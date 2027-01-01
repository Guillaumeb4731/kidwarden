//! Politiques de Firefox : /etc/firefox/policies/policies.json.
//!
//! Firefox ne lit qu'un fichier : celui de /etc s'il existe, sinon celui que la
//! distribution place dans son dossier d'installation (distribution/policies.json).
//! Le démon ne remplace donc pas le fichier : il y pose ses clés, en part du
//! fichier de la distribution quand celui de /etc n'existe pas, et note ce qu'il a
//! changé pour le remettre en place quand il retire ses politiques.

use super::ca::write_atomic;
use crate::texts as t;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Une installation de Firefox et le fichier de politiques qu'elle lit.
pub struct Target {
    pub policies: PathBuf,
    /// Fichier de la distribution, lu quand celui de /etc n'existe pas.
    pub distribution: Option<PathBuf>,
}

/// (dossier de configuration sous /etc, dossiers et commandes qui signalent le
/// navigateur). Firefox lit /etc/<nom du programme>/policies.
const VARIANTS: &[(&str, &[&str])] = &[
    (
        "etc/firefox",
        &[
            "usr/lib64/firefox",
            "usr/lib/firefox",
            "opt/firefox",
            "usr/bin/firefox",
            // le snap d'Ubuntu lit aussi /etc/firefox/policies
            "snap/bin/firefox",
        ],
    ),
    (
        "etc/firefox-esr",
        &[
            "usr/lib64/firefox-esr",
            "usr/lib/firefox-esr",
            "usr/bin/firefox-esr",
        ],
    ),
    // le programme et non son dossier, que l'intégration de KDE crée sans LibreWolf
    (
        "etc/librewolf",
        &[
            "usr/lib/librewolf/librewolf",
            "usr/lib64/librewolf/librewolf",
            "usr/share/librewolf/librewolf",
            "usr/bin/librewolf",
        ],
    ),
    ("etc/zen", &["opt/zen-browser-bin"]),
];

pub fn targets(root: &Path, created: &[PathBuf]) -> Vec<Target> {
    let mut out = Vec::new();
    for (etc, marks) in VARIANTS {
        let etc_dir = root.join(etc);
        let configured = etc_dir.is_dir() && !created.contains(&etc_dir);
        if !configured && !marks.iter().any(|m| root.join(m).exists()) {
            continue;
        }
        out.push(Target {
            policies: etc_dir.join("policies/policies.json"),
            distribution: distribution(root, marks),
        });
    }
    out
}

fn distribution(root: &Path, marks: &[&str]) -> Option<PathBuf> {
    marks
        .iter()
        .map(|m| root.join(m))
        .map(|m| match m.parent() {
            Some(dir) if m.is_file() => dir.join("distribution/policies.json"),
            _ => m.join("distribution/policies.json"),
        })
        .find(|p| p.is_file())
}

/// Fichier de la distribution du navigateur qui lit `policies`.
pub fn distribution_of(root: &Path, policies: &Path) -> Option<PathBuf> {
    VARIANTS
        .iter()
        .find(|(etc, _)| policies.starts_with(root.join(etc)))
        .and_then(|(_, marks)| distribution(root, marks))
}

/// Module PKCS#11 de p11-kit : il donne à Firefox les autorités du magasin du
/// système, dont celle de KidWarden.
pub fn p11_kit_trust(root: &Path) -> Option<String> {
    let mut candidates: Vec<PathBuf> = vec![
        root.join("usr/lib64/pkcs11/p11-kit-trust.so"),
        root.join("usr/lib/pkcs11/p11-kit-trust.so"),
    ];
    // Debian et Ubuntu : /usr/lib/<triplet>/pkcs11
    if let Ok(dir) = fs::read_dir(root.join("usr/lib")) {
        let mut multiarch: Vec<_> = dir
            .flatten()
            .map(|e| e.path().join("pkcs11/p11-kit-trust.so"))
            .collect();
        multiarch.sort();
        candidates.extend(multiarch);
    }
    candidates.into_iter().find(|p| p.is_file()).map(|p| {
        let rel = p.strip_prefix(root).unwrap_or(&p);
        format!("/{}", rel.display())
    })
}

/// Clés posées par le démon, par leur chemin sous `policies`.
pub fn wanted(block_doh: bool, p11: Option<&str>) -> Vec<(Vec<String>, Value)> {
    let path = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let mut out = Vec::new();
    if block_doh {
        out.push((
            path(&["DNSOverHTTPS"]),
            json!({ "Enabled": false, "Locked": true }),
        ));
    }
    if let Some(p) = p11 {
        out.push((path(&["SecurityDevices", "Add", "p11-kit-trust"]), json!(p)));
    }
    out
}

/// Un fichier modifié par le démon.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Applied {
    pub path: PathBuf,
    /// Le fichier n'existait pas : il est supprimé au retrait.
    pub created: bool,
    /// Contenu repris de la distribution à la création (absent des états notés avant la
    /// version 0.1.0-rc.14).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<Value>,
    /// Valeur d'origine des clés changées (`None` : absente).
    pub previous: Vec<(Vec<String>, Option<Value>)>,
}

