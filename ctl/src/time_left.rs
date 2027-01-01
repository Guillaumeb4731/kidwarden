//! `kidwardenctl time-left` : le temps qu'il reste au compte qui la lance, dans le
//! terminal ou en notification (entrée de menu « Mon temps restant »).
//!
//! Aucun mot de passe : à une connexion non autorisée, le démon ne donne que les
//! horaires du compte qui l'interroge.

use crate::texts as t;
use kidwarden_core::i18n::Text;
use kidwarden_core::protocol::{Status, UserTime};
use std::path::PathBuf;
use std::process::Stdio;

/// Ce qu'on dit au compte `uid`, une phrase par élément, la plus importante d'abord.
/// `now` : minutes depuis minuit, heure locale.
pub fn message(s: &Status, uid: u32, now: u16) -> Vec<Text> {
    // le démon vient de démarrer et n'a pas encore fait ses comptes
    if s.time_limits_enabled && !s.hours.enabled {
        return vec![t::time_not_ready()];
    }
    match s.hours.users.iter().find(|u| u.uid == uid) {
        Some(u) if s.time_limits_enabled => user_message(u, now),
        _ => vec![t::time_unlimited()],
    }
}

fn user_message(u: &UserTime, now: u16) -> Vec<Text> {
    let left = u.max_minutes.map(|m| m.saturating_sub(u.minutes));
    if !u.allowed {
        return vec![if left == Some(0) {
            t::time_used_up()
        } else {
            t::time_outside()
        }];
    }
    let mut out = Vec::new();
    if let Some(r) = u.remaining {
        out.push(t::time_session(&duration(r)));
        if left != Some(r) {
            // c'est la plage horaire qui se termine d'abord
            let end = (now + r) % (24 * 60);
            out.push(t::time_closing(&format!("{:02}:{:02}", end / 60, end % 60)));
        }
    }
    match u.max_web_minutes.map(|m| m.saturating_sub(u.web_minutes)) {
        Some(0) => out.push(t::time_web_used_up()),
        Some(w) => out.push(t::time_web(&duration(w))),
        None => {}
    }
    if out.is_empty() {
        out.push(t::time_unlimited());
    }
    out
}

/// « 25 min », « 2 h », « 1 h 05 min » : pareil dans les quatre langues.
fn duration(minutes: u16) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m:02} min"),
    }
}

pub fn now() -> u16 {
    // SAFETY: localtime_r écrit dans `tm`, que nous possédons.
    let tm = unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm
    };
    (tm.tm_hour * 60 + tm.tm_min) as u16
}

/// Affiche une notification par `kidwardend --notify`, qui sait déjà le faire. Elle
/// remplace la précédente : cliquer plusieurs fois n'en empile pas.
///
/// La première phrase sert de titre : GNOME coupe le texte à une ligne.
pub async fn notify(lines: &[Text]) -> Result<(), Text> {
    let json = |t: &Text| serde_json::to_string(t).expect("texte sérialisable");
    let (title, rest) = lines.split_first().expect("au moins une phrase");
    let last =
        std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("kidwarden-time-left"));
    let replaces = last
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0);
    let daemon = std::env::current_exe()
        .map(|p| p.with_file_name("kidwardend"))
        .map_err(|e| Text::ctx("kidwardend", e))?;
    let out = tokio::process::Command::new(daemon)
        .args(["--notify", &json(title), &json(&Text::join(rest, " "))])
        .args([&replaces.to_string(), "normal"])
        .stdin(Stdio::null())
        .output()
        .await
        .map_err(|e| Text::ctx("kidwardend", e))?;
    if !out.status.success() {
        return Err(Text::raw(
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    if let Some(p) = last {
        // sans ce fichier, la prochaine s'ajoute au lieu de remplacer : sans gravité
        let _ = std::fs::write(p, out.stdout);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user() -> UserTime {
        UserTime {
            uid: 1001,
            allowed: true,
            ..UserTime::default()
        }
    }

    #[test]
    fn durees() {
        for (m, s) in [
            (0, "0 min"),
            (25, "25 min"),
            (120, "2 h"),
            (65, "1 h 05 min"),
        ] {
            assert_eq!(duration(m), s);
        }
    }

    fn lines(texts: Vec<Text>) -> String {
        Text::join(&texts, "\n").fr
    }

    #[test]
    fn messages() {
        let m = |u: &UserTime| lines(user_message(u, 18 * 60 + 50));
        assert_eq!(m(&user()), t::time_unlimited().fr);
        // le temps du jour s'épuise avant la fin de la plage
        let quota = UserTime {
            minutes: 50,
            max_minutes: Some(120),
            remaining: Some(70),
            web_minutes: 5,
            max_web_minutes: Some(30),
            ..user()
        };
        assert_eq!(
            m(&quota),
            "Il te reste 1 h 10 min d'ordinateur.\nIl te reste 25 min de navigation."
        );
        // la plage se termine d'abord
        let range = UserTime {
            remaining: Some(70),
            max_web_minutes: Some(0),
            ..user()
        };
        assert_eq!(
            m(&range),
            "Il te reste 1 h 10 min d'ordinateur.\nTa session sera fermée à 20:00.\n\
             Ton temps de navigation est épuisé."
        );
        assert!(lines(user_message(&range, 23 * 60)).contains("00:10"));
        let closed = UserTime {
            allowed: false,
            remaining: Some(0),
            ..user()
        };
        assert_eq!(m(&closed), t::time_outside().fr);
        let over = UserTime {
            minutes: 120,
            max_minutes: Some(120),
            ..closed
        };
        assert_eq!(m(&over), t::time_used_up().fr);
    }
}
