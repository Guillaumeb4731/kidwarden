//! Comptes de la machine qu'on peut régler (même règle que `listeusers` de CTparental) :
//! uid entre UID_MIN et UID_MAX de /etc/login.defs, dossier personnel existant,
//! hors compte technique `ctsync`.

use crate::protocol::SystemUser;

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

/// Comptes humains d'un texte au format /etc/passwd, triés par nom.
pub fn human_users(
    passwd: &str,
    login_defs: &str,
    home_exists: impl Fn(&str) -> bool,
) -> Vec<SystemUser> {
    let (min, max) = uid_range(login_defs);
    let mut out: Vec<_> = passwd
        .lines()
        .filter_map(|l| {
            let f: Vec<_> = l.split(':').collect();
            let (name, uid, home) = (*f.first()?, f.get(2)?.parse::<u32>().ok()?, *f.get(5)?);
            (name != "ctsync" && (min..=max).contains(&uid) && home_exists(home)).then(|| {
                SystemUser {
                    name: name.to_owned(),
                    uid,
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
        let users = human_users(passwd, defs, |h| h != "/home/absent");
        let names: Vec<_> = users.iter().map(|u| u.name.as_str()).collect();
        assert_eq!(names, ["enfant", "guillaume"]);
        assert_eq!(uid_range(""), (1000, 60000));
    }
}
