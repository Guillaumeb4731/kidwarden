# KidWarden en Rust : démon, commande et interface Tauri

Ce dépôt remplace à terme les scripts shell de CTparental. Il est en cours de
développement. Il télécharge les listes, fait tourner le résolveur filtrant, tient
le pare-feu, applique les horaires et pose les politiques des navigateurs et la
recherche sécurisée. Il s'installe par les paquets `kidwarden` et `kidwarden-gui`
(deb, rpm, Arch) et parle français, anglais, espagnol et italien.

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
       - écrit les règles du résolveur, le démarre et l'arrête (D-Bus systemd)
       - charge la table nftables inet kidwarden (nft)
       - décompte le temps, verrouille les comptes, ferme les sessions (logind)
                     |
       kidwarden-dnscrypt.service : dnscrypt-proxy
       127.0.0.10:54 et [::1]:54, compte systemd éphémère (DynamicUser)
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
   [dist/org.kidwarden.policy](dist/org.kidwarden.policy). La règle est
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

## Configuration

Le fichier est `/etc/kidwarden/kidwarden.toml`, et
[core/src/config.rs](core/src/config.rs) le documente champ par champ.

```toml
version = 1

[filtering]
enabled = true
mode = "blacklist"              # ou "whitelist"
blacklist = ["adult", "malware", "phishing"]
blocked_domains = ["exemple.com"]
allowed_domains = ["wikipedia.org"]
strict_whitelist = false        # liste blanche : adresses IP des sites permis seulement
allowed_addresses = []          # toujours joignables : ["192.168.1.20", "192.168.1.0/24"]
blocked_addresses = []          # bloquées pour tous les comptes, root compris

[safesearch]
google = true
youtube = true

[browsers]
block_doh = true                # DNS sur HTTPS des navigateurs interdit

[dns]
servers = ["google", "cloudflare"]   # noms de la liste publique de dnscrypt-proxy
log = false                          # journal des requêtes dans /var/log/kidwarden-dnscrypt

[time_limits]
enabled = true
# hors du temps web ; valeur par défaut : les réseaux locaux
uncounted_addresses = ["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "fc00::/7", "fe80::/10"]

[users.enfant]
time_limits = true

[users.enfant.schedule.monday]
minutes = 120                   # temps de session maximum
web_minutes = 60                # temps web maximum
hours = ["08:00-12:00", "14:00-20:00"]
```

Le fichier se modifie à la main :

- **Prise en compte** : le démon le relit dès qu'il change.
- **Fichier invalide** : le démon garde la version précédente et signale l'erreur
  dans `kidwardenctl status` et dans l'interface.
- **Écriture par le démon** : elle est atomique (fichier temporaire puis renommage).
- **Modifications concurrentes** : chaque version porte un numéro de révision. Si la
  configuration a changé entre la lecture et l'enregistrement, l'enregistrement est
  refusé (conflit) au lieu d'écraser l'autre modification.

## Compiler

Le démon, `kidwardenctl` et les tests ne demandent qu'un compilateur C (pour
`ring`, la cryptographie TLS) :

```sh
cargo test
cargo build --release -p kidwardend -p kidwardenctl
```

Pour des binaires utilisables sur toutes les distributions, la CI compile sur
Debian 12 (glibc 2.34 au plus). Elle n'utilise pas musl : son résolveur DNS
abandonne quand la requête IPv6 échoue, ce qui est le cas du serveur FTP de
Toulouse. glibc suit aussi la configuration de la machine (nsswitch,
systemd-resolved, /etc/hosts).

```sh
docker run --rm -v "$PWD":/repo -w /repo rust:1-bookworm \
  cargo build --release -p kidwardend -p kidwardenctl
```

L'interface demande WebKitGTK 4.1, et Node.js 22.12 ou plus (avec npm) pour compiler ses pages :

| Distribution | Paquets |
|---|---|
| Debian, Ubuntu, Mint | `libwebkit2gtk-4.1-dev build-essential` |
| Fedora | `webkit2gtk4.1-devel` |
| Arch | `webkit2gtk-4.1 base-devel` |

