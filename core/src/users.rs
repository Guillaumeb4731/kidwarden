//! Comptes de la machine qu'on peut régler (même règle que `listeusers` de CTparental) :
//! uid entre UID_MIN et UID_MAX de /etc/login.defs, dossier personnel existant,
//! hors compte technique `ctsync`.

use crate::protocol::SystemUser;
use std::collections::BTreeSet;

/// Bornes UID_MIN et UID_MAX lues dans le texte de /etc/login.defs.
pub fn uid_range(login_defs: &str) -> (u32, u32) {
    let get = |key: &str, default: u32| {
        login_defs
            .lines()
            .filter_map(|l| {
                let mut it = l.split_whitespace();
                (it.next() == Some(key)).then(|| it.next()?.parse().ok())?
            })
            .next_back()
            .unwrap_or(default)
    };
    (get("UID_MIN", 1000), get("UID_MAX", 60000))
}

/// Comptes membres de wheel, sudo ou admin (groupe secondaire ou principal).
pub fn administrators(group: &str, passwd: &str) -> BTreeSet<String> {
    let mut gids = BTreeSet::new();
    let mut out = BTreeSet::new();
    for line in group.lines() {
        let f: Vec<&str> = line.split(':').collect();
        if f.len() >= 4 && matches!(f[0], "wheel" | "sudo" | "admin") {
            gids.insert(f[2].to_owned());
            out.extend(f[3].split(',').filter(|u| !u.is_empty()).map(str::to_owned));
        }
    }
    for line in passwd.lines() {
        let f: Vec<&str> = line.split(':').collect();
        if f.len() >= 4 && gids.contains(f[3]) {
            out.insert(f[0].to_owned());
        }
    }
    out
}

/// Comptes humains de textes au format /etc/passwd et /etc/group, triés par nom.
pub fn human_users(
    passwd: &str,
    group: &str,
    login_defs: &str,
    home_exists: impl Fn(&str) -> bool,
) -> Vec<SystemUser> {
    let (min, max) = uid_range(login_defs);
    let admins = administrators(group, passwd);
    let mut out: Vec<_> = passwd
        .lines()
        .filter_map(|l| {
            let f: Vec<_> = l.split(':').collect();
            let (name, uid, home) = (*f.first()?, f.get(2)?.parse::<u32>().ok()?, *f.get(5)?);
            (name != "ctsync" && (min..=max).contains(&uid) && home_exists(home)).then(|| {
                SystemUser {
                    name: name.to_owned(),
                    uid,
                    admin: admins.contains(name),
                }
            })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out.dedup_by(|a, b| a.name == b.name);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comptes_humains() {
        let passwd = "root:x:0:0::/root:/bin/bash\n\
                      guillaume:x:1000:1000::/home/guillaume:/bin/bash\n\
                      enfant:x:1001:1001::/home/enfant:/bin/bash\n\
                      sansdossier:x:1002:1002::/home/absent:/bin/bash\n\
                      ctsync:x:1003:1003::/home/ctsync:/bin/sh\n\
                      nobody:x:65534:65534::/nonexistent:/usr/sbin/nologin\n\
                      ligne cassée\n";
        let defs = "# commentaire\nUID_MIN\t\t 1000\nUID_MAX 60000\nSYS_UID_MIN 100\n";
        let users = human_users(passwd, "sudo:x:27:guillaume\n", defs, |h| {
            h != "/home/absent"
        });
        let names: Vec<_> = users.iter().map(|u| u.name.as_str()).collect();
        assert_eq!(names, ["enfant", "guillaume"]);
        assert_eq!([users[0].admin, users[1].admin], [false, true]);
        assert_eq!(uid_range(""), (1000, 60000));
    }

    #[test]
    fn administrateurs() {
        let group = "root:x:0:\nwheel:x:10:parent\nsudo:x:27:\nusers:x:100:enfant\n";
        let passwd = "admin2:x:1005:10::/home/admin2:/bin/bash\nenfant:x:1001:1001::/home/enfant:/bin/bash\n";
        assert_eq!(
            administrators(group, passwd),
            BTreeSet::from(["admin2".to_owned(), "parent".to_owned()])
        );
    }
}