fn get<'a>(root: &'a Value, path: &[String]) -> Option<&'a Value> {
    path.iter().try_fold(root, |v, k| v.get(k))
}

fn set(root: &mut Value, path: &[String], value: Option<Value>) {
    let (last, parents) = path.split_last().expect("chemin non vide");
    let mut v = root;
    for k in parents {
        if !v.is_object() {
            *v = Value::Object(Map::new());
        }
        let m = v.as_object_mut().expect("objet");
        if value.is_none() && !m.contains_key(k) {
            return;
        }
        v = m
            .entry(k.clone())
            .or_insert_with(|| Value::Object(Map::new()));
    }
    if !v.is_object() {
        *v = Value::Object(Map::new());
    }
    let m = v.as_object_mut().expect("objet");
    match value {
        Some(x) => {
            m.insert(last.clone(), x);
        }
        None => {
            m.remove(last);
        }
    }
}

/// Retire les objets vidés en remontant le chemin.
fn prune(root: &mut Value, path: &[String]) {
    for depth in (1..path.len()).rev() {
        let parent = &path[..depth];
        if get(root, parent).is_some_and(|v| v.as_object().is_some_and(Map::is_empty)) {
            set(root, parent, None);
        } else {
            break;
        }
    }
}

fn read(path: &Path) -> io::Result<Option<Value>> {
    match fs::read(path) {
        Ok(t) => serde_json::from_slice(&t).map(Some).map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                t::bad_json(&e.to_string()).to_string(),
            )
        }),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn write(path: &Path, doc: &Value) -> io::Result<()> {
    let mut text = serde_json::to_vec_pretty(doc).expect("sérialisable");
    text.push(b'\n');
    write_atomic(path, &text, 0o644)
}

/// Pose les clés voulues dans le fichier de `target`. `state` : ce qui avait été
/// posé dans ce fichier.
pub fn apply(
    target: &Target,
    wanted: &[(Vec<String>, Value)],
    state: Option<Applied>,
    created_dirs: &mut Vec<PathBuf>,
) -> io::Result<Applied> {
    let path = &target.policies;
    let existing = read(path)?;
    let mut st = state.unwrap_or_else(|| Applied {
        path: path.clone(),
        created: existing.is_none(),
        base: None,
        previous: Vec::new(),
    });
    let mut doc = match existing {
        Some(d) => d,
        None => {
            // supprimé à la main : on repart du fichier de la distribution
            st.created = true;
            st.previous.clear();
            st.base = target
                .distribution
                .as_deref()
                .map(read)
                .transpose()?
                .flatten();
            st.base.clone().unwrap_or_else(|| json!({}))
        }
    };
    if !doc.is_object() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            t::not_json_object().to_string(),
        ));
    }
    let before = doc.clone();
    let policies = doc
        .as_object_mut()
        .expect("objet")
        .entry("policies")
        .or_insert_with(|| json!({}));

    // clés qui ne sont plus voulues : valeur d'origine
    let (keep, gone): (Vec<_>, Vec<_>) = std::mem::take(&mut st.previous)
        .into_iter()
        .partition(|(p, _)| wanted.iter().any(|(w, _)| w == p));
    for (p, old) in gone {
        set(policies, &p, old);
        prune(policies, &p);
    }
    st.previous = keep;
    for (p, v) in wanted {
        let current = get(policies, p).cloned();
        if current.as_ref() == Some(v) {
            continue;
        }
        if !st.previous.iter().any(|(q, _)| q == p) {
            st.previous.push((p.clone(), current));
        }
        set(policies, p, Some(v.clone()));
    }
    if doc != before || !path.is_file() {
        if let Some(dir) = path.parent() {
            create_dirs(dir, created_dirs)?;
        }
        write(path, &doc)?;
        eprintln!("{}", t::browsers_updated(&path.display().to_string()));
    }
    Ok(st)
}

/// Remet les clés d'origine ; supprime le fichier s'il a été créé par le démon et
/// qu'il ne porte rien d'autre que ce qu'il avait repris de la distribution.
pub fn remove(st: &Applied, distribution: Option<&Path>) -> io::Result<()> {
    let Some(mut doc) = read(&st.path)? else {
        return Ok(());
    };
    if let Some(policies) = doc.get_mut("policies") {
        for (p, old) in &st.previous {
            set(policies, p, old.clone());
            prune(policies, p);
        }
    }
    let base = match &st.base {
        Some(b) => b.clone(),
        None => distribution
            .map(read)
            .transpose()?
            .flatten()
            .unwrap_or_else(|| json!({})),
    };
    let empty = doc.get("policies").is_none_or(|p| p == &json!({}))
        && doc.as_object().is_some_and(|m| m.len() <= 1);
    if st.created && (doc == base || empty) {
        fs::remove_file(&st.path)?;
    } else {
        write(&st.path, &doc)?;
    }
    eprintln!("{}", t::policies_removed(&st.path.display().to_string()));
    Ok(())
}

