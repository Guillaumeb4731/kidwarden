//! Pages d'aide, ouvertes dans le navigateur de l'utilisateur.
//!
//! Les adresses sont écrites ici : les pages de l'interface ne peuvent pas en faire
//! ouvrir d'autres.

use kidwarden_core::i18n::{Lang, Text, lang};
use kidwarden_core::texts;
use std::process::{Command, Stdio};

texts! {
    fn cannot_open(url: &str) {
        fr: "impossible d'ouvrir le navigateur ; la page est à l'adresse {url}",
        en: "cannot open the browser; the page is at {url}",
        es: "no se puede abrir el navegador; la página está en {url}",
        it: "impossibile aprire il browser; la pagina si trova su {url}",
    }
}

/// « Protéger le démarrage » : en français, sinon en anglais.
fn boot_url(lang: Lang) -> &'static str {
    match lang {
        Lang::Fr => "https://github.com/Guillaumeb4731/kidwarden/blob/main/docs/DEMARRAGE.md",
        _ => "https://github.com/Guillaumeb4731/kidwarden/blob/main/docs/DEMARRAGE.en.md",
    }
}

/// Selon le bureau, `xdg-open` rend la main aussitôt ou à la fermeture du navigateur :
/// un fil l'attend, sans bloquer l'interface.
#[tauri::command]
pub fn open_boot_help() -> Result<(), Text> {
    let url = boot_url(lang());
    let mut child = Command::new("xdg-open")
        .arg(url)
        .stdin(Stdio::null())
        .spawn()
        .map_err(|_| cannot_open(url))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque page ouverte existe dans le dépôt.
    #[test]
    fn pages_presentes() {
        for l in Lang::ALL {
            let (_, page) = boot_url(l).split_once("/blob/main/").unwrap();
            let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
            assert!(std::path::Path::new(root).join(page).is_file(), "{page}");
        }
    }
}