```sh
(cd gui/ui && npm ci && npm run build)     # vérifie les types, écrit gui/ui/dist
cargo build --release -p kidwarden-gui     # produit target/release/kidwarden
```

Node.js ne sert qu'à la compilation : les pages sont intégrées au binaire. Après une
modification dans `gui/ui/src`, relancer `npm run build` puis `cargo`.

`cargo build` sans `-p` ne compile pas l'interface (elle est hors de
`default-members`). Sans WebKitGTK sur le poste, on peut la compiler dans un
conteneur Arch.

```sh
docker run --rm -v "$PWD":/repo -w /repo archlinux:latest sh -c \
  'pacman -Syu --noconfirm --needed webkit2gtk-4.1 rust base-devel nodejs npm && (cd gui/ui && npm ci && npm run build) && cargo build -p kidwarden-gui'
```

### Pages de l'interface (`gui/ui/src`)

| Dossier | Rôle |
|---|---|
| `App.svelte` | menu, page affichée, relecture périodique de l'état |
| `lib/` | logique sans affichage : démon et état partagé (`store.svelte.ts`), saisie (`parse.ts`), textes |
| `lib/types.ts` | messages du démon ; à modifier en même temps que `core/src/protocol.rs`, `config.rs`, `lists.rs` et `schedule.rs` |
| `components/` | morceaux d'écran |
| `pages/` | une page par entrée du menu |

La CSP de `tauri.conf.json` ignore les attributs `style="…"` : les styles vont dans
`style.css`.

## Essayer sans rien installer

Les compilations de débogage acceptent `--insecure-allow-all`, qui autorise toutes
les connexions sans polkit. Cette option n'existe pas dans les binaires `--release`.

```sh
cargo run -p kidwardend -- --config /tmp/kw/kidwarden.toml \
    --socket /tmp/kw/kidwardend.sock --lists-dir /tmp/kw/lists --insecure-allow-all
cargo run -p kidwardenctl -- --socket /tmp/kw/kidwardend.sock status
(cd gui/ui && npm ci && npm run build)
KIDWARDEN_SOCKET=/tmp/kw/kidwardend.sock cargo run -p kidwarden-gui
```

## Paquets

`packaging/build.sh` fait les paquets dans `packaging/out` : il compile les pages de
l'interface (npm), puis les binaires, les `.deb` et les `.rpm` dans un conteneur
Docker Debian 12 (`packaging/Dockerfile`, glibc 2.36 : les binaires tournent sur
toute distribution récente), et enfin les paquets Arch avec `makepkg`, dans un
conteneur Arch si la machine n'en a pas.

| Paquet | Contenu |
|---|---|
| `kidwarden` | `kidwardend`, `kidwardenctl`, services systemd, action polkit |
| `kidwarden-gui` | interface Tauri, lanceur et icônes ; demande `kidwarden` de même version |

À l'installation, le paquet `kidwarden` :

- appelle `kidwardend --setup`, qui retire `resolve` de la ligne `hosts:` de
  `/etc/nsswitch.conf` (la ligne d'origine est gardée dans
  `/var/lib/kidwarden/setup.json`) ;
- active et démarre `kidwardend.service` (une mise à jour le redémarre seulement).

À la désinstallation, il arrête le service et appelle `kidwardend --uninstall`, qui
déverrouille les comptes verrouillés par les horaires, supprime la table nftables,
arrête le résolveur, retire les politiques des navigateurs et l'autorité de
certification, et remet la ligne `hosts:` d'origine. `/var/lib/kidwarden` est
supprimé (à la purge pour le deb) ; `/etc/kidwarden` est gardé, sauf purge du deb.

### Versions et publication

La version de référence est celle de `Cargo.toml`, au format SemVer. Le reste en
découle (`packaging/version.sh`) :

| Où | Préversion | Version finale |
|---|---|---|
| `Cargo.toml`, `tauri.conf.json`, `package.json` | `0.1.0-rc.1` | `0.1.0` |
| Tag git et release GitHub | `v0.1.0-rc.1` | `v0.1.0` |
| deb et rpm | `0.1.0~rc.1-1` | `0.1.0-1` |
| Arch | `0.1.0rc1-1` | `0.1.0-1` |

