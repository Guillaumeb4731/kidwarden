//! Comptes de la machine : ceux de /etc/passwd, et ceux qu'un annuaire connaît
//! (LDAP, Active Directory, systemd-homed…), demandés un par un à `getent`.
//!
//! Le pare-feu filtre tout uid de compte humain, connu ou non, sauf ceux qui sont
//! exemptés : un compte du réseau ou un compte tout juste créé est filtré dès sa
//! première connexion, sans attendre d'avoir été vu ici.

use kidwarden_core::config::Config;
use kidwarden_core::i18n::Text;
use kidwarden_core::protocol::SystemUser;
use kidwarden_core::users::{self, UidRange};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::SystemTime;

/// Un annuaire injoignable ne doit pas retenir le démon (secondes).
const GETENT_TIMEOUT: &str = "3";

pub struct Accounts {
    /// Comptes humains, triés par nom.
    pub users: Vec<SystemUser>,
    passwd: String,
    network: String,
    login_defs: String,
}

/// Comptes humains de la machine et de l'annuaire.
pub fn read(config: &Config) -> Result<Accounts, Text> {
    let file = |p: &str| fs::read_to_string(p).map_err(|e| Text::ctx(p, e));
    let passwd = file("/etc/passwd")?;
    let mut group = file("/etc/group")?;
    let login_defs = fs::read_to_string("/etc/login.defs").unwrap_or_default();

    // administrateurs déclarés par l'annuaire
    group.push('\n');
    group.push_str(&getent("group", &users::ADMIN_GROUPS.map(String::from)));

    let local = users::names_and_uids(&passwd);
    let names: BTreeSet<&str> = local.iter().map(|(n, _)| *n).collect();
    let uids: BTreeSet<u32> = local.iter().map(|(_, u)| *u).collect();
    let mut wanted: BTreeSet<String> = config.users.keys().cloned().collect();
    wanted.extend(users::administrators(&group, &passwd));
    wanted.retain(|n| !names.contains(n.as_str()));
    // comptes de l'annuaire déjà venus : session ouverte ou dossier personnel
    let seen = sessions().into_iter().chain(home_owners());
    wanted.extend(
        seen.filter(|u| !uids.contains(u) && users::is_human_uid(*u, &login_defs))
            .map(|u| u.to_string()),
    );
    let wanted: Vec<String> = wanted.into_iter().collect();
    let network = getent("passwd", &wanted);
    let found: Vec<String> = users::names_and_uids(&network)
        .into_iter()
        .map(|(n, _)| n.to_owned())
        .collect();
    let groups = getent("initgroups", &found);
    Ok(Accounts {
        users: users::human_users(&passwd, (&network, &groups), &group, &login_defs, |h| {
            Path::new(h).is_dir()
        }),
        passwd,
        network,
        login_defs,
    })
}

impl Accounts {
    /// Les uid à filtrer, par profil : tous ceux de comptes humains, sauf les privilégiés.
    pub fn profile_uids(&self, config: &Config) -> BTreeMap<String, Vec<UidRange>> {
        let subuid = fs::read_to_string("/etc/subuid").unwrap_or_default();
        users::profile_uids(
            &self.users,
            |u| config.profile_of(u),
            &config.filtering.default_profile,
            &self.passwd,
            &subuid,
            &self.login_defs,
        )
        .into_iter()
        .map(|(p, r)| (p.to_owned(), r))
        .collect()
    }

    /// Profils des comptes filtrés qui ont une session.
    pub fn connected_profiles(&self, config: &Config) -> BTreeSet<String> {
        let all = self.profile_uids(config);
        let inside =
            |ranges: &[UidRange], uid| ranges.iter().any(|(a, b)| (*a..=*b).contains(&uid));
        let sessions = sessions();
        all.into_iter()
            .filter(|(_, ranges)| sessions.iter().any(|u| inside(ranges, *u)))
            .map(|(p, _)| p)
            .collect()
    }

    /// gid principal d'un compte, et s'il est de la machine (dans /etc/passwd).
    pub fn primary_gid(&self, name: &str) -> Option<(u32, bool)> {
        users::primary_gid(&self.passwd, name)
            .map(|g| (g, true))
            .or_else(|| users::primary_gid(&self.network, name).map(|g| (g, false)))
    }
}

/// Un fichier par compte qui a une session, nommé par son uid (logind).
const SESSIONS: &str = "/run/systemd/users";

fn sessions() -> Vec<u32> {
    let entries = fs::read_dir(SESSIONS).into_iter().flatten();
    entries
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
        .collect()
}

fn home_owners() -> Vec<u32> {
    let entries = fs::read_dir("/home").into_iter().flatten();
    entries
        .flatten()
        .filter_map(|e| Some(e.metadata().ok()?.uid()))
        .collect()
}

/// Lignes de `getent BASE CLÉ…`. Annuaire muet : dernière réponse reçue pour les mêmes
/// clés, pour qu'un compte privilégié du réseau le reste pendant une panne.
fn getent(base: &'static str, keys: &[String]) -> String {
    type Answers = BTreeMap<&'static str, (Vec<String>, String)>;
    static LAST: Mutex<Answers> = Mutex::new(BTreeMap::new());
    if keys.is_empty() {
        return String::new();
    }
    let out = Command::new("timeout")
        .args([GETENT_TIMEOUT, "getent", base, "--"])
        .args(keys)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    match out {
        // 2 : certaines clés sont inconnues, les autres lignes sont données
        Ok(o) if matches!(o.status.code(), Some(0 | 2)) => {
            let text = String::from_utf8_lossy(&o.stdout).into_owned();
            last.insert(base, (keys.to_vec(), text.clone()));
            text
        }
        _ => last
            .get(base)
            .filter(|(k, _)| k == keys)
            .map(|(_, t)| t.clone())
            .unwrap_or_default(),
    }
}

pub type Stamp = [Option<(SystemTime, u64)>; 4];

/// Change quand un compte ou un groupe de la machine est créé, modifié ou supprimé, et
/// quand un compte ouvre sa première session ou ferme la dernière.
pub fn stamp() -> Stamp {
    ["/etc/passwd", "/etc/group", "/etc/subuid", SESSIONS].map(|p| {
        let m = fs::metadata(p).ok()?;
        Some((m.modified().ok()?, m.ino()))
    })
}
