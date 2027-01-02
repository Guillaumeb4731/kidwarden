//! Messages du démon : réponses aux clients, état, journal et notifications.
//!
//! Le journal et les notifications sont écrits dans la langue du système ; les
//! clients reçoivent toutes les langues.

use kidwarden_core::i18n::{Lang, Text, plural};
use kidwarden_core::texts;

// démarrage et options
texts! {
    pub fn usage() {
        fr: "usage : kidwardend [OPTIONS]

  --config FICHIER     configuration (défaut /etc/kidwarden/kidwarden.toml)
  --lists-dir DOSSIER  listes de filtrage (défaut /var/lib/kidwarden/lists)
  --dns-dir DOSSIER    fichiers de dnscrypt-proxy (défaut /var/lib/kidwarden/dnscrypt)
  --dns-unit SERVICE   service systemd du résolveur (défaut kidwarden-dnscrypt@.service)
  --no-dns-service     écrit les fichiers du résolveur sans piloter le service (tests)
  --no-firewall        ne touche pas au pare-feu (tests)
  --no-hours           n'applique pas les horaires (tests)
  --no-browsers        ne touche pas aux navigateurs ni au magasin de certificats (tests)
  --remove-browsers    retire les politiques des navigateurs et l'autorité, puis quitte
  --unlock-due         avant l'écran de connexion : déverrouille les comptes de
                       nouveau permis
  --load-firewall      au démarrage de la machine : charge les dernières règles
                       enregistrées du pare-feu
  --setup              après installation : retire « resolve » de /etc/nsswitch.conf,
                       puis quitte
  --uninstall          avant suppression (démon arrêté) : remet le système en état, puis quitte
  --socket CHEMIN      socket d'écoute (défaut /run/kidwarden/kidwardend.sock)
  --no-auto-update     pas de mise à jour automatique des listes (tests)
  --version            affiche la version",
        en: "usage: kidwardend [OPTIONS]

  --config FILE        configuration (default /etc/kidwarden/kidwarden.toml)
  --lists-dir DIR      filtering lists (default /var/lib/kidwarden/lists)
  --dns-dir DIR        dnscrypt-proxy files (default /var/lib/kidwarden/dnscrypt)
  --dns-unit SERVICE   systemd service of the resolver (default kidwarden-dnscrypt@.service)
  --no-dns-service     writes the resolver files without driving the service (tests)
  --no-firewall        leaves the firewall alone (tests)
  --no-hours           does not enforce schedules (tests)
  --no-browsers        leaves browsers and the certificate store alone (tests)
  --remove-browsers    removes the browser policies and the authority, then exits
  --unlock-due         before the login screen: unlocks the accounts that are
                       allowed again
  --load-firewall      at system startup: loads the last saved firewall rules
  --setup              after installation: removes “resolve” from /etc/nsswitch.conf,
                       then exits
  --uninstall          before removal (daemon stopped): restores the system, then exits
  --socket PATH        listening socket (default /run/kidwarden/kidwardend.sock)
  --no-auto-update     no automatic list updates (tests)
  --version            shows the version",
        es: "uso: kidwardend [OPCIONES]

  --config ARCHIVO     configuración (por defecto /etc/kidwarden/kidwarden.toml)
  --lists-dir CARPETA  listas de filtrado (por defecto /var/lib/kidwarden/lists)
  --dns-dir CARPETA    archivos de dnscrypt-proxy (por defecto /var/lib/kidwarden/dnscrypt)
  --dns-unit SERVICIO  servicio systemd del resolutor (por defecto kidwarden-dnscrypt@.service)
  --no-dns-service     escribe los archivos del resolutor sin controlar el servicio (pruebas)
  --no-firewall        no toca el cortafuegos (pruebas)
  --no-hours           no aplica los horarios (pruebas)
  --no-browsers        no toca los navegadores ni el almacén de certificados (pruebas)
  --remove-browsers    quita las políticas de los navegadores y la autoridad, y sale
  --unlock-due         antes de la pantalla de inicio de sesión: desbloquea las
                       cuentas permitidas de nuevo
  --load-firewall      al arrancar el equipo: carga las últimas reglas guardadas
                       del cortafuegos
  --setup              tras la instalación: quita «resolve» de /etc/nsswitch.conf,
                       y sale
  --uninstall          antes de desinstalar (demonio parado): restaura el sistema, y sale
  --socket RUTA        socket de escucha (por defecto /run/kidwarden/kidwardend.sock)
  --no-auto-update     sin actualización automática de las listas (pruebas)
  --version            muestra la versión",
        it: "uso: kidwardend [OPZIONI]

  --config FILE        configurazione (predefinita /etc/kidwarden/kidwarden.toml)
  --lists-dir CARTELLA liste di filtraggio (predefinita /var/lib/kidwarden/lists)
  --dns-dir CARTELLA   file di dnscrypt-proxy (predefinita /var/lib/kidwarden/dnscrypt)
  --dns-unit SERVIZIO  servizio systemd del resolver (predefinito kidwarden-dnscrypt@.service)
  --no-dns-service     scrive i file del resolver senza gestire il servizio (test)
  --no-firewall        non tocca il firewall (test)
  --no-hours           non applica gli orari (test)
  --no-browsers        non tocca i browser né l'archivio dei certificati (test)
  --remove-browsers    rimuove le policy dei browser e l'autorità, poi esce
  --unlock-due         prima della schermata di accesso: sblocca gli account di
                       nuovo consentiti
  --load-firewall      all'avvio del computer: carica le ultime regole salvate
                       del firewall
  --setup              dopo l'installazione: rimuove «resolve» da /etc/nsswitch.conf,
                       poi esce
  --uninstall          prima della rimozione (demone fermo): ripristina il sistema, poi esce
  --socket PERCORSO    socket di ascolto (predefinito /run/kidwarden/kidwardend.sock)
  --no-auto-update     nessun aggiornamento automatico delle liste (test)
  --version            mostra la versione",
    }
    pub fn missing_value(option: &str) {
        fr: "{option} : valeur manquante",
        en: "{option}: missing value",
        es: "{option}: falta el valor",
        it: "{option}: valore mancante",
    }
    pub fn unknown_option(option: &str) {
        fr: "option inconnue « {option} »",
        en: "unknown option “{option}”",
        es: "opción desconocida «{option}»",
        it: "opzione sconosciuta «{option}»",
    }
    pub fn config_invalid_defaults() {
        fr: "configuration invalide, valeurs par défaut en attendant",
        en: "invalid configuration, using defaults meanwhile",
        es: "configuración no válida, valores por defecto mientras tanto",
        it: "configurazione non valida, valori predefiniti nel frattempo",
    }
    pub fn allow_all_warning() {
        fr: "ATTENTION : --insecure-allow-all, toute connexion est autorisée",
        en: "WARNING: --insecure-allow-all, every connection is authorized",
        es: "ATENCIÓN: --insecure-allow-all, se autoriza cualquier conexión",
        it: "ATTENZIONE: --insecure-allow-all, ogni connessione è autorizzata",
    }
    pub fn ready(version: &str, socket: &str, config: &str) {
        fr: "kidwardend {version} prêt : {socket}, configuration {config}",
        en: "kidwardend {version} ready: {socket}, configuration {config}",
        es: "kidwardend {version} listo: {socket}, configuración {config}",
        it: "kidwardend {version} pronto: {socket}, configurazione {config}",
    }
    pub fn too_many_clients() {
        fr: "trop de connexions : client refusé",
        en: "too many connections: client refused",
        es: "demasiadas conexiones: cliente rechazado",
        it: "troppe connessioni: client rifiutato",
    }
    pub fn stopped() {
        fr: "kidwardend arrêté",
        en: "kidwardend stopped",
        es: "kidwardend detenido",
        it: "kidwardend fermato",
    }
}