/// mkdir -p qui note les dossiers créés (retirés au retrait, s'ils sont vides).
pub fn create_dirs(dir: &Path, created: &mut Vec<PathBuf>) -> io::Result<()> {
    let mut missing = Vec::new();
    let mut d = dir;
    while !d.exists() {
        missing.push(d.to_path_buf());
        match d.parent() {
            Some(p) => d = p,
            None => break,
        }
    }
    fs::create_dir_all(dir)?;
    for m in missing.into_iter().rev() {
        if !created.contains(&m) {
            created.push(m);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kidwarden-ff-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn detection() {
        let root = tmp("detection");
        assert!(targets(&root, &[]).is_empty());
        fs::create_dir_all(root.join("usr/lib64/firefox/distribution")).unwrap();
        fs::write(
            root.join("usr/lib64/firefox/distribution/policies.json"),
            "{}",
        )
        .unwrap();
        let t = targets(&root, &[]);
        assert_eq!(t.len(), 1);
        assert_eq!(
            t[0].policies,
            root.join("etc/firefox/policies/policies.json")
        );
        assert!(t[0].distribution.is_some());
        fs::create_dir_all(root.join("usr/lib/x86_64-linux-gnu/pkcs11")).unwrap();
        fs::write(
            root.join("usr/lib/x86_64-linux-gnu/pkcs11/p11-kit-trust.so"),
            "",
        )
        .unwrap();
        assert_eq!(
            p11_kit_trust(&root).as_deref(),
            Some("/usr/lib/x86_64-linux-gnu/pkcs11/p11-kit-trust.so")
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn fichier_cree_depuis_la_distribution_puis_retire() {
        let root = tmp("distribution");
        let dist = root.join("dist.json");
        fs::write(&dist, r#"{"policies":{"DisableAppUpdate":true}}"#).unwrap();
        let target = Target {
            policies: root.join("etc/firefox/policies/policies.json"),
            distribution: Some(dist.clone()),
        };
        let mut dirs = Vec::new();
        let w = wanted(true, Some("/p11.so"));
        let st = apply(&target, &w, None, &mut dirs).unwrap();
        assert!(st.created);
        assert_eq!(
            dirs,
            [
                root.join("etc"),
                root.join("etc/firefox"),
                root.join("etc/firefox/policies")
            ]
        );
        let doc = read(&target.policies).unwrap().unwrap();
        assert_eq!(doc["policies"]["DisableAppUpdate"], json!(true));
        assert_eq!(doc["policies"]["DNSOverHTTPS"]["Locked"], json!(true));
        assert_eq!(
            doc["policies"]["SecurityDevices"]["Add"]["p11-kit-trust"],
            json!("/p11.so")
        );
        // seconde passe : rien ne change
        let st2 = apply(&target, &w, Some(st.clone()), &mut dirs).unwrap();
        assert_eq!(st2, st);
        remove(&st2, Some(&dist)).unwrap();
        assert!(!target.policies.exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn fichier_de_l_administrateur_preserve() {
        let root = tmp("admin");
        let target = Target {
            policies: root.join("policies.json"),
            distribution: None,
        };
        let original = json!({"policies": {
            "DNSOverHTTPS": {"Enabled": true},
            "SecurityDevices": {"Add": {"carte": "/carte.so"}},
            "Homepage": {"URL": "https://exemple.fr"}
        }});
        write(&target.policies, &original).unwrap();
        let mut dirs = Vec::new();
        let st = apply(&target, &wanted(true, Some("/p11.so")), None, &mut dirs).unwrap();
        assert!(!st.created && dirs.is_empty());
        let doc = read(&target.policies).unwrap().unwrap();
        assert_eq!(doc["policies"]["DNSOverHTTPS"]["Enabled"], json!(false));
        assert_eq!(
            doc["policies"]["SecurityDevices"]["Add"]["carte"],
            json!("/carte.so")
        );
        // DoH de nouveau permis par la configuration : la valeur d'origine revient
        let st = apply(
            &target,
            &wanted(false, Some("/p11.so")),
            Some(st),
            &mut dirs,
        )
        .unwrap();
        let doc = read(&target.policies).unwrap().unwrap();
        assert_eq!(doc["policies"]["DNSOverHTTPS"], json!({"Enabled": true}));
        remove(&st, None).unwrap();
        assert_eq!(read(&target.policies).unwrap().unwrap(), original);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn json_invalide_laisse_tel_quel() {
        let root = tmp("invalide");
        let target = Target {
            policies: root.join("policies.json"),
            distribution: None,
        };
        fs::write(&target.policies, "{ pas du json").unwrap();
        assert!(apply(&target, &wanted(true, None), None, &mut Vec::new()).is_err());
        assert_eq!(
            fs::read_to_string(&target.policies).unwrap(),
            "{ pas du json"
        );
        fs::remove_dir_all(&root).unwrap();
    }
}
