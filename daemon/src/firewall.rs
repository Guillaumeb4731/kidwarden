//! Pare-feu : la table nftables `inet kidwarden`.
//!
//! Remplace `nftablesreload` et `nftablesbuild` du script CTparental, pour la
//! partie filtrage. Pour chaque compte filtré :
//! - ses requêtes DNS (port 53) sont renvoyées au résolveur filtrant ;
//! - DNS-over-TLS et DNS-over-QUIC (port 853), qui le contourneraient, sont rejetés ;
//! - les adresses IP des catégories bloquées sont rejetées.
//!
//! La table est rechargée d'un bloc (`nft -f -`, une transaction) et seulement
//! quand ce qui la compose a changé.

use kidwarden_core::config::{Config, Mode};
use kidwarden_core::lists::Index;
use kidwarden_core::protocol::{FirewallStatus, SystemUser};
use md5::{Digest, Md5};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;

const TABLE: &str = "inet kidwarden";
/// Change quand la façon d'écrire les règles change.
const FORMAT: &str = "kidwarden-nft-1";

/// Ce dont dépendent les règles.
pub struct Input {
    pub config: Config,
    pub index: Index,
    pub gen_dir: PathBuf,
    /// Le résolveur écoute aussi sur [::1]:54.
    pub v6_loopback: bool,
}

/// Les règles à charger.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub uids: Vec<u32>,
    /// Comptes dont le temps de navigation est épuisé : tout le réseau coupé,
    /// sauf la boucle locale.
    pub web_blocked: Vec<u32>,
    pub v4: BTreeSet<(Ipv4Addr, u8)>,
    pub v6: BTreeSet<(Ipv6Addr, u8)>,
    pub v6_loopback: bool,
}

fn parse_v4(s: &str) -> Option<(Ipv4Addr, u8)> {
    let (a, len) = s.split_once('/').unwrap_or((s, "32"));
    let len: u8 = len.parse().ok().filter(|l| (1..=32).contains(l))?;
    let mask = u32::MAX.checked_shl(32 - u32::from(len)).unwrap_or(0);
    let net = Ipv4Addr::from(u32::from(a.parse::<Ipv4Addr>().ok()?) & mask);
    // jamais la boucle locale (le résolveur y écoute) : ni dedans, ni par-dessus
    let lo = 0x7f00_0000;
    let touches_lo = u32::from(net) >> 24 == 127 || lo & mask == u32::from(net);
    (!touches_lo && !net.is_unspecified()).then_some((net, len))
}

fn parse_v6(s: &str) -> Option<(Ipv6Addr, u8)> {
    let (a, len) = s.split_once('/').unwrap_or((s, "128"));
    let len: u8 = len.parse().ok().filter(|l| (1..=128).contains(l))?;
    let mask = u128::MAX.checked_shl(128 - u32::from(len)).unwrap_or(0);
    let net = Ipv6Addr::from(u128::from(a.parse::<Ipv6Addr>().ok()?) & mask);
    let lo = Ipv6Addr::LOCALHOST;
    let covers_lo = u128::from(lo) & mask == u128::from(net);
    (!covers_lo && !net.is_unspecified()).then_some((net, len))
}

/// Comptes filtrés : tous les comptes humains, sauf les privilégiés quand les
/// comptes privilégiés sont activés.
pub fn filtered(config: &Config, users: &[SystemUser]) -> Vec<SystemUser> {
    users
        .iter()
        .filter(|u| {
            !(config.privileged.enabled && config.users.get(&u.name).is_some_and(|c| c.privileged))
        })
        .cloned()
        .collect()
}