// connexions des clients
texts! {
    pub fn peer_unreadable(error: &str) {
        fr: "identité du client illisible : {error}",
        en: "cannot read the client's identity: {error}",
        es: "no se puede leer la identidad del cliente: {error}",
        it: "impossibile leggere l'identità del client: {error}",
    }
    pub fn peer_without_pid(uid: u32) {
        fr: "client sans pid lisible (uid {uid}) : connexion fermée",
        en: "client without a readable pid (uid {uid}): connection closed",
        es: "cliente sin pid legible (uid {uid}): conexión cerrada",
        it: "client senza pid leggibile (uid {uid}): connessione chiusa",
    }
    pub fn request_too_long() {
        fr: "requête trop longue",
        en: "request too long",
        es: "petición demasiado larga",
        it: "richiesta troppo lunga",
    }
    pub fn request_unreadable(error: &str) {
        fr: "requête illisible : {error}",
        en: "unreadable request: {error}",
        es: "petición ilegible: {error}",
        it: "richiesta illeggibile: {error}",
    }
    pub fn auth_required() {
        fr: "authentification d'un administrateur nécessaire",
        en: "an administrator must authenticate",
        es: "se necesita la autenticación de un administrador",
        it: "è necessaria l'autenticazione di un amministratore",
    }
    pub fn update_requested(uid: u32, pid: u32) {
        fr: "mise à jour des listes demandée par uid {uid} (pid {pid})",
        en: "list update requested by uid {uid} (pid {pid})",
        es: "actualización de las listas pedida por uid {uid} (pid {pid})",
        it: "aggiornamento delle liste richiesto da uid {uid} (pid {pid})",
    }
    pub fn conflict() {
        fr: "la configuration a été modifiée entre-temps : rechargez-la",
        en: "the configuration was changed in the meantime: reload it",
        es: "la configuración se ha modificado mientras tanto: vuelva a cargarla",
        it: "la configurazione è stata modificata nel frattempo: ricaricarla",
    }
    pub fn saved(revision: u64, uid: u32, pid: u32) {
        fr: "configuration enregistrée (révision {revision}) par uid {uid} (pid {pid})",
        en: "configuration saved (revision {revision}) by uid {uid} (pid {pid})",
        es: "configuración guardada (revisión {revision}) por uid {uid} (pid {pid})",
        it: "configurazione salvata (revisione {revision}) da uid {uid} (pid {pid})",
    }
    pub fn save_failed(error: &str) {
        fr: "enregistrement impossible : {error}",
        en: "cannot save: {error}",
        es: "no se puede guardar: {error}",
        it: "impossibile salvare: {error}",
    }
    pub fn auth_granted(uid: u32, pid: u32) {
        fr: "autorisation accordée à uid {uid} (pid {pid})",
        en: "authorization granted to uid {uid} (pid {pid})",
        es: "autorización concedida a uid {uid} (pid {pid})",
        it: "autorizzazione concessa a uid {uid} (pid {pid})",
    }
    pub fn auth_denied_log(uid: u32, pid: u32) {
        fr: "autorisation refusée à uid {uid} (pid {pid})",
        en: "authorization denied to uid {uid} (pid {pid})",
        es: "autorización denegada a uid {uid} (pid {pid})",
        it: "autorizzazione negata a uid {uid} (pid {pid})",
    }
    pub fn auth_denied() {
        fr: "autorisation refusée",
        en: "authorization denied",
        es: "autorización denegada",
        it: "autorizzazione negata",
    }
    pub fn no_agent_log(uid: u32, pid: u32) {
        fr: "autorisation impossible pour uid {uid} (pid {pid}) : aucun agent polkit",
        en: "cannot authorize uid {uid} (pid {pid}): no polkit agent",
        es: "no se puede autorizar a uid {uid} (pid {pid}): ningún agente polkit",
        it: "impossibile autorizzare uid {uid} (pid {pid}): nessun agente polkit",
    }
    pub fn no_agent() {
        fr: "aucun agent d'authentification polkit pour demander le mot de passe",
        en: "no polkit authentication agent to ask for the password",
        es: "ningún agente de autenticación polkit para pedir la contraseña",
        it: "nessun agente di autenticazione polkit per chiedere la password",
    }
    pub fn bus_unreachable(error: &str) {
        fr: "bus système D-Bus injoignable : {error}",
        en: "cannot reach the D-Bus system bus: {error}",
        es: "no se puede acceder al bus de sistema D-Bus: {error}",
        it: "impossibile raggiungere il bus di sistema D-Bus: {error}",
    }
    pub fn polkit_unreachable(error: &str) {
        fr: "polkit injoignable : {error}",
        en: "cannot reach polkit: {error}",
        es: "no se puede acceder a polkit: {error}",
        it: "impossibile raggiungere polkit: {error}",
    }
}

