//! Protocole entre kidwardend et ses clients (interface Tauri, kidwardenctl).
//!
//! Une connexion au socket Unix porte une suite de requêtes : une ligne JSON par
//! requête, une ligne JSON par réponse, dans l'ordre. La connexion reste ouverte.
//!
//! Le démon identifie le client par le socket (uid et pid du processus). Les
//! opérations marquées « autorisation » demandent, une fois par connexion, un
//! `Authenticate` : le démon interroge polkit, qui fait taper le mot de passe d'un
//! administrateur. root est autorisé d'office.
//!
//! Les messages ([`Text`]) sont envoyés dans toutes les langues : le client
//! affiche la sienne.

use crate::config::{Config, Issue, Profile};
use crate::i18n::Text;
use crate::lists::ListsStatus;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Version du protocole ; le client la compare à celle annoncée par `Hello`.
pub const PROTOCOL_VERSION: u32 = 4;
/// Taille maximale d'une ligne (requête ou réponse).
pub const MAX_LINE: usize = 4 << 20;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    /// Présentation : versions, et si la connexion est déjà autorisée.
    Hello,
    /// Demande l'autorisation polkit pour cette connexion.
    Authenticate,
    /// État du démon et du filtrage. Sans autorisation, les horaires sont limités au
    /// compte qui demande.
    Status,
    /// Catégories connues, avec leur description, et profils fournis.
    Catalog,
    /// Comptes de la machine (autorisation).
    ListUsers,
    /// Configuration en cours (autorisation).
    GetConfig,
    /// Vérifie une configuration sans l'enregistrer (autorisation).
    CheckConfig { config: Config },
    /// Lance la mise à jour des listes de filtrage (autorisation).
    UpdateLists,
    /// Remplace la configuration (autorisation). `revision` est celle qu'on a lue :
    /// si la configuration a changé entre-temps, la réponse est un conflit.
    SetConfig { config: Config, revision: u64 },
}

