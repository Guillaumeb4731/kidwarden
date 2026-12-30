//! Magasin de certificats du système : l'autorité de KidWarden y est ajoutée comme
//! ancre de confiance, puis le magasin est régénéré par l'outil de la distribution.

use super::ca::{Ca, write_atomic};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

const FILE: &str = "kidwarden-ca.crt";

/// Les magasins connus, dans l'ordre où on les cherche.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Arch : p11-kit, `trust extract-compat` (ou update-ca-trust).
    Arch,
    /// Fedora, RHEL, Mageia : update-ca-trust.
    CaTrust,
    /// openSUSE : update-ca-certificates sur /etc/pki/trust.
    Suse,
    /// Debian, Ubuntu, Mint : update-ca-certificates.
    Debian,
}

impl Kind {
    fn anchors(self) -> &'static str {
        match self {
            Self::Arch => "etc/ca-certificates/trust-source/anchors",
            Self::CaTrust => "etc/pki/ca-trust/source/anchors",
            Self::Suse => "etc/pki/trust/anchors",
            Self::Debian => "usr/local/share/ca-certificates",
        }
    }

    /// Le magasin de la machine (sous `root`).
    pub fn detect(root: &Path) -> Option<Self> {
        [Self::Arch, Self::CaTrust, Self::Suse, Self::Debian]
            .into_iter()
            .find(|k| root.join(k.anchors()).is_dir())
    }

    /// Commande qui régénère le magasin ; `fresh` : après un retrait.
    fn command(self, fresh: bool) -> Result<(PathBuf, Vec<&'static str>), String> {
        let (names, args): (&[&str], Vec<&str>) = match self {
            Self::Arch => {
                if let Some(p) = find_tool("update-ca-trust") {
                    return Ok((p, vec![]));
                }
                (&["trust"], vec!["extract-compat"])
            }
            Self::CaTrust => (&["update-ca-trust"], vec!["extract"]),
            Self::Suse | Self::Debian => (
                &["update-ca-certificates"],
                if fresh { vec!["--fresh"] } else { vec![] },
            ),
        };
        names
            .iter()
            .find_map(|n| find_tool(n))
            .map(|p| (p, args))
            .ok_or_else(|| format!("{} introuvable", names.join(", ")))
    }
}

fn find_tool(name: &str) -> Option<PathBuf> {
    ["/usr/sbin", "/usr/bin", "/sbin", "/bin"]
        .iter()
        .map(|d| Path::new(d).join(name))
        .find(|p| p.is_file())
}

/// Ce qui a été posé.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    pub kind: Kind,
    pub path: PathBuf,
}

fn refresh(root: &Path, kind: Kind, fresh: bool) -> Result<(), String> {
    // racine de test : pas d'outil à lancer
    if root != Path::new("/") {
        return Ok(());
    }
    let (tool, args) = kind.command(fresh)?;
    let out = Command::new(&tool)
        .args(&args)
        .output()
        .map_err(|e| format!("{} : {e}", tool.display()))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(format!(
            "{} : {}",
            tool.display(),
            err.lines().last().unwrap_or("échec").trim()
        ))
    }
}

/// Ajoute l'autorité au magasin. `previous` : ce qui avait été posé (un autre
/// magasin si la machine a changé, ou le même fichier).
pub fn install(root: &Path, ca: &Ca, previous: Option<&Installed>) -> Result<Installed, String> {
    let kind = Kind::detect(root).ok_or("magasin de certificats du système introuvable")?;
    let path = root.join(kind.anchors()).join(FILE);
    if let Some(p) = previous.filter(|p| p.path != path) {
        remove(root, p)?;
    }
    let current = fs::read_to_string(&path).ok();
    let mut changed = current.as_deref() != Some(ca.pem.as_str());
    if changed {
        write_atomic(&path, ca.pem.as_bytes(), 0o644)
            .map_err(|e| format!("{} : {e}", path.display()))?;
    }
    // pas encore posé : la régénération précédente a pu échouer
    changed |= previous.is_none_or(|p| p.path != path);
    if changed {
        refresh(root, kind, false)?;
        eprintln!("navigateurs : autorité ajoutée au magasin du système");
    }
    Ok(Installed { kind, path })
}

pub fn remove(root: &Path, installed: &Installed) -> Result<(), String> {
    match fs::remove_file(&installed.path) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{} : {e}", installed.path.display())),
    }
    refresh(root, installed.kind, true)?;
    eprintln!("navigateurs : autorité retirée du magasin du système");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detection_et_pose() {
        let root = std::env::temp_dir().join(format!("kidwarden-trust-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        assert_eq!(Kind::detect(&root), None);
        fs::create_dir_all(root.join("usr/local/share/ca-certificates")).unwrap();
        assert_eq!(Kind::detect(&root), Some(Kind::Debian));
        fs::create_dir_all(root.join("etc/pki/ca-trust/source/anchors")).unwrap();
        assert_eq!(Kind::detect(&root), Some(Kind::CaTrust));

        let ca = super::super::ca::ensure(&root.join("ca"), 1_800_000_000).unwrap();
        let i = install(&root, &ca, None).unwrap();
        assert_eq!(i.kind, Kind::CaTrust);
        assert_eq!(fs::read_to_string(&i.path).unwrap(), ca.pem);
        // la machine passe à un autre magasin : l'ancien fichier est retiré
        fs::create_dir_all(root.join("etc/ca-certificates/trust-source/anchors")).unwrap();
        let j = install(&root, &ca, Some(&i)).unwrap();
        assert_eq!(j.kind, Kind::Arch);
        assert!(!i.path.exists() && j.path.exists());
        remove(&root, &j).unwrap();
        assert!(!j.path.exists());
        fs::remove_dir_all(&root).unwrap();
    }
}