// configuration
texts! {
    pub fn config_valid_again() {
        fr: "configuration relue, de nouveau valable",
        en: "configuration reloaded, valid again",
        es: "configuración releída, de nuevo válida",
        it: "configurazione riletta, di nuovo valida",
    }
    pub fn config_invalid_kept() {
        fr: "configuration modifiée mais invalide, version précédente gardée",
        en: "configuration changed but invalid, previous version kept",
        es: "configuración modificada pero no válida, se mantiene la versión anterior",
        it: "configurazione modificata ma non valida, mantenuta la versione precedente",
    }
}

// installation et désinstallation
texts! {
    pub fn resolve_removed(file: &str, line: &str) {
        fr: "{file} : « resolve » retiré ({line})",
        en: "{file}: “resolve” removed ({line})",
        es: "{file}: «resolve» eliminado ({line})",
        it: "{file}: «resolve» rimosso ({line})",
    }
    pub fn hosts_restored(file: &str) {
        fr: "{file} : ligne « hosts » d'origine remise",
        en: "{file}: original “hosts” line restored",
        es: "{file}: restaurada la línea «hosts» original",
        it: "{file}: ripristinata la riga «hosts» originale",
    }
    pub fn command_not_found(cmd: &str) {
        fr: "{cmd} introuvable",
        en: "{cmd} not found",
        es: "{cmd} no encontrado",
        it: "{cmd} non trovato",
    }
    pub fn account_unlocked(name: &str) {
        fr: "compte {name} déverrouillé",
        en: "account {name} unlocked",
        es: "cuenta {name} desbloqueada",
        it: "account {name} sbloccato",
    }
    pub fn table_removed() {
        fr: "table nftables inet kidwarden retirée",
        en: "nftables table inet kidwarden removed",
        es: "tabla nftables inet kidwarden eliminada",
        it: "tabella nftables inet kidwarden rimossa",
    }
}

