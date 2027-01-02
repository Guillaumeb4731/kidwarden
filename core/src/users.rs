//! Comptes de la machine qu'on peut régler (même règle que `listeusers` de CTparental) :
//! uid entre UID_MIN et UID_MAX de /etc/login.defs, dossier personnel existant,
//! hors compte technique `ctsync`. S'y ajoutent le compte invité de LightDM et les
//! comptes d'un annuaire (LDAP, Active Directory, systemd-homed).

use crate::protocol::SystemUser;
use std::collections::{BTreeMap, BTreeSet};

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

/// Groupes dont les membres sont administrateurs.
pub const ADMIN_GROUPS: [&str; 3] = ["wheel", "sudo", "admin"];

/// Comptes membres de wheel, sudo ou admin (groupe secondaire ou principal).
pub fn administrators(group: &str, passwd: &str) -> BTreeSet<String> {
    let mut gids = BTreeSet::new();
    let mut out = BTreeSet::new();
    for line in group.lines() {
        let f: Vec<&str> = line.split(':').collect();
        if f.len() >= 4 && ADMIN_GROUPS.contains(&f[0]) {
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

/// Plage d'uid, bornes comprises.
pub type UidRange = (u32, u32);

/// uid que peut porter un compte humain, d'après systemd (docs/UIDS-GIDS.md). En sont
/// exclus les écrans de connexion (60578-60705), les services à uid dynamique
/// (61184-65519, dont le résolveur), nobody et la valeur « pas d'uid ».
fn human_ranges(login_defs: &str) -> [UidRange; 3] {
    let (min, _) = uid_range(login_defs);
    [
        (min.min(60577), 60577),
        (60706, 61183),
        (65536, u32::MAX - 1),
    ]
}

pub fn is_human_uid(uid: u32, login_defs: &str) -> bool {
    human_ranges(login_defs)
        .iter()
        .any(|(a, b)| (*a..=*b).contains(&uid))
}

/// Compte invité de LightDM : créé à l'ouverture de sa session avec un uid de compte
/// système, et un dossier dans /tmp que le démon ne voit pas (PrivateTmp).
fn is_guest(name: &str, home: &str) -> bool {
    name.starts_with("guest-") && home.starts_with("/tmp/guest-")
}

/// Nom et uid de chaque ligne au format /etc/passwd.
pub fn names_and_uids(passwd: &str) -> Vec<(&str, u32)> {
    passwd
        .lines()
        .filter_map(|l| {
            let mut f = l.split(':');
            Some((f.next()?, f.nth(1)?.parse().ok()?))
        })
        .collect()
}

pub fn primary_gid(passwd: &str, name: &str) -> Option<u32> {
    passwd
        .lines()
        .map(|l| l.split(':').collect::<Vec<_>>())
        .find(|f| f[0] == name)?
        .get(3)?
        .parse()
        .ok()
}

/// Administrateurs parmi des lignes de `getent initgroups` (« nom gid gid… ») : le seul
/// moyen de connaître tous les groupes d'un compte d'annuaire, dont ceux de la machine
/// (systemd-homed n'ajoute pas ses membres au groupe wheel de /etc/group).
pub fn administrators_by_gid(initgroups: &str, group: &str) -> BTreeSet<String> {
    let gids: BTreeSet<&str> = group
        .lines()
        .map(|l| l.split(':').collect::<Vec<_>>())
        .filter(|f| f.len() >= 4 && ADMIN_GROUPS.contains(&f[0]))
        .map(|f| f[2])
        .collect();
    initgroups
        .lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            let name = f.next()?;
            f.any(|g| gids.contains(g)).then(|| name.to_owned())
        })
        .collect()
}

/// Comptes humains de textes au format /etc/passwd et /etc/group, triés par nom.
/// `network` : lignes données par l'annuaire, dont le dossier personnel peut n'être
/// créé ou monté qu'à l'ouverture de session, et `initgroups`, leurs groupes.
pub fn human_users(
    passwd: &str,
    (network, initgroups): (&str, &str),
    group: &str,
    login_defs: &str,
    home_exists: impl Fn(&str) -> bool,
) -> Vec<SystemUser> {
    let (min, max) = uid_range(login_defs);
    let mut admins = administrators(group, passwd);
    admins.extend(administrators(group, network));
    admins.extend(administrators_by_gid(initgroups, group));
    let parse = |l: &str| {
        let f: Vec<_> = l.split(':').collect();
        let (name, uid, home) = (*f.first()?, f.get(2)?.parse::<u32>().ok()?, *f.get(5)?);
        let user = SystemUser {
            name: name.to_owned(),
            uid,
            admin: admins.contains(name),
        };
        (name != "ctsync").then(|| (user, home.to_owned()))
    };
    // ceux de la machine d'abord : à nom égal, ils l'emportent
    let mut out: Vec<_> = passwd
        .lines()
        .filter_map(parse)
        .filter(|(u, home)| {
            is_guest(&u.name, home) || ((min..=max).contains(&u.uid) && home_exists(home))
        })
        .chain(
            network
                .lines()
                .filter_map(parse)
                .filter(|(u, _)| is_human_uid(u.uid, login_defs)),
        )
        .map(|(u, _)| u)
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out.dedup_by(|a, b| a.name == b.name);
    out
}

/// Retire une plage d'un ensemble de plages.
fn subtract(ranges: Vec<UidRange>, (a, b): UidRange) -> Vec<UidRange> {
    let mut out = Vec::new();
    for (x, y) in ranges {
        if b < x || a > y {
            out.push((x, y));
            continue;
        }
        if x < a {
            out.push((x, a - 1));
        }
        if b < y {
            out.push((b + 1, y));
        }
    }
    out
}

/// Plages d'uid subordonnés (/etc/subuid) des comptes donnés : un programme peut y
/// tourner sous un autre uid que celui du compte (conteneurs podman, `unshare`).
fn subordinate(subuid: &str, users: &[&SystemUser]) -> Vec<UidRange> {
    subuid
        .lines()
        .filter_map(|l| {
            let mut f = l.trim().split(':');
            let (owner, start, count) = (f.next()?, f.next()?, f.next()?);
            let (start, count) = (start.parse::<u32>().ok()?, count.parse::<u32>().ok()?);
            let uid = owner.parse::<u32>().ok();
            let end = start.checked_add(count.checked_sub(1)?)?.min(u32::MAX - 1);
            (start <= end && users.iter().any(|u| u.name == owner || Some(u.uid) == uid))
                .then_some((start, end))
        })
        .collect()
}

/// Les uid à filtrer, en plages triées et disjointes : tout uid de compte humain, même
/// inconnu (compte du réseau, compte tout juste créé), sauf les comptes privilégiés et
/// ceux de /etc/passwd qui ne sont pas des personnes.
pub fn filtered_uids(
    users: &[SystemUser],
    is_privileged: impl Fn(&SystemUser) -> bool,
    passwd: &str,
    subuid: &str,
    login_defs: &str,
) -> Vec<UidRange> {
    let (privileged, filtered): (Vec<_>, Vec<_>) = users.iter().partition(|u| is_privileged(u));
    let known: BTreeSet<u32> = users.iter().map(|u| u.uid).collect();
    let services = names_and_uids(passwd)
        .into_iter()
        .map(|(_, uid)| uid)
        .filter(|uid| !known.contains(uid));
    let mut ranges = human_ranges(login_defs).to_vec();
    for r in services
        .chain(privileged.iter().map(|u| u.uid))
        .map(|u| (u, u))
        .chain(subordinate(subuid, &privileged))
    {
        ranges = subtract(ranges, r);
    }
    // en dernier : un compte filtré le reste, quoi que disent les plages des autres
    for r in filtered
        .iter()
        .map(|u| (u.uid, u.uid))
        .chain(subordinate(subuid, &filtered))
    {
        ranges = subtract(ranges, r);
        ranges.push(r);
    }
    merge(ranges)
}

/// Plages triées et disjointes.
fn merge(mut ranges: Vec<UidRange>) -> Vec<UidRange> {
    ranges.sort_unstable();
    let mut out: Vec<UidRange> = Vec::new();
    for (a, b) in ranges {
        match out.last_mut() {
            Some(last) if a <= last.1.saturating_add(1) => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// Répartit les uid filtrés (voir [`filtered_uids`]) entre les profils. Un uid n'est que
/// dans un profil ; ceux de comptes inconnus sont dans `default`.
pub fn profile_uids<'a>(
    users: &[SystemUser],
    profile_of: impl Fn(&SystemUser) -> Option<&'a str>,
    default: &'a str,
    passwd: &str,
    subuid: &str,
    login_defs: &str,
) -> BTreeMap<&'a str, Vec<UidRange>> {
    let all = |u: &SystemUser| profile_of(u).is_none();
    let mut rest = filtered_uids(users, all, passwd, subuid, login_defs);
    let mut members: BTreeMap<&str, Vec<&SystemUser>> = BTreeMap::new();
    for u in users {
        if let Some(p) = profile_of(u) {
            members.entry(p).or_default().push(u);
        }
    }
    let own: Vec<UidRange> = members.values().flatten().map(|u| (u.uid, u.uid)).collect();
    let mut taken = Vec::new();
    let mut out = BTreeMap::new();
    for (profile, users) in members.iter().filter(|(p, _)| **p != default) {
        let mut ranges: Vec<UidRange> = users.iter().map(|u| (u.uid, u.uid)).collect();
        for sub in subordinate(subuid, users) {
            // jamais l'uid d'un autre compte, ni une plage déjà donnée
            let free = own.iter().chain(&taken);
            ranges.extend(free.fold(vec![sub], |r, t| subtract(r, *t)));
        }
        let ranges = merge(ranges);
        taken.extend(&ranges);
        out.insert(*profile, ranges);
    }
    for t in taken {
        rest = subtract(rest, t);
    }
    out.insert(default, rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uid_par_profil() {
        let user = |name: &str, uid| SystemUser {
            name: name.into(),
            uid,
            admin: false,
        };
        let users = [
            user("parent", 1000),
            user("lea", 1001),
            user("tom", 1002),
            user("zoe", 1003),
        ];
        let of = |u: &SystemUser| match u.name.as_str() {
            "parent" => None,
            "lea" => Some("enfant"),
            "tom" => Some("ado"),
            _ => Some("collegien"),
        };
        // plages subordonnées : celle de tom empiète sur celle de lea
        let subuid = "lea:100000:1000\ntom:100500:1000\nparent:300000:10\n";
        let got = profile_uids(&users, of, "collegien", "", subuid, "");
        let all = filtered_uids(&users, |u| of(u).is_none(), "", subuid, "");
        let inside = |r: &[UidRange], u: u32| r.iter().any(|(a, b)| (*a..=*b).contains(&u));
        let owner = |uid| -> Vec<&str> {
            let of = got.iter().filter(|(_, r)| inside(r, uid));
            of.map(|(p, _)| *p).collect()
        };
        assert_eq!(owner(1001), ["enfant"]);
        assert_eq!(owner(1002), ["ado"]);
        assert_eq!(owner(1003), ["collegien"]);
        // compte inconnu : profil par défaut ; compte privilégié : aucun
        assert_eq!(owner(1500), ["collegien"]);
        assert!(owner(1000).is_empty() && owner(300_005).is_empty());
        // un uid de conteneur partagé n'a qu'un profil
        for uid in [100_000, 100_700, 101_400] {
            assert_eq!(owner(uid).len(), 1, "{uid}");
        }
        // rien n'échappe au filtrage en chemin
        let mut joined = merge(got.values().flatten().copied().collect());
        joined.dedup();
        assert_eq!(joined, all);
    }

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
        let users = human_users(passwd, ("", ""), "sudo:x:27:guillaume\n", defs, |h| {
            h != "/home/absent"
        });
        let names: Vec<_> = users.iter().map(|u| u.name.as_str()).collect();
        assert_eq!(names, ["enfant", "guillaume"]);
        assert_eq!([users[0].admin, users[1].admin], [false, true]);
        assert_eq!(uid_range(""), (1000, 60000));
    }

    const DEFS: &str = "UID_MIN 1000\nUID_MAX 60000\n";

    fn has(ranges: &[UidRange], uid: u32) -> bool {
        ranges.iter().any(|(a, b)| (*a..=*b).contains(&uid))
    }

    #[test]
    fn invite_et_annuaire() {
        let passwd = "parent:x:1000:1000::/home/parent:/bin/bash\n\
                      guest-ab12cd:x:997:997:Invité:/tmp/guest-ab12cd:/bin/bash\n\
                      guest-faux:x:996:996::/var/lib/x:/bin/false\n";
        let network = "parent:x:5000:5000::/home/parent:/bin/bash\n\
                       ldap:x:1668600001:10::/home/ldap:/bin/bash\n\
                       chef:x:1668600002:5::/home/chef:/bin/bash\n\
                       homed:x:60451:60451::/home/homed:/bin/bash\n\
                       service:x:61500:61500::/:/bin/false\n";
        let initgroups = "homed                 10 60451\nldap  100 101\n";
        let group = "wheel:x:10:parent,chef\nusers:x:100:\n";
        let users = human_users(passwd, (network, initgroups), group, DEFS, |h| {
            h == "/home/parent"
        });
        let seen: Vec<_> = users
            .iter()
            .map(|u| (u.name.as_str(), u.uid, u.admin))
            .collect();
        assert_eq!(
            seen,
            [
                ("chef", 1668600002, true),
                ("guest-ab12cd", 997, false),
                ("homed", 60451, true),
                ("ldap", 1668600001, true),
                ("parent", 1000, true),
            ]
        );
        assert_eq!(primary_gid(network, "chef"), Some(5));
        assert_eq!(primary_gid(network, "absent"), None);
    }

    #[test]
    fn uid_filtres() {
        let passwd = "root:x:0:0::/root:/bin/bash\n\
                      parent:x:1000:1000::/home/parent:/bin/bash\n\
                      enfant:x:1001:1001::/home/enfant:/bin/bash\n\
                      nixbld1:x:30001:30000::/var/empty:/bin/false\n\
                      guest-ab12cd:x:997:997::/tmp/guest-ab12cd:/bin/bash\n\
                      nobody:x:65534:65534::/:/bin/false\n";
        let network = "chef:x:1668600002:5::/home/chef:/bin/bash\n";
        let users = human_users(
            passwd,
            (network, ""),
            "wheel:x:10:parent,chef\n",
            DEFS,
            |h| h.starts_with("/home/"),
        );
        let subuid =
            "parent:100000:65536\n1001:165536:65536\nroot:1000000:5\ncassée:1\nparent:5:0\n";
        let r = filtered_uids(&users, |u| u.admin, passwd, subuid, DEFS);
        // privilégiés, leurs conteneurs, services et comptes système : libres
        for uid in [
            0,
            33,
            996,
            998,
            1000,
            30001,
            60600,
            61184,
            65519,
            65534,
            65535,
            100000,
            165535,
            1668600002,
            u32::MAX,
        ] {
            assert!(!has(&r, uid), "{uid}");
        }
        // enfant et ses conteneurs, invité, uid inconnus (annuaire, compte nouveau)
        for uid in [
            997,
            1001,
            1002,
            30002,
            60001,
            61000,
            65536,
            165536,
            231071,
            231072,
            1668600001,
            1668600003,
            u32::MAX - 1,
        ] {
            assert!(has(&r, uid), "{uid}");
        }
        assert!(r.windows(2).all(|w| w[0].1 + 1 < w[1].0), "{r:?}");

        // administrateur filtré par son réglage : ses conteneurs le sont aussi
        let r = filtered_uids(&users, |_| false, passwd, subuid, DEFS);
        assert!(has(&r, 1000) && has(&r, 100000) && has(&r, 1668600002) && !has(&r, 30001));
        // plage d'un privilégié qui couvre un compte filtré : il le reste
        let r = filtered_uids(&users, |u| u.admin, passwd, "parent:1001:1\n", DEFS);
        assert!(has(&r, 1001));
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
