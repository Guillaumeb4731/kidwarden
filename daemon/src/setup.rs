//! Installation et désinstallation : ce que les paquets (deb, rpm, Arch) font
//! faire au démon, pour que les trois formats se comportent de la même façon.
//!
//! - `kidwardend --setup` (après installation ou mise à jour) : retire `resolve` de
//!   la ligne `hosts:` de /etc/nsswitch.conf. Avec lui, les programmes résolvent les
//!   noms par systemd-resolved, en D-Bus, sans passer par le port 53 que le
//!   pare-feu renvoie au résolveur filtrant.
//! - `kidwardend --uninstall` (avant suppression, démon arrêté) : remet
//!   nsswitch.conf, retire les politiques des navigateurs et l'autorité, la table
//!   nftables et ses règles enregistrées, arrête le résolveur et déverrouille les comptes verrouillés par les
//!   horaires.

use crate::texts as t;
use kidwarden_core::i18n::Text;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::path::Path;
use std::process::{Command, Stdio};

const NSSWITCH: &str = "/etc/nsswitch.conf";
const STATE: &str = "/var/lib/kidwarden/setup.json";

/// Ce que l'installation a changé hors de ses propres fichiers.
#[derive(Debug, Default, Serialize, Deserialize)]
struct State {
    /// Ligne `hosts:` d'origine et celle écrite à la place.
    nsswitch_original: Option<String>,
    nsswitch_written: Option<String>,
}