Pour publier :

```sh
packaging/version.sh 0.1.0-rc.1        # écrit la version dans tous les fichiers
git commit -am "Version 0.1.0-rc.1"    # puis fusion dans main
git tag -a v0.1.0-rc.1 -m "KidWarden 0.1.0-rc.1"   # sur main
git push origin v0.1.0-rc.1
```

Le tag lance `.github/workflows/release.yml` : il vérifie que le tag correspond à
`Cargo.toml`, construit les paquets et les joint à une release GitHub avec leurs
sommes SHA-256. Un tag avec un tiret donne une préversion. Un tag publié ne se
déplace pas : en cas de problème, passer à la version suivante. Lancé à la main, le
workflow construit les paquets sans rien publier.

Les paquets ne touchent pas à CTparental : le désinstaller avant d'installer
KidWarden, les deux se disputent l'adresse du résolveur.

## Installer à la main (machine de test)

```sh
sudo install -m755 kidwardend kidwardenctl kidwarden /usr/bin/
sudo install -m644 dist/kidwardend.service dist/kidwarden-dnscrypt.service /etc/systemd/system/
sudo install -m644 dist/org.kidwarden.policy /usr/share/polkit-1/actions/
sudo install -m644 dist/kidwarden.desktop /usr/share/applications/
sudo install -m644 gui/icons/icon.png /usr/share/icons/hicolor/256x256/apps/kidwarden.png
sudo systemctl daemon-reload && sudo systemctl enable --now kidwardend
```

Le résolveur demande le paquet `dnscrypt-proxy`. `kidwarden-dnscrypt.service` ne
s'active pas : c'est le démon qui le démarre. Sur une machine où CTparental est
installé, arrêter d'abord `CTparentaldnscrypt-proxy`, qui écoute sur la même adresse.

## Commande `kidwardenctl`

```
kidwardenctl status | categories | users
kidwardenctl config show | check FICHIER | apply FICHIER | edit
kidwardenctl filter on|off
kidwardenctl mode blacklist|whitelist
kidwardenctl strict on|off
kidwardenctl time-limits on|off
kidwardenctl lists | lists update
kidwardenctl dns | firewall | browsers | safesearch | hours
```

Dans un terminal sans agent polkit (une session ssh par exemple), `kidwardenctl`
lance l'agent texte `pkttyagent` le temps de demander le mot de passe.

## Listes de filtrage

Le démon télécharge et prépare lui-même les listes dans `/var/lib/kidwarden/lists`.
Il remplace `CTparental -dl`, `CTblgen`, le minuteur `CTparentalaup` et la
préparation faite par `adapt`.

- **Université Toulouse Capitole** : l'archive `blacklists.tar.gz` est récupérée
  par FTP, en IPv4 (le serveur n'a pas d'IPv6). Sa somme MD5 est vérifiée avec
  `MD5SUM.LST`, ce que le shell ne faisait pas. L'archive n'est retéléchargée que si
  cette somme change.
- **Catégories générées** (`ct_doh_dot_doq`, `pgl_yoyo_org`, `tor_nodes`) : les
  sources publiques sont lues en HTTPS. Si une source ne répond pas, ou renvoie une
  liste anormalement courte, sa dernière version valable est reprise.
- **Catégories livrées avec KidWarden** : `adultsearchengine`, `ctparental` et
  `wctparental` sont intégrées au binaire.
- **Tri des lignes** : chaque ligne devient un nom de domaine (`domains`), une
  adresse IPv4 (`ipv4`) ou IPv6 (`ipv6`), ou elle est écartée (nom invalide,
  sous-domaines blogspot).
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

## Résolveur filtrant (dnscrypt-proxy)

Le démon remplace `dnscryptproxyon`, `catChoice` et `reabdomaine`. Il écrit dans
`/var/lib/kidwarden/dnscrypt` :

