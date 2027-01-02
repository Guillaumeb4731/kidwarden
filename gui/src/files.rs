//! Export et import des réglages : un fichier TOML, le même que celui du démon et de
//! `kidwardenctl config show` et `config apply`.
//!
//! Les fenêtres de choix de fichier sont ouvertes d'ici : les pages n'ont accès à aucun
//! fichier, elles ne reçoivent que des réglages déjà lus.

use kidwarden_core::config::Config;
use kidwarden_core::i18n::Text;
use kidwarden_core::texts;
use serde::Serialize;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder};

/// Bien plus que la plus longue des configurations : un fichier choisi par erreur
/// (vidéo, archive) ne doit pas être chargé en mémoire.
const MAX_SIZE: u64 = 1 << 20;

texts! {
    fn settings() {
        fr: "Réglages de KidWarden",
        en: "KidWarden settings",
        es: "Ajustes de KidWarden",
        it: "Impostazioni di KidWarden",
    }
    fn export_title() {
        fr: "Exporter les réglages",
        en: "Export settings",
        es: "Exportar los ajustes",
        it: "Esporta le impostazioni",
    }
    fn import_title() {
        fr: "Importer des réglages",
        en: "Import settings",
        es: "Importar ajustes",
        it: "Importa impostazioni",
    }
    fn not_settings() {
        fr: "ce n'est pas un fichier de réglages de KidWarden",
        en: "this is not a KidWarden settings file",
        es: "no es un archivo de ajustes de KidWarden",
        it: "non è un file di impostazioni di KidWarden",
    }
}

#[derive(Serialize)]
pub struct Imported {
    file: String,
    config: Config,
}

fn dialog(app: &tauri::AppHandle, window: &tauri::WebviewWindow) -> FileDialogBuilder<tauri::Wry> {
    app.dialog()
        .file()
        .set_parent(window)
        .add_filter(settings().to_string(), &["toml"])
}

/// Nom du fichier écrit ; `None` : l'utilisateur a annulé.
#[tauri::command]
pub async fn export_config(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    config: Config,
    name: String,
) -> Result<Option<String>, Text> {
    let Some(path) = dialog(&app, &window)
        .set_title(export_title().to_string())
        .set_file_name(name)
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = path.into_path().map_err(|e| Text::raw(e.to_string()))?;
    write(&path, &config.to_toml()).map_err(|e| Text::ctx(path.display(), e))?;
    Ok(Some(path.display().to_string()))
}

/// Réglages lus, à vérifier et enregistrer ; `None` : l'utilisateur a annulé.
#[tauri::command]
pub async fn import_config(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Option<Imported>, Text> {
    let Some(path) = dialog(&app, &window)
        .set_title(import_title().to_string())
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = path.into_path().map_err(|e| Text::raw(e.to_string()))?;
    let config = read(&path).map_err(|e| e.context(path.display()))?;
    Ok(Some(Imported {
        file: path.display().to_string(),
        config,
    }))
}

/// Lisible par son seul propriétaire : le fichier dit quels sites sont permis ou bloqués.
fn write(path: &Path, text: &str) -> io::Result<()> {
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    // fichier remplacé : garde ses droits d'avant sinon. Sans effet sur une clé USB (FAT).
    let _ = f.set_permissions(fs::Permissions::from_mode(0o600));
    f.write_all(text.as_bytes())?;
    f.sync_all()
}

fn read(path: &Path) -> Result<Config, Text> {
    let mut text = String::new();
    fs::File::open(path)
        .and_then(|f| f.take(MAX_SIZE + 1).read_to_string(&mut text))
        .map_err(|e| match e.kind() {
            io::ErrorKind::InvalidData => not_settings(),
            _ => Text::raw(e.to_string()),
        })?;
    // un fichier vide serait une configuration par défaut : il effacerait tout
    if text.len() as u64 > MAX_SIZE || text.trim().is_empty() {
        return Err(not_settings());
    }
    let mut config = Config::from_toml(&text).map_err(|e| not_settings().colon(one_line(&e)))?;
    config.normalize();
    Ok(config)
}

/// Erreur de lecture TOML sans l'extrait du fichier, qu'elle montre sur plusieurs lignes :
/// « TOML parse error at line 1, column 2, unknown field `x` ». Sans la liste des noms
/// possibles non plus, trop longue pour un message bref.
fn one_line(e: &str) -> String {
    let mut lines = e.lines().filter(|l| !l.trim().is_empty());
    let first = lines.next().unwrap_or_default();
    match lines.next_back() {
        Some(last) => {
            let last = last.split(", expected").next().unwrap_or(last);
            format!("{first}, {last}")
        }
        None => first.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aller_retour() {
        let dir = std::env::temp_dir().join(format!("kidwarden-export-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("r.toml");

        let mut config = Config::default();
        config.profiles.get_mut("ado").unwrap().blocked_domains = vec!["exemple.com".into()];
        config.normalize();
        fs::write(&path, "plus long que la configuration\n".repeat(900)).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        write(&path, &config.to_toml()).unwrap();
        assert_eq!(read(&path).unwrap(), config);
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);

        // réglages d'une ancienne version : noms de catégories convertis
        fs::write(&path, "[filtering]\nblacklist = ['ctparental']\n").unwrap();
        assert_eq!(
            read(&path).unwrap().profiles["mon_filtrage"].blacklist,
            ["kidwarden_pub"]
        );

        let refused = |data: &[u8]| {
            fs::write(&path, data).unwrap();
            let e = read(&path).unwrap_err();
            assert!(e.fr.starts_with(&not_settings().fr), "{}", e.fr);
            assert!(!e.fr.contains('\n') && e.fr.len() < 200, "{}", e.fr);
        };
        refused(b"");
        refused(b" \n");
        refused(b"\xff\xfe\x00");
        refused(b"[autre]\nx = 1\n");
        refused(&b"#".repeat(MAX_SIZE as usize + 1));
        assert!(read(&dir.join("absent")).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