/// « n compte(s) filtré(s) ».
pub fn filtered_accounts(n: usize) -> Text {
    Text::new(|l| {
        let p = plural(l, n as u64);
        match (l, p) {
            (Lang::Fr, false) => format!("{n} compte filtré"),
            (Lang::Fr, true) => format!("{n} comptes filtrés"),
            (Lang::En, false) => format!("{n} filtered account"),
            (Lang::En, true) => format!("{n} filtered accounts"),
            (Lang::Es, false) => format!("{n} cuenta filtrada"),
            (Lang::Es, true) => format!("{n} cuentas filtradas"),
            (Lang::It, false) => format!("{n} account filtrato"),
            (Lang::It, true) => format!("{n} account filtrati"),
        }
    })
}

// pare-feu
texts! {
    pub fn nft_missing() {
        fr: "nft n'est pas installé (paquet nftables)",
        en: "nft is not installed (nftables package)",
        es: "nft no está instalado (paquete nftables)",
        it: "nft non è installato (pacchetto nftables)",
    }
    pub fn resolve_bypass() {
        fr: "/etc/nsswitch.conf : « resolve » (systemd-resolved par D-Bus) contourne le pare-feu ; à retirer de la ligne « hosts » (kidwardend --setup le fait)",
        en: "/etc/nsswitch.conf: “resolve” (systemd-resolved over D-Bus) bypasses the firewall; remove it from the “hosts” line (kidwardend --setup does it)",
        es: "/etc/nsswitch.conf: «resolve» (systemd-resolved por D-Bus) elude el cortafuegos; hay que quitarlo de la línea «hosts» (kidwardend --setup lo hace)",
        it: "/etc/nsswitch.conf: «resolve» (systemd-resolved via D-Bus) aggira il firewall; va tolto dalla riga «hosts» (kidwardend --setup lo fa)",
    }
    pub fn firewall() {
        fr: "pare-feu",
        en: "firewall",
        es: "cortafuegos",
        it: "firewall",
    }
    pub fn lists() {
        fr: "listes",
        en: "lists",
        es: "listas",
        it: "liste",
    }
    pub fn firewall_removed() {
        fr: "pare-feu : règles retirées",
        en: "firewall: rules removed",
        es: "cortafuegos: reglas eliminadas",
        it: "firewall: regole rimosse",
    }
    pub fn firewall_loaded_strict(accounts: Text) {
        fr: "pare-feu : règles chargées ({accounts}, seules les adresses des sites permis sont joignables)",
        en: "firewall: rules loaded ({accounts}, only the addresses of allowed sites can be reached)",
        es: "cortafuegos: reglas cargadas ({accounts}, solo se puede acceder a las direcciones de los sitios permitidos)",
        it: "firewall: regole caricate ({accounts}, sono raggiungibili solo gli indirizzi dei siti consentiti)",
    }
    pub fn dns_relay() {
        fr: "relais DNS",
        en: "DNS relay",
        es: "relé DNS",
        it: "relay DNS",
    }
    pub fn too_many_addresses() {
        fr: "trop d'adresses ouvertes à la fois",
        en: "too many addresses open at once",
        es: "demasiadas direcciones abiertas a la vez",
        it: "troppi indirizzi aperti contemporaneamente",
    }
    pub fn firewall_loaded(accounts: Text, v4: u64, v6: u64) {
        fr: "pare-feu : règles chargées ({accounts}, {v4} adresses IPv4 et {v6} IPv6 rejetées)",
        en: "firewall: rules loaded ({accounts}, {v4} IPv4 and {v6} IPv6 addresses rejected)",
        es: "cortafuegos: reglas cargadas ({accounts}, {v4} direcciones IPv4 y {v6} IPv6 rechazadas)",
        it: "firewall: regole caricate ({accounts}, {v4} indirizzi IPv4 e {v6} IPv6 respinti)",
    }
}

