# Configuration

Fichier de configuration et ligne de commande de KidWarden.
[English](CONFIGURATION.en.md) | **Français** · Retour au [README](../README.fr.md).

L'interface graphique suffit pour l'usage courant. Le fichier et la commande servent à
sauvegarder les réglages, à les copier sur un autre ordinateur ou à administrer à distance.

## Fichier `kidwarden.toml`

Le fichier est `/etc/kidwarden/kidwarden.toml`. Exemple :

```toml
version = 2

[filtering]
enabled = true
default_profile = "collegien"

[profiles.enfant]
mode = "whitelist"
whitelist = ["kidwarden_systeme", "liste_bu"]
allowed_domains = ["lumni.fr", "vikidia.org"]

[profiles.collegien]
mode = "blacklist"
blacklist = ["adult", "malware", "phishing", "social_networks"]
blocked_domains = ["exemple.com"]

[profiles.collegien.safesearch]
google = true
youtube = true

[time_limits]
enabled = true

[users.lea]
profile = "enfant"
time_limits = true

[users.lea.schedule.monday]
minutes = 120
web_minutes = 60
hours = ["08:00-12:00", "14:00-20:00"]
```

Une clé absente prend sa valeur par défaut. Une clé inconnue est refusée.

### Filtrage : `[filtering]`

| Clé | Par défaut | Rôle |
|---|---|---|
| `enabled` | `true` | active le filtrage |
| `default_profile` | `"collegien"` | profil des comptes filtrés pour lesquels aucun n'est choisi |

### Profils : `[profiles.ID]`

Un profil regroupe des règles de filtrage, à donner à un ou plusieurs comptes. `ID` se
compose de lettres minuscules, de chiffres et de `_`, 32 caractères au plus. Il peut y avoir
16 profils. Trois sont fournis ; vous pouvez les modifier, les copier et les
réinitialiser, mais pas les supprimer. Le démon remet celui qui manque dans le fichier :

| Profil | Règles |
|---|---|
| `enfant` | liste blanche : quelques sites pour enfants et les sites permis de la liste de Toulouse |
| `collegien` | liste noire : 34 catégories, dont les réseaux sociaux, les messageries et les forums |
| `ado` | liste noire : 29 catégories, dont les sites pour adultes et les sites malveillants |

| Clé | Par défaut | Rôle |
|---|---|---|
| `name` | absent | nom affiché, 40 caractères au plus |
| `mode` | `"blacklist"` | `"blacklist"` : tout est permis sauf ce qui est bloqué ; `"whitelist"` : tout est bloqué sauf ce qui est permis |
| `blacklist` | 29 catégories | catégories bloquées en mode liste noire |
| `whitelist` | `[]` | catégories permises en mode liste blanche |
| `blocked_domains` | `[]` | sites toujours bloqués, sous-domaines compris |
| `allowed_domains` | `[]` | sites toujours permis, sous-domaines compris |
| `strict_whitelist` | `false` | en liste blanche, refuse aussi l'accès direct par adresse IP |
| `allowed_addresses` | `[]` | adresses ou réseaux toujours joignables, par exemple `"192.168.1.20"` ou `"192.168.1.0/24"` |
| `blocked_addresses` | `[]` | adresses ou réseaux bloqués ; ils l'emportent sur les adresses permises |

`kidwardenctl categories` donne le nom et la description des catégories.

### Recherche sécurisée : `[profiles.ID.safesearch]`

`google`, `youtube`, `bing`, `duckduckgo`, `qwant`, `brave`, `ecosia` et `lilo` valent
tous `true` par défaut.

Les politiques des navigateurs valent pour tout l'ordinateur. Elles n'imposent donc la
recherche sécurisée de Google et de YouTube que si tous les profils utilisés la demandent.
Sinon, seul le filtre DNS l'impose, aux comptes concernés.

### Navigateurs : `[browsers]`

| Clé | Par défaut | Rôle |
|---|---|---|
| `block_doh` | `true` | interdit le DNS sur HTTPS dans les navigateurs, qui contournerait le filtre |

### Serveurs DNS

Section `[dns]` :

