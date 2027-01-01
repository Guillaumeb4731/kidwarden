//! Configuration de KidWarden : un seul fichier TOML, lu et écrit par le démon.
//!
//! Exemple :
//!
//! ```toml
//! version = 1
//!
//! [filtering]
//! enabled = true
//! mode = "blacklist"
//! blacklist = ["adult", "malware"]
//! blocked_domains = ["exemple.com"]
//!
//! [time_limits]
//! enabled = true
//!
//! [browsers]
//! block_doh = true
//!
//! [users.enfant]
//! time_limits = true
//!
//! [users.enfant.schedule.monday]
//! minutes = 120
//! hours = ["08:00-12:00", "14:00-20:00"]
//! ```

use crate::catalog::CATALOG;
use crate::i18n::Text;
use crate::protocol::SystemUser;
use crate::schedule::{DAY_KEYS, Week};
use crate::texts;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Version du format de fichier.
pub const CONFIG_VERSION: u32 = 1;

/// Catégories renommées après la 0.1.0-rc.6 : ancien nom, nouveau nom.
pub const RENAMED: [(&str, &str); 2] = [
    ("ctparental", "kidwarden_pub"),
    ("wctparental", "kidwarden_systeme"),
];

/// Catégories cochées par défaut (celles de « Réinitialiser les catégories » de CTparental,
/// sans « ossi » : les domaines ajoutés à la main sont dans `blocked_domains`).
pub const DEFAULT_BLACKLIST: &[&str] = &[
    "adult",
    "adultsearchengine",
    "agressif",
    "bitcoin",
    "ct_doh_dot_doq",
    "cryptojacking",
    "dangerous_material",
    "dating",
    "ddos",
    "doh",
    "drogue",
    "gambling",
    "hacking",
    "kidwarden_pub",
    "malware",
    "marketingware",
    "mixed_adult",
    "pgl_yoyo_org",
    "phishing",
    "publicite",
    "redirector",
    "sect",
    "stalkerware",
    "strict_redirector",
    "strong_redirector",
    "tor_nodes",
    "tricheur",
    "vpn",
    "warez",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default = "config_version")]
    pub version: u32,
    #[serde(default)]
    pub filtering: Filtering,
    #[serde(default)]
    pub safesearch: SafeSearch,
    #[serde(default)]
    pub time_limits: TimeLimits,
    #[serde(default)]
    pub updates: Updates,
    #[serde(default)]
    pub dns: Dns,
    #[serde(default)]
    pub browsers: Browsers,
    /// Réglages par compte, repérés par leur nom de connexion.
    #[serde(default)]
    pub users: BTreeMap<String, User>,
    /// Ancien interrupteur général, jusqu'à la 0.1.0-rc.4 : lu, puis repris par
    /// `from_toml`, jamais réécrit.
    #[serde(default, rename = "privileged", skip_serializing)]
    old_privileged: Option<OldPrivileged>,
}

fn config_version() -> u32 {
    CONFIG_VERSION
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            filtering: Filtering::default(),
            safesearch: SafeSearch::default(),
            time_limits: TimeLimits::default(),
            updates: Updates::default(),
            dns: Dns::default(),
            browsers: Browsers::default(),
            users: BTreeMap::new(),
            old_privileged: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Tout est permis sauf les catégories et domaines bloqués.
    #[default]
    Blacklist,
    /// Tout est bloqué sauf les catégories et domaines permis.
    Whitelist,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Filtering {
    pub enabled: bool,
    pub mode: Mode,
    /// Catégories bloquées en mode liste noire.
    pub blacklist: Vec<String>,
    /// Catégories permises en mode liste blanche.
    pub whitelist: Vec<String>,
    /// Domaines toujours bloqués (et leurs sous-domaines).
    pub blocked_domains: Vec<String>,
    /// Domaines toujours permis (et leurs sous-domaines).
    pub allowed_domains: Vec<String>,
    /// En liste blanche, rejeter aussi toute adresse IP que le résolveur n'a pas
    /// donnée pour un site permis (accès direct par adresse).
    pub strict_whitelist: bool,
    /// Adresses et réseaux toujours joignables, même dans une catégorie bloquée ou en
    /// liste blanche stricte (serveur ou imprimante de la maison) : « 192.168.1.20 »,
    /// « 192.168.1.0/24 », « 2001:db8::/32 ».
    pub allowed_addresses: Vec<String>,
    /// Adresses et réseaux bloqués pour tous les comptes, privilégiés et root compris.
    /// Ils l'emportent sur `allowed_addresses`.
    pub blocked_addresses: Vec<String>,
}

impl Default for Filtering {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: Mode::Blacklist,
            blacklist: DEFAULT_BLACKLIST.iter().map(|s| s.to_string()).collect(),
            whitelist: Vec::new(),
            blocked_domains: Vec::new(),
            allowed_domains: Vec::new(),
            strict_whitelist: false,
            allowed_addresses: Vec::new(),
            blocked_addresses: Vec::new(),
        }
    }
}

