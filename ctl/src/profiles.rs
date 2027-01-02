//! Commandes des profils de filtrage : ce qu'elles changent dans la configuration.

use crate::{Res, mode_name, texts as t};
use kidwarden_core::config::{Config, Mode, Profile};
use kidwarden_core::i18n::Text;
use kidwarden_core::protocol::SystemUser;
use kidwarden_core::texts::no_such_profile;
use std::collections::BTreeMap;

/// Nom affiché : celui choisi, sinon celui d'un profil fourni, sinon l'identifiant.
pub fn name(id: &str, p: &Profile) -> Text {
    if p.name.is_empty() {
        t::profile_name(id).unwrap_or_else(|| Text::raw(id))
    } else {
        Text::raw(&p.name)
    }
}

/// Applique `profile …` (sans le premier mot) ; `None` : commande inconnue.
pub fn change(
    c: &mut Config,
    shipped: &BTreeMap<String, Profile>,
    words: &[&str],
) -> Option<Res<()>> {
    Some(match words {
        ["copy", id, new, name @ ..] => copy(c, id, new, &name.join(" ")),
        ["rename", id, name, rest @ ..] => edit(c, id, |p| {
            p.name = [&[*name], rest].concat().join(" ");
        }),
        ["delete", id] if shipped.contains_key(*id) => Err(t::profile_shipped(id)),
        ["delete", id] => delete(c, id),
        ["reset", id] => match shipped.get(*id) {
            Some(p) => {
                c.profiles.insert(id.to_string(), p.clone());
                Ok(())
            }
            None => Err(t::not_shipped(id)),
        },
        ["default", id] => {
            let found = edit(c, id, |_| {});
            if found.is_ok() {
                c.filtering.default_profile = id.to_string();
            }
            found
        }
        ["mode", id, "blacklist"] => edit(c, id, |p| p.mode = Mode::Blacklist),
        ["mode", id, "whitelist"] => edit(c, id, |p| p.mode = Mode::Whitelist),
        ["strict", id, "on"] => edit(c, id, |p| p.strict_whitelist = true),
        ["strict", id, "off"] => edit(c, id, |p| p.strict_whitelist = false),
        _ => return None,
    })
}

fn edit(c: &mut Config, id: &str, f: impl FnOnce(&mut Profile)) -> Res<()> {
    f(c.profiles.get_mut(id).ok_or_else(|| no_such_profile(id))?);
    Ok(())
}

fn copy(c: &mut Config, id: &str, new: &str, name: &str) -> Res<()> {
    let mut p = c
        .profiles
        .get(id)
        .ok_or_else(|| no_such_profile(id))?
        .clone();
    if c.profiles.contains_key(new) {
        return Err(t::profile_exists(new));
    }
    p.name = if name.is_empty() { new } else { name }.to_owned();
    c.profiles.insert(new.to_owned(), p);
    Ok(())
}

fn delete(c: &mut Config, id: &str) -> Res<()> {
    if !c.profiles.contains_key(id) {
        return Err(no_such_profile(id));
    }
    if c.filtering.default_profile == id {
        return Err(t::profile_is_default(id));
    }
    let users: Vec<&str> = c
        .users
        .iter()
        .filter(|(_, u)| u.profile.as_deref() == Some(id))
        .map(|(n, _)| n.as_str())
        .collect();
    if !users.is_empty() {
        return Err(t::profile_in_use(id, &users.join(", ")));
    }
    c.profiles.remove(id);
    Ok(())
}

/// Choix fait pour un compte par `user NOM …`.
pub enum Choice<'a> {
    Profile(&'a str),
    /// Aucun choix : profil par défaut, ou pas de filtrage pour un administrateur.
    Default,
    Unfiltered,
}

pub fn assign(c: &mut Config, user: &SystemUser, choice: &Choice) -> Res<()> {
    let mut u = c.users.remove(&user.name).unwrap_or_default();
    u.profile = None;
    u.privileged = None;
    match choice {
        Choice::Profile(id) => {
            edit(c, id, |_| {})?;
            u.profile = Some(id.to_string());
        }
        // pour un administrateur, c'est l'état normal : rien à écrire
        Choice::Unfiltered if !user.admin => u.privileged = Some(true),
        Choice::Unfiltered | Choice::Default => {}
    }
    if u != Default::default() {
        c.users.insert(user.name.clone(), u);
    }
    Ok(())
}