/// Ligne `hosts:` sans `resolve` (et son action entre crochets) ; `None` : rien à
/// retirer.
pub fn strip_resolve(line: &str) -> Option<String> {
    let rest = line.strip_prefix("hosts:")?;
    let mut out = Vec::new();
    let mut words = rest.split_whitespace().peekable();
    let mut removed = false;
    while let Some(w) = words.next() {
        if w == "resolve" {
            removed = true;
            // action qui suit : « [!UNAVAIL=return] », éventuellement en plusieurs mots
            if words.peek().is_some_and(|n| n.starts_with('[')) {
                for n in words.by_ref() {
                    if n.ends_with(']') {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(w);
    }
    removed.then(|| format!("hosts:{:>width$}{}", "", out.join(" "), width = 6))
}

/// Remplace une ligne en gardant le fichier (droits, inode, lien symbolique : sur
/// Fedora, /etc/nsswitch.conf est un lien géré par authselect).
fn replace_line(path: &Path, old: &str, new: &str) -> io::Result<bool> {
    let target = fs::canonicalize(path)?;
    let text = fs::read_to_string(&target)?;
    if !text.lines().any(|l| l == old) {
        return Ok(false);
    }
    let mut out: String = text
        .lines()
        .map(|l| if l == old { new } else { l })
        .collect::<Vec<_>>()
        .join("\n");
    if text.ends_with('\n') {
        out.push('\n');
    }
    let mut f = fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&target)?;
    f.write_all(out.as_bytes())?;
    f.sync_all()?;
    Ok(true)
}

fn load_state(path: &Path) -> State {
    fs::read(path)
        .ok()
        .and_then(|t| serde_json::from_slice(&t).ok())
        .unwrap_or_default()
}

fn save_state(path: &Path, s: &State) -> io::Result<()> {
    if let Some(d) = path.parent() {
        fs::create_dir_all(d)?;
    }
    fs::write(path, serde_json::to_vec_pretty(s).expect("sérialisable"))
}

fn nsswitch_setup(nsswitch: &Path, state: &Path) -> Result<Option<String>, Text> {
    let text = fs::read_to_string(nsswitch).map_err(|e| Text::ctx(nsswitch.display(), e))?;
    let Some(line) = text.lines().find(|l| l.starts_with("hosts:")) else {
        return Ok(None);
    };
    let Some(new) = strip_resolve(line) else {
        return Ok(None);
    };
    let mut st = load_state(state);
    // déjà retiré une fois : on garde la toute première ligne d'origine
    if st.nsswitch_original.is_none() {
        st.nsswitch_original = Some(line.to_owned());
    }
    st.nsswitch_written = Some(new.clone());
    save_state(state, &st).map_err(|e| Text::ctx(state.display(), e))?;
    replace_line(nsswitch, line, &new).map_err(|e| Text::ctx(nsswitch.display(), e))?;
    Ok(Some(new))
}

fn nsswitch_restore(nsswitch: &Path, state: &Path) -> Result<bool, Text> {
    let st = load_state(state);
    let (Some(orig), Some(written)) = (st.nsswitch_original, st.nsswitch_written) else {
        return Ok(false);
    };
    // modifiée depuis par l'administrateur : on la laisse
    let done =
        replace_line(nsswitch, &written, &orig).map_err(|e| Text::ctx(nsswitch.display(), e))?;
    let _ = fs::remove_file(state);
    Ok(done)
}

pub fn setup() -> Result<(), Text> {
    let mut errors = Vec::new();
    match nsswitch_setup(Path::new(NSSWITCH), Path::new(STATE)) {
        Ok(Some(line)) => println!("{}", t::resolve_removed(NSSWITCH, &line)),
        Ok(None) => {}
        Err(e) => errors.push(e),
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(Text::join(&errors, "\n"))
    }
}

pub fn run(cmd: &str, args: &[&str]) -> Result<(), Text> {
    let path = ["/usr/sbin", "/usr/bin", "/sbin", "/bin"]
        .iter()
        .map(|d| Path::new(d).join(cmd))
        .find(|p| p.is_file())
        .ok_or_else(|| t::command_not_found(cmd))?;
    let out = Command::new(path)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Text::ctx(cmd, e))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(Text::ctx(
            format!("{cmd} {}", args.join(" ")),
            String::from_utf8_lossy(&out.stderr).trim(),
        ))
    }
}

/// Rejoint l'espace réseau du système. pacman (7.1) lance les scripts des paquets dans un
/// espace à part : `nft` n'y voit pas notre table, qui resterait en place après le retrait,
/// et les comptes filtrés n'auraient plus de DNS.
fn join_system_network() -> io::Result<()> {
    let net = fs::File::open("/proc/1/ns/net")?;
    // SAFETY: le descripteur est ouvert et valable pendant l'appel ; seul le fil courant,
    // celui qui lance ensuite les commandes, change d'espace réseau.
    match unsafe { libc::setns(net.as_raw_fd(), libc::CLONE_NEWNET) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

pub fn uninstall() -> Result<(), Text> {
    let mut errors = Vec::new();
    if let Err(e) = join_system_network() {
        errors.push(Text::ctx("/proc/1/ns/net", e));
    }
    if let Err(e) = crate::hours::unlock_all() {
        errors.push(e);
    }
    let _ = fs::remove_file(crate::hours::DEFAULT_FILE);
    let _ = fs::remove_file(crate::firewall::SAVED);
    // table absente : rien à faire
    if run("nft", &["list", "table", "inet", "kidwarden"]).is_ok() {
        match run("nft", &["delete", "table", "inet", "kidwarden"]) {
            Ok(()) => println!("{}", t::table_removed()),
            Err(e) => errors.push(e),
        }
    }
    // un par un : systemctl n'arrête rien si l'un des services n'est pas chargé
    for unit in ["kidwarden-dnscrypt@*.service", crate::dns::OLD_UNIT] {
        let _ = run("systemctl", &["stop", unit]);
    }
    if let Err(e) = crate::browsers::remove_all(Path::new(crate::browsers::DEFAULT_DIR)) {
        errors.push(e);
    }
    match nsswitch_restore(Path::new(NSSWITCH), Path::new(STATE)) {
        Ok(true) => println!("{}", t::hosts_restored(NSSWITCH)),
        Ok(false) => {}
        Err(e) => errors.push(e),
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(Text::join(&errors, "\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retrait_de_resolve() {
        assert_eq!(
            strip_resolve(
                "hosts:      files myhostname mdns4_minimal [NOTFOUND=return] resolve [!UNAVAIL=return] dns"
            )
            .as_deref(),
            Some("hosts:      files myhostname mdns4_minimal [NOTFOUND=return] dns")
        );
        assert_eq!(
            strip_resolve("hosts: files resolve dns").as_deref(),
            Some("hosts:      files dns")
        );
        assert_eq!(strip_resolve("hosts: files dns"), None);
        assert_eq!(strip_resolve("passwd: files resolve"), None);
    }

    #[test]
    fn nsswitch_retire_puis_remis_par_le_lien() {
        let d = std::env::temp_dir().join(format!("kidwarden-setup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        // comme sur Fedora : un lien vers le fichier d'authselect
        let real = d.join("authselect-nsswitch.conf");
        let original = "passwd: files\nhosts:      files resolve [!UNAVAIL=return] dns\n";
        fs::write(&real, original).unwrap();
        let link = d.join("nsswitch.conf");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let state = d.join("state/setup.json");

        assert!(nsswitch_setup(&link, &state).unwrap().is_some());
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            fs::read_to_string(&real).unwrap(),
            "passwd: files\nhosts:      files dns\n"
        );
        // seconde fois : rien à faire
        assert!(nsswitch_setup(&link, &state).unwrap().is_none());
        assert!(nsswitch_restore(&link, &state).unwrap());
        assert_eq!(fs::read_to_string(&real).unwrap(), original);
        assert!(!state.exists());
        fs::remove_dir_all(&d).unwrap();
    }
}