/// Recherche sécurisée forcée, moteur par moteur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SafeSearch {
    pub google: bool,
    pub youtube: bool,
    pub bing: bool,
    pub duckduckgo: bool,
    pub qwant: bool,
    pub brave: bool,
    pub ecosia: bool,
    pub lilo: bool,
}

impl Default for SafeSearch {
    fn default() -> Self {
        Self {
            google: true,
            youtube: true,
            bing: true,
            duckduckgo: true,
            qwant: true,
            brave: true,
            ecosia: true,
            lilo: true,
        }
    }
}

/// Horaires et temps maximum, appliqués aux comptes qui ont `time_limits = true`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TimeLimits {
    pub enabled: bool,
    /// Adresses et réseaux dont les connexions ne comptent pas dans le temps web, et
    /// qui restent joignables quand il est épuisé. Par défaut, les réseaux locaux.
    pub uncounted_addresses: Vec<String>,
}

/// Réseaux privés et adresses de lien local.
pub const LOCAL_NETWORKS: [&str; 5] = [
    "10.0.0.0/8",
    "172.16.0.0/12",
    "192.168.0.0/16",
    "fc00::/7",
    "fe80::/10",
];

impl Default for TimeLimits {
    fn default() -> Self {
        Self {
            enabled: false,
            uncounted_addresses: LOCAL_NETWORKS.map(str::to_owned).to_vec(),
        }
    }
}

/// Ancienne section `[privileged]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct OldPrivileged {
    enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Updates {
    /// Mise à jour automatique des listes.
    pub auto: bool,
    /// Intervalle entre deux mises à jour, en jours (1 à 30).
    pub interval_days: u8,
}

impl Default for Updates {
    fn default() -> Self {
        Self {
            auto: true,
            interval_days: 7,
        }
    }
}

/// Résolveur filtrant (dnscrypt-proxy).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Dns {
    /// Serveurs DNS chiffrés utilisés, par leur nom dans la liste publique de
    /// dnscrypt-proxy (https://dnscrypt.info/public-servers).
    pub servers: Vec<String>,
    /// Journal des requêtes, des noms inexistants et des noms bloqués
    /// (/var/log/kidwarden-dnscrypt).
    pub log: bool,
}

/// Serveurs de CTparental : ceux de Google et de Cloudflare.
pub const DEFAULT_DNS_SERVERS: &[&str] = &["google", "cloudflare"];

impl Default for Dns {
    fn default() -> Self {
        Self {
            servers: DEFAULT_DNS_SERVERS.iter().map(|s| s.to_string()).collect(),
            log: false,
        }
    }
}

/// Politiques des navigateurs (Firefox, Chromium et ses dérivés), posées quand le
/// filtrage est activé.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Browsers {
    /// Interdit le DNS sur HTTPS des navigateurs, qui contournerait le résolveur
    /// filtrant.
    pub block_doh: bool,
}

