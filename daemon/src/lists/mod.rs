//! Listes de filtrage : téléchargement, construction, mise à jour automatique.

mod build;
mod fetch;

use crate::texts as t;
use build::{GENERATED, Toulouse};
use kidwarden_core::i18n::Text;
use kidwarden_core::lists::{Index, ListsStatus};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::Notify;

/// Délai avant une nouvelle tentative après un échec.
const RETRY_AFTER: u64 = 3600;
/// Sans aucune liste, rien n'est filtré : on n'attend pas une heure, l'échec vient
/// souvent du réseau qui n'était pas encore là.
const RETRY_WITHOUT_LISTS: u64 = 120;

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Ce qui est gardé entre deux démarrages (state.json).
#[derive(Debug, Default, Serialize, Deserialize)]
struct Saved {
    last_check: Option<u64>,
    last_attempt: Option<u64>,
    last_error: Option<Text>,
    #[serde(default)]
    warnings: Vec<Text>,
}

pub struct Lists {
    dir: PathBuf,
    inner: Mutex<Inner>,
    /// Prévenu quand de nouvelles listes sont en service.
    changed: Arc<Notify>,
}

struct Inner {
    status: ListsStatus,
    index: Option<Index>,
}

pub enum Outcome {
    UpToDate,
    Updated,
}