impl Request {
    pub fn needs_authorization(&self) -> bool {
        matches!(
            self,
            Self::ListUsers
                | Self::GetConfig
                | Self::CheckConfig { .. }
                | Self::SetConfig { .. }
                | Self::UpdateLists
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
// une réponse par requête, sérialisée aussitôt : la taille de l'énumération est sans effet
#[allow(clippy::large_enum_variant)]
pub enum Response {
    Hello {
        protocol: u32,
        daemon_version: String,
        uid: u32,
        authorized: bool,
    },
    Authorized,
    Status(Status),
    Catalog {
        categories: Vec<Category>,
        /// Profils fournis, tels qu'à l'installation.
        profiles: BTreeMap<String, Profile>,
    },
    Users {
        users: Vec<SystemUser>,
    },
    Config {
        config: Config,
        revision: u64,
    },
    Valid,
    Saved {
        revision: u64,
    },
    Lists(ListsStatus),
    Invalid {
        issues: Vec<Issue>,
    },
    Error {
        code: ErrorCode,
        message: Text,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// L'opération demande un `Authenticate` préalable.
    AuthRequired,
    /// polkit a refusé (mot de passe faux, fenêtre fermée, compte non administrateur).
    NotAuthorized,
    /// La configuration a changé depuis la lecture : relire puis recommencer.
    Conflict,
    BadRequest,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub daemon_version: String,
    pub config_path: String,
    pub revision: u64,
    pub filtering_enabled: bool,
    pub time_limits_enabled: bool,
    /// Le fichier de configuration a été modifié à la main et n'est pas valable :
    /// le démon garde la version précédente.
    pub config_error: Option<Text>,
    pub uptime_secs: u64,
    pub lists: ListsStatus,
    pub dns: DnsStatus,
    pub firewall: FirewallStatus,
    pub hours: HoursStatus,
    #[serde(default)]
    pub browsers: BrowsersStatus,
    #[serde(default)]
    pub safesearch: SafeSearchStatus,
}

/// Serveur de redirection de la recherche sécurisée (Brave Search, Qwant, Lilo).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafeSearchStatus {
    /// Au moins un de ces moteurs est à rediriger (filtrage activé).
    pub wanted: bool,
    /// Le serveur écoute.
    pub running: bool,
    /// Moteurs redirigés : brave, qwant, lilo.
    pub engines: Vec<String>,
    /// Adresses d'écoute.
    pub listen: Vec<String>,
    pub last_error: Option<Text>,
}

/// Navigateurs : autorité de certification locale et politiques.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowsersStatus {
    /// Le démon gère les navigateurs (faux pendant les tests).
    pub managed: bool,
    /// Politiques et autorité en place : filtrage activé.
    pub wanted: bool,
    /// Empreinte SHA-256 de l'autorité de certification locale.
    pub ca_fingerprint: Option<String>,
    /// L'autorité est dans le magasin de certificats du système.
    pub ca_trusted: bool,
    /// DNS sur HTTPS interdit par les politiques.
    pub doh_blocked: bool,
    /// Fichiers de politiques en place.
    pub policies: Vec<String>,
    /// Date de la dernière application (secondes depuis 1970).
    pub applied: Option<u64>,
    pub last_error: Option<Text>,
    /// Navigateurs que les politiques du système n'atteignent pas.
    #[serde(default)]
    pub warnings: Vec<Text>,
}

/// Horaires et temps maximum, compte par compte.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoursStatus {
    /// Horaires activés et appliqués par le démon.
    pub enabled: bool,
    /// Comptes qui ont des horaires (`time_limits = true`), hors administrateurs. Une
    /// connexion non autorisée n'y voit que son propre compte.
    pub users: Vec<UserTime>,
    pub last_error: Option<Text>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserTime {
    pub name: String,
    #[serde(default)]
    pub uid: u32,
    /// Une session est ouverte.
    pub session: bool,
    /// Le compte peut être utilisé en ce moment.
    pub allowed: bool,
    /// Temps de session utilisé aujourd'hui et maximum, en minutes.
    pub minutes: u16,
    pub max_minutes: Option<u16>,
    /// Temps de navigation utilisé aujourd'hui et maximum, en minutes.
    pub web_minutes: u16,
    pub max_web_minutes: Option<u16>,
    /// Minutes avant la fermeture de la session (plage ou temps du jour).
    pub remaining: Option<u16>,
    /// Compte verrouillé par le démon.
    pub locked: bool,
    /// Navigation coupée (temps web épuisé).
    pub web_blocked: bool,
}

/// État du pare-feu (table nftables `inet kidwarden`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirewallStatus {
    /// Le démon gère le pare-feu (faux pendant les tests).
    pub managed: bool,
    /// La table est en place.
    pub active: bool,
    /// Comptes filtrés : DNS renvoyé au résolveur, adresses des listes rejetées.
    pub filtered_users: Vec<String>,
    /// Adresses et réseaux rejetés pour ces comptes.
    pub blocked_ipv4: u64,
    pub blocked_ipv6: u64,
    /// Liste blanche stricte : seules les adresses des sites permis sont joignables.
    #[serde(default)]
    pub strict: bool,
    /// Date du dernier chargement des règles (secondes depuis 1970).
    pub applied: Option<u64>,
    pub last_error: Option<Text>,
    /// Ce qui permet de contourner le filtrage sur cette machine.
    #[serde(default)]
    pub warnings: Vec<Text>,
}

/// État du résolveur filtrant (dnscrypt-proxy, service kidwarden-dnscrypt).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DnsStatus {
    /// Le résolveur doit tourner : filtrage activé et listes prêtes.
    pub wanted: bool,
    /// Pourquoi il ne tourne pas, quand `wanted` est faux.
    pub reason: Option<Text>,
    /// État du service selon systemd (active, inactive, failed…) ; `None` : le
    /// démon ne pilote pas le service (tests).
    pub service: Option<String>,
    /// Le résolveur a répondu à la dernière vérification.
    pub responding: bool,
    /// Adresses d'écoute.
    pub listen: Vec<String>,
    /// Date de la dernière préparation des fichiers (secondes depuis 1970).
    pub applied: Option<u64>,
    /// Règles de blocage et d'autorisation en service.
    pub blocked: u64,
    pub allowed: u64,
    /// Catégories choisies mais absentes des listes téléchargées.
    #[serde(default)]
    pub missing: Vec<String>,
    pub last_error: Option<Text>,
    /// Détail par profil en usage : un résolveur chacun, en route seulement quand un de
    /// ses comptes a une session (le dernier utilisé reste prêt).
    #[serde(default)]
    pub profiles: Vec<ResolverStatus>,
}

/// Le résolveur d'un profil.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolverStatus {
    pub profile: String,
    /// Il doit tourner.
    pub wanted: bool,
    pub responding: bool,
    pub blocked: u64,
    pub allowed: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Category {
    pub name: String,
    pub description: Text,
    /// Proposée en mode liste noire.
    pub blacklist: bool,
    /// Proposée en mode liste blanche.
    pub whitelist: bool,
    /// Cochée par « Sélection par défaut ».
    pub default_selected: bool,
    /// Présente dans les listes téléchargées.
    pub available: bool,
    /// Nombre d'entrées (domaines et adresses) dans les listes téléchargées.
    pub entries: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemUser {
    pub name: String,
    pub uid: u32,
    /// Administrateur (wheel, sudo, admin) : privilégié par défaut, jamais limité.
    pub admin: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_json() {
        let r: Request = serde_json::from_str(r#"{"op":"hello"}"#).unwrap();
        assert_eq!(r, Request::Hello);
        let s = serde_json::to_string(&Response::Error {
            code: ErrorCode::AuthRequired,
            message: Text::raw("x"),
        })
        .unwrap();
        assert_eq!(
            s,
            r#"{"type":"error","code":"auth_required","message":{"fr":"x","en":"x","es":"x","it":"x"}}"#
        );
        let set = Request::SetConfig {
            config: Config::default(),
            revision: 3,
        };
        let back: Request = serde_json::from_str(&serde_json::to_string(&set).unwrap()).unwrap();
        assert_eq!(back, set);
        assert!(set.needs_authorization());
        assert!(!Request::Status.needs_authorization());
    }
}