impl Default for Browsers {
    fn default() -> Self {
        Self { block_doh: true }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct User {
    /// Compte non filtré. Absent : selon ses droits, un administrateur ne l'est pas.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub privileged: Option<bool>,
    /// Horaires et temps maximum appliqués à ce compte.
    pub time_limits: bool,
    pub schedule: Week,
}

/// Un problème trouvé dans la configuration : où, et quoi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issue {
    pub path: String,
    pub message: Text,
}

impl std::fmt::Display for Issue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} : {}", self.path, self.message)
    }
}

/// Ce que la validation connaît du système.
#[derive(Debug, Clone, Default)]
pub struct Context {
    /// Catégories de liste noire disponibles.
    pub blacklist: BTreeSet<String>,
    /// Catégories de liste blanche disponibles.
    pub whitelist: BTreeSet<String>,
    /// Comptes du système ; `None` : non vérifié.
    pub users: Option<BTreeSet<String>>,
    /// Vérifier que les catégories existent ; sinon, seulement que leur nom est
    /// bien formé (fichier modifié à la main : une catégorie inconnue est ignorée).
    pub check_categories: bool,
}

impl Context {
    /// Catégories du catalogue intégré.
    pub fn from_catalog() -> Self {
        let mut ctx = Self {
            check_categories: true,
            ..Self::default()
        };
        for k in CATALOG {
            if k.whitelist {
                ctx.whitelist.insert(k.name.to_string());
            } else {
                ctx.blacklist.insert(k.name.to_string());
            }
        }
        ctx
    }

    /// Ajoute une catégorie des listes téléchargées.
    pub fn add_category(&mut self, name: &str, blacklist: bool, whitelist: bool) {
        if blacklist {
            self.blacklist.insert(name.to_owned());
        }
        if whitelist {
            self.whitelist.insert(name.to_owned());
        }
    }
}

impl Config {
    /// Lit un fichier TOML.
    pub fn from_toml(text: &str) -> Result<Self, String> {
        Self::from_toml_or_old(text).map(|(config, _)| config)
    }

    /// Comme `from_toml` ; dit aussi si le fichier a l'ancienne section `[privileged]`.
    /// Ces versions écrivaient `privileged = false` pour tout compte réglé, et `true`
    /// était sans effet quand la section était désactivée : seul un `true` qui avait
    /// un effet est un choix à garder.
    pub fn from_toml_or_old(text: &str) -> Result<(Self, bool), String> {
        let mut config: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        let Some(old) = config.old_privileged.take() else {
            return Ok((config, false));
        };
        for user in config.users.values_mut() {
            user.privileged = user.privileged.filter(|p| *p && old.enabled);
        }
        Ok((config, true))
    }

    /// Ce compte échappe-t-il au filtrage ? Le réglage du compte l'emporte ; sans
    /// réglage, un administrateur est privilégié tant qu'il a ses droits.
    pub fn is_privileged(&self, user: &SystemUser) -> bool {
        self.users
            .get(&user.name)
            .and_then(|u| u.privileged)
            .unwrap_or(user.admin)
    }

    pub fn to_toml(&self) -> String {
        let body = toml::to_string_pretty(self).expect("configuration sérialisable");
        format!("{}\n\n{body}", texts::config_header())
    }

    /// Met les listes en forme : catégories renommées, domaines en minuscules, sans
    /// doublons, triés.
    pub fn normalize(&mut self) {
        let f = &mut self.filtering;
        for list in [&mut f.blacklist, &mut f.whitelist] {
            for c in list.iter_mut() {
                *c = c.trim().to_owned();
                if let Some((_, new)) = RENAMED.iter().find(|(old, _)| c == old) {
                    *c = (*new).to_owned();
                }
            }
            list.retain(|c| !c.is_empty());
            list.sort();
            list.dedup();
        }
        for list in [&mut f.blocked_domains, &mut f.allowed_domains] {
            for d in list.iter_mut() {
                *d = d.trim().trim_end_matches('.').to_ascii_lowercase();
            }
            list.retain(|d| !d.is_empty());
            list.sort();
            list.dedup();
        }
        for list in [
            &mut f.allowed_addresses,
            &mut f.blocked_addresses,
            &mut self.time_limits.uncounted_addresses,
        ] {
            for a in list.iter_mut() {
                *a = a.trim().to_ascii_lowercase();
            }
            list.retain(|a| !a.is_empty());
            list.sort();
            list.dedup();
        }
        let servers = &mut self.dns.servers;
        for s in servers.iter_mut() {
            *s = s.trim().to_owned();
        }
        servers.retain(|s| !s.is_empty());
        // l'ordre est gardé : sans doublons seulement
        let mut seen = BTreeSet::new();
        servers.retain(|s| seen.insert(s.clone()));
    }