/// Lit les adresses des catégories bloquées (mode liste noire seulement : en
/// liste blanche, le résolveur bloque déjà tout nom non permis).
pub fn plan(input: &Input, uids: Vec<u32>) -> std::io::Result<Plan> {
    let mut p = Plan {
        uids,
        v6_loopback: input.v6_loopback,
        ..Plan::default()
    };
    let f = &input.config.filtering;
    if f.mode == Mode::Blacklist {
        for c in &f.blacklist {
            if !input.index.categories.iter().any(|i| i.name == *c) {
                continue;
            }
            let dir = input.gen_dir.join(c);
            for line in BufReader::new(fs::File::open(dir.join("ipv4"))?).lines() {
                p.v4.extend(parse_v4(line?.trim()));
            }
            for line in BufReader::new(fs::File::open(dir.join("ipv6"))?).lines() {
                p.v6.extend(parse_v6(line?.trim()));
            }
        }
    }
    Ok(p)
}

fn elements<A: std::fmt::Display>(set: &BTreeSet<(A, u8)>, full: u8) -> String {
    let mut out = String::new();
    for (i, (a, len)) in set.iter().enumerate() {
        if i > 0 {
            out.push_str(if i % 8 == 0 { ",\n\t\t\t" } else { ", " });
        }
        if *len == full {
            let _ = write!(out, "{a}");
        } else {
            let _ = write!(out, "{a}/{len}");
        }
    }
    out
}

/// Le script nft : la table est supprimée puis recréée dans la même transaction
/// (ses ensembles sont donc vidés). « table … » d'abord : la suppression ne
/// peut pas échouer si elle n'existe pas encore.
pub fn script(p: &Plan) -> String {
    let mut s = format!("table {TABLE}\ndelete table {TABLE}\ntable {TABLE} {{\n");
    s.push_str("\tset filtered {\n\t\ttypeof meta skuid\n");
    if !p.uids.is_empty() {
        let uids: Vec<String> = p.uids.iter().map(u32::to_string).collect();
        let _ = writeln!(s, "\t\telements = {{ {} }}", uids.join(", "));
    }
    s.push_str("\t}\n");
    s.push_str("\tset web_blocked {\n\t\ttypeof meta skuid\n");
    if !p.web_blocked.is_empty() {
        let uids: Vec<String> = p.web_blocked.iter().map(u32::to_string).collect();
        let _ = writeln!(s, "\t\telements = {{ {} }}", uids.join(", "));
    }
    s.push_str("\t}\n");
    for (name, kind, els) in [
        ("blocked_v4", "ipv4_addr", elements(&p.v4, 32)),
        ("blocked_v6", "ipv6_addr", elements(&p.v6, 128)),
    ] {
        let _ = writeln!(
            s,
            "\tset {name} {{\n\t\ttype {kind}\n\t\tflags interval\n\t\tauto-merge"
        );
        if !els.is_empty() {
            let _ = writeln!(s, "\t\telements = {{ {els} }}");
        }
        s.push_str("\t}\n");
    }
    // saut explicite vers les chaînes des comptes filtrés : un paquet sans socket
    // (émis par le noyau) n'a pas d'uid et reste hors du filtrage
    s.push_str(
        "\tchain filter_output {\n\
         \t\ttype filter hook output priority filter; policy accept;\n\
         \t\t# temps de navigation épuisé (horaires)\n\
         \t\tmeta skuid @web_blocked oifname != \"lo\" reject\n\
         \t\tmeta skuid @filtered jump filtered\n\
         \t}\n\
         \tchain filtered {\n\
         \t\t# DNS-over-TLS et DNS-over-QUIC contourneraient le résolveur filtrant\n\
         \t\tmeta l4proto { tcp, udp } th dport 853 reject\n",
    );
    if !p.v6_loopback {
        s.push_str("\t\tmeta nfproto ipv6 meta l4proto { tcp, udp } th dport 53 reject\n");
    }
    s.push_str(
        "\t\tip daddr @blocked_v4 reject\n\
         \t\tip6 daddr @blocked_v6 reject\n\
         \t}\n\
         \tchain dns_output {\n\
         \t\ttype nat hook output priority dstnat; policy accept;\n\
         \t\tmeta skuid @filtered jump filtered_dns\n\
         \t}\n\
         \tchain filtered_dns {\n\
         \t\tmeta nfproto ipv4 meta l4proto { tcp, udp } th dport 53 dnat ip to 127.0.0.10:54\n",
    );
    if p.v6_loopback {
        s.push_str(
            "\t\tmeta nfproto ipv6 meta l4proto { tcp, udp } th dport 53 dnat ip6 to [::1]:54\n",
        );
    }
    s.push_str("\t}\n}\n");
    s
}

