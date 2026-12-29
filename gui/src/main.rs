//! KidWarden : interface graphique d'administration.
//!
//! Tourne avec les droits de l'utilisateur qui l'ouvre. Elle ne lit ni n'écrit
//! rien elle-même : tout passe par le démon kidwardend, qui demande à polkit le
//! mot de passe d'un administrateur avant d'accepter.

use kidwarden_client::{Client, Error};
use kidwarden_core::protocol::{Request, Response};
use std::path::PathBuf;
use tokio::sync::Mutex;

struct Daemon {
    socket: PathBuf,
    /// Connexion au démon : l'autorisation polkit vaut pour elle seule.
    client: Mutex<Option<Client>>,
}

/// Envoie une requête au démon. La première ouvre la connexion ; si elle se
/// coupe (démon redémarré), l'interface le dit et doit se réauthentifier.
#[tauri::command]
async fn request(daemon: tauri::State<'_, Daemon>, req: Request) -> Result<Response, String> {
    let mut slot = daemon.client.lock().await;
    if slot.is_none() || matches!(req, Request::Hello) {
        let (client, hello) = Client::connect(&daemon.socket)
            .await
            .map_err(|e| e.to_string())?;
        *slot = Some(client);
        if matches!(req, Request::Hello) {
            return Ok(hello);
        }
    }
    let client = slot.as_mut().expect("connexion ouverte");
    match client.call(&req).await {
        Ok(r) => Ok(r),
        Err(e) => {
            *slot = None;
            Err(match e {
                Error::Io(_) => "connexion au démon perdue".into(),
                e => e.to_string(),
            })
        }
    }
}

fn main() {
    let socket = std::env::var_os("KIDWARDEN_SOCKET")
        .map(PathBuf::from)
        .unwrap_or_else(|| kidwarden_core::DEFAULT_SOCKET.into());
    tauri::Builder::default()
        .manage(Daemon {
            socket,
            client: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![request])
        .run(tauri::generate_context!())
        .expect("lancement de l'interface");
}
