//! Messages de la validation de la configuration et des horaires.

use crate::texts;

texts! {
    pub fn version_unsupported(found: u32, expected: u32) {
        fr: "version {found} non prise en charge (attendu {expected})",
        en: "version {found} is not supported (expected {expected})",
        es: "versión {found} no compatible (se esperaba {expected})",
        it: "versione {found} non supportata (attesa {expected})",
    }
    pub fn bad_category(name: &str) {
        fr: "nom de catégorie invalide « {name} »",
        en: "invalid category name “{name}”",
        es: "nombre de categoría no válido «{name}»",
        it: "nome di categoria non valido «{name}»",
    }
    pub fn unknown_category(name: &str) {
        fr: "catégorie inconnue « {name} »",
        en: "unknown category “{name}”",
        es: "categoría desconocida «{name}»",
        it: "categoria sconosciuta «{name}»",
    }
    pub fn too_many_profiles(max: usize) {
        fr: "{max} profils au plus",
        en: "{max} profiles at most",
        es: "{max} perfiles como máximo",
        it: "{max} profili al massimo",
    }
    pub fn no_such_profile(name: &str) {
        fr: "le profil « {name} » n'existe pas",
        en: "profile “{name}” does not exist",
        es: "el perfil «{name}» no existe",
        it: "il profilo «{name}» non esiste",
    }
    pub fn bad_profile_id() {
        fr: "identifiant de profil invalide : lettres minuscules, chiffres et _",
        en: "invalid profile identifier: lower-case letters, digits and _",
        es: "identificador de perfil no válido: letras minúsculas, cifras y _",
        it: "identificatore di profilo non valido: lettere minuscole, cifre e _",
    }
    pub fn bad_profile_name(max: usize) {
        fr: "nom de profil : {max} caractères au plus",
        en: "profile name: {max} characters at most",
        es: "nombre de perfil: {max} caracteres como máximo",
        it: "nome del profilo: {max} caratteri al massimo",
    }
    pub fn bad_domain(name: &str) {
        fr: "nom de domaine invalide « {name} »",
        en: "invalid domain name “{name}”",
        es: "nombre de dominio no válido «{name}»",
        it: "nome di dominio non valido «{name}»",
    }
    pub fn bad_address(name: &str) {
        fr: "adresse ou réseau invalide « {name} »",
        en: "invalid address or network “{name}”",
        es: "dirección o red no válida «{name}»",
        it: "indirizzo o rete non valida «{name}»",
    }
    pub fn blocked_and_allowed(name: &str) {
        fr: "« {name} » est à la fois bloqué et permis",
        en: "“{name}” is both blocked and allowed",
        es: "«{name}» está a la vez bloqueado y permitido",
        it: "«{name}» è sia bloccato sia consentito",
    }
    pub fn interval_days(days: u32) {
        fr: "{days} jours : choisir entre 1 et 30",
        en: "{days} days: choose between 1 and 30",
        es: "{days} días: elija entre 1 y 30",
        it: "{days} giorni: scegliere tra 1 e 30",
    }
    pub fn no_dns_server() {
        fr: "au moins un serveur DNS",
        en: "at least one DNS server is needed",
        es: "se necesita al menos un servidor DNS",
        it: "serve almeno un server DNS",
    }
    pub fn too_many_dns_servers(max: usize) {
        fr: "{max} serveurs au plus",
        en: "{max} servers at most",
        es: "{max} servidores como máximo",
        it: "{max} server al massimo",
    }
    pub fn bad_dns_server(name: &str) {
        fr: "nom de serveur invalide « {name} »",
        en: "invalid server name “{name}”",
        es: "nombre de servidor no válido «{name}»",
        it: "nome di server non valido «{name}»",
    }
    pub fn bad_username() {
        fr: "nom de compte invalide",
        en: "invalid account name",
        es: "nombre de cuenta no válido",
        it: "nome di account non valido",
    }
    pub fn no_such_user() {
        fr: "ce compte n'existe pas sur la machine",
        en: "this account does not exist on this computer",
        es: "esta cuenta no existe en el equipo",
        it: "questo account non esiste sul computer",
    }
    pub fn bad_range(range: &str) {
        fr: "plage horaire « {range} » invalide : attendu HH:MM-HH:MM, le début avant la fin",
        en: "invalid time range “{range}”: expected HH:MM-HH:MM, start before end",
        es: "franja horaria «{range}» no válida: se esperaba HH:MM-HH:MM, el inicio antes del final",
        it: "fascia oraria «{range}» non valida: atteso HH:MM-HH:MM, l'inizio prima della fine",
    }
    pub fn minutes_out_of_range(name: &str, value: u16, max: u16) {
        fr: "{name} : {value} hors de 1 à {max}",
        en: "{name}: {value} is not between 1 and {max}",
        es: "{name}: {value} fuera de 1 a {max}",
        it: "{name}: {value} non è tra 1 e {max}",
    }
    pub fn web_over_session(web: u16, session: u16) {
        fr: "le temps web ({web} min) dépasse le temps de session ({session} min)",
        en: "web time ({web} min) exceeds session time ({session} min)",
        es: "el tiempo web ({web} min) supera el tiempo de sesión ({session} min)",
        it: "il tempo web ({web} min) supera il tempo di sessione ({session} min)",
    }
    pub fn too_many_ranges(max: usize) {
        fr: "au plus {max} plages horaires par jour",
        en: "{max} time ranges per day at most",
        es: "{max} franjas horarias por día como máximo",
        it: "{max} fasce orarie al giorno al massimo",
    }
    pub fn ranges_overlap(first: &str, second: &str) {
        fr: "les plages {first} et {second} se chevauchent ou ne sont pas dans l'ordre",
        en: "ranges {first} and {second} overlap or are out of order",
        es: "las franjas {first} y {second} se solapan o no están en orden",
        it: "le fasce {first} e {second} si sovrappongono o non sono in ordine",
    }
    pub fn config_header() {
        fr: "# Configuration de KidWarden, écrite par kidwardend.\n# Modifiable à la main : le démon la relit et la vérifie.",
        en: "# KidWarden configuration, written by kidwardend.\n# May be edited by hand: the daemon reloads and checks it.",
        es: "# Configuración de KidWarden, escrita por kidwardend.\n# Se puede editar a mano: el demonio la vuelve a leer y la comprueba.",
        it: "# Configurazione di KidWarden, scritta da kidwardend.\n# Modificabile a mano: il demone la rilegge e la verifica.",
    }
}
