//! Autorisation par polkit : le démon demande si le processus client peut
//! exécuter l'action `org.kidwarden.manage`. Selon la règle installée
//! (auth_admin_keep), polkit fait taper le mot de passe d'un administrateur
//! par l'agent d'authentification de la session du client.

use kidwarden_core::i18n::Text;
use std::collections::HashMap;
use tokio::sync::OnceCell;
use zbus::zvariant::Value;

#[zbus::proxy(
    interface = "org.freedesktop.PolicyKit1.Authority",
    default_service = "org.freedesktop.PolicyKit1",
    default_path = "/org/freedesktop/PolicyKit1/Authority"
)]
trait Authority {
    fn check_authorization(
        &self,
        subject: &(&str, HashMap<&str, Value<'_>>),
        action_id: &str,
        details: HashMap<&str, &str>,
        flags: u32,
        cancellation_id: &str,
    ) -> zbus::Result<(bool, bool, HashMap<String, String>)>;
}

/// Autoriser polkit à interroger l'utilisateur (fenêtre de mot de passe).
const ALLOW_USER_INTERACTION: u32 = 1;

/// Le processus client, tel que le socket l'a identifié à la connexion.
#[derive(Debug, Clone, Copy)]
pub struct Subject {
    pub pid: u32,
    pub uid: u32,
    /// Date de démarrage du processus (champ 22 de /proc/PID/stat) : empêche
    /// qu'un autre processus reprenne le même pid entre-temps.
    pub start_time: u64,
}

pub enum Outcome {
    Authorized,
    /// Refusé : mot de passe faux, fenêtre fermée ou compte non administrateur.
    Denied,
    /// polkit voulait demander un mot de passe mais aucun agent n'est là pour le faire.
    NoAgent,
}

/// Date de démarrage d'un processus, lue dans /proc.
pub fn start_time(pid: u32) -> Option<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // le nom du programme (champ 2) est entre parenthèses et peut contenir des espaces
    let rest = &stat[stat.rfind(')')? + 1..];
    rest.split_whitespace().nth(19)?.parse().ok()
}

static BUS: OnceCell<zbus::Connection> = OnceCell::const_new();

/// Connexion au bus système, partagée (polkit, systemd).
pub async fn bus() -> Result<&'static zbus::Connection, Text> {
    BUS.get_or_try_init(zbus::Connection::system)
        .await
        .map_err(|e| crate::texts::bus_unreachable(&e.to_string()))
}

pub async fn check(subject: Subject, action: &str) -> Result<Outcome, Text> {
    let bus = bus().await?;
    let authority = AuthorityProxy::new(bus)
        .await
        .map_err(|e| crate::texts::polkit_unreachable(&e.to_string()))?;
    let mut details = HashMap::new();
    details.insert("pid", Value::U32(subject.pid));
    details.insert("start-time", Value::U64(subject.start_time));
    details.insert("uid", Value::I32(subject.uid as i32));
    let (authorized, challenge, _) = authority
        .check_authorization(
            &("unix-process", details),
            action,
            HashMap::new(),
            ALLOW_USER_INTERACTION,
            "",
        )
        .await
        .map_err(|e| Text::ctx("polkit", e))?;
    Ok(if authorized {
        Outcome::Authorized
    } else if challenge {
        Outcome::NoAgent
    } else {
        Outcome::Denied
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn date_de_demarrage() {
        let me = std::process::id();
        let t = super::start_time(me).expect("/proc lisible");
        assert!(t > 0);
        assert_eq!(super::start_time(me), Some(t));
        assert_eq!(super::start_time(u32::MAX), None);
    }
}
