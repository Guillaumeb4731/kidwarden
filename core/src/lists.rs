//! Listes de filtrage téléchargées : tri des entrées, index d'une génération de
//! listes, état des mises à jour.

use crate::config::is_valid_domain;
use crate::i18n::Text;
use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, Ipv6Addr};

/// Une ligne d'un fichier `domains`, triée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Domain(String),
    /// Adresse ou réseau IPv4 (« 1.2.3.4 » ou « 1.2.3.0/24 »).
    Ipv4(String),
    Ipv6(String),
}

/// Trie une ligne de liste : nom de domaine, adresse IPv4 ou IPv6. Rend `None`
/// pour ce qui est à écarter : commentaire, ligne vide, nom invalide, et les
/// sous-domaines blogspot (plus de trois millions d'entrées dans `adult`), comme le faisait
/// CTparental. À la place, le démon bloque tout blogspot avec la catégorie `adult`. De même
/// pour les extensions entières (« xxx », « porn ») : un nom sans point n'est jamais repris,
/// car une ligne « com » mise par erreur bloquerait tout.
pub fn classify(line: &str) -> Option<Entry> {
    let s = line.trim();
    if s.is_empty() || s.starts_with('#') || s.len() > 253 {
        return None;
    }
    let (addr, prefix) = match s.split_once('/') {
        Some((a, p)) => (a, Some(p.parse::<u8>().ok()?)),
        None => (s, None),
    };
    if let Ok(ip) = addr.parse::<Ipv4Addr>() {
        return match prefix {
            None => Some(Entry::Ipv4(ip.to_string())),
            Some(p @ 1..=32) => Some(Entry::Ipv4(format!("{ip}/{p}"))),
            Some(_) => None,
        };
    }
    if let Ok(ip) = addr.parse::<Ipv6Addr>() {
        return match prefix {
            None => Some(Entry::Ipv6(ip.to_string())),
            Some(p @ 1..=128) => Some(Entry::Ipv6(format!("{ip}/{p}"))),
            Some(_) => None,
        };
    }
    if prefix.is_some() {
        return None;
    }
    let mut d = s.to_ascii_lowercase();
    while d.contains("..") {
        d = d.replace("..", ".");
    }
    let d = d.trim_matches('.');
    if d.contains("blogspot.") || !is_listed_domain(d) {
        return None;
    }
    Some(Entry::Domain(d.to_owned()))
}

/// Nom accepté dans une liste : comme `is_valid_domain`, mais une étiquette peut commencer
/// ou finir par un tiret. C'est interdit à l'enregistrement, mais de tels sous-domaines
/// existent (« nom-.tumblr.com ») et les listes en contiennent.
fn is_listed_domain(d: &str) -> bool {
    let trimmed: Vec<&str> = d.split('.').map(|l| l.trim_matches('-')).collect();
    d.len() <= 253 && d.split('.').all(|l| l.len() <= 63) && is_valid_domain(&trimmed.join("."))
}

/// D'où vient une catégorie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Archive de l'université Toulouse Capitole.
    Toulouse,
    /// Générée à partir de sources publiques (DoH, publicité, relais Tor).
    Generated,
    /// Livrée avec KidWarden.
    Builtin,
}

/// Une catégorie d'une génération de listes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListCategory {
    pub name: String,
    /// Utilisable en mode liste noire (à bloquer).
    pub blacklist: bool,
    /// Utilisable en mode liste blanche (à permettre). Toulouse marque certaines
    /// catégories des deux (chat, webmail, bank…).
    pub whitelist: bool,
    pub source: Source,
    pub domains: u64,
    pub ipv4: u64,
    pub ipv6: u64,
}

impl ListCategory {
    pub fn entries(&self) -> u64 {
        self.domains + self.ipv4 + self.ipv6
    }
}

/// `index.json` d'une génération de listes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Index {
    /// Date de construction (secondes depuis 1970).
    pub created: u64,
    /// Empreinte des sources : identique = rien à refaire.
    pub fingerprint: String,
    /// Somme MD5 de l'archive de Toulouse utilisée.
    pub toulouse_md5: Option<String>,
    pub categories: Vec<ListCategory>,
}

/// État des listes, montré par `status`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListsStatus {
    /// Une mise à jour est en cours.
    pub running: bool,
    /// Étape en cours.
    pub step: Option<Text>,
    /// Dernière vérification réussie des sources (secondes depuis 1970).
    pub last_check: Option<u64>,
    /// Dernière tentative, réussie ou non.
    pub last_attempt: Option<u64>,
    /// Erreur de la dernière tentative, si elle a échoué.
    pub last_error: Option<Text>,
    /// Sources indisponibles lors de la dernière mise à jour (version précédente gardée).
    #[serde(default)]
    pub warnings: Vec<Text>,
    /// Date des listes en service.
    pub built: Option<u64>,
    /// Nombre de catégories en service.
    pub categories: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(s: &str) -> Option<Entry> {
        classify(s)
    }

    #[test]
    fn tri_des_lignes() {
        assert_eq!(c("Exemple.COM"), Some(Entry::Domain("exemple.com".into())));
        assert_eq!(
            c("  www..exemple.com. "),
            Some(Entry::Domain("www.exemple.com".into()))
        );
        assert_eq!(
            c("xn--bcher-kva.de"),
            Some(Entry::Domain("xn--bcher-kva.de".into()))
        );
        assert_eq!(c("1.2.3.4"), Some(Entry::Ipv4("1.2.3.4".into())));
        assert_eq!(c("10.0.0.0/8"), Some(Entry::Ipv4("10.0.0.0/8".into())));
        assert_eq!(c("2001:DB8::1"), Some(Entry::Ipv6("2001:db8::1".into())));
        assert_eq!(
            c("2001:db8::/32"),
            Some(Entry::Ipv6("2001:db8::/32".into()))
        );
        assert_eq!(
            c("nom-.exemple.com"),
            Some(Entry::Domain("nom-.exemple.com".into()))
        );
        for bad in [
            "",
            "# commentaire",
            "localhost",
            "-.com",
            "xxx",
            "com",
            "accentué.fr",
            "a b.com",
            "x.blogspot.com",
            "1.2.3.4/33",
            "1.2.3.4/0",
            "exemple.com/chemin",
            "999.1.1.1/8",
        ] {
            assert_eq!(c(bad), None, "{bad}");
        }
    }
}
