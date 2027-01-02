//! Messages de kidwardenctl.

use kidwarden_core::i18n::{Lang, Text, plural};
use kidwarden_core::texts;

texts! {
    pub fn usage() {
        fr: "usage : kidwardenctl [--socket CHEMIN] COMMANDE

Commandes :
  status                          état du démon et du filtrage
  categories                      catégories connues
  users                           comptes de la machine
  user NOM profile ID             profil d'un compte
  user NOM default                profil par défaut (aucun filtrage pour un administrateur)
  user NOM unfiltered             ne filtre pas ce compte
  config show                     affiche la configuration (TOML)
  config check FICHIER            vérifie un fichier sans l'appliquer
  config apply FICHIER            vérifie puis applique un fichier
  config edit                     modifie la configuration dans $EDITOR
  filter on|off                   active ou suspend le filtrage
  profiles                        profils de filtrage et comptes qui les utilisent
  profile show ID                 affiche un profil (TOML)
  profile copy ID NOUVEAU [NOM]   copie un profil
  profile rename ID NOM           change le nom affiché
  profile delete ID               supprime un profil ajouté et inutilisé
  profile reset ID                remet un profil fourni comme à l'installation
  profile default ID              profil des comptes sans choix
  profile mode ID blacklist|whitelist
                                  liste noire ou liste blanche
  profile strict ID on|off        en liste blanche, adresses IP des sites permis seulement
  time-limits on|off              horaires et temps maximum
  lists                           état des listes de filtrage
  lists update                    met les listes à jour maintenant
  dns                             état du résolveur filtrant (dnscrypt-proxy)
  firewall                        état du pare-feu (nftables)
  browsers                        politiques des navigateurs et autorité locale
  safesearch                      redirections de Brave Search, Qwant et Lilo
  hours                           utilisation du jour des comptes qui ont des horaires
  time-left [--notify]            temps qu'il reste à ton compte (ou en notification)
  version                         version de kidwardenctl",
        en: "usage: kidwardenctl [--socket PATH] COMMAND

Commands:
  status                          daemon and filtering status
  categories                      known categories
  users                           accounts of this computer
  user NAME profile ID            profile of an account
  user NAME default               default profile (no filtering for an administrator)
  user NAME unfiltered            does not filter this account
  config show                     shows the configuration (TOML)
  config check FILE               checks a file without applying it
  config apply FILE               checks then applies a file
  config edit                     edits the configuration in $EDITOR
  filter on|off                   turns filtering on or suspends it
  profiles                        filtering profiles and the accounts that use them
  profile show ID                 shows a profile (TOML)
  profile copy ID NEW [NAME]      copies a profile
  profile rename ID NAME          changes the displayed name
  profile delete ID               deletes an added, unused profile
  profile reset ID                restores a supplied profile as first installed
  profile default ID              profile of accounts without a choice
  profile mode ID blacklist|whitelist
                                  blacklist or whitelist
  profile strict ID on|off        in whitelist mode, only the IP addresses of allowed sites
  time-limits on|off              schedules and maximum times
  lists                           filtering lists status
  lists update                    updates the lists now
  dns                             filtering resolver status (dnscrypt-proxy)
  firewall                        firewall status (nftables)
  browsers                        browser policies and local authority
  safesearch                      Brave Search, Qwant and Lilo redirections
  hours                           today's usage of the accounts that have schedules
  time-left [--notify]            time left for your account (or as a notification)
  version                         kidwardenctl version",
        es: "uso: kidwardenctl [--socket RUTA] ORDEN

Órdenes:
  status                          estado del demonio y del filtrado
  categories                      categorías conocidas
  users                           cuentas del equipo
  user NOMBRE profile ID          perfil de una cuenta
  user NOMBRE default             perfil predeterminado (sin filtrado para un administrador)
  user NOMBRE unfiltered          no filtra esta cuenta
  config show                     muestra la configuración (TOML)
  config check ARCHIVO            comprueba un archivo sin aplicarlo
  config apply ARCHIVO            comprueba y aplica un archivo
  config edit                     modifica la configuración en $EDITOR
  filter on|off                   activa o suspende el filtrado
  profiles                        perfiles de filtrado y cuentas que los usan
  profile show ID                 muestra un perfil (TOML)
  profile copy ID NUEVO [NOMBRE]  copia un perfil
  profile rename ID NOMBRE        cambia el nombre mostrado
  profile delete ID               elimina un perfil añadido y sin uso
  profile reset ID                restablece un perfil incluido como en la instalación
  profile default ID              perfil de las cuentas sin elección
  profile mode ID blacklist|whitelist
                                  lista negra o lista blanca
  profile strict ID on|off        en lista blanca, solo las direcciones IP de los sitios permitidos
  time-limits on|off              horarios y tiempos máximos
  lists                           estado de las listas de filtrado
  lists update                    actualiza las listas ahora
  dns                             estado del resolutor filtrante (dnscrypt-proxy)
  firewall                        estado del cortafuegos (nftables)
  browsers                        políticas de los navegadores y autoridad local
  safesearch                      redirecciones de Brave Search, Qwant y Lilo
  hours                           uso de hoy de las cuentas con horarios
  time-left [--notify]            tiempo que le queda a tu cuenta (o como notificación)
  version                         versión de kidwardenctl",
        it: "uso: kidwardenctl [--socket PERCORSO] COMANDO

Comandi:
  status                          stato del demone e del filtraggio
  categories                      categorie conosciute
  users                           account del computer
  user NOME profile ID            profilo di un account
  user NOME default               profilo predefinito (nessun filtraggio per un amministratore)
  user NOME unfiltered            non filtra questo account
  config show                     mostra la configurazione (TOML)
  config check FILE               verifica un file senza applicarlo
  config apply FILE               verifica e poi applica un file
  config edit                     modifica la configurazione in $EDITOR
  filter on|off                   attiva o sospende il filtraggio
  profiles                        profili di filtraggio e account che li usano
  profile show ID                 mostra un profilo (TOML)
  profile copy ID NUOVO [NOME]    copia un profilo
  profile rename ID NOME          cambia il nome visualizzato
  profile delete ID               elimina un profilo aggiunto e inutilizzato
  profile reset ID                ripristina un profilo fornito come all'installazione
  profile default ID              profilo degli account senza scelta
  profile mode ID blacklist|whitelist
                                  lista nera o lista bianca
  profile strict ID on|off        in lista bianca, solo gli indirizzi IP dei siti consentiti
  time-limits on|off              orari e tempi massimi
  lists                           stato delle liste di filtraggio
  lists update                    aggiorna le liste adesso
  dns                             stato del resolver filtrante (dnscrypt-proxy)
  firewall                        stato del firewall (nftables)
  browsers                        policy dei browser e autorità locale
  safesearch                      reindirizzamenti di Brave Search, Qwant e Lilo
  hours                           uso di oggi degli account con orari
  time-left [--notify]            tempo rimasto al tuo account (o come notifica)
  version                         versione di kidwardenctl",
    }
    pub fn missing_socket() {
        fr: "--socket : chemin manquant",
        en: "--socket: missing path",
        es: "--socket: falta la ruta",
        it: "--socket: percorso mancante",
    }
    pub fn valid_local(file: &str) {
        fr: "{file} : configuration valable (comptes non vérifiés : démon absent)",
        en: "{file}: valid configuration (accounts not checked: no daemon)",
        es: "{file}: configuración válida (cuentas no comprobadas: sin demonio)",
        it: "{file}: configurazione valida (account non verificati: demone assente)",
    }
    pub fn valid(file: &str) {
        fr: "{file} : configuration valable",
        en: "{file}: valid configuration",
        es: "{file}: configuración válida",
        it: "{file}: configurazione valida",
    }
    pub fn rerun(message: &Text) {
        fr: "{message} (relancez la commande)",
        en: "{message} (run the command again)",
        es: "{message} (vuelva a ejecutar la orden)",
        it: "{message} (rilanciare il comando)",
    }
    pub fn refused() {
        fr: "configuration refusée",
        en: "configuration refused",
        es: "configuración rechazada",
        it: "configurazione rifiutata",
    }
    pub fn unexpected(answer: &str) {
        fr: "réponse inattendue : {answer}",
        en: "unexpected answer: {answer}",
        es: "respuesta inesperada: {answer}",
        it: "risposta inattesa: {answer}",
    }
    pub fn unexpected_answer() {
        fr: "réponse inattendue",
        en: "unexpected answer",
        es: "respuesta inesperada",
        it: "risposta inattesa",
    }
    pub fn saved(revision: u64) {
        fr: "configuration enregistrée (révision {revision})",
        en: "configuration saved (revision {revision})",
        es: "configuración guardada (revisión {revision})",
        it: "configurazione salvata (revisione {revision})",
    }
    pub fn unknown_command(words: &str) {
        fr: "commande inconnue « {words} »",
        en: "unknown command “{words}”",
        es: "orden desconocida «{words}»",
        it: "comando sconosciuto «{words}»",
    }
    pub fn update_failed() {
        fr: "la mise à jour des listes a échoué",
        en: "the list update failed",
        es: "la actualización de las listas ha fallado",
        it: "l'aggiornamento delle liste non è riuscito",
    }
    pub fn editor_failed(editor: &str) {
        fr: "{editor} a échoué : configuration inchangée",
        en: "{editor} failed: configuration unchanged",
        es: "{editor} ha fallado: configuración sin cambios",
        it: "{editor} non è riuscito: configurazione invariata",
    }
    pub fn unchanged() {
        fr: "configuration inchangée",
        en: "configuration unchanged",
        es: "configuración sin cambios",
        it: "configurazione invariata",
    }
    pub fn no_change() {
        fr: "aucun changement",
        en: "no change",
        es: "ningún cambio",
        it: "nessuna modifica",
    }
    pub fn retry_question() {
        fr: "Reprendre la modification ? [O/n] ",
        en: "Edit again? [Y/n] ",
        es: "¿Volver a modificar? [S/n] ",
        it: "Riprendere la modifica? [S/n] ",
    }

    // libellés des colonnes
    pub fn l_daemon() { fr: "démon", en: "daemon", es: "demonio", it: "demone", }
    pub fn l_config() { fr: "configuration", en: "configuration", es: "configuración", it: "configurazione", }
    pub fn l_filtering() { fr: "filtrage", en: "filtering", es: "filtrado", it: "filtraggio", }
    pub fn l_profiles() { fr: "profils", en: "profiles", es: "perfiles", it: "profili", }
    pub fn l_profile() { fr: "profil", en: "profile", es: "perfil", it: "profilo", }
    pub fn l_hours() { fr: "horaires", en: "schedules", es: "horarios", it: "orari", }
    pub fn l_resolver() { fr: "résolveur", en: "resolver", es: "resolutor", it: "resolver", }
    pub fn l_firewall() { fr: "pare-feu", en: "firewall", es: "cortafuegos", it: "firewall", }
    pub fn l_browsers() { fr: "navigateurs", en: "browsers", es: "navegadores", it: "browser", }
    pub fn l_redirections() { fr: "redirections", en: "redirections", es: "redirecciones", it: "reindirizzamenti", }
    pub fn l_warning() { fr: "ATTENTION", en: "WARNING", es: "ATENCIÓN", it: "ATTENZIONE", }
    pub fn l_last_error() { fr: "dernier échec", en: "last failure", es: "último fallo", it: "ultimo errore", }
    pub fn l_filtered() { fr: "comptes filtrés", en: "filtered accounts", es: "cuentas filtradas", it: "account filtrati", }
    pub fn strict_whitelist() { fr: "liste blanche stricte", en: "strict whitelist", es: "lista blanca estricta", it: "lista bianca rigorosa", }
    pub fn l_ipv4() { fr: "IPv4 rejetées", en: "IPv4 rejected", es: "IPv4 rechazadas", it: "IPv4 respinti", }
    pub fn l_ipv6() { fr: "IPv6 rejetées", en: "IPv6 rejected", es: "IPv6 rechazadas", it: "IPv6 respinti", }
    pub fn l_rules() { fr: "règles du", en: "rules from", es: "reglas del", it: "regole del", }
    pub fn l_authority() { fr: "autorité locale", en: "local authority", es: "autoridad local", it: "autorità locale", }
    pub fn l_fingerprint() { fr: "empreinte", en: "fingerprint", es: "huella", it: "impronta", }
    pub fn l_doh() { fr: "DNS sur HTTPS", en: "DNS over HTTPS", es: "DNS sobre HTTPS", it: "DNS su HTTPS", }
    pub fn l_policies() { fr: "politiques", en: "policies", es: "políticas", it: "policy", }
    pub fn l_applied() { fr: "appliqué", en: "applied", es: "aplicado", it: "applicato", }
    pub fn l_listen() { fr: "écoute", en: "listening", es: "escucha", it: "ascolto", }
    pub fn l_categories() { fr: "catégories", en: "categories", es: "categorías", it: "categorie", }
    pub fn l_lists() { fr: "listes du", en: "lists from", es: "listas del", it: "liste del", }
    pub fn l_checked() { fr: "vérifiées", en: "checked", es: "comprobadas", it: "verificate", }
    pub fn l_running() { fr: "en cours", en: "in progress", es: "en curso", it: "in corso", }
    pub fn l_attention() { fr: "attention", en: "warning", es: "atención", it: "attenzione", }
    pub fn l_service() { fr: "service", en: "service", es: "servicio", it: "servizio", }
    pub fn l_blocked() { fr: "bloquées", en: "blocked", es: "bloqueadas", it: "bloccate", }
    pub fn l_allowed() { fr: "permises", en: "allowed", es: "permitidas", it: "consentite", }
    pub fn l_missing() { fr: "non téléchargées", en: "not downloaded", es: "no descargadas", it: "non scaricate", }

    // valeurs
    pub fn since(version: &str, secs: u64) {
        fr: "kidwardend {version} (depuis {secs} s)",
        en: "kidwardend {version} (for {secs} s)",
        es: "kidwardend {version} (desde hace {secs} s)",
        it: "kidwardend {version} (da {secs} s)",
    }
    pub fn revision(path: &str, revision: u64) {
        fr: "{path} (révision {revision})",
        en: "{path} (revision {revision})",
        es: "{path} (revisión {revision})",
        it: "{path} (revisione {revision})",
    }
    pub fn on() { fr: "activé", en: "on", es: "activado", it: "attivo", }
    pub fn off() { fr: "désactivé", en: "off", es: "desactivado", it: "disattivato", }
    pub fn blacklist() { fr: "liste noire", en: "blacklist", es: "lista negra", it: "lista nera", }
    pub fn whitelist() { fr: "liste blanche", en: "whitelist", es: "lista blanca", it: "lista bianca", }
    pub fn unfiltered() { fr: "sans filtrage", en: "not filtered", es: "sin filtrado", it: "senza filtraggio", }
    pub fn waiting() { fr: "en attente d'une session", en: "waiting for a session", es: "a la espera de una sesión", it: "in attesa di una sessione", }
    pub fn profile_rules(state: &Text, blocked: u64, allowed: u64) {
        fr: "{state} ; règles de blocage : {blocked}, d'autorisation : {allowed}",
        en: "{state}; blocking rules: {blocked}, allowing rules: {allowed}",
        es: "{state}; reglas de bloqueo: {blocked}, de permiso: {allowed}",
        it: "{state}; regole di blocco: {blocked}, di consenso: {allowed}",
    }
    pub fn default_mark() {
        fr: "* profil par défaut",
        en: "* default profile",
        es: "* perfil predeterminado",
        it: "* profilo predefinito",
    }
    pub fn no_such_account(name: &str) {
        fr: "compte « {name} » inconnu (voir kidwardenctl users)",
        en: "unknown account “{name}” (see kidwardenctl users)",
        es: "cuenta «{name}» desconocida (véase kidwardenctl users)",
        it: "account «{name}» sconosciuto (vedere kidwardenctl users)",
    }
    pub fn profile_exists(id: &str) {
        fr: "le profil « {id} » existe déjà",
        en: "profile “{id}” already exists",
        es: "el perfil «{id}» ya existe",
        it: "il profilo «{id}» esiste già",
    }
    pub fn not_shipped(id: &str) {
        fr: "« {id} » n'est pas un profil fourni avec KidWarden",
        en: "“{id}” is not a profile supplied with KidWarden",
        es: "«{id}» no es un perfil incluido en KidWarden",
        it: "«{id}» non è un profilo fornito con KidWarden",
    }
    pub fn profile_shipped(id: &str) {
        fr: "« {id} » est fourni avec KidWarden et ne se supprime pas ; pour le remettre comme à l'installation : kidwardenctl profile reset {id}",
        en: "“{id}” is supplied with KidWarden and cannot be deleted; to restore it as first installed: kidwardenctl profile reset {id}",
        es: "«{id}» está incluido en KidWarden y no se puede eliminar; para restablecerlo como en la instalación: kidwardenctl profile reset {id}",
        it: "«{id}» è fornito con KidWarden e non si può eliminare; per ripristinarlo come all'installazione: kidwardenctl profile reset {id}",
    }
    pub fn profile_is_default(id: &str) {
        fr: "« {id} » est le profil par défaut : choisissez-en d'abord un autre",
        en: "“{id}” is the default profile: choose another one first",
        es: "«{id}» es el perfil predeterminado: elija antes otro",
        it: "«{id}» è il profilo predefinito: sceglierne prima un altro",
    }
    pub fn profile_in_use(id: &str, users: &str) {
        fr: "le profil « {id} » est utilisé par : {users}",
        en: "profile “{id}” is used by: {users}",
        es: "el perfil «{id}» lo usan: {users}",
        it: "il profilo «{id}» è usato da: {users}",
    }
    // noms des profils fournis, comme dans l'interface
    fn child() { fr: "Enfant", en: "Child", es: "Niño", it: "Bambino", }
    fn middle() { fr: "Collégien", en: "Preteen", es: "Preadolescente", it: "Preadolescente", }
    fn teen() { fr: "Ado", en: "Teen", es: "Adolescente", it: "Adolescente", }
    fn my_filtering() { fr: "Mon filtrage", en: "My filtering", es: "Mi filtrado", it: "Il mio filtraggio", }
    pub fn both() { fr: "les deux", en: "both", es: "ambas", it: "entrambe", }
    pub fn kind_white() { fr: "blanche", en: "white", es: "blanca", it: "bianca", }
    pub fn kind_black() { fr: "noire", en: "black", es: "negra", it: "nera", }
    pub fn bad_config_file(error: &Text) {
        fr: "fichier invalide, version précédente utilisée : {error}",
        en: "invalid file, previous version in use: {error}",
        es: "archivo no válido, se usa la versión anterior: {error}",
        it: "file non valido, in uso la versione precedente: {error}",
    }
    pub fn time_not_ready() {
        fr: "KidWarden vient de démarrer. Réessaie dans un instant.",
        en: "KidWarden has just started. Try again in a moment.",
        es: "KidWarden acaba de arrancar. Vuelve a intentarlo en un momento.",
        it: "KidWarden si è appena avviato. Riprova tra un momento.",
    }
    pub fn time_unavailable() {
        fr: "KidWarden ne répond pas pour le moment.",
        en: "KidWarden is not answering at the moment.",
        es: "KidWarden no responde por el momento.",
        it: "KidWarden non risponde al momento.",
    }
    pub fn time_unlimited() {
        fr: "Ton temps n'est pas limité aujourd'hui.",
        en: "Your time is not limited today.",
        es: "Tu tiempo no está limitado hoy.",
        it: "Il tuo tempo non è limitato oggi.",
    }
    pub fn time_used_up() {
        fr: "Ton temps d'ordinateur est épuisé pour aujourd'hui.",
        en: "Your computer time is used up for today.",
        es: "Se te ha acabado el tiempo de ordenador por hoy.",
        it: "Il tuo tempo al computer per oggi è finito.",
    }
    pub fn time_outside() {
        fr: "Tu es en dehors de tes horaires.",
        en: "You are outside your allowed hours.",
        es: "Estás fuera de tu horario.",
        it: "Sei fuori dal tuo orario.",
    }
    pub fn time_session(left: &str) {
        fr: "Il te reste {left} d'ordinateur.",
        en: "You have {left} of computer time left.",
        es: "Te quedan {left} de ordenador.",
        it: "Ti restano {left} di computer.",
    }
    pub fn time_closing(end: &str) {
        fr: "Ta session sera fermée à {end}.",
        en: "Your session will close at {end}.",
        es: "Tu sesión se cerrará a las {end}.",
        it: "La tua sessione verrà chiusa alle {end}.",
    }
    pub fn time_web(left: &str) {
        fr: "Il te reste {left} de navigation.",
        en: "You have {left} of browsing left.",
        es: "Te quedan {left} de navegación.",
        it: "Ti restano {left} di navigazione.",
    }
    pub fn time_web_used_up() {
        fr: "Ton temps de navigation est épuisé.",
        en: "Your browsing time is used up.",
        es: "Se te ha acabado el tiempo de navegación.",
        it: "Il tuo tempo di navigazione è finito.",
    }
    pub fn hours_off() {
        fr: "horaires désactivés",
        en: "schedules off",
        es: "horarios desactivados",
        it: "orari disattivati",
    }
    pub fn administrator() {
        fr: "administrateur",
        en: "administrator",
        es: "administrador",
        it: "amministratore",
    }
    pub fn outside_locked() {
        fr: "hors horaires, verrouillé",
        en: "outside schedule, locked",
        es: "fuera de horario, bloqueada",
        it: "fuori orario, bloccato",
    }
    pub fn outside() {
        fr: "hors horaires",
        en: "outside schedule",
        es: "fuera de horario",
        it: "fuori orario",
    }
    pub fn closing_in(minutes: u16) {
        fr: "fermeture dans {minutes} min",
        en: "closing in {minutes} min",
        es: "cierre dentro de {minutes} min",
        it: "chiusura tra {minutes} min",
    }
    pub fn no_limit_now() {
        fr: "sans limite maintenant",
        en: "no limit now",
        es: "sin límite ahora",
        it: "senza limite ora",
    }
    pub fn logged_in() { fr: ", connecté", en: ", logged in", es: ", conectado", it: ", connesso", }
    pub fn web_cut() { fr: ", navigation coupée", en: ", browsing cut", es: ", navegación cortada", it: ", navigazione bloccata", }
    pub fn none() { fr: "aucun", en: "none", es: "ninguna", it: "nessuno", }
    pub fn ca_trusted() {
        fr: "approuvée par le système",
        en: "trusted by the system",
        es: "aprobada por el sistema",
        it: "approvata dal sistema",
    }
    pub fn ca_not_trusted() {
        fr: "pas encore approuvée par le système",
        en: "not yet trusted by the system",
        es: "aún no aprobada por el sistema",
        it: "non ancora approvata dal sistema",
    }
    pub fn absent() { fr: "absente", en: "missing", es: "ausente", it: "assente", }
    pub fn forbidden() { fr: "interdit", en: "blocked", es: "prohibido", it: "vietato", }
    pub fn allowed() { fr: "permis", en: "allowed", es: "permitido", it: "consentito", }
    pub fn never() { fr: "jamais", en: "never", es: "nunca", it: "mai", }
    pub fn just_now() { fr: "à l'instant", en: "just now", es: "ahora mismo", it: "proprio ora", }
    pub fn minutes_ago(n: u64) { fr: "il y a {n} min", en: "{n} min ago", es: "hace {n} min", it: "{n} min fa", }
    pub fn hours_ago(n: u64) { fr: "il y a {n} h", en: "{n} h ago", es: "hace {n} h", it: "{n} h fa", }
    pub fn days_ago(n: u64) { fr: "il y a {n} jours", en: "{n} days ago", es: "hace {n} días", it: "{n} giorni fa", }
    pub fn stopped(reason: &Text) {
        fr: "arrêté ({reason})",
        en: "stopped ({reason})",
        es: "detenido ({reason})",
        it: "fermo ({reason})",
    }
    pub fn filtering_off() {
        fr: "filtrage désactivé",
        en: "filtering off",
        es: "filtrado desactivado",
        it: "filtraggio disattivato",
    }
    pub fn answering() { fr: "répond", en: "answering", es: "responde", it: "risponde", }
    pub fn failing(error: &Text) {
        fr: "en échec : {error}",
        en: "failing: {error}",
        es: "con fallos: {error}",
        it: "in errore: {error}",
    }
    pub fn starting() { fr: "démarrage", en: "starting", es: "iniciando", it: "avvio", }
    pub fn rules(state: &Text, blocked: u64) {
        fr: "{state} ({blocked} règles de blocage)",
        en: "{state} ({blocked} blocking rules)",
        es: "{state} ({blocked} reglas de bloqueo)",
        it: "{state} ({blocked} regole di blocco)",
    }
    pub fn not_managed() { fr: "non géré", en: "not managed", es: "no gestionado", it: "non gestito", }
    pub fn active(accounts: &Text) {
        fr: "actif ({accounts})",
        en: "active ({accounts})",
        es: "activo ({accounts})",
        it: "attivo ({accounts})",
    }
    pub fn inactive() { fr: "inactif", en: "inactive", es: "inactivo", it: "inattivo", }
    pub fn policies_removed() {
        fr: "politiques retirées (filtrage désactivé)",
        en: "policies removed (filtering off)",
        es: "políticas eliminadas (filtrado desactivado)",
        it: "policy rimosse (filtraggio disattivato)",
    }
    pub fn no_browser() {
        fr: "aucun navigateur trouvé",
        en: "no browser found",
        es: "ningún navegador encontrado",
        it: "nessun browser trovato",
    }
    pub fn doh_blocked() {
        fr: ", DNS sur HTTPS interdit",
        en: ", DNS over HTTPS blocked",
        es: ", DNS sobre HTTPS prohibido",
        it: ", DNS su HTTPS vietato",
    }
    pub fn no_redirection() {
        fr: "aucune (filtrage désactivé ou moteurs non choisis)",
        en: "none (filtering off or no engine selected)",
        es: "ninguna (filtrado desactivado o ningún buscador elegido)",
        it: "nessuno (filtraggio disattivato o nessun motore scelto)",
    }
    pub fn in_service(engines: &str) {
        fr: "en service : {engines}",
        en: "in service: {engines}",
        es: "en servicio: {engines}",
        it: "in servizio: {engines}",
    }
}