| Fichier | Contenu |
|---|---|
| `dnscrypt-proxy.toml` | configuration : écoute, serveurs (`[dns]`), cache, journaux |
| `blocked-names.txt` | liste noire : domaines des catégories choisies et `blocked_domains` ; liste blanche : `*.*`, tout nom |
| `allowed-names.txt` | `allowed_domains`, plus les catégories choisies en mode liste blanche |
| `cloaking-rules.txt` | recherche sécurisée et nom de vérification |
| `applied.json` | empreinte de ce qui est en place |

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
- **IPv6** : le démon écoute sur `[::1]:54`. CTparental ajoutait `fd00::127:10` à
  `lo` par systemd-networkd, ce qui n'est plus utile. Sans adresse IPv6 globale, les
  réponses AAAA sont vides, comme avant.
- **Reste du shell non repris** : la liste blanche ajoutait les dépôts apt et le
  serveur de Toulouse. Root et les services système ne passeront pas par le
  résolveur filtrant (règles du pare-feu par compte), donc c'est inutile.

## Pare-feu (nftables)

Le démon remplace `nftablesreload` et `nftablesbuild` pour le filtrage. Il charge une
seule table, `inet kidwarden`, d'un bloc (`nft -f -`, une transaction). Il la retire
quand le filtrage est désactivé.

- **Comptes filtrés** : tous les comptes humains (uid entre `UID_MIN` et `UID_MAX`,
  avec un dossier personnel). Quand `[privileged]` est activé, les comptes marqués
  `privileged = true` ne le sont pas. Root et les services système ne le sont jamais.