    /// Problèmes de la configuration ; vide si elle est valable.
    pub fn validate(&self, ctx: &Context) -> Vec<Issue> {
        let mut out = Vec::new();
        let mut issue = |path: String, message: Text| out.push(Issue { path, message });

        if self.version != CONFIG_VERSION {
            issue(
                "version".into(),
                texts::version_unsupported(self.version, CONFIG_VERSION),
            );
        }
        let f = &self.filtering;
        for (key, list, known) in [
            ("blacklist", &f.blacklist, &ctx.blacklist),
            ("whitelist", &f.whitelist, &ctx.whitelist),
        ] {
            for c in list {
                if !is_valid_category(c) {
                    issue(format!("filtering.{key}"), texts::bad_category(c));
                } else if ctx.check_categories && !known.contains(c) {
                    issue(format!("filtering.{key}"), texts::unknown_category(c));
                }
            }
        }
        for (key, list) in [
            ("blocked_domains", &f.blocked_domains),
            ("allowed_domains", &f.allowed_domains),
        ] {
            for d in list {
                if !is_valid_domain(d) {
                    issue(format!("filtering.{key}"), texts::bad_domain(d));
                }
            }
        }
        for a in f.allowed_addresses.iter().filter(|a| !is_valid_address(a)) {
            issue("filtering.allowed_addresses".into(), texts::bad_address(a));
        }
        // la boucle locale ne peut pas être bloquée : la refuser plutôt que l'ignorer
        let network = |a: &str| {
            parse_v4(a)
                .map(|(n, l)| (IpAddr::V4(n), l))
                .or_else(|| parse_v6(a).map(|(n, l)| (IpAddr::V6(n), l)))
        };
        let allowed: BTreeSet<_> = f
            .allowed_addresses
            .iter()
            .filter_map(|a| network(a))
            .collect();
        for a in &f.blocked_addresses {
            match network(a) {
                None => issue("filtering.blocked_addresses".into(), texts::bad_address(a)),
                Some(n) if allowed.contains(&n) => {
                    issue("filtering".into(), texts::blocked_and_allowed(a));
                }
                Some(_) => {}
            }
        }
        let uncounted = &self.time_limits.uncounted_addresses;
        for a in uncounted.iter().filter(|a| !is_valid_address(a)) {
            issue(
                "time_limits.uncounted_addresses".into(),
                texts::bad_address(a),
            );
        }
        let allowed: BTreeSet<_> = f.allowed_domains.iter().collect();
        for d in f.blocked_domains.iter().filter(|d| allowed.contains(d)) {
            issue("filtering".into(), texts::blocked_and_allowed(d));
        }
        if !(1..=30).contains(&self.updates.interval_days) {
            issue(
                "updates.interval_days".into(),
                texts::interval_days(self.updates.interval_days.into()),
            );
        }
        let servers = &self.dns.servers;
        if servers.is_empty() {
            issue("dns.servers".into(), texts::no_dns_server());
        } else if servers.len() > MAX_DNS_SERVERS {
            issue(
                "dns.servers".into(),
                texts::too_many_dns_servers(MAX_DNS_SERVERS),
            );
        }
        for s in servers.iter().filter(|s| !is_valid_dns_server(s)) {
            issue("dns.servers".into(), texts::bad_dns_server(s));
        }
        for (name, user) in &self.users {
            let path = format!("users.{name}");
            if !is_valid_username(name) {
                issue(path.clone(), texts::bad_username());
            } else if let Some(users) = &ctx.users {
                if !users.contains(name) {
                    issue(path.clone(), texts::no_such_user());
                }
            }
            for (key, day) in DAY_KEYS.iter().zip(user.schedule.days()) {
                for m in day.check() {
                    issue(format!("{path}.schedule.{key}"), m);
                }
            }
        }
        out
    }
}

