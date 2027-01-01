//! Politiques de Chromium et de ses dérivés : un fichier kidwarden.json dans leur
//! dossier de politiques imposées (`policies/managed`). Ces navigateurs lisent
//! tous les fichiers du dossier : celui du démon ne touche pas aux autres.

use kidwarden_core::config::Config;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

pub const FILE: &str = "kidwarden.json";

/// (dossier des politiques, dossiers et commandes qui signalent le navigateur).
/// Les Flatpak de Chrome, Brave et Edge ont accès au /etc du système (`host-etc`) et
/// leur lanceur y reprend les politiques ; celui de Chromium ne le fait pas.
const BROWSERS: &[(&str, &[&str])] = &[
    (
        "etc/chromium/policies/managed",
        &[
            "usr/lib64/chromium-browser",
            "usr/lib/chromium",
            "usr/lib/chromium-browser",
            "usr/bin/chromium",
            "usr/bin/chromium-browser",
        ],
    ),
    // snap de Chromium (Ubuntu)
    (
        "etc/chromium-browser/policies/managed",
        &["snap/bin/chromium"],
    ),
    (
        "etc/opt/chrome/policies/managed",
        &["opt/google/chrome", "var/lib/flatpak/app/com.google.Chrome"],
    ),
    (
        "etc/brave/policies/managed",
        &[
            "opt/brave.com/brave",
            "var/lib/flatpak/app/com.brave.Browser",
        ],
    ),
    (
        "etc/opt/edge/policies/managed",
        &[
            "opt/microsoft/msedge",
            "var/lib/flatpak/app/com.microsoft.Edge",
        ],
    ),
];

/// Dossiers de politiques des navigateurs installés (ou dont le dossier existe).
pub fn targets(root: &Path) -> Vec<PathBuf> {
    BROWSERS
        .iter()
        .filter(|(dir, marks)| {
            root.join(dir).is_dir() || marks.iter().any(|m| root.join(m).exists())
        })
        .map(|(dir, _)| root.join(dir))
        .collect()
}

/// Contenu de kidwarden.json.
pub fn policies(config: &Config, ca_base64: Option<&str>) -> Value {
    let mut p = Map::new();
    if config.browsers.block_doh {
        p.insert("DnsOverHttpsMode".into(), json!("off"));
    }
    if let Some(ca) = ca_base64 {
        p.insert("CACertificates".into(), json!([ca]));
    }
    // en plus du résolveur, qui renvoie déjà vers les adresses restreintes
    if config.safesearch.google {
        p.insert("ForceGoogleSafeSearch".into(), json!(true));
    }
    if config.safesearch.youtube {
        // 1 : mode restreint modéré, comme le résolveur
        p.insert("ForceYouTubeRestrict".into(), json!(1));
    }
    Value::Object(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detection() {
        let root = std::env::temp_dir().join(format!("kidwarden-chr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        assert!(targets(&root).is_empty());
        std::fs::create_dir_all(root.join("opt/google/chrome")).unwrap();
        std::fs::create_dir_all(root.join("etc/brave/policies/managed")).unwrap();
        assert_eq!(
            targets(&root),
            [
                root.join("etc/opt/chrome/policies/managed"),
                root.join("etc/brave/policies/managed")
            ]
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn detection_flatpak() {
        let root = std::env::temp_dir().join(format!("kidwarden-chrf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for app in [
            "com.google.Chrome",
            "com.brave.Browser",
            "com.microsoft.Edge",
            "org.chromium.Chromium",
        ] {
            std::fs::create_dir_all(root.join("var/lib/flatpak/app").join(app)).unwrap();
        }
        // pas Chromium : son Flatpak ne lit pas /etc/chromium
        assert_eq!(
            targets(&root),
            [
                root.join("etc/opt/chrome/policies/managed"),
                root.join("etc/brave/policies/managed"),
                root.join("etc/opt/edge/policies/managed")
            ]
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn contenu() {
        let mut c = Config::default();
        let p = policies(&c, Some("MIIB"));
        assert_eq!(
            p,
            json!({
                "DnsOverHttpsMode": "off",
                "CACertificates": ["MIIB"],
                "ForceGoogleSafeSearch": true,
                "ForceYouTubeRestrict": 1
            })
        );
        c.browsers.block_doh = false;
        c.safesearch.google = false;
        c.safesearch.youtube = false;
        assert_eq!(policies(&c, None), json!({}));
    }
}
