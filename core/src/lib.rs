//! KidWarden : ce que partagent le démon `kidwardend`, `kidwardenctl` et l'interface.

pub mod catalog;
pub mod config;
pub mod i18n;
pub mod lists;
pub mod protocol;
pub mod schedule;
pub mod texts;
pub mod users;

/// Fichier de configuration du démon.
pub const DEFAULT_CONFIG: &str = "/etc/kidwarden/kidwarden.toml";
/// Dossier des listes de filtrage téléchargées.
pub const DEFAULT_LISTS_DIR: &str = "/var/lib/kidwarden/lists";
/// Socket du démon.
pub const DEFAULT_SOCKET: &str = "/run/kidwarden/kidwardend.sock";
/// Action polkit qui autorise à lire et modifier la configuration.
pub const POLKIT_ACTION: &str = "org.kidwarden.manage";
