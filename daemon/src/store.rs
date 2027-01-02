//! La configuration en mémoire et son fichier : lecture, relecture après une
//! modification à la main, enregistrement atomique.

use crate::texts as t;
use kidwarden_core::config::{Config, Context};
use kidwarden_core::i18n::Text;
use std::fs;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub struct Store {
    path: PathBuf,
    config: Config,
    /// Augmente à chaque changement (enregistrement ou relecture).
    revision: u64,
    /// Date et taille du fichier lors de la dernière lecture ou écriture.
    stamp: Option<(SystemTime, u64)>,
    /// Le fichier n'est pas valable : on garde la configuration précédente.
    error: Option<Text>,
}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let m = fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Lit et vérifie un fichier (sans vérifier l'existence des comptes).
/// Le booléen : fichier d'une ancienne version, à réécrire.
fn read(path: &Path) -> Result<(Config, bool), Text> {
    let text = fs::read_to_string(path).map_err(|e| Text::ctx(path.display(), e))?;
    let (mut config, old) = Config::from_toml_or_old(&text).map_err(Text::raw)?;
    config.normalize();
    // catégories : nom bien formé seulement (les listes téléchargées peuvent en
    // ajouter qui ne sont pas dans le catalogue intégré)
    let issues = config.validate(&Context::default());
    if issues.is_empty() {
        Ok((config, old))
    } else {
        let parts: Vec<Text> = issues.iter().map(|i| i.message.context(&i.path)).collect();
        Err(Text::join(&parts, " ; "))
    }
}

impl Store {
    /// Ouvre le fichier ; le crée avec les valeurs par défaut s'il n'existe pas.
    /// S'il n'est pas valable, le démon démarre quand même, sur les valeurs par
    /// défaut, sans écraser le fichier : l'erreur est signalée par `Status`.
    pub fn open(path: PathBuf) -> std::io::Result<Self> {
        let mut store = Self {
            path,
            config: Config::default(),
            revision: 1,
            stamp: None,
            error: None,
        };
        if store.path.exists() {
            match read(&store.path) {
                Ok((c, old)) => {
                    // au format actuel tout de suite : dans un ancien fichier, un
                    // réglage de compte modifié à la main serait mal compris
                    let written = if old {
                        store.keep_old().and_then(|()| store.write(&c))
                    } else {
                        Ok(())
                    };
                    if let Err(e) = written {
                        eprintln!("{}", t::save_failed(&e.to_string()));
                    }
                    store.config = c;
                }
                Err(e) => store.error = Some(e),
            }
            store.stamp = stamp(&store.path);
        } else {
            store.write(&Config::default())?;
        }
        Ok(store)
    }

    /// Relit le fichier s'il a changé depuis la dernière fois.
    pub fn refresh(&mut self) {
        let now = stamp(&self.path);
        if now == self.stamp {
            return;
        }
        self.stamp = now;
        match read(&self.path) {
            Ok((c, _)) => {
                if c != self.config {
                    self.config = c;
                    self.revision += 1;
                }
                if self.error.take().is_some() {
                    eprintln!("{}", t::config_valid_again());
                }
            }
            Err(e) => {
                eprintln!("{}", t::config_invalid_kept().colon_text(&e));
                self.error = Some(e);
            }
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn error(&self) -> Option<&Text> {
        self.error.as_ref()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Enregistre une configuration déjà vérifiée.
    pub fn save(&mut self, config: Config) -> std::io::Result<u64> {
        self.write(&config)?;
        self.config = config;
        self.revision += 1;
        self.error = None;
        Ok(self.revision)
    }

    /// Garde à côté le fichier d'une ancienne version, que celle-ci ne saurait plus lire
    /// une fois réécrit : il suffit de le remettre pour revenir en arrière.
    fn keep_old(&self) -> std::io::Result<()> {
        let mut name = self.path.clone().into_os_string();
        name.push(".v1");
        fs::copy(&self.path, name).map(drop)
    }

    /// Écriture atomique : fichier temporaire du même dossier, fsync, renommage.
    fn write(&mut self, config: &Config) -> std::io::Result<()> {
        let dir = self.path.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(dir)?;
        let name = self
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config");
        let tmp = dir.join(format!(".{name}.tmp"));
        let _ = fs::remove_file(&tmp);
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o644)
            .open(&tmp)?;
        f.write_all(config.to_toml().as_bytes())?;
        f.set_permissions(fs::Permissions::from_mode(0o644))?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, &self.path)?;
        if let Ok(d) = fs::File::open(dir) {
            let _ = d.sync_all();
        }
        self.stamp = stamp(&self.path);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kidwarden-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn creation_enregistrement_relecture() {
        let d = dir("cycle");
        let path = d.join("kidwarden.toml");
        let mut s = Store::open(path.clone()).unwrap();
        assert!(path.exists());
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o644
        );
        assert_eq!(s.revision(), 1);

        let mut c = s.config().clone();
        c.filtering.enabled = false;
        assert_eq!(s.save(c).unwrap(), 2);
        s.refresh();
        assert_eq!(
            s.revision(),
            2,
            "notre propre écriture ne compte pas comme un changement"
        );

        // modification à la main, valable
        std::thread::sleep(std::time::Duration::from_millis(20));
        let text = fs::read_to_string(&path)
            .unwrap()
            .replace("mode = \"blacklist\"", "mode = \"whitelist\"");
        fs::write(&path, text).unwrap();
        s.refresh();
        assert_eq!(s.revision(), 3);
        assert_eq!(
            s.config().profiles["ado"].mode,
            kidwarden_core::config::Mode::Whitelist
        );

        // modification à la main, invalide : on garde la précédente
        fs::write(
            &path,
            "version = 1\n[filtering]\nblacklist = [\"n'importe\"]\n",
        )
        .unwrap();
        s.refresh();
        assert_eq!(s.revision(), 3);
        assert!(s.error().unwrap().fr.contains("n'importe"));
        assert!(!s.config().filtering.enabled);

        // ancien fichier : repris et réécrit au démarrage
        let old = d.join("ancien.toml");
        fs::write(
            &old,
            "[privileged]\nenabled = true\n[users.a]\nprivileged = true\n",
        )
        .unwrap();
        let s3 = Store::open(old.clone()).unwrap();
        assert!(s3.error().is_none());
        let text = fs::read_to_string(&old).unwrap();
        assert!(!text.contains("[privileged]"), "{text}");
        assert_eq!(s3.config().users["a"].privileged, Some(true));
        assert_eq!(&Config::from_toml(&text).unwrap(), s3.config());

        // un démarrage sur un fichier invalide ne l'écrase pas
        let s2 = Store::open(path.clone()).unwrap();
        assert!(s2.error().is_some());
        assert!(fs::read_to_string(&path).unwrap().contains("n'importe"));
        let _ = fs::remove_dir_all(&d);
    }
}
