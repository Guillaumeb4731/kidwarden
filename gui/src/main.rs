//! KidWarden : interface graphique d'administration.
//!
//! Tourne avec les droits de l'utilisateur qui l'ouvre. Elle ne lit ni n'écrit que
//! les fichiers d'export choisis par l'utilisateur (files.rs) : le reste passe par le
//! démon kidwardend, qui demande à polkit le mot de passe d'un administrateur avant
//! d'accepter.

mod files;
mod help;

use kidwarden_client::{Client, Error};
use kidwarden_core::i18n::{Lang, Text};
use kidwarden_core::protocol::{Request, Response};
use kidwarden_core::texts;
use std::path::PathBuf;
use tokio::sync::Mutex;

struct Daemon {
    socket: PathBuf,
    /// Connexion au démon : l'autorisation polkit vaut pour elle seule.
    client: Mutex<Option<Client>>,
}

texts! {
    fn window_title() {
        fr: "KidWarden — contrôle parental",
        en: "KidWarden — parental control",
        es: "KidWarden — control parental",
        it: "KidWarden — controllo parentale",
    }
    fn connection_lost() {
        fr: "connexion au démon perdue",
        en: "connection to the daemon lost",
        es: "conexión con el demonio perdida",
        it: "connessione al demone persa",
    }
}

/// Langue de l'interface : celle de la session (LANGUAGE, LC_ALL, LC_MESSAGES,
/// LANG), anglais si elle n'est pas traduite.
#[tauri::command]
fn lang() -> Lang {
    kidwarden_core::i18n::lang()
}

/// Envoie une requête au démon. La première ouvre la connexion ; si elle se
/// coupe (démon redémarré), l'interface le dit et doit se réauthentifier.
#[tauri::command]
async fn request(daemon: tauri::State<'_, Daemon>, req: Request) -> Result<Response, Text> {
    let mut slot = daemon.client.lock().await;
    if slot.is_none() || matches!(req, Request::Hello) {
        let (client, hello) = Client::connect(&daemon.socket)
            .await
            .map_err(|e| e.text())?;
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
                Error::Io(_) => connection_lost(),
                e => e.text(),
            })
        }
    }
}

fn main() {
    let socket = std::env::var_os("KIDWARDEN_SOCKET")
        .map(PathBuf::from)
        .unwrap_or_else(|| kidwarden_core::DEFAULT_SOCKET.into());
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Daemon {
            socket,
            client: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            lang,
            request,
            files::export_config,
            files::import_config,
            help::open_boot_help
        ])
        .setup(|app| {
            use tauri::Manager;
            for w in app.webview_windows().values() {
                let _ = w.set_title(&window_title().to_string());
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("lancement de l'interface");
}
