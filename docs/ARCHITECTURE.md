# Architecture et fonctionnement

Fonctionnement interne de KidWarden : contrôle parental pour Linux.
Retour au [README](../README.fr.md).

KidWarden reprend les fonctions de [CTparental](https://gitlab.com/marsat/CTparental),
écrit en shell. Les noms comme `dnscryptproxyon` ou `IPRULES` désignent ses fonctions et
ses réglages, « le shell » désigne ses scripts.

## Architecture

```
 interface Tauri (kidwarden)      kidwardenctl
   utilisateur normal          utilisateur ou root
            \                        /
             \   socket Unix, JSON  /
              v                    v
     /run/kidwarden/kidwardend.sock  (0666)
                     |
              kidwardend (root)
       - identifie le client (uid, pid)
       - demande l'autorisation à polkit
       - seul à écrire /etc/kidwarden/kidwarden.toml
       - télécharge les listes de filtrage
       - écrit les règles des résolveurs, les démarre et les arrête (D-Bus systemd)
       - charge la table nftables inet kidwarden (nft)
       - décompte le temps, verrouille les comptes, ferme les sessions (logind)
                     |
       kidwarden-dnscrypt@PROFIL.service : un dnscrypt-proxy par profil
       127.0.0.10 et [::1], ports 225 à 240, compte systemd éphémère (DynamicUser)
```

| Crate | Rôle |
|---|---|
| `core` | modèle de configuration (TOML), validation, horaires, protocole, catalogue des catégories |
| `client` | client du socket, partagé par `kidwardenctl` et l'interface |
| `daemon` | `kidwardend`, le démon root |
| `ctl` | `kidwardenctl`, administration en ligne de commande |
| `gui` | `kidwarden`, interface graphique Tauri 2 ; pages en Svelte 5 et TypeScript dans `gui/ui` |

## Qui peut modifier les réglages

L'interface ne tourne **pas** en root. Wayland refuse les applications graphiques
lancées en root, et un moteur web en root serait une large surface d'attaque.

Les droits sont vérifiés par le démon :

1. Tout le monde peut se connecter au socket. Le noyau donne au démon l'uid et le
   pid du client (`SO_PEERCRED`), qu'aucun client ne peut falsifier.
2. Les opérations publiques (`status`, `catalog`) ne donnent rien de sensible.
3. Lire ou modifier la configuration demande un `authenticate`. Le démon interroge
   polkit sur l'action `org.kidwarden.manage`, voir
   [dist/org.kidwarden.policy](../dist/org.kidwarden.policy). La règle est
   `auth_admin_keep` : la fenêtre système demande le mot de passe d'un
   administrateur (groupe `sudo` ou `wheel` selon la distribution), et polkit le
   garde quelques minutes.
4. L'autorisation vaut pour la connexion : l'interface garde la sienne ouverte et
   ne redemande pas le mot de passe à chaque enregistrement.
5. root est autorisé d'office, par exemple `sudo kidwardenctl …`.

Un compte enfant peut ouvrir l'interface, mais il ne passe pas l'écran
d'authentification sans le mot de passe d'un administrateur.

## Langues

Français, anglais, espagnol et italien ; anglais pour toute autre langue.

- **Interface et `kidwardenctl`** : langue de la session, lue comme gettext
  (`LANGUAGE` si la locale n'est pas C, puis `LC_ALL`, `LC_MESSAGES`, `LANG`).
- **Messages du démon** (erreurs, état, problèmes de configuration, descriptions
  des catégories) : envoyés dans les quatre langues (`Text` de
  `core/src/i18n.rs`) ; chaque client affiche la sienne. Le démon n'a donc pas à
  connaître la langue de ses clients.
- **Journal du démon et `--setup`/`--uninstall`** : langue du système
  (`/etc/locale.conf` ou `/etc/default/locale`, transmise par systemd).
- **Notifications aux enfants** (fin de session, temps web) : langue de la session
  du compte, lue dans l'environnement de son gestionnaire systemd ; à défaut, celle
  du système.

Textes Rust : macro `texts!` (`core/src/i18n.rs`) dans un module `texts.rs` par
programme ; chaque langue est obligatoire et chaque paramètre doit paraître dans
chaque traduction, sinon la compilation échoue. Textes de l'interface :
`gui/ui/src/lib/i18n/{fr,en,es,it}.ts`, le français fait référence et
`svelte-check` refuse une clé manquante. Ajouter une langue : une variante de
`Lang`, une traduction dans chaque `texts!` et un fichier dans `lib/i18n`.

## Listes de filtrage

Le démon télécharge et prépare lui-même les listes dans `/var/lib/kidwarden/lists`.
Il remplace `CTparental -dl`, `CTblgen`, le minuteur `CTparentalaup` et la
préparation faite par `adapt`.

- **Université Toulouse Capitole** : l'archive `blacklists.tar.gz` est récupérée en
  HTTPS, ou par FTP si le HTTPS échoue, en IPv4 dans les deux cas (le serveur n'a pas
  d'IPv6). Sa somme MD5 est vérifiée avec `MD5SUM.LST`, ce que le shell ne faisait pas.
  L'archive n'est retéléchargée que si cette somme change. Le FTP n'est ni chiffré ni
  authentifié : le journal du démon signale chaque repli.
- **Catégories générées** (`ct_doh_dot_doq`, `pgl_yoyo_org`, `tor_nodes`) : les
  sources publiques sont lues en HTTPS. Si une source ne répond pas, ou renvoie une
  liste anormalement courte, sa dernière version valable est reprise.
- **Catégories livrées avec KidWarden** : `adultsearchengine`, `kidwarden_pub` et
  `kidwarden_systeme` sont intégrées au binaire. Jusqu'à la 0.1.0-rc.6, les deux
  dernières s'appelaient `ctparental` et `wctparental` : le démon convertit la
  configuration et les listes déjà téléchargées. Quand une nouvelle version change ces
  catégories, le démon les met à jour à son démarrage, sans réseau.
- **`adultsearchengine`** : moteurs dont la recherche sécurisée ne peut pas être imposée
  par le DNS. S'y ajoutent des adresses secondaires de moteurs sûrs : `html` et `lite` de
  DuckDuckGo, `www2` et `www4` de Bing. La liste n'est pas exhaustive, surtout pour les
  instances de SearXNG, qui sont nombreuses et changent souvent.
- **Tri des lignes** : chaque ligne devient un nom de domaine (`domains`), une
  adresse IPv4 (`ipv4`) ou IPv6 (`ipv6`), ou elle est écartée (nom invalide ou sans
  point, sous-domaines blogspot). Cinq règles ajoutées avec la catégorie `adult`
  remplacent ce qui est écarté : `*.blogspot.*`, pour plus de trois millions de blogs
  nommés dans les listes, et les extensions `*.adult`, `*.porn`, `*.sex` et `*.xxx`, que
  Toulouse bloque en entier. Un site placé dans `allowed_domains` reste accessible.
- **Non repris** : les fichiers `urls` (environ 42 000 pages précises, surtout dans
  `malware`) et `expressions` de Toulouse. Le DNS ne voit que le nom du site, et bloquer
  le site entier pour une page serait excessif.
- **Mise en service** : une génération est construite à côté de l'ancienne, puis le
  lien `current` bascule d'un coup. Une coupure ne laisse jamais de listes à moitié
  écrites.
- **Usage des catégories** : Toulouse marque certaines catégories à la fois
  « black » et « white » (chat, webmail, bank…). Elles sont proposées dans les deux
  modes. Le shell les réservait à la liste blanche.
- **Quand** : la mise à jour automatique (`[updates]`) tourne tous les
  `interval_days` jours. Le premier téléchargement est fait même sans mise à jour
  automatique, puisque le filtrage en a besoin. Après un échec, le démon réessaie au
  bout d'une heure. `kidwardenctl lists update` et le bouton de l'interface lancent
  une mise à jour à la demande.

## Résolveurs filtrants (dnscrypt-proxy)

Le démon remplace `dnscryptproxyon`, `catChoice` et `reabdomaine`. Chaque profil de
filtrage a son résolveur, `kidwarden-dnscrypt@ID.service`, et ses fichiers dans
`/var/lib/kidwarden/dnscrypt/ID` :

| Fichier | Contenu |
|---|---|
| `dnscrypt-proxy.toml` | configuration : écoute, serveurs (`[dns]`), cache, journaux |
| `blocked-names.txt` | liste noire : domaines des catégories choisies et `blocked_domains` ; liste blanche : `*.*`, tout nom |
| `allowed-names.txt` | `allowed_domains`, plus les catégories choisies en mode liste blanche |
| `cloaking-rules.txt` | recherche sécurisée et nom de vérification |
| `applied.json` | empreinte de ce qui est en place |

- **Un résolveur par profil** : chaque profil reçoit un emplacement de 0 à 15, gardé dans
  `/var/lib/kidwarden/dnscrypt/profiles.json`. Son résolveur écoute sur le port 225 plus
  l'emplacement. Une liste noire occupe environ 280 Mo de mémoire, une liste blanche 15 Mo :
  seul tourne le résolveur d'un profil dont un compte a une session ouverte. Quand la
  dernière session se ferme, ou après un redémarrage, les derniers utilisés restent prêts. À l'ouverture de
  session d'un autre profil, son DNS répond au bout de trois à quatre secondes en liste noire. Un programme
  qui demande un nom pendant ce temps peut attendre sa nouvelle tentative, cinq secondes.
  Limite : un compte filtré sans session (tâche planifiée) peut ne pas avoir de DNS.
- **Quand** : au démarrage du démon, après un enregistrement, après une mise à jour
  des listes, et toutes les 60 s (fichier modifié à la main, réseau). Les fichiers
  sont réécrits, et le résolveur redémarré, seulement si l'empreinte a changé :
  configuration, listes, réseau. Un redémarrage du démon ne coupe donc pas le DNS.
- **Arrêt** : filtrage désactivé, ou listes pas encore téléchargées.
- **Surveillance** : le démon envoie au résolveur une requête pour
  `ready.kidwarden.invalid`, à laquelle une règle répond `127.0.0.10` : l'état
  « répond » de `kidwardenctl dns` et de l'interface. Si le service s'arrête, le
  démon le relance à la vérification suivante ; après un échec, il attend 5 minutes.
- **Recherche sécurisée par le DNS** : Google, YouTube (mode restreint modéré), Bing,
  DuckDuckGo et Ecosia. Brave Search, Qwant et Lilo sont renvoyés vers `127.0.0.11`,
  où le démon sert leur redirection (voir plus bas).
- **IPv6** : les résolveurs écoutent aussi sur `[::1]`. CTparental ajoutait `fd00::127:10` à
  `lo` par systemd-networkd, ce qui n'est plus utile. Sans adresse IPv6 globale, les
  réponses AAAA sont vides, comme avant.
- **Reste du shell non repris** : la liste blanche ajoutait les dépôts apt et le
  serveur de Toulouse. Root et les services système ne passent pas par le
  résolveur filtrant (règles du pare-feu par compte), donc c'est inutile.

## Pare-feu (nftables)

Le démon remplace `nftablesreload` et `nftablesbuild` pour le filtrage. Il charge une
seule table, `inet kidwarden`, d'un bloc (`nft -f -`, une transaction). Il la retire
quand le filtrage est désactivé.

- **Comptes filtrés** : tous les comptes humains (uid entre `UID_MIN` et `UID_MAX`,
  avec un dossier personnel) et ceux d'un annuaire, sauf les privilégiés. Un compte suit
  son réglage `privileged` ; sans réglage, un administrateur (`wheel`, `sudo`, `admin`) est privilégié
  tant qu'il a ses droits, relus à chaque passage. Root et les services système ne sont
  jamais filtrés.
- **Pour ces comptes** :
  - les requêtes DNS (port 53, UDP et TCP, vers n'importe quel serveur) sont
    renvoyées au résolveur de leur profil ; celles qui ne le sont pas sont rejetées (la
    redirection ne vaut que pour les nouvelles connexions : une requête partie du même
    port qu'une requête récente d'un compte non filtré y échapperait) ;
  - DNS-over-TLS et DNS-over-QUIC (port 853) sont rejetés, ce que le shell ne
    faisait pas ;
  - en mode liste noire, les adresses IPv4 et IPv6 des catégories du profil sont
    rejetées. Les doublons sont retirés et les réseaux qui se chevauchent fusionnés.
    Les adresses de la boucle locale sont toujours écartées. Celles de
    `allowed_addresses` restent joignables, sauf vers le port 853. Cela n'ouvre que
    l'adresse : le nom d'un site bloqué le reste.
- **Un jeu de règles par profil** : des ensembles et des chaînes numérotés selon
  l'emplacement (`filtered_N`, `denied_N_v4`…). Un compte filtré inconnu suit le profil par
  défaut. Les adresses affichées par `kidwardenctl firewall` additionnent tous les profils.
- **Adresses bloquées** (`blocked_addresses`) : rejetées en sortie pour les comptes du
  profil, tant que le filtrage est activé. Elles l'emportent sur les adresses permises :
  on peut permettre un réseau et y bloquer un appareil. Jusqu'à la 0.1.0-rc.7, elles
  l'étaient pour tous les comptes, root compris.
- **Étendue des règles** (`daemon/src/accounts.rs`, `core/src/users.rs`) : les règles portent
  sur des plages d'uid. Tout uid de compte humain est filtré, même inconnu : un compte
  d'annuaire ou tout juste créé l'est dès sa première connexion. En sont retirés :
  - les comptes privilégiés, et leurs uid subordonnés (`/etc/subuid`, conteneurs). Ceux
    d'un compte filtré restent filtrés : sinon `unshare` ou `podman` suffirait pour
    échapper aux règles ;
  - les comptes de `/etc/passwd` sans dossier personnel, et les plages que systemd réserve
    aux services et aux écrans de connexion.

  Le compte invité de LightDM a un uid de compte système : il est reconnu à son nom
  `guest-…` et à son dossier dans `/tmp`. Les comptes d'annuaire sont demandés un par un à
  `getent` (sessions ouvertes, propriétaires des dossiers de `/home`, comptes de la
  configuration, membres de `wheel`, `sudo` et `admin`), sans lister l'annuaire ; leurs
  groupes viennent de `getent initgroups`.
- **Quand** : comme pour le résolveur, toutes les 60 s et après chaque changement.
  Les règles ne sont rechargées que si la configuration, les listes ou les comptes
  ont changé. Un changement de `/etc/passwd`, `/etc/group` ou `/etc/subuid`, ou une ouverture de
  session, est vu en une seconde. Une table supprimée à la main est remise.
- **Démarrage de la machine** : le démon enregistre les règles chargées dans
  `/var/lib/kidwarden/firewall.nft`, et `kidwarden-firewall.service` les recharge avant
  le réseau, comme `CTparentalfirewall.service`. Le démon démarre plus tard et les
  remplace sans attendre le résolveur. Jusqu'à ce que celui-ci réponde, les comptes
  filtrés n'ont pas de DNS. `systemctl disable kidwardend` désactive les deux services ;
  si le démon ne démarre pas, les dernières règles restent appliquées.
- **Liste blanche stricte** (`strict_whitelist`, désactivée par défaut) : la liste
  blanche seule ne filtre que les noms ; un accès direct par adresse IP passe. En mode
  strict, un compte filtré ne joint que :
  - les adresses que le résolveur vient de donner pour un nom permis. Ses requêtes DNS
    passent par un relais du démon (`127.0.0.10` et `[::1]`, port 288 plus
    l'emplacement du profil, `daemon/src/relay.rs`),
    qui ouvre ces adresses pour une heure avant de transmettre la réponse. Il ramène la
    durée de vie des réponses à 60 s : les clients redemandent souvent, et retrouvent
    leurs adresses après un rechargement des règles ;
  - les adresses des catégories permises et celles de `allowed_addresses` (serveur ou
    imprimante de la maison ; le réseau local n'est pas permis d'office) ;
  - la boucle locale, et les connexions déjà établies.

  Il remplace `WHITEIPONLY`, qui n'autorisait que les adresses des catégories : les
  listes de Toulouse en ont 191 pour 72 476 domaines permis, presque tous les sites
  permis étaient donc coupés. Limites : un site interdit hébergé à la même adresse
  qu'un site permis (CDN) reste joignable par qui connaît cette adresse ; les
  programmes qui n'utilisent pas le DNS (jeux, appels vidéo, pair à pair) ne
  fonctionnent plus. Le DNS des comptes filtrés s'arrête avec le démon.
- **Contournement par nss-resolve** : sur Fedora et Ubuntu, la ligne `hosts:` de
  `/etc/nsswitch.conf` contient souvent `resolve`. Les programmes résolvent alors les
  noms par systemd-resolved, en D-Bus, sans passer par le port 53. L'installation de
  CTparental retirait ce mot. Les paquets le retirent (`kidwardend --setup`) ; à
  défaut, le démon le signale dans `kidwardenctl status` et dans l'interface.
- **Reste du shell non repris** :
  - le pare-feu complet `IPRULES` (tout fermé sauf quelques ports) ;
  - les journaux nftables et ceux des connexions de session, gardés un an (`-logon`).

## Navigateurs

Le démon remplace `CActparental`, `cajsonfirefox` et `cajsonchromium`. Quand le
filtrage est activé, il pose ce qui suit, et le retire quand le filtrage est
désactivé. `kidwardend --remove-browsers` retire tout (désinstallation).

- **Autorité de certification locale** : créée par le démon (ECDSA P-256, 10 ans),
  sans openssl, dans `/var/lib/kidwarden/browsers/ca`, clé lisible par root seulement.
  Elle signe le certificat des pages HTTPS de la recherche sécurisée. Une contrainte de noms la
  limite à `search.brave.com`, `qwant.com` et `search.lilo.org` : même volée, sa clé
  ne permet pas d'usurper un autre site. Elle est recréée quand cette liste change ou
  qu'il lui reste moins d'un an.
- **Magasin du système** : l'autorité est ajoutée comme ancre de confiance, puis le
  magasin régénéré :

  | Distribution | Dossier | Commande |
  |---|---|---|
  | Arch | `/etc/ca-certificates/trust-source/anchors` | `update-ca-trust` |
  | Fedora, RHEL, Mageia | `/etc/pki/ca-trust/source/anchors` | `update-ca-trust extract` |
  | openSUSE | `/etc/pki/trust/anchors` | `update-ca-certificates` |
  | Debian, Ubuntu, Mint | `/usr/local/share/ca-certificates` | `update-ca-certificates` |

- **Firefox** (`/etc/firefox/policies/policies.json`, et `/etc/firefox-esr` pour
  l'ESR de Debian) : `DNSOverHTTPS` désactivé et verrouillé, et `SecurityDevices`
  charge le module p11-kit-trust, qui donne à Firefox les autorités du système.
  Firefox ne lit qu'un fichier de politiques : le démon y pose ses clés sans toucher
  aux autres, part du fichier de la distribution (`distribution/policies.json`)
  quand celui de `/etc` n'existe pas, et remet les valeurs d'origine au retrait. Un
  fichier au JSON invalide n'est pas modifié ; l'erreur est signalée. LibreWolf et Zen
  installés en paquet sont traités de même, dans `/etc/librewolf` et `/etc/zen`.
- **Chromium, Google Chrome, Brave, Edge, snap Chromium** : un fichier
  `kidwarden.json` dans leur dossier `policies/managed` : `DnsOverHttpsMode` à
  `off`, `CACertificates` (l'autorité), `ForceGoogleSafeSearch` et
  `ForceYouTubeRestrict`, en plus du résolveur. Les Flatpak de Chrome, Brave et Edge
  lisent le même fichier : ils ont accès au `/etc` du système et leur lanceur y reprend
  les politiques à chaque démarrage. Celui de Chromium lit une extension Flatpak : le
  démon la crée dans `/var/lib/flatpak/extension`, sous le nom
  `org.chromium.Chromium.Extension.kidwarden`.
- **Profils** : ces politiques valent pour tout l'ordinateur. Celles de la recherche
  sécurisée ne sont posées que si tous les profils en usage la demandent ; sinon le
  résolveur de chaque profil s'en charge seul.
- **Détection** : un navigateur est pris en compte s'il est installé ou si son dossier
  de politiques existe sans avoir été créé par le démon. Le démon revérifie après chaque
  enregistrement et toutes les 5 minutes : un navigateur installé ensuite est couvert,
  les fichiers d'un navigateur retiré sont supprimés, avec les dossiers que le démon
  avait créés.
- **Hors d'atteinte** : les Flatpak de Firefox, LibreWolf, Opera, Vivaldi, Zen et Tor
  Browser, ainsi qu'Opera et Vivaldi, ne lisent pas ces politiques. Le démon les
  signale dans `kidwardenctl browsers` et dans l'interface. Le pare-feu continue de
  rejeter le port 853 et les adresses des serveurs DoH connus.
- **Non repris** : l'import de l'autorité dans chaque profil par `certutil`
  (`FIREFOXCERTUTIL`, `CHROMIUMCERTUTIL`), qui posait problème avec le mot de passe
  principal de Firefox ; les politiques suffisent.
- **systemd** : l'unité permet au démon d'écrire dans `/etc` (politiques, magasin de
  certificats), dans `/usr/local/share/ca-certificates` et dans `/var/lib`
  (magasin d'openSUSE, extension du Flatpak de Chromium).

## Recherche sécurisée de Brave Search, Qwant et Lilo

Ces moteurs n'ont pas d'adresse « sécurisée » à donner par le DNS : il faut changer
de page. Le résolveur répond `127.0.0.11` pour leur nom, et le démon y écoute en
HTTP (port 80) et en HTTPS (port 443). Il remplace le serveur web (lighttpd, nginx)
que CTparental configurait pour ces redirections.

| Nom | Redirigé vers |
|---|---|
| `search.brave.com` | `safe.search.brave.com`, même chemin (recherche stricte imposée) |
| `www.qwant.com`, `qwant.com` | `www.qwantjunior.com/?q=…` |
| `search.lilo.org` | `www.qwantjunior.com/?q=…` |

- **Certificat** : un seul, pour ces quatre noms, signé par l'autorité locale (voir
  Navigateurs), valable 397 jours, gardé en mémoire et refait au démarrage du démon,
  quand l'autorité change ou à 30 jours de l'expiration.
- **Redirection** : `302 Found` sans cache, pour qu'un moteur décoché redevienne
  accessible aussitôt. Pour Qwant Junior, seul le paramètre de recherche `q` est
  gardé.
- **Quand** : filtrage activé et au moins un de ces moteurs coché dans un profil en usage. Les réglages sont
  relus à chaque requête ; le serveur s'arrête quand aucun moteur n'est à rediriger.
- **Port 80 occupé** (serveur web écoutant sur toutes les adresses) : seul HTTPS est
  redirigé, et c'est signalé. Les navigateurs ouvrent ces moteurs en HTTPS.
- **Comptes non filtrés** : root et les comptes privilégiés n'utilisent pas le
  résolveur filtrant ; ils gardent les vrais moteurs.
- `kidwardenctl safesearch` et la page Recherche sécurisée montrent l'état.

## Horaires et temps maximum

Le démon remplace `updatetimelogin`, `readTimeFILECONF`, pam_time et les minuteurs
`CTparentalskill` et `CTparentalnotify`. Ils s'appliquent quand `[time_limits]` est
activé, aux comptes qui ont `time_limits = true`, sauf aux administrateurs. Chaque minute :

- **Décompte** : une minute de session si le compte a une session ouverte (logind,
  état « active » ou « online »). Une minute de navigation s'il a une connexion
  établie vers le port 80 ou 443 hors boucle locale : TCP, ou UDP pour QUIC et
  HTTP/3. Les connexions vers `uncounted_addresses` ne comptent pas : par défaut les
  réseaux locaux, pour la box ou un serveur de la maison. Un appareil joint par une
  adresse IPv6 publique est à ajouter. Le shell avait le fichier `nohcoutip`, sans
  les réseaux locaux. Les compteurs sont dans `/var/lib/kidwarden/hours.json` et repartent de
  zéro à minuit, heure locale.
- **Hors des plages, ou temps de session épuisé** : le compte est verrouillé
  (`usermod -L -e 1`) et ses sessions sont fermées, dès
  leur ouverture si elle a lieu hors horaires (signal `SessionNew` de logind).
  - Fermeture : les programmes du compte reçoivent SIGTERM, puis SIGKILL après 5 secondes ;
    `TerminateUser` de logind ne passe qu'ensuite, pour ce qui reste. Utilisé seul, il
    arrête aussi l'auxiliaire de SDDM, qui laisse alors un écran noir, sans connexion
    possible.
  - `-L` verrouille le mot de passe, `-e 1` fait expirer le compte : sans cela, un compte
    sans mot de passe (groupe `nopasswdlogin` de Linux Mint) ou en connexion automatique
    pourrait rouvrir une session. Exception : un compte en connexion automatique avec GDM
    n'expire pas, car GDM n'affiche alors plus d'écran de connexion, pour personne. Au démarrage hors horaires, sa session s'ouvre donc quelques secondes
    avant d'être fermée. La date d'expiration d'origine est notée dans
    `hours.json` avant le verrouillage, et rendue ensuite.
  - Le verrouillage remplace pam_time : plus de fichiers PAM à modifier selon la
    distribution.
  - usermod est lancé par `systemd-run`, hors du bac à sable du démon, qui ne peut
    pas écrire `/etc/shadow`.
  - Le compte est déverrouillé dès qu'il retrouve le droit : nouvelle plage,
    lendemain, horaires modifiés ou désactivés. Seuls les comptes verrouillés par
    le démon sont déverrouillés.
  - Au démarrage, `kidwardend --unlock-due` (`ExecStartPre`) le fait avant l'écran de
    connexion, pour que la connexion automatique marche le matin.
- **Temps de navigation épuisé** : le pare-feu coupe tout le réseau de ce compte,
  sauf la boucle locale et `uncounted_addresses`.
- **Avertissements** : notification sur le bureau à 10, 5, 2 et 1 minute de la
  fermeture, et à 10, 5 et 1 minute de la fin du temps de navigation. Chaque
  avertissement remplace le précédent, que GNOME garderait à l'écran devant les
  suivants ; deux avertissements de la même minute forment un seul message. Le démon se
  relance sous l'identité du compte (`kidwardend --notify`) pour joindre son bus
  D-Bus de session : `notify-send` n'est plus nécessaire.
- **Plages** : la fin est exclue, la session est fermée à l'heure de fin. `23:59` va
  jusqu'à minuit.
- **Administrateurs** : un compte des groupes `wheel`, `sudo` ou `admin` n'est ni
  décompté, ni averti, ni verrouillé, pour ne pas perdre l'accès à la machine.

`kidwardenctl hours` et la page Comptes et horaires montrent l'utilisation du jour de tous
les comptes, à un administrateur. À une connexion non autorisée, le démon ne donne que les
horaires du compte qui demande : c'est ce qu'affiche `kidwardenctl time-left`, et l'entrée
de menu « Mon temps restant » (`dist/kidwarden-time-left.desktop`) qui le montre en
notification. Elle remplace `CTparentalnotify 1`.