- **Pour ces comptes** :
  - les requêtes DNS (port 53, UDP et TCP, vers n'importe quel serveur) sont
    renvoyées au résolveur filtrant ;
  - DNS-over-TLS et DNS-over-QUIC (port 853) sont rejetés, ce que le shell ne
    faisait pas ;
  - en mode liste noire, les adresses IPv4 et IPv6 des catégories choisies sont
    rejetées. Les doublons sont retirés et les réseaux qui se chevauchent fusionnés.
    Les adresses de la boucle locale sont toujours écartées. Celles de
    `allowed_addresses` restent joignables, sauf vers le port 853. Cela n'ouvre que
    l'adresse : le nom d'un site bloqué le reste.
- **Adresses bloquées** (`blocked_addresses`) : rejetées en sortie et ignorées en
  entrée pour tous les comptes, privilégiés, root et services compris, tant que le
  filtrage est activé. Elles l'emportent sur les adresses permises : on peut permettre
  un réseau et y bloquer un appareil. Le fichier équivalent du shell ne servait
  qu'avec le pare-feu complet `IPRULES`.
- **Quand** : comme pour le résolveur, toutes les 60 s et après chaque changement.
  Les règles ne sont rechargées que si la configuration, les listes ou les comptes
  ont changé. Un nouveau compte est donc filtré dans la minute. Une table supprimée
  à la main est remise.
- **Liste blanche stricte** (`strict_whitelist`, désactivée par défaut) : la liste
  blanche seule ne filtre que les noms ; un accès direct par adresse IP passe. En mode
  strict, un compte filtré ne joint que :
  - les adresses que le résolveur vient de donner pour un nom permis. Ses requêtes DNS
    passent par un relais du démon (`127.0.0.10:55` et `[::1]:55`, `daemon/src/relay.rs`),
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
  Elle servira aux pages HTTPS de la recherche sécurisée. Une contrainte de noms la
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
  fichier au JSON invalide n'est pas modifié ; l'erreur est signalée.
- **Chromium, Google Chrome, Brave, Edge, snap Chromium** : un fichier
  `kidwarden.json` dans leur dossier `policies/managed` : `DnsOverHttpsMode` à
  `off`, `CACertificates` (l'autorité), `ForceGoogleSafeSearch` et
  `ForceYouTubeRestrict`, en plus du résolveur.
- **Détection** : un navigateur est pris en compte s'il est installé ou si son dossier
  de politiques existe. Le démon revérifie après chaque enregistrement et toutes les
  5 minutes : un navigateur installé ensuite est couvert, les fichiers d'un navigateur
  retiré sont supprimés, avec les dossiers que le démon avait créés.
- **Hors d'atteinte** : les Flatpak (Firefox, Chromium, Chrome, Brave, Edge,
  LibreWolf, Opera, Tor Browser), LibreWolf, Vivaldi et Opera ne lisent pas ces
  politiques. Le démon les signale dans `kidwardenctl browsers` et dans l'interface.
  Le pare-feu continue de rejeter le port 853 et les adresses des serveurs DoH connus.
- **Non repris** : l'import de l'autorité dans chaque profil par `certutil`
  (`FIREFOXCERTUTIL`, `CHROMIUMCERTUTIL`), qui posait problème avec le mot de passe
  principal de Firefox ; les politiques suffisent.
- **systemd** : l'unité permet au démon d'écrire dans `/etc` (politiques, magasin de
  certificats), dans `/usr/local/share/ca-certificates` et `/var/lib/ca-certificates`.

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
- **Quand** : filtrage activé et au moins un de ces moteurs coché. Les réglages sont
  relus à chaque requête ; le serveur s'arrête quand aucun moteur n'est à rediriger.
- **Port 80 occupé** (serveur web écoutant sur toutes les adresses) : seul HTTPS est
  redirigé, et c'est signalé. Les navigateurs ouvrent ces moteurs en HTTPS.
- **Comptes non filtrés** : root et les comptes privilégiés n'utilisent pas le
  résolveur filtrant ; ils gardent les vrais moteurs.
- `kidwardenctl safesearch` et la page Recherche sécurisée montrent l'état.

## Horaires et temps maximum

Le démon remplace `updatetimelogin`, `readTimeFILECONF`, pam_time et les minuteurs
`CTparentalskill` et `CTparentalnotify`. Ils s'appliquent quand `[time_limits]` est
activé, aux comptes qui ont `time_limits = true`. Chaque minute :

- **Décompte** : une minute de session si le compte a une session ouverte (logind,
  état « active » ou « online »). Une minute de navigation s'il a une connexion
  établie vers le port 80 ou 443 hors boucle locale : TCP, ou UDP pour QUIC et
  HTTP/3. Les connexions vers `uncounted_addresses` ne comptent pas : par défaut les
  réseaux locaux, pour la box ou un serveur de la maison. Un appareil joint par une
  adresse IPv6 publique est à ajouter. Le shell avait le fichier `nohcoutip`, sans
  les réseaux locaux. Les compteurs sont dans `/var/lib/kidwarden/hours.json` et repartent de
  zéro à minuit, heure locale.
- **Hors des plages, ou temps de session épuisé** : le compte est verrouillé
  (`usermod -L`) et ses sessions sont fermées (logind `TerminateUser`).
  - Le verrouillage remplace pam_time : plus de fichiers PAM à modifier selon la
    distribution.
  - usermod est lancé par `systemd-run`, hors du bac à sable du démon, qui ne peut
    pas écrire `/etc/shadow`.
  - Le compte est déverrouillé dès qu'il retrouve le droit : nouvelle plage,
    lendemain, horaires modifiés ou désactivés. Seuls les comptes verrouillés par
    le démon sont déverrouillés.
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
- **Administrateurs** : un compte des groupes `wheel`, `sudo` ou `admin` est décompté
  mais jamais verrouillé ni coupé, pour ne pas perdre l'accès à la machine.

`kidwardenctl hours` et la page Comptes et horaires montrent l'utilisation du jour.

## Avancement

Fait :

- fondations :
  - configuration TOML et sa validation ;
  - démon, socket et autorisation polkit ;
  - `kidwardenctl` ;
  - interface (état, catégories, domaines, recherche sécurisée, comptes et horaires,
    mises à jour).
- listes de filtrage : téléchargement, préparation, mise à jour automatique.
- résolveur filtrant : fichiers de dnscrypt-proxy, service piloté par le démon,
  surveillance.
- pare-feu : table nftables des comptes filtrés.
- horaires : décompte, verrouillage, fermeture des sessions, avertissements.
- navigateurs : autorité de certification locale, magasin du système, politiques de
  Firefox et de Chromium.
- recherche sécurisée de Brave Search, Qwant et Lilo : redirections servies par le
  démon en HTTPS.
- tests :
  - tests unitaires ;
  - tests d'intégration du démon réel ;
  - polkit vérifié sur Fedora : administrateur accepté, mauvais mot de passe refusé ;
  - téléchargement réel des listes sous systemd, vérifié sur Fedora ;
  - résolveur et pare-feu vérifiés sur Fedora (avec firewalld) : un compte filtré
    est redirigé même s'il interroge 8.8.8.8, ses adresses bloquées et le port 853
    sont rejetés, root et les comptes privilégiés passent.
  - horaires vérifiés sur Fedora avec une vraie session : décompte, navigation
    coupée au bout du temps web, compte verrouillé et session fermée à la fin de la
    plage, déverrouillage quand les horaires changent.
  - avertissements des horaires vus dans une session GNOME, sur Fedora 45 et Ubuntu
    26.04 : chacun remplace le précédent, deux de la même minute sont réunis, et un
    avertissement fermé n'empêche pas le suivant. Vus aussi sous KDE Plasma (CachyOS).
  - navigateurs vérifiés sur Fedora 45 (Firefox 162, Chromium 159) : politiques
    chargées (`about:policies`, `chrome://policy`), autorité approuvée par les deux
    navigateurs et par OpenSSL, certificat hors de la contrainte de noms refusé,
    `policies.json` de l'administrateur rendu intact au retrait.
  - recherche sécurisée vérifiée sur Fedora 45 avec un compte filtré : Firefox et
    Chromium arrivent sur `safe.search.brave.com` et `www.qwantjunior.com` sans
    alerte de certificat ; root garde les vrais moteurs.
  - navigateurs et recherche sécurisée vérifiés aussi sur Ubuntu 26.04, avec les
    snaps de Firefox (154) et de Chromium (159) : politiques chargées, autorité
    approuvée, redirections suivies, retrait propre (`update-ca-certificates
    --fresh`).
  - liste blanche stricte vérifiée sur Fedora 45 et Ubuntu 26.04 : site permis
    accessible, accès direct par adresse refusé (sauf root), adresse refermée quand le
    site est retiré, accès retrouvé après un redémarrage du démon et refus maintenu
    quand il est arrêté.
  - adresses vérifiées sur Fedora 45, Ubuntu 26.04 et CachyOS : adresse bloquée refusée
    à tous les comptes, root compris ; adresse permise joignable malgré sa catégorie ;
    serveur du réseau local non décompté, et joignable une fois le temps web épuisé.
  - sur CachyOS (Arch, KDE Plasma, ufw actif) : paquets installés, réglages de la liste
    blanche stricte dans l'interface, et Firefox en mode strict (Wikipédia avec ses
    images ; site interdit et accès direct par adresse refusés).
  - paquets vérifiés sur Fedora 45 (rpm) et Ubuntu 26.04 (deb), sur des machines
    neuves : service démarré, `resolve` retiré, listes, résolveur et pare-feu en
    place ; mise à jour, puis désinstallation (et purge) qui remettent
    `nsswitch.conf` et retirent politiques, autorité et table nftables. Paquets
    Arch installés et retirés dans un conteneur.
- paquets `kidwarden` et `kidwarden-gui` : deb, rpm, Arch.
- traductions : français, anglais, espagnol et italien pour l'interface,
  `kidwardenctl`, les messages du démon et le catalogue des catégories.
  - vérifiées sur Fedora 45 et Ubuntu 26.04 (paquets) : `kidwardenctl` dans les
    quatre langues et ses replis (`LANGUAGE`, locale C, langue non traduite),
    problèmes de configuration dans la langue du client, journal du démon dans
    celle du système, interface en espagnol et en italien (catégories comprises).

À faire : le reste du shell (paragraphes « Reste du shell non repris » plus haut), et :

- l'export et l'import de la configuration dans l'interface (`-exp`, `-imp`) ;
  `kidwardenctl config show` et `config apply` le font en ligne de commande ;
- la synchronisation entre un serveur et des postes clients (`-srvon`, `-syncon`,
  `-csync`) ;
- le mot de passe de GRUB (`-grubPon`), qui dépend du chargeur de démarrage.
