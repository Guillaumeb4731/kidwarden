//! Navigateurs : autorité de certification locale et politiques de Firefox, de
//! Chromium et de ses dérivés.
//!
//! Quand le filtrage est activé, le démon :
//! - crée son autorité de certification et l'ajoute au magasin du système ;
//! - interdit le DNS sur HTTPS des navigateurs, qui contournerait le résolveur
//!   filtrant (réglage `browsers.block_doh`) ;
//! - fait approuver son autorité par Firefox (module p11-kit du magasin du système)
//!   et par Chromium (politique `CACertificates`).
//!
//! Ce qui est posé est noté dans /var/lib/kidwarden/browsers/applied.json, pour
//! être retiré quand le filtrage est désactivé ou par `kidwardend --remove-browsers`.

pub mod ca;
mod chromium;
mod firefox;
mod trust;

use crate::server::Shared;
use crate::texts as t;
use ca::write_atomic;
use kidwarden_core::config::Config;
use kidwarden_core::i18n::Text;
use kidwarden_core::protocol::BrowsersStatus;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

pub const DEFAULT_DIR: &str = "/var/lib/kidwarden/browsers";
const APPLIED: &str = "applied.json";
/// Vérification périodique : navigateur installé ou retiré, fichier modifié.
const TICK: Duration = Duration::from_secs(300);

/// Ce qui est en place.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Applied {
    trust: Option<trust::Installed>,
    firefox: Vec<firefox::Applied>,
    /// Fichiers kidwarden.json écrits.
    chromium: Vec<PathBuf>,
    /// Dossiers créés par le démon, du plus haut au plus profond.
    created_dirs: Vec<PathBuf>,
}

/// Navigateurs que les politiques du système n'atteignent pas : (chemin, nom).
const UNREACHED: &[(&str, &str)] = &[
    (
        "var/lib/flatpak/app/org.mozilla.firefox",
        "Firefox (Flatpak)",
    ),
    (
        "var/lib/flatpak/app/io.gitlab.librewolf-community",
        "LibreWolf (Flatpak)",
    ),
    ("var/lib/flatpak/app/com.opera.Opera", "Opera (Flatpak)"),
    (
        "var/lib/flatpak/app/com.vivaldi.Vivaldi",
        "Vivaldi (Flatpak)",
    ),
    ("var/lib/flatpak/app/app.zen_browser.zen", "Zen (Flatpak)"),
    (
        "var/lib/flatpak/app/org.torproject.torbrowser-launcher",
        "Tor Browser (Flatpak)",
    ),
    ("opt/vivaldi", "Vivaldi"),
    ("usr/lib/x86_64-linux-gnu/opera", "Opera"),
    ("usr/lib64/opera", "Opera"),
];

pub struct Browsers {
    dir: PathBuf,
    /// Racine du système : « / », sauf pendant les tests.
    root: PathBuf,
    managed: bool,
    kick: Notify,
    status: Mutex<BrowsersStatus>,
}

impl Browsers {
    pub fn new(dir: PathBuf, managed: bool) -> Arc<Self> {
        Arc::new(Self {
            dir,
            root: "/".into(),
            managed,
            kick: Notify::new(),
            status: Mutex::new(BrowsersStatus {
                managed,
                ..BrowsersStatus::default()
            }),
        })
    }