// résolveur
texts! {
    pub fn unit_not_installed(unit: &str) {
        fr: "le service {unit} n'est pas installé (paquet incomplet)",
        en: "service {unit} is not installed (incomplete package)",
        es: "el servicio {unit} no está instalado (paquete incompleto)",
        it: "il servizio {unit} non è installato (pacchetto incompleto)",
    }
    pub fn dnscrypt_stopped(state: &str, unit: &str) {
        fr: "dnscrypt-proxy s'est arrêté ({state}) : voir « journalctl -u {unit} »",
        en: "dnscrypt-proxy stopped ({state}): see “journalctl -u {unit}”",
        es: "dnscrypt-proxy se ha detenido ({state}): véase «journalctl -u {unit}»",
        it: "dnscrypt-proxy si è fermato ({state}): vedere «journalctl -u {unit}»",
    }
    pub fn dnscrypt_silent(secs: u64, unit: &str) {
        fr: "dnscrypt-proxy ne répond pas après {secs} s : voir « journalctl -u {unit} »",
        en: "dnscrypt-proxy does not answer after {secs} s: see “journalctl -u {unit}”",
        es: "dnscrypt-proxy no responde tras {secs} s: véase «journalctl -u {unit}»",
        it: "dnscrypt-proxy non risponde dopo {secs} s: vedere «journalctl -u {unit}»",
    }
}
texts! {
    pub fn filtering_disabled() {
        fr: "filtrage désactivé",
        en: "filtering disabled",
        es: "filtrado desactivado",
        it: "filtraggio disattivato",
    }
    pub fn lists_not_downloaded() {
        fr: "listes de filtrage pas encore téléchargées",
        en: "filtering lists not downloaded yet",
        es: "listas de filtrado aún no descargadas",
        it: "liste di filtraggio non ancora scaricate",
    }
    pub fn resolver_stopped(profile: &str, reason: &Text) {
        fr: "dns : {profile} : résolveur arrêté ({reason})",
        en: "dns: {profile}: resolver stopped ({reason})",
        es: "dns: {profile}: resolutor detenido ({reason})",
        it: "dns: {profile}: resolver fermato ({reason})",
    }
    pub fn preparing_rules() {
        fr: "préparation des règles",
        en: "preparing the rules",
        es: "preparación de las reglas",
        it: "preparazione delle regole",
    }
    pub fn no_session() {
        fr: "aucune session ouverte avec ce profil",
        en: "no open session with this profile",
        es: "ninguna sesión abierta con este perfil",
        it: "nessuna sessione aperta con questo profilo",
    }
    pub fn rules_ready(profile: &str, blocked: u64, allowed: u64) {
        fr: "dns : {profile} : règles préparées ({blocked} bloquées, {allowed} permises)",
        en: "dns: {profile}: rules ready ({blocked} blocked, {allowed} allowed)",
        es: "dns: {profile}: reglas preparadas ({blocked} bloqueadas, {allowed} permitidas)",
        it: "dns: {profile}: regole pronte ({blocked} bloccate, {allowed} consentite)",
    }
    pub fn category_missing(name: &str) {
        fr: "dns : catégorie « {name} » choisie mais absente des listes",
        en: "dns: category “{name}” selected but missing from the lists",
        es: "dns: categoría «{name}» elegida pero ausente de las listas",
        it: "dns: categoria «{name}» scelta ma assente dalle liste",
    }
    pub fn dnscrypt_missing() {
        fr: "dnscrypt-proxy n'est pas installé",
        en: "dnscrypt-proxy is not installed",
        es: "dnscrypt-proxy no está instalado",
        it: "dnscrypt-proxy non è installato",
    }
    pub fn resolver_restarted(profile: &str) {
        fr: "dns : {profile} : résolveur redémarré",
        en: "dns: {profile}: resolver restarted",
        es: "dns: {profile}: resolutor reiniciado",
        it: "dns: {profile}: resolver riavviato",
    }
    pub fn resolver_started(profile: &str) {
        fr: "dns : {profile} : résolveur démarré",
        en: "dns: {profile}: resolver started",
        es: "dns: {profile}: resolutor iniciado",
        it: "dns: {profile}: resolver avviato",
    }
}