/// `kidwardenctl profiles` : une ligne par profil, « * » devant celui par défaut.
pub fn list(c: &Config, users: &[SystemUser]) -> Vec<String> {
    c.profiles
        .iter()
        .map(|(id, p)| {
            let star = if *id == c.filtering.default_profile {
                '*'
            } else {
                ' '
            };
            let mut mode = mode_name(p.mode);
            if p.mode == Mode::Whitelist && p.strict_whitelist {
                mode = t::strict_whitelist();
            }
            let names: Vec<&str> = users
                .iter()
                .filter(|u| c.profile_of(u) == Some(id))
                .map(|u| u.name.as_str())
                .collect();
            format!(
                "{star} {id:<16} {:<20} {:<22} {}",
                name(id, p).to_string(),
                mode.to_string(),
                names.join(", ")
            )
            .trim_end()
            .to_owned()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kidwarden_core::config::{CHILD, MIDDLE, TEEN, shipped_profiles};

    fn run(c: &mut Config, line: &str) -> Res<()> {
        let words: Vec<&str> = line.split(' ').collect();
        change(c, &shipped_profiles(), &words).expect("commande connue")
    }

    fn user(name: &str, admin: bool) -> SystemUser {
        SystemUser {
            name: name.into(),
            uid: 1000,
            admin,
        }
    }

    #[test]
    fn profils_copies_modifies_supprimes() {
        let mut c = Config::default();
        run(&mut c, "copy ado grands Les grands").unwrap();
        assert_eq!(c.profiles["grands"].name, "Les grands");
        assert_eq!(c.profiles["grands"].blacklist, c.profiles[TEEN].blacklist);
        assert!(run(&mut c, "copy ado grands").is_err(), "existe déjà");
        assert!(run(&mut c, "copy absent autre").is_err());

        run(&mut c, "mode grands whitelist").unwrap();
        run(&mut c, "strict grands on").unwrap();
        run(&mut c, "rename grands Au lycée").unwrap();
        let p = &c.profiles["grands"];
        assert_eq!((p.mode, p.strict_whitelist), (Mode::Whitelist, true));
        assert_eq!(p.name, "Au lycée");
        assert!(run(&mut c, "reset grands").is_err(), "pas un profil fourni");

        run(&mut c, "default grands").unwrap();
        assert!(run(&mut c, "delete grands").is_err(), "par défaut");
        assert!(run(&mut c, "default absent").is_err());
        assert_eq!(c.filtering.default_profile, "grands");
        run(&mut c, "default ado").unwrap();
        run(&mut c, "delete grands").unwrap();
        assert!(!c.profiles.contains_key("grands"));

        run(&mut c, "mode ado whitelist").unwrap();
        run(&mut c, "reset ado").unwrap();
        assert_eq!(c.profiles[TEEN], shipped_profiles()[TEEN]);
        assert!(run(&mut c, "delete enfant").is_err(), "profil fourni");
        assert!(c.profiles.contains_key(CHILD));

        let shipped = shipped_profiles();
        for bad in ["copy ado", "rename ado", "mode ado gris", "strict ado"] {
            let words: Vec<&str> = bad.split(' ').collect();
            assert!(change(&mut c, &shipped, &words).is_none(), "{bad}");
        }
    }

    #[test]
    fn profil_d_un_compte() {
        let mut c = Config::default();
        let (child, parent) = (user("lea", false), user("papa", true));
        assign(&mut c, &child, &Choice::Profile(CHILD)).unwrap();
        assert_eq!(c.profile_of(&child), Some(CHILD));
        run(&mut c, "copy ado grands").unwrap();
        assign(&mut c, &child, &Choice::Profile("grands")).unwrap();
        assert!(run(&mut c, "delete grands").is_err(), "utilisé");
        assign(&mut c, &child, &Choice::Profile(CHILD)).unwrap();
        run(&mut c, "delete grands").unwrap();
        assert!(list(&c, &[child.clone(), parent.clone()])[2].ends_with("lea"));

        // un profil absent ne change rien d'autre que l'erreur rendue
        let mut copy = c.clone();
        assert!(assign(&mut copy, &child, &Choice::Profile("absent")).is_err());

        assign(&mut c, &child, &Choice::Unfiltered).unwrap();
        assert_eq!(c.profile_of(&child), None);
        // les horaires restent
        c.users.get_mut("lea").unwrap().time_limits = true;
        assign(&mut c, &child, &Choice::Default).unwrap();
        assert_eq!(c.profile_of(&child), Some(MIDDLE));
        assert!(c.users["lea"].time_limits);

        assign(&mut c, &parent, &Choice::Profile(TEEN)).unwrap();
        assert_eq!(c.profile_of(&parent), Some(TEEN));
        assign(&mut c, &parent, &Choice::Unfiltered).unwrap();
        assert_eq!(c.profile_of(&parent), None);
        assert!(!c.users.contains_key("papa"), "rien à garder");
    }
}