    pub fn status(&self) -> BrowsersStatus {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn kick(&self) {
        self.kick.notify_one();
    }

    pub async fn run(self: Arc<Self>, shared: Arc<Shared>) {
        if !self.managed {
            return;
        }
        loop {
            let config = {
                let mut store = shared.store.lock().await;
                store.refresh();
                store.config().clone()
            };
            let this = self.clone();
            let wanted = config.filtering.enabled.then_some(config);
            let for_sync = wanted.clone();
            let now = crate::lists::now();
            let status = tokio::task::spawn_blocking(move || {
                sync(&this.dir, &this.root, for_sync.as_ref(), now)
            })
            .await
            .unwrap_or_else(|e| BrowsersStatus {
                managed: true,
                last_error: Some(Text::raw(e.to_string())),
                ..BrowsersStatus::default()
            });
            if let Some(e) = &status.last_error {
                eprintln!("{}", e.context(t::browsers()));
            }
            *self.status.lock().unwrap_or_else(|e| e.into_inner()) = status;
            // pages de recherche sécurisée, avec l'autorité tout juste vérifiée
            shared
                .safesearch
                .update(wanted.as_ref(), &self.dir.join("ca"), now as i64)
                .await;
            tokio::select! {
                _ = self.kick.notified() => {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                _ = tokio::time::sleep(TICK) => {}
            }
        }
    }
}

/// Retire tout ce que le démon a posé (désinstallation).
pub fn remove_all(dir: &Path) -> Result<(), Text> {
    let s = sync(dir, Path::new("/"), None, crate::lists::now());
    s.last_error.map_or(Ok(()), Err)
}

fn load(dir: &Path) -> Applied {
    fs::read(dir.join(APPLIED))
        .ok()
        .and_then(|t| serde_json::from_slice(&t).ok())
        .unwrap_or_default()
}

fn save(dir: &Path, a: &Applied) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    write_atomic(
        &dir.join(APPLIED),
        &serde_json::to_vec_pretty(a).expect("sérialisable"),
        0o644,
    )
}

/// Chemin tel que le voit le système (sans la racine de test).
fn shown(root: &Path, p: &Path) -> String {
    match p.strip_prefix(root) {
        Ok(rel) => format!("/{}", rel.display()),
        Err(_) => p.display().to_string(),
    }
}

/// Met les navigateurs en accord avec `config` ; `None` : retire tout.
fn sync(dir: &Path, root: &Path, config: Option<&Config>, now: u64) -> BrowsersStatus {
    let mut errors: Vec<Text> = Vec::new();
    let mut a = load(dir);
    let mut status = BrowsersStatus {
        managed: true,
        wanted: config.is_some(),
        ..BrowsersStatus::default()
    };

    // autorité et magasin du système
    let ca = config.and_then(|_| {
        ca::ensure(&dir.join("ca"), now as i64)
            .map_err(|e| errors.push(t::authority().colon(e)))
            .ok()
    });
    match (&ca, a.trust.clone()) {
        (Some(ca), prev) => match trust::install(root, ca, prev.as_ref()) {
            Ok(i) => {
                a.trust = Some(i);
                status.ca_trusted = true;
            }
            Err(e) => errors.push(e),
        },
        (None, Some(prev)) => match trust::remove(root, &prev) {
            Ok(()) => a.trust = None,
            Err(e) => errors.push(e),
        },
        (None, None) => {}
    }
    status.ca_fingerprint = ca.as_ref().map(|c| c.fingerprint.clone());

    // Firefox
    let block_doh = config.is_some_and(|c| c.browsers.block_doh);
    let p11 = ca.as_ref().and_then(|_| firefox::p11_kit_trust(root));
    let wanted = firefox::wanted(block_doh, p11.as_deref());
    let targets = if wanted.is_empty() {
        Vec::new()
    } else {
        firefox::targets(root, &a.created_dirs)
    };
    let mut old = std::mem::take(&mut a.firefox);
    for t in &targets {
        let prev = old
            .iter()
            .position(|s| s.path == t.policies)
            .map(|i| old.remove(i));
        match firefox::apply(t, &wanted, prev.clone(), &mut a.created_dirs) {
            Ok(st) => {
                status.policies.push(shown(root, &st.path));
                a.firefox.push(st);
            }
            Err(e) => {
                errors.push(Text::ctx(shown(root, &t.policies), e));
                a.firefox.extend(prev);
            }
        }
    }
    for st in old {
        let distribution = firefox::distribution_of(root, &st.path);
        if let Err(e) = firefox::remove(&st, distribution.as_deref()) {
            errors.push(Text::ctx(shown(root, &st.path), e));
            a.firefox.push(st);
        }
    }
    let firefox_doh = block_doh && !a.firefox.is_empty();

    // Chromium et dérivés
    let content = config.map(|c| chromium::policies(c, ca.as_ref().map(|c| c.base64()).as_deref()));
    let mut text = content
        .as_ref()
        .filter(|v| v.as_object().is_some_and(|m| !m.is_empty()))
        .map(|v| serde_json::to_vec_pretty(v).expect("sérialisable"));
    if let Some(t) = &mut text {
        t.push(b'\n');
    }
    let mut written = Vec::new();
    if let Some(text) = &text {
        for d in chromium::targets(root, &a.created_dirs) {
            let file = d.join(chromium::FILE);
            if fs::read(&file).ok().as_deref() == Some(text.as_slice()) {
                written.push(file);
                continue;
            }
            let r = firefox::create_dirs(&d, &mut a.created_dirs)
                .and_then(|()| write_atomic(&file, text, 0o644));
            match r {
                Ok(()) => {
                    eprintln!("{}", t::browsers_updated(&shown(root, &file)));
                    written.push(file);
                }
                Err(e) => errors.push(Text::ctx(shown(root, &file), e)),
            }
        }
    }
    for f in std::mem::take(&mut a.chromium) {
        if written.contains(&f) {
            continue;
        }
        match fs::remove_file(&f) {
            Ok(()) => eprintln!("{}", t::browsers_removed(&shown(root, &f))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => {
                errors.push(Text::ctx(shown(root, &f), e));
                written.push(f);
            }
        }
    }
    let chromium_doh = block_doh && !written.is_empty();
    status
        .policies
        .extend(written.iter().map(|f| shown(root, f)));
    a.chromium = written;

    // dossiers créés devenus vides
    a.created_dirs.retain(|d| d.exists());
    for d in a.created_dirs.clone().iter().rev() {
        let empty = fs::read_dir(d).is_ok_and(|mut r| r.next().is_none());
        if empty && fs::remove_dir(d).is_ok() {
            a.created_dirs.retain(|x| x != d);
        }
    }

    if let Err(e) = save(dir, &a) {
        errors.push(Text::ctx(dir.join(APPLIED).display(), e));
    }
    status.doh_blocked = firefox_doh || chromium_doh;
    status.applied = Some(now);
    status.warnings = UNREACHED
        .iter()
        .filter(|(p, _)| config.is_some() && root.join(p).exists())
        .map(|(_, name)| t::not_reached(name))
        .collect();
    status.warnings.dedup();
    status.last_error = (!errors.is_empty()).then(|| Text::join(&errors, " ; "));
    status
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kidwarden-nav-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn read(p: &Path) -> Value {
        serde_json::from_slice(&fs::read(p).unwrap()).unwrap()
    }

    #[test]
    fn derives_de_firefox() {
        let root = tmp("derives");
        let dir = root.join("var/lib/kidwarden/browsers");
        fs::create_dir_all(root.join("etc")).unwrap();
        // dossier de l'intégration de KDE, sans LibreWolf
        fs::create_dir_all(root.join("usr/lib/librewolf/native-messaging-hosts")).unwrap();
        fs::create_dir_all(root.join("opt/zen-browser-bin")).unwrap();
        let config = Config::default();
        let s = sync(&dir, &root, Some(&config), 1_800_000_000);
        assert_eq!(s.policies, ["/etc/zen/policies/policies.json"]);
        assert!(s.warnings.is_empty(), "{:?}", s.warnings);

        // LibreWolf installé : ses propres politiques sont gardées ; Zen retiré
        let lw = root.join("usr/lib/librewolf");
        fs::write(lw.join("librewolf"), "").unwrap();
        fs::create_dir_all(lw.join("distribution")).unwrap();
        fs::write(
            lw.join("distribution/policies.json"),
            r#"{"policies":{"DisableTelemetry":true}}"#,
        )
        .unwrap();
        fs::remove_dir_all(root.join("opt/zen-browser-bin")).unwrap();
        let s = sync(&dir, &root, Some(&config), 1_800_000_100);
        assert_eq!(s.policies, ["/etc/librewolf/policies/policies.json"]);
        assert!(!root.join("etc/zen").exists());
        let p = read(&root.join("etc/librewolf/policies/policies.json"));
        assert_eq!(p["policies"]["DisableTelemetry"], json!(true));
        assert_eq!(p["policies"]["DNSOverHTTPS"]["Locked"], json!(true));

        // le fichier de la distribution a changé depuis : la copie est retirée quand même
        fs::write(lw.join("distribution/policies.json"), "{}").unwrap();
        sync(&dir, &root, None, 1_800_000_200);
        assert!(!root.join("etc/librewolf").exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn pose_puis_retrait() {
        let root = tmp("systeme");
        let dir = root.join("var/lib/kidwarden/browsers");
        for d in [
            "etc/pki/ca-trust/source/anchors",
            "usr/lib64/firefox",
            "usr/lib64/pkcs11",
            "usr/lib64/chromium-browser",
            "opt/google/chrome",
            "var/lib/flatpak/app/org.mozilla.firefox",
            // atteint par /etc/opt/chrome : pas d'avertissement
            "var/lib/flatpak/app/com.google.Chrome",
        ] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        fs::write(root.join("usr/lib64/pkcs11/p11-kit-trust.so"), "").unwrap();
        fs::create_dir_all(root.join("etc/opt")).unwrap();

        let config = Config::default();
        let s = sync(&dir, &root, Some(&config), 1_800_000_000);
        assert_eq!(s.last_error, None);
        assert!(s.wanted && s.ca_trusted && s.doh_blocked);
        assert_eq!(
            s.policies,
            [
                "/etc/firefox/policies/policies.json",
                "/etc/chromium/policies/managed/kidwarden.json",
                "/etc/opt/chrome/policies/managed/kidwarden.json"
            ]
        );
        assert_eq!(s.warnings.len(), 1, "{:?}", s.warnings);
        let anchor = root.join("etc/pki/ca-trust/source/anchors/kidwarden-ca.crt");
        assert!(anchor.is_file());
        let ff = read(&root.join("etc/firefox/policies/policies.json"));
        assert_eq!(
            ff["policies"]["SecurityDevices"]["Add"]["p11-kit-trust"],
            json!("/usr/lib64/pkcs11/p11-kit-trust.so")
        );
        let chr = read(&root.join("etc/opt/chrome/policies/managed/kidwarden.json"));
        assert_eq!(chr["DnsOverHttpsMode"], json!("off"));
        assert_eq!(chr["CACertificates"].as_array().unwrap().len(), 1);
        let applied = load(&dir);

        // seconde passe : rien ne change
        let s2 = sync(&dir, &root, Some(&config), 1_800_000_100);
        assert_eq!(s2.policies, s.policies);
        assert_eq!(s2.ca_fingerprint, s.ca_fingerprint);
        assert_eq!(load(&dir), applied);

        // DoH permis : Firefox garde l'autorité, Chromium aussi
        let mut c = config.clone();
        c.browsers.block_doh = false;
        let s3 = sync(&dir, &root, Some(&c), 1_800_000_200);
        assert!(!s3.doh_blocked);
        let ff = read(&root.join("etc/firefox/policies/policies.json"));
        assert!(ff["policies"].get("DNSOverHTTPS").is_none());
        let chr = read(&root.join("etc/opt/chrome/policies/managed/kidwarden.json"));
        assert!(chr.get("DnsOverHttpsMode").is_none());

        // Chrome désinstallé : son fichier est retiré, avec les dossiers créés
        fs::remove_dir_all(root.join("opt/google/chrome")).unwrap();
        fs::remove_dir_all(root.join("var/lib/flatpak/app/com.google.Chrome")).unwrap();
        let s4 = sync(&dir, &root, Some(&config), 1_800_000_300);
        assert_eq!(s4.policies.len(), 2);
        assert!(!root.join("etc/opt/chrome").exists());

        // filtrage désactivé : tout est retiré, /etc/opt (préexistant) reste
        let s5 = sync(&dir, &root, None, 1_800_000_400);
        assert_eq!(s5.last_error, None);
        assert!(!s5.wanted && s5.policies.is_empty() && !s5.ca_trusted);
        assert!(!anchor.exists());
        assert!(!root.join("etc/firefox").exists());
        assert!(!root.join("etc/chromium").exists());
        assert!(root.join("etc/opt").is_dir());
        assert_eq!(load(&dir), Applied::default());
        fs::remove_dir_all(&root).unwrap();
    }
}