impl Lists {
    pub fn open(dir: PathBuf, changed: Arc<Notify>) -> std::io::Result<Arc<Self>> {
        fs::create_dir_all(dir.join("cache"))?;
        let saved: Saved = fs::read(dir.join("state.json"))
            .ok()
            .and_then(|t| serde_json::from_slice(&t).ok())
            .unwrap_or_default();
        let mut index = build::current_index(&dir);
        if let Some(i) = &mut index {
            // un échec ne doit pas empêcher de filtrer : nouvel essai au prochain démarrage
            if let Err(e) =
                build::rename_categories(&dir, i).and_then(|()| build::refresh_builtin(&dir, i))
            {
                eprintln!("{}", Text::ctx(dir.display(), e));
            }
        }
        if let Some(target) = fs::read_link(dir.join("current"))
            .ok()
            .and_then(|t| t.to_str().map(str::to_owned))
        {
            build::cleanup(&dir, &target);
        }
        let status = ListsStatus {
            running: false,
            step: None,
            last_check: saved.last_check,
            last_attempt: saved.last_attempt,
            last_error: saved.last_error,
            warnings: saved.warnings,
            built: None,
            categories: 0,
        };
        Ok(Arc::new(Self {
            dir,
            inner: Mutex::new(Inner { status, index }),
            changed,
        }))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn status(&self) -> ListsStatus {
        let inner = self.lock();
        let mut s = inner.status.clone();
        s.built = inner.index.as_ref().map(|i| i.created);
        s.categories = inner.index.as_ref().map_or(0, |i| i.categories.len());
        s
    }

    pub fn index(&self) -> Option<Index> {
        self.lock().index.clone()
    }

    /// Dossier réel de la génération en service.
    pub fn current_dir(&self) -> Option<PathBuf> {
        fs::canonicalize(self.dir.join("current")).ok()
    }

    /// Premier passage du planificateur après le démarrage : tout de suite ou presque après
    /// une installation, sinon en laissant le réseau monter.
    pub fn first_check(&self) -> Duration {
        Duration::from_secs(if self.lock().index.is_none() { 5 } else { 120 })
    }

    /// Passages suivants.
    pub fn check_every(&self) -> Duration {
        Duration::from_secs(if self.lock().index.is_none() { 30 } else { 600 })
    }

    /// Une mise à jour est-elle due ? Sans listes du tout, oui, même sans mise à
    /// jour automatique : le filtrage en a besoin.
    pub fn due(&self, auto: bool, interval_days: u8, now: u64) -> bool {
        let inner = self.lock();
        let s = &inner.status;
        if s.running {
            return false;
        }
        let retry_after = if inner.index.is_none() {
            RETRY_WITHOUT_LISTS
        } else {
            RETRY_AFTER
        };
        let failed_recently = s.last_error.is_some()
            && s.last_attempt
                .is_some_and(|t| now.saturating_sub(t) < retry_after);
        if failed_recently {
            return false;
        }
        if inner.index.is_none() {
            return true;
        }
        auto && now.saturating_sub(s.last_check.unwrap_or(0)) >= u64::from(interval_days) * 86400
    }

    /// Lance une mise à jour en arrière-plan ; `false` si une est déjà en cours.
    pub fn start_update(self: &Arc<Self>) -> bool {
        {
            let mut inner = self.lock();
            if inner.status.running {
                return false;
            }
            inner.status.running = true;
            inner.status.step = Some(t::step_starting());
        }
        let me = self.clone();
        tokio::task::spawn_blocking(move || me.run());
        true
    }

    fn step(&self, text: Text) {
        eprintln!("{}", text.context(t::lists()));
        self.lock().status.step = Some(text);
    }

    fn run(&self) {
        let started = now();
        let result = self.update(started);
        let mut inner = self.lock();
        let s = &mut inner.status;
        s.running = false;
        s.step = None;
        s.last_attempt = Some(started);
        match result {
            Ok((outcome, warnings)) => {
                s.last_check = Some(started);
                s.last_error = None;
                s.warnings = warnings;
                match outcome {
                    Outcome::UpToDate => eprintln!("{}", t::lists_up_to_date()),
                    Outcome::Updated => eprintln!("{}", t::lists_updated()),
                }
            }
            Err(e) => {
                eprintln!("{}", t::update_failed().colon_text(&e).context(t::lists()));
                s.last_error = Some(e);
            }
        }
        let saved = Saved {
            last_check: s.last_check,
            last_attempt: s.last_attempt,
            last_error: s.last_error.clone(),
            warnings: s.warnings.clone(),
        };
        drop(inner);
        let path = self.dir.join("state.json");
        let tmp = self.dir.join(".state.json.tmp");
        let ok = fs::write(
            &tmp,
            serde_json::to_vec_pretty(&saved).expect("état sérialisable"),
        )
        .and_then(|()| fs::rename(&tmp, &path));
        if let Err(e) = ok {
            eprintln!("{}", Text::ctx(path.display(), e).context(t::lists()));
        }
    }

    fn update(&self, now: u64) -> Result<(Outcome, Vec<Text>), Text> {
        self.step(t::step_checking());
        let (md5, via) = fetch::TOULOUSE.archive_md5()?;

        self.step(t::step_extra());
        let agent = fetch::http_agent();
        let mut warnings = Vec::new();
        let mut generated = Vec::new();
        for g in GENERATED {
            let cache = self.dir.join("cache").join(format!("{}.txt", g.name));
            match g.fetch(&agent) {
                Ok(text) => {
                    if fs::read_to_string(&cache).ok().as_deref() != Some(text.as_str()) {
                        let _ = fs::write(&cache, &text);
                    }
                    generated.push((g.name.to_owned(), text));
                }
                Err(e) => match fs::read_to_string(&cache) {
                    Ok(text) if !text.is_empty() => {
                        warnings.push(t::previous_kept(g.name, &e));
                        generated.push((g.name.to_owned(), text));
                    }
                    _ => warnings.push(t::category_absent(g.name, &e)),
                },
            }
        }
        for w in &warnings {
            eprintln!("{}", w.context(t::lists()));
        }

        let current = self.index();
        if current
            .as_ref()
            .is_some_and(|i| i.fingerprint == build::fingerprint(&md5, &generated))
        {
            return Ok((Outcome::UpToDate, warnings));
        }
        let cur_dir = self.dir.join("current");
        let reuse = current
            .as_ref()
            .filter(|i| i.toulouse_md5.as_deref() == Some(md5.as_str()) && cur_dir.is_dir());
        let archive = self.dir.join(".blacklists.tar.gz");
        let source = match reuse {
            Some(idx) => Toulouse::Reuse(&cur_dir, idx),
            None => {
                self.step(t::step_toulouse());
                let size = fetch::TOULOUSE
                    .download_archive(&archive, &md5, via)
                    .inspect_err(|_| {
                        let _ = fs::remove_file(&archive);
                    })?;
                eprintln!("{}", t::archive_received(size >> 20));
                Toulouse::Archive(&archive)
            }
        };
        self.step(t::step_building());
        let built = build::build(&self.dir, source, &md5, &generated, now);
        let _ = fs::remove_file(&archive);
        let index = built?;
        eprintln!(
            "{}",
            t::lists_built(
                index.categories.len(),
                index.categories.iter().map(|c| c.entries()).sum::<u64>()
            )
        );
        self.lock().index = Some(index);
        self.changed.notify_one();
        Ok((Outcome::Updated, warnings))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echeances() {
        let d = std::env::temp_dir().join(format!("kidwarden-due-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let l = Lists::open(d.clone(), Arc::default()).unwrap();
        // aucune liste : due même sans mise à jour automatique
        assert!(l.due(false, 7, 1000));
        assert_eq!(l.first_check().as_secs(), 5);
        // échec récent : on attend deux minutes, une heure s'il y a déjà des listes
        {
            let mut i = l.lock();
            i.status.last_attempt = Some(1000);
            i.status.last_error = Some(Text::raw("réseau"));
        }
        assert!(!l.due(true, 7, 1000 + RETRY_WITHOUT_LISTS - 1));
        assert!(l.due(true, 7, 1000 + RETRY_WITHOUT_LISTS));
        // listes présentes et récentes
        {
            let mut i = l.lock();
            i.status.last_error = None;
            i.status.last_check = Some(1000);
            i.index = Some(Index {
                created: 1000,
                fingerprint: String::new(),
                toulouse_md5: None,
                categories: vec![],
            });
        }
        assert_eq!(l.first_check().as_secs(), 120);
        l.lock().status.last_error = Some(Text::raw("réseau"));
        assert!(!l.due(true, 1, 1000 + RETRY_AFTER - 1));
        l.lock().status.last_error = None;
        assert!(!l.due(true, 7, 1000 + 86400));
        assert!(l.due(true, 7, 1000 + 7 * 86400));
        assert!(!l.due(false, 7, 1000 + 30 * 86400));
        let _ = fs::remove_dir_all(&d);
    }
}