/// « n problème(s) dans la configuration ».
pub fn problems(n: usize) -> Text {
    Text::new(|l| {
        let p = plural(l, n as u64);
        match (l, p) {
            (Lang::Fr, false) => format!("{n} problème dans la configuration"),
            (Lang::Fr, true) => format!("{n} problèmes dans la configuration"),
            (Lang::En, false) => format!("{n} problem in the configuration"),
            (Lang::En, true) => format!("{n} problems in the configuration"),
            (Lang::Es, false) => format!("{n} problema en la configuración"),
            (Lang::Es, true) => format!("{n} problemas en la configuración"),
            (Lang::It, false) => format!("{n} problema nella configurazione"),
            (Lang::It, true) => format!("{n} problemi nella configurazione"),
        }
    })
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

/// « n fichier(s) de politiques ».
pub fn policy_files(n: usize) -> Text {
    Text::new(|l| {
        let p = plural(l, n as u64);
        match (l, p) {
            (Lang::Fr, false) => format!("{n} fichier de politiques"),
            (Lang::Fr, true) => format!("{n} fichiers de politiques"),
            (Lang::En, false) => format!("{n} policy file"),
            (Lang::En, true) => format!("{n} policy files"),
            (Lang::Es, false) => format!("{n} archivo de políticas"),
            (Lang::Es, true) => format!("{n} archivos de políticas"),
            (Lang::It, false) => format!("{n} file di policy"),
            (Lang::It, true) => format!("{n} file di policy"),
        }
    })
}

/// Nom des profils fournis, comme dans l'interface ; `None` pour les autres.
pub fn profile_name(id: &str) -> Option<Text> {
    Some(match id {
        "enfant" => child(),
        "collegien" => middle(),
        "ado" => teen(),
        "mon_filtrage" => my_filtering(),
        _ => return None,
    })
}