| Clé | Par défaut | Rôle |
|---|---|---|
| `servers` | `["google", "cloudflare"]` | serveurs utilisés, par leur nom dans la [liste publique de dnscrypt-proxy](https://dnscrypt.info/public-servers) ; 1 à 16 |
| `log` | `false` | journal des requêtes, un dossier par profil dans `/var/log/kidwarden-dnscrypt` |

### Mise à jour des listes : `[updates]`

| Clé | Par défaut | Rôle |
|---|---|---|
| `auto` | `true` | met les listes à jour automatiquement |
| `interval_days` | `7` | intervalle en jours, de 1 à 30 |

### Horaires : `[time_limits]`

| Clé | Par défaut | Rôle |
|---|---|---|
| `enabled` | `false` | active les horaires et les temps maximum |
| `uncounted_addresses` | réseaux locaux | adresses qui ne comptent pas dans le temps web et restent joignables quand il est épuisé |

Les réseaux locaux par défaut sont `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`,
`fc00::/7` et `fe80::/10`.

### Comptes : `[users.NOM]`

| Clé | Par défaut | Rôle |
|---|---|---|
| `profile` | profil par défaut | profil de filtrage de ce compte ; en donner un à un administrateur le filtre |
| `privileged` | selon les droits du compte | `true` : ce compte n'est pas filtré ; `false` : il l'est |
| `time_limits` | `false` | applique les horaires à ce compte, si `[time_limits]` est activé |

Sans les clés `profile` et `privileged`, un administrateur (membre de `wheel`, `sudo` ou `admin`) n'est
pas filtré et les autres comptes le sont. Un compte qui perd ses droits est filtré de
nouveau dans la minute. `time_limits` est sans effet sur un administrateur.

Le compte invité et les comptes d'un annuaire (LDAP, Active Directory, systemd-homed) sont
filtrés dès leur première connexion. Un compte d'annuaire apparaît dans l'interface une fois
qu'il a ouvert une session ; les horaires ferment ses sessions, sans verrouiller son mot de
passe.

### Fichier d'une version 0.1.0

Les versions 0.1.0 n'avaient qu'un seul filtrage pour tous les comptes. Au premier
démarrage, le démon en fait un profil, `mon_filtrage`, donné par défaut : rien ne change pour
les comptes, et les trois profils fournis s'ajoutent. L'ancien fichier est gardé à côté, sous
le nom `kidwarden.toml.v1`. L'import et `config apply` acceptent aussi ces anciens fichiers.

### Limites par jour : `[users.NOM.schedule.JOUR]`

`JOUR` va de `monday` à `sunday`. Un jour absent n'a aucune limite.

| Clé | Rôle |
|---|---|
| `minutes` | temps de session maximum dans la journée |
| `web_minutes` | temps web maximum dans la journée, au plus `minutes` |
| `hours` | plages autorisées, 4 au plus ; la session est fermée à l'heure de fin, et `23:59` va jusqu'à minuit |

## Modifier le fichier à la main

- **Prise en compte** : le démon le relit dès qu'il change.
- **Fichier invalide** : le démon garde la version précédente et signale l'erreur
  dans `kidwardenctl status` et dans l'interface.
- **Écriture par le démon** : elle est atomique (fichier temporaire puis renommage).
- **Modifications concurrentes** : chaque version porte un numéro de révision. Si la
  configuration a changé entre la lecture et l'enregistrement, l'enregistrement est
  refusé (conflit) au lieu d'écraser l'autre modification.

## Commande `kidwardenctl`

| Commande | Rôle |
|---|---|
| `status` | état du démon et du filtrage |
| `categories` | catégories connues |
| `users` | comptes de l'ordinateur et leur profil |
| `user NOM profile ID` | donne un profil à un compte |
| `user NOM default` | retire ce choix : profil par défaut, ou pas de filtrage pour un administrateur |
| `user NOM unfiltered` | ne filtre pas ce compte |
| `profiles` | profils, leur mode et les comptes qui les utilisent |
| `profile show ID` | affiche un profil |
| `profile copy ID NOUVEAU [NOM]` | copie un profil sous un nouvel identifiant |
| `profile rename ID NOM` | change le nom affiché |
| `profile delete ID` | supprime un profil ajouté que personne n'utilise |
| `profile reset ID` | remet un profil fourni comme à l'installation |
| `profile default ID` | choisit le profil par défaut |
| `profile mode ID blacklist\|whitelist` | change le mode d'un profil |
| `profile strict ID on\|off` | active ou désactive la liste blanche stricte d'un profil |
| `config show` | affiche la configuration |
| `config check FICHIER` | vérifie un fichier sans l'appliquer |
| `config apply FICHIER` | vérifie puis applique un fichier |
| `config edit` | modifie la configuration dans `$EDITOR` |
| `filter on\|off` | active ou suspend le filtrage |
| `time-limits on\|off` | active ou suspend les horaires |
| `lists`, `lists update` | état des listes, mise à jour immédiate |
| `dns`, `firewall`, `browsers`, `safesearch` | état de chaque partie |
| `hours` | temps utilisé aujourd'hui par chaque compte limité (mot de passe d'un administrateur) |
| `time-left` | temps qu'il reste au compte qui la lance, sans mot de passe ; `--notify` l'affiche en notification, comme « Mon temps restant » dans le menu des applications |

Lire ou modifier la configuration demande le mot de passe d'un administrateur. Dans un
terminal sans agent polkit (une session ssh par exemple), `kidwardenctl` lance l'agent
texte `pkttyagent` le temps de le demander.

### Sauvegarder et restaurer

Dans l'interface, la page « Sauvegarde » exporte les réglages dans un fichier et les importe.
L'import ignore les comptes et les catégories absents de cet ordinateur, et ne change rien
avant « Enregistrer ». Le fichier est le même qu'en ligne de commande :

```sh
kidwardenctl config show > kidwarden-sauvegarde.toml
kidwardenctl config apply kidwarden-sauvegarde.toml
```

En ligne de commande, les comptes cités dans le fichier doivent exister : sinon,
adaptez d'abord les sections `[users.NOM]`.