/// Réseau IPv4, bits d'hôte à zéro. `None` : illisible, ou touche la boucle locale.
pub fn parse_v4(s: &str) -> Option<(Ipv4Addr, u8)> {
    let (a, len) = s.split_once('/').unwrap_or((s, "32"));
    let len: u8 = len.parse().ok().filter(|l| (1..=32).contains(l))?;
    let mask = u32::MAX.checked_shl(32 - u32::from(len)).unwrap_or(0);
    let net = Ipv4Addr::from(u32::from(a.parse::<Ipv4Addr>().ok()?) & mask);
    // jamais la boucle locale (le résolveur y écoute) : ni dedans, ni par-dessus
    let lo = 0x7f00_0000;
    let touches_lo = u32::from(net) >> 24 == 127 || lo & mask == u32::from(net);
    (!touches_lo && !net.is_unspecified()).then_some((net, len))
}

/// Comme `parse_v4`, en IPv6.
pub fn parse_v6(s: &str) -> Option<(Ipv6Addr, u8)> {
    let (a, len) = s.split_once('/').unwrap_or((s, "128"));
    let len: u8 = len.parse().ok().filter(|l| (1..=128).contains(l))?;
    let mask = u128::MAX.checked_shl(128 - u32::from(len)).unwrap_or(0);
    let net = Ipv6Addr::from(u128::from(a.parse::<Ipv6Addr>().ok()?) & mask);
    let lo = Ipv6Addr::LOCALHOST;
    let covers_lo = u128::from(lo) & mask == u128::from(net);
    (!covers_lo && !net.is_unspecified()).then_some((net, len))
}

/// Une adresse IP, seule ou avec la longueur d'un réseau (« 10.0.0.0/8 »).
pub fn is_valid_address(s: &str) -> bool {
    let (addr, len) = match s.split_once('/') {
        Some((a, l)) => (a, Some(l)),
        None => (s, None),
    };
    let Ok(addr) = addr.parse::<IpAddr>() else {
        return false;
    };
    let max: u8 = if addr.is_ipv4() { 32 } else { 128 };
    !addr.is_unspecified()
        && len.is_none_or(|l| l.parse::<u8>().is_ok_and(|l| (1..=max).contains(&l)))
}

/// Nom de domaine : étiquettes de lettres, chiffres et tirets, au moins un point.
pub fn is_valid_domain(d: &str) -> bool {
    d.len() <= 253
        && d.contains('.')
        && d.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        })
}

/// Serveurs DNS au plus.
pub const MAX_DNS_SERVERS: usize = 16;