// listes de filtrage
texts! {
    pub fn too_few_entries(got: usize, min: usize) {
        fr: "{got} entrées seulement (au moins {min} attendues)",
        en: "only {got} entries (at least {min} expected)",
        es: "solo {got} entradas (se esperaban al menos {min})",
        it: "solo {got} voci (almeno {min} attese)",
    }
    pub fn onionoo_unreadable(error: &str) {
        fr: "réponse Onionoo illisible : {error}",
        en: "unreadable Onionoo answer: {error}",
        es: "respuesta de Onionoo ilegible: {error}",
        it: "risposta di Onionoo illeggibile: {error}",
    }
    pub fn onionoo_no_relays() {
        fr: "réponse Onionoo sans « relays »",
        en: "Onionoo answer without “relays”",
        es: "respuesta de Onionoo sin «relays»",
        it: "risposta di Onionoo senza «relays»",
    }
    pub fn toulouse_archive() {
        fr: "archive de Toulouse",
        en: "Toulouse archive",
        es: "archivo de Toulouse",
        it: "archivio di Tolosa",
    }
    pub fn toulouse_empty() {
        fr: "archive de Toulouse sans aucune catégorie",
        en: "Toulouse archive without any category",
        es: "archivo de Toulouse sin ninguna categoría",
        it: "archivio di Tolosa senza alcuna categoria",
    }
    pub fn no_ipv4(host: &str) {
        fr: "{host} : pas d'adresse IPv4",
        en: "{host}: no IPv4 address",
        es: "{host}: sin dirección IPv4",
        it: "{host}: nessun indirizzo IPv4",
    }
    pub fn login_refused(host: &str, error: &str) {
        fr: "{host} : connexion refusée : {error}",
        en: "{host}: login refused: {error}",
        es: "{host}: conexión rechazada: {error}",
        it: "{host}: accesso rifiutato: {error}",
    }
    pub fn https_failed(error: &Text) {
        fr: "échec du HTTPS, essai en FTP : {error}",
        en: "HTTPS failed, trying FTP: {error}",
        es: "fallo del HTTPS, se intenta por FTP: {error}",
        it: "HTTPS non riuscito, tentativo in FTP: {error}",
    }
    pub fn sum_not_found(path: &str, archive: &str) {
        fr: "{path} : somme de {archive} introuvable",
        en: "{path}: checksum of {archive} not found",
        es: "{path}: no se encuentra la suma de {archive}",
        it: "{path}: somma di {archive} non trovata",
    }
    pub fn archive_too_big(path: &str) {
        fr: "{path} : archive anormalement grande",
        en: "{path}: archive abnormally large",
        es: "{path}: archivo anormalmente grande",
        it: "{path}: archivio anormalmente grande",
    }
    pub fn bad_md5(path: &str, got: &str, expected: &str) {
        fr: "{path} : somme MD5 incorrecte ({got} au lieu de {expected}), archive abîmée",
        en: "{path}: wrong MD5 checksum ({got} instead of {expected}), damaged archive",
        es: "{path}: suma MD5 incorrecta ({got} en lugar de {expected}), archivo dañado",
        it: "{path}: somma MD5 errata ({got} invece di {expected}), archivio danneggiato",
    }
    pub fn step_starting() {
        fr: "Démarrage",
        en: "Starting",
        es: "Inicio",
        it: "Avvio",
    }
    pub fn step_checking() {
        fr: "Vérification de la liste de l'université Toulouse Capitole",
        en: "Checking the Toulouse Capitole University list",
        es: "Comprobación de la lista de la Universidad Toulouse Capitole",
        it: "Verifica della lista dell'Università Toulouse Capitole",
    }
    pub fn step_extra() {
        fr: "Téléchargement des listes complémentaires",
        en: "Downloading the additional lists",
        es: "Descarga de las listas complementarias",
        it: "Scaricamento delle liste aggiuntive",
    }
    pub fn step_toulouse() {
        fr: "Téléchargement de la liste de l'université Toulouse Capitole",
        en: "Downloading the Toulouse Capitole University list",
        es: "Descarga de la lista de la Universidad Toulouse Capitole",
        it: "Scaricamento della lista dell'Università Toulouse Capitole",
    }
    pub fn step_building() {
        fr: "Préparation des listes",
        en: "Preparing the lists",
        es: "Preparación de las listas",
        it: "Preparazione delle liste",
    }
    pub fn lists_up_to_date() {
        fr: "listes : déjà à jour",
        en: "lists: already up to date",
        es: "listas: ya actualizadas",
        it: "liste: già aggiornate",
    }
    pub fn lists_updated() {
        fr: "listes : mises à jour",
        en: "lists: updated",
        es: "listas: actualizadas",
        it: "liste: aggiornate",
    }
    pub fn update_failed() {
        fr: "échec de la mise à jour",
        en: "update failed",
        es: "fallo de la actualización",
        it: "aggiornamento non riuscito",
    }
    pub fn previous_kept(source: &str, error: &Text) {
        fr: "{source} : {error} ; version précédente gardée",
        en: "{source}: {error}; previous version kept",
        es: "{source}: {error}; se mantiene la versión anterior",
        it: "{source}: {error}; mantenuta la versione precedente",
    }
    pub fn category_absent(source: &str, error: &Text) {
        fr: "{source} : {error} ; catégorie absente",
        en: "{source}: {error}; category missing",
        es: "{source}: {error}; categoría ausente",
        it: "{source}: {error}; categoria assente",
    }
    pub fn archive_received(mb: u64) {
        fr: "listes : archive de Toulouse reçue ({mb} Mo)",
        en: "lists: Toulouse archive received ({mb} MB)",
        es: "listas: archivo de Toulouse recibido ({mb} MB)",
        it: "liste: archivio di Tolosa ricevuto ({mb} MB)",
    }
    pub fn lists_built(categories: usize, entries: u64) {
        fr: "listes : {categories} catégories, {entries} entrées",
        en: "lists: {categories} categories, {entries} entries",
        es: "listas: {categories} categorías, {entries} entradas",
        it: "liste: {categories} categorie, {entries} voci",
    }
}