fn nft_binary() -> Option<PathBuf> {
    ["/usr/sbin/nft", "/usr/bin/nft", "/sbin/nft"]
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
}

/// Charge un script par `nft -f -`.
fn nft_load(text: &str) -> Result<(), String> {
    let nft = nft_binary().ok_or("nft n'est pas installé (paquet nftables)")?;
    let mut child = Command::new(nft)
        .args(["-f", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("nft : {e}"))?;
    let mut stdin = child.stdin.take().expect("stdin");
    let written = stdin.write_all(text.as_bytes());
    drop(stdin);
    let out = child.wait_with_output().map_err(|e| format!("nft : {e}"))?;
    if out.status.success() {
        written.map_err(|e| format!("nft : {e}"))
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(format!(
            "nft : {}",
            err.lines().take(6).collect::<Vec<_>>().join(" / ")
        ))
    }
}

/// La table existe-t-elle ? (`-t` : sans le contenu des ensembles)
fn table_exists() -> bool {
    nft_binary().is_some_and(|nft| {
        Command::new(nft)
            .args(["-t", "list", "table", "inet", "kidwarden"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    })
}

/// Ce qui contourne le filtrage par DNS sur cette machine.
pub fn warnings(nsswitch: &str) -> Vec<String> {
    let mut out = Vec::new();
    let hosts = nsswitch
        .lines()
        .map(|l| l.split('#').next().unwrap_or(""))
        .find_map(|l| l.trim().strip_prefix("hosts:"));
    if hosts.is_some_and(|h| h.split_whitespace().any(|w| w == "resolve")) {
        out.push(
            "/etc/nsswitch.conf : « resolve » (systemd-resolved par D-Bus) contourne le \
             pare-feu ; à retirer de la ligne « hosts » (ce que faisait l'installation de CTparental)"
                .to_owned(),
        );
    }
    out
}

/// « 1 compte filtré », « 2 comptes filtrés ».
pub fn accounts(n: usize) -> String {
    if n < 2 {
        format!("{n} compte filtré")
    } else {
        format!("{n} comptes filtrés")
    }
}

pub struct Firewall {
    managed: bool,
    inner: Mutex<State>,
}

#[derive(Default)]
struct State {
    status: FirewallStatus,
    fingerprint: Option<String>,
}

fn fingerprint(input: Option<&Input>, uids: &[u32], web_blocked: &[u32]) -> String {
    let parts = input.map(|i| {
        (
            i.config.filtering.mode,
            &i.config.filtering.blacklist,
            (&i.index.fingerprint, i.index.created),
            &i.gen_dir,
            i.v6_loopback,
        )
    });
    let data =
        serde_json::to_vec(&(FORMAT, parts, uids, web_blocked)).expect("empreinte sérialisable");
    Md5::digest(&data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Firewall {
    pub fn new(managed: bool) -> Self {
        Self {
            managed,
            inner: Mutex::new(State {
                status: FirewallStatus {
                    managed,
                    ..FirewallStatus::default()
                },
                fingerprint: None,
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn status(&self) -> FirewallStatus {
        self.lock().status.clone()
    }

    fn fail(&self, e: String) {
        eprintln!("pare-feu : {e}");
        let mut s = self.lock();
        s.status.last_error = Some(e);
        // on réessaiera au passage suivant
        s.fingerprint = None;
    }

    /// Met la table en place, ou la retire quand il n'y a ni filtrage (`None`) ni
    /// compte sans navigation.
    pub async fn apply(&self, input: Option<Input>, web_blocked: Vec<u32>) {
        self.lock().status.warnings =
            warnings(&fs::read_to_string("/etc/nsswitch.conf").unwrap_or_default());
        if !self.managed {
            return;
        }
        if input.is_none() && web_blocked.is_empty() {
            let had = self.lock().status.active;
            if had
                || tokio::task::spawn_blocking(table_exists)
                    .await
                    .unwrap_or(true)
            {
                let removed = tokio::task::spawn_blocking(|| {
                    nft_load(&format!("table {TABLE}\ndelete table {TABLE}\n"))
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
                match removed {
                    Ok(()) => eprintln!("pare-feu : règles retirées"),
                    Err(e) => return self.fail(e),
                }
            }
            let mut s = self.lock();
            s.status.active = false;
            s.status.filtered_users.clear();
            s.status.blocked_ipv4 = 0;
            s.status.blocked_ipv6 = 0;
            s.status.last_error = None;
            s.fingerprint = None;
            return;
        }

        let users = match (&input, crate::server::system_users()) {
            (None, _) => Vec::new(),
            (Some(i), Ok(u)) => filtered(&i.config, &u),
            (Some(_), Err(e)) => return self.fail(e),
        };
        let uids: Vec<u32> = users.iter().map(|u| u.uid).collect();
        let fp = fingerprint(input.as_ref(), &uids, &web_blocked);
        let same = self.lock().fingerprint.as_deref() == Some(fp.as_str());
        if same
            && tokio::task::spawn_blocking(table_exists)
                .await
                .unwrap_or(false)
        {
            return;
        }
        let loaded = tokio::task::spawn_blocking(move || {
            let mut p = match &input {
                Some(i) => plan(i, uids).map_err(|e| format!("listes : {e}"))?,
                None => Plan::default(),
            };
            p.web_blocked = web_blocked;
            nft_load(&script(&p))?;
            Ok::<_, String>((p.v4.len() as u64, p.v6.len() as u64))
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
        match loaded {
            Ok((v4, v6)) => {
                eprintln!(
                    "pare-feu : règles chargées ({}, {v4} adresses IPv4 et {v6} IPv6 rejetées)",
                    accounts(users.len())
                );
                let mut s = self.lock();
                s.status.active = true;
                s.status.filtered_users = users.into_iter().map(|u| u.name).collect();
                s.status.blocked_ipv4 = v4;
                s.status.blocked_ipv6 = v6;
                s.status.applied = Some(crate::lists::now());
                s.status.last_error = None;
                s.fingerprint = Some(fp);
            }
            Err(e) => self.fail(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kidwarden_core::config::User;

    #[test]
    fn adresses() {
        assert_eq!(parse_v4("1.2.3.4"), Some(("1.2.3.4".parse().unwrap(), 32)));
        // bits d'hôte remis à zéro : nft refuserait 10.1.2.3/8
        assert_eq!(
            parse_v4("10.1.2.3/8"),
            Some(("10.0.0.0".parse().unwrap(), 8))
        );
        for bad in [
            "127.0.0.10",
            "127.1.0.0/16",
            "64.0.0.0/2",
            "0.0.0.0",
            "1.2.3.4/0",
            "x",
        ] {
            assert_eq!(parse_v4(bad), None, "{bad}");
        }
        assert_eq!(
            parse_v6("2001:db8::1/32"),
            Some(("2001:db8::".parse().unwrap(), 32))
        );
        for bad in ["::1", "::/1", "::", "1::/129"] {
            assert_eq!(parse_v6(bad), None, "{bad}");
        }
    }

    #[test]
    fn comptes_filtres() {
        let users = vec![
            SystemUser {
                name: "parent".into(),
                uid: 1000,
            },
            SystemUser {
                name: "enfant".into(),
                uid: 1001,
            },
        ];
        let mut c = Config::default();
        c.users.insert(
            "parent".into(),
            User {
                privileged: true,
                ..User::default()
            },
        );
        // comptes privilégiés désactivés : tout le monde est filtré
        assert_eq!(filtered(&c, &users).len(), 2);
        c.privileged.enabled = true;
        let f = filtered(&c, &users);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].name, "enfant");
    }

    #[test]
    fn script_nft() {
        let mut p = Plan {
            uids: vec![1001, 1002],
            v6_loopback: true,
            ..Plan::default()
        };
        p.v4.insert(("1.2.3.4".parse().unwrap(), 32));
        p.v4.insert(("10.0.0.0".parse().unwrap(), 8));
        let s = script(&p);
        assert!(s.starts_with("table inet kidwarden\ndelete table inet kidwarden\n"));
        assert!(s.contains("elements = { 1001, 1002 }"));
        assert!(s.contains("elements = { 1.2.3.4, 10.0.0.0/8 }"));
        assert!(s.contains("dnat ip to 127.0.0.10:54"));
        assert!(s.contains("dnat ip6 to [::1]:54"));
        assert!(s.contains("meta skuid @web_blocked oifname != \"lo\" reject"));
        assert!(!s.contains("set web_blocked {\n\t\ttypeof meta skuid\n\t\telements"));
        let w = script(&Plan {
            web_blocked: vec![1003],
            ..Plan::default()
        });
        assert!(w.contains("set web_blocked {\n\t\ttypeof meta skuid\n\t\telements = { 1003 }"));
        // ensemble IPv6 vide : pas de ligne elements
        let v6 = s.split("set blocked_v6").nth(1).unwrap();
        assert!(!v6.split('}').next().unwrap().contains("elements"));
        let no6 = script(&Plan::default());
        assert!(!no6.contains("dnat ip6"));
        assert!(no6.contains("meta nfproto ipv6 meta l4proto { tcp, udp } th dport 53 reject"));
        assert!(!no6.contains("typeof meta skuid\n\t\telements"));
    }

    #[test]
    fn contournements() {
        let fedora = "passwd: files\nhosts:      files myhostname resolve [!UNAVAIL=return] dns\n";
        assert_eq!(warnings(fedora).len(), 1);
        assert!(warnings("hosts: files dns # resolve\n").is_empty());
        assert!(warnings("hosts: files mdns4_minimal [NOTFOUND=return] dns\n").is_empty());
    }

    #[test]
    fn lecture_des_listes() {
        let base = std::env::temp_dir().join(format!("kidwarden-nft-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("adult")).unwrap();
        fs::write(base.join("adult/ipv4"), "1.2.3.4\n1.2.3.4\n5.6.0.0/16\n").unwrap();
        fs::write(base.join("adult/ipv6"), "2001:db8::/32\n").unwrap();
        let index: Index = serde_json::from_str(
            r#"{"created":1,"fingerprint":"f","toulouse_md5":null,"categories":[
            {"name":"adult","blacklist":true,"whitelist":false,"source":"toulouse","domains":0,"ipv4":3,"ipv6":1}]}"#,
        )
        .unwrap();
        let mut config = Config::default();
        config.filtering.blacklist = vec!["adult".into(), "absente".into()];
        let mut input = Input {
            config,
            index,
            gen_dir: base.clone(),
            v6_loopback: true,
        };
        let p = plan(&input, vec![1001]).unwrap();
        assert_eq!((p.v4.len(), p.v6.len()), (2, 1));
        input.config.filtering.mode = Mode::Whitelist;
        let p = plan(&input, vec![1001]).unwrap();
        assert!(p.v4.is_empty() && p.v6.is_empty());
        let _ = fs::remove_dir_all(&base);
    }
}

/// Écrit le script des listes de `KIDWARDEN_LISTS` (une génération) dans
/// `KIDWARDEN_NFT_OUT`, pour le vérifier avec `unshare -rn nft -c -f` :
/// `cargo test -p kidwardend -- --ignored script_reel`.
#[cfg(test)]
#[test]
#[ignore]
fn script_reel() {
    let gen_dir = PathBuf::from(std::env::var("KIDWARDEN_LISTS").expect("KIDWARDEN_LISTS"));
    let index: Index =
        serde_json::from_slice(&fs::read(gen_dir.join("index.json")).unwrap()).unwrap();
    let input = Input {
        config: Config::default(),
        index,
        gen_dir,
        v6_loopback: true,
    };
    let p = plan(&input, vec![1001, 1002]).unwrap();
    fs::write(
        std::env::var("KIDWARDEN_NFT_OUT").expect("KIDWARDEN_NFT_OUT"),
        script(&p),
    )
    .unwrap();
}