/// Nom de serveur de la liste de dnscrypt-proxy (« cloudflare », « quad9-doh-ip4-port443-filter-pri »…).
pub fn is_valid_dns_server(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 64
        && n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

/// Nom de catégorie : lettres, chiffres, « _ », « - » et « . ».
pub fn is_valid_category(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 64
        && !n.starts_with('.')
        && n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

/// Nom de connexion POSIX raisonnable.
pub fn is_valid_username(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 32
        && !n.starts_with('-')
        && n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schedule::{DayLimits, Range};

    #[test]
    fn adresses_permises() {
        for ok in ["192.168.1.20", "192.168.1.0/24", "2001:db8::/32", "fe80::1"] {
            assert!(is_valid_address(ok), "{ok}");
        }
        for bad in [
            "",
            "x",
            "1.2.3",
            "1.2.3.4/0",
            "1.2.3.4/33",
            "0.0.0.0",
            "::/0",
            "::1/129",
            "1.2.3.4/",
        ] {
            assert!(!is_valid_address(bad), "{bad}");
        }
        let mut c = Config::default();
        c.filtering.allowed_addresses = vec![" 2001:DB8::1 ".into(), "".into(), "non".into()];
        c.normalize();
        assert_eq!(c.filtering.allowed_addresses, ["2001:db8::1", "non"]);
        let issues = c.validate(&Context::default());
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].path, "filtering.allowed_addresses");
    }

    #[test]
    fn adresses_bloquees() {
        let mut c = Config::default();
        c.filtering.allowed_addresses = vec!["192.168.1.0/24".into()];
        // un appareil d'un réseau permis peut être bloqué
        c.filtering.blocked_addresses = vec![" 192.168.1.5 ".into(), "2001:DB8::/32".into()];
        c.normalize();
        assert_eq!(
            c.filtering.blocked_addresses,
            ["192.168.1.5", "2001:db8::/32"]
        );
        assert!(c.validate(&Context::default()).is_empty());
        // le même réseau, écrit autrement ; la boucle locale ; une adresse illisible
        c.filtering.blocked_addresses = vec![
            "192.168.1.7/24".into(),
            "127.0.0.10".into(),
            "::1".into(),
            "x".into(),
        ];
        let issues = c.validate(&Context::default());
        let paths: Vec<_> = issues.iter().map(|i| i.path.as_str()).collect();
        let bad = "filtering.blocked_addresses";
        assert_eq!(paths, ["filtering", bad, bad, bad]);
    }

    #[test]
    fn adresses_non_decomptees() {
        // réglage absent : réseaux locaux ; vide : tout compte
        let c = Config::from_toml("[time_limits]\nenabled = true\n").unwrap();
        assert_eq!(c.time_limits.uncounted_addresses, LOCAL_NETWORKS);
        let mut n = c.clone();
        n.normalize();
        assert_eq!(n.time_limits, c.time_limits);
        let mut c = Config::from_toml("[time_limits]\nuncounted_addresses = []\n").unwrap();
        assert!(c.time_limits.uncounted_addresses.is_empty());
        c.time_limits.uncounted_addresses = vec!["x".into()];
        let issues = c.validate(&Context::default());
        assert_eq!(issues[0].path, "time_limits.uncounted_addresses");
    }

    #[test]
    fn serveurs_dns() {
        let mut c = Config::from_toml(
            "[dns]\nservers = [' quad9-dnscrypt-ip4-filter-pri ', 'cloudflare', 'cloudflare']\n",
        )
        .unwrap();
        c.normalize();
        assert_eq!(
            c.dns.servers,
            ["quad9-dnscrypt-ip4-filter-pri", "cloudflare"]
        );
        assert!(c.validate(&Context::from_catalog()).is_empty());
        c.dns.servers = vec!["a'b".into()];
        assert_eq!(c.validate(&Context::from_catalog())[0].path, "dns.servers");
        c.dns.servers.clear();
        assert_eq!(c.validate(&Context::from_catalog()).len(), 1);
    }

    #[test]
    fn configuration_par_defaut_valable_et_relue() {
        let c = Config::default();
        assert!(c.validate(&Context::from_catalog()).is_empty());
        let text = c.to_toml();
        assert_eq!(Config::from_toml(&text).unwrap(), c);
        assert_eq!(Config::from_toml("").unwrap(), c);
    }

    #[test]
    fn horaires_relus() {
        let mut c = Config::default();
        c.time_limits.enabled = true;
        c.users.insert(
            "enfant".into(),
            User {
                time_limits: true,
                schedule: Week {
                    monday: DayLimits {
                        minutes: Some(120),
                        web_minutes: None,
                        hours: vec![Range::parse("08:00-12:00").unwrap()],
                    },
                    ..Week::default()
                },
                ..User::default()
            },
        );
        let text = c.to_toml();
        assert!(text.contains("[users.enfant.schedule.monday]"), "{text}");
        assert!(text.contains("\"08:00-12:00\""), "{text}");
        assert_eq!(Config::from_toml(&text).unwrap(), c);
    }

    #[test]
    fn comptes_privilegies() {
        let user = |name: &str, admin| SystemUser {
            name: name.into(),
            uid: 1000,
            admin,
        };
        let c = Config::from_toml(
            "[users.exempte]\nprivileged = true\n[users.filtre]\nprivileged = false\n\
             [users.regle]\ntime_limits = true\n",
        )
        .unwrap();
        for admin in [true, false] {
            // sans choix, selon les droits du moment ; sinon, le choix
            assert_eq!(c.is_privileged(&user("inconnu", admin)), admin);
            assert_eq!(c.is_privileged(&user("regle", admin)), admin);
            assert!(c.is_privileged(&user("exempte", admin)));
            assert!(!c.is_privileged(&user("filtre", admin)));
        }
        let text = c.to_toml();
        assert_eq!(text.matches("privileged").count(), 2, "{text}");
        assert_eq!(Config::from_toml(&text).unwrap(), c);
    }

    #[test]
    fn ancienne_section_privileged() {
        let read = |enabled| {
            Config::from_toml_or_old(&format!(
                "[privileged]\nenabled = {enabled}\n[users.a]\nprivileged = true\n\
                 [users.b]\nprivileged = false\n"
            ))
            .unwrap()
        };
        let (on, old) = read(true);
        assert!(old);
        assert_eq!(on.users["a"].privileged, Some(true));
        assert_eq!(on.users["b"].privileged, None);
        let (off, old) = read(false);
        assert!(old);
        assert_eq!(off.users["a"].privileged, None);
        assert!(!off.to_toml().contains("privileged"));
        assert!(!Config::from_toml_or_old("").unwrap().1);
        assert!(Config::from_toml("[privileged]\nautre = 1").is_err());
    }

    #[test]
    fn categories_renommees() {
        let mut c = Config::from_toml(
            "[filtering]\nblacklist = ['ctparental', 'adult', 'kidwarden_pub']\n\
             whitelist = ['wctparental']\n",
        )
        .unwrap();
        c.normalize();
        assert_eq!(c.filtering.blacklist, ["adult", "kidwarden_pub"]);
        assert_eq!(c.filtering.whitelist, ["kidwarden_systeme"]);
        assert!(c.validate(&Context::from_catalog()).is_empty());
    }

    #[test]
    fn erreurs_de_lecture() {
        assert!(Config::from_toml("[filtering]\nmode = \"grey\"").is_err());
        assert!(Config::from_toml("inconnu = 1").is_err());
        let e =
            Config::from_toml("[users.a.schedule.monday]\nhours = [\"9:00-10:00\"]").unwrap_err();
        assert!(e.contains("HH:MM-HH:MM"), "{e}");
    }

    #[test]
    fn validation() {
        let mut c = Config::default();
        c.filtering.blacklist.push("inexistante".into());
        c.filtering.blocked_domains = vec!["Exemple.COM.".into(), "pas un domaine".into()];
        c.filtering.allowed_domains = vec!["exemple.com".into()];
        c.updates.interval_days = 0;
        c.users.insert("fantome".into(), User::default());
        c.normalize();
        assert_eq!(
            c.filtering.blocked_domains,
            ["exemple.com", "pas un domaine"]
        );
        let mut ctx = Context::from_catalog();
        ctx.users = Some(["enfant".to_string()].into());
        let issues = c.validate(&ctx);
        let paths: Vec<_> = issues.iter().map(|i| i.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "filtering.blacklist",
                "filtering.blocked_domains",
                "filtering",
                "updates.interval_days",
                "users.fantome"
            ],
            "{issues:?}"
        );
    }

    #[test]
    fn domaines() {
        assert!(is_valid_domain("exemple.com"));
        assert!(is_valid_domain("a-b.c_d.fr"));
        for bad in ["exemple", "-a.com", "a..com", "a b.com", "é.fr", "A.com"] {
            assert!(!is_valid_domain(bad), "{bad}");
        }
    }

    #[test]
    fn catalogue_coherent() {
        let ctx = Context::from_catalog();
        for c in DEFAULT_BLACKLIST {
            assert!(ctx.blacklist.contains(*c), "{c} absente du catalogue");
        }
    }
}