// horaires
texts! {
    pub fn hours() {
        fr: "horaires",
        en: "schedules",
        es: "horarios",
        it: "orari",
    }
    pub fn hours_locked(name: &str) {
        fr: "horaires : compte {name} verrouillé",
        en: "schedules: account {name} locked",
        es: "horarios: cuenta {name} bloqueada",
        it: "orari: account {name} bloccato",
    }
    pub fn hours_unlocked(name: &str) {
        fr: "horaires : compte {name} déverrouillé",
        en: "schedules: account {name} unlocked",
        es: "horarios: cuenta {name} desbloqueada",
        it: "orari: account {name} sbloccato",
    }
    pub fn hours_session_closed(name: &str) {
        fr: "horaires : session de {name} fermée",
        en: "schedules: session of {name} closed",
        es: "horarios: sesión de {name} cerrada",
        it: "orari: sessione di {name} chiusa",
    }
    pub fn web_time_over() {
        fr: "Ton temps de navigation est épuisé pour aujourd'hui.",
        en: "Your browsing time is used up for today.",
        es: "Se te ha acabado el tiempo de navegación por hoy.",
        it: "Il tuo tempo di navigazione per oggi è finito.",
    }
    pub fn session_bus(error: &str) {
        fr: "bus de session : {error}",
        en: "session bus: {error}",
        es: "bus de sesión: {error}",
        it: "bus di sessione: {error}",
    }
    pub fn notifications(error: &str) {
        fr: "notifications : {error}",
        en: "notifications: {error}",
        es: "notificaciones: {error}",
        it: "notifiche: {error}",
    }
    pub fn notify_bad_text() {
        fr: "texte de la notification illisible",
        en: "unreadable notification text",
        es: "texto de la notificación ilegible",
        it: "testo della notifica illeggibile",
    }
}

/// Minutes, au singulier ou au pluriel.
fn minutes(l: Lang, n: u16) -> String {
    let p = plural(l, n.into());
    match (l, p) {
        (Lang::Fr | Lang::En, false) => format!("{n} minute"),
        (Lang::Fr | Lang::En, true) => format!("{n} minutes"),
        (Lang::Es, false) => format!("{n} minuto"),
        (Lang::Es, true) => format!("{n} minutos"),
        (Lang::It, false) => format!("{n} minuto"),
        (Lang::It, true) => format!("{n} minuti"),
    }
}

/// « Ta session sera fermée dans 5 minutes. »
pub fn session_closing(n: u16) -> Text {
    Text::new(|l| {
        let m = minutes(l, n);
        match l {
            Lang::Fr => format!("Ta session sera fermée dans {m}."),
            Lang::En => format!("Your session will be closed in {m}."),
            Lang::Es => format!("Tu sesión se cerrará dentro de {m}."),
            Lang::It => format!("La tua sessione verrà chiusa tra {m}."),
        }
    })
}

/// « Il te reste 5 minutes de navigation. »
pub fn web_time_left(n: u16) -> Text {
    Text::new(|l| {
        let m = minutes(l, n);
        match l {
            Lang::Fr => format!("Il te reste {m} de navigation."),
            Lang::En => format!("You have {m} of browsing left."),
            Lang::Es => format!("Te quedan {m} de navegación."),
            Lang::It => format!("Ti restano {m} di navigazione."),
        }
    })
}

// navigateurs
texts! {
    pub fn browsers() {
        fr: "navigateurs",
        en: "browsers",
        es: "navegadores",
        it: "browser",
    }
    pub fn authority() {
        fr: "autorité de certification",
        en: "certificate authority",
        es: "autoridad de certificación",
        it: "autorità di certificazione",
    }
    pub fn not_reached(browser: &str) {
        fr: "{browser} : les politiques du système ne s'y appliquent pas",
        en: "{browser}: the system policies do not apply to it",
        es: "{browser}: las políticas del sistema no se le aplican",
        it: "{browser}: le policy di sistema non vi si applicano",
    }
    pub fn browsers_updated(file: &str) {
        fr: "navigateurs : {file} mis à jour",
        en: "browsers: {file} updated",
        es: "navegadores: {file} actualizado",
        it: "browser: {file} aggiornato",
    }
    pub fn browsers_removed(file: &str) {
        fr: "navigateurs : {file} retiré",
        en: "browsers: {file} removed",
        es: "navegadores: {file} eliminado",
        it: "browser: {file} rimosso",
    }
    pub fn policies_removed(file: &str) {
        fr: "navigateurs : politiques retirées de {file}",
        en: "browsers: policies removed from {file}",
        es: "navegadores: políticas eliminadas de {file}",
        it: "browser: policy rimosse da {file}",
    }
    pub fn ca_created() {
        fr: "navigateurs : autorité de certification locale créée",
        en: "browsers: local certificate authority created",
        es: "navegadores: autoridad de certificación local creada",
        it: "browser: autorità di certificazione locale creata",
    }
    pub fn ca_trusted() {
        fr: "navigateurs : autorité ajoutée au magasin du système",
        en: "browsers: authority added to the system store",
        es: "navegadores: autoridad añadida al almacén del sistema",
        it: "browser: autorità aggiunta all'archivio di sistema",
    }
    pub fn ca_untrusted() {
        fr: "navigateurs : autorité retirée du magasin du système",
        en: "browsers: authority removed from the system store",
        es: "navegadores: autoridad eliminada del almacén del sistema",
        it: "browser: autorità rimossa dall'archivio di sistema",
    }
    pub fn no_trust_store() {
        fr: "magasin de certificats du système introuvable",
        en: "system certificate store not found",
        es: "no se encuentra el almacén de certificados del sistema",
        it: "archivio dei certificati di sistema non trovato",
    }
}

// recherche sécurisée
texts! {
    pub fn safesearch() {
        fr: "recherche sécurisée",
        en: "safe search",
        es: "búsqueda segura",
        it: "ricerca sicura",
    }
    pub fn safesearch_stopped() {
        fr: "recherche sécurisée : serveur arrêté",
        en: "safe search: server stopped",
        es: "búsqueda segura: servidor detenido",
        it: "ricerca sicura: server fermato",
    }
    pub fn safesearch_listening(addresses: &str) {
        fr: "recherche sécurisée : serveur en écoute ({addresses})",
        en: "safe search: server listening ({addresses})",
        es: "búsqueda segura: servidor a la escucha ({addresses})",
        it: "ricerca sicura: server in ascolto ({addresses})",
    }
    pub fn https_only(error: &Text) {
        fr: "{error} : seul HTTPS est redirigé",
        en: "{error}: only HTTPS is redirected",
        es: "{error}: solo se redirige HTTPS",
        it: "{error}: solo HTTPS viene reindirizzato",
    }
    pub fn page_certificate() {
        fr: "certificat des pages",
        en: "page certificate",
        es: "certificado de las páginas",
        it: "certificato delle pagine",
    }
}

// erreurs de fichiers (portées par std::io::Error : langue du système)
texts! {
    pub fn unreadable_certificate() {
        fr: "certificat illisible",
        en: "unreadable certificate",
        es: "certificado ilegible",
        it: "certificato illeggibile",
    }
    pub fn no_random() {
        fr: "générateur aléatoire indisponible",
        en: "random generator unavailable",
        es: "generador aleatorio no disponible",
        it: "generatore casuale non disponibile",
    }
    pub fn no_common_name() {
        fr: "autorité sans nom commun",
        en: "authority without a common name",
        es: "autoridad sin nombre común",
        it: "autorità senza nome comune",
    }
    pub fn not_json_object() {
        fr: "le fichier n'est pas un objet JSON",
        en: "the file is not a JSON object",
        es: "el archivo no es un objeto JSON",
        it: "il file non è un oggetto JSON",
    }
    pub fn bad_json(error: &str) {
        fr: "JSON invalide : {error}",
        en: "invalid JSON: {error}",
        es: "JSON no válido: {error}",
        it: "JSON non valido: {error}",
    }
}
