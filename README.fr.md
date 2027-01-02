<p align="center"><img src="gui/icons/icon.png" width="128" alt="Logo de KidWarden"></p>

# KidWarden – Contrôle parental pour Linux

[English](README.md) | **Français**

[![CI](https://github.com/Guillaumeb4731/kidwarden/actions/workflows/rust.yml/badge.svg?branch=main)](https://github.com/Guillaumeb4731/kidwarden/actions/workflows/rust.yml)
[![Version](https://img.shields.io/github/v/release/Guillaumeb4731/kidwarden?include_prereleases)](https://github.com/Guillaumeb4731/kidwarden/releases)
[![Licence : GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)](LICENSE)

**KidWarden** est un logiciel libre de contrôle parental pour Linux. Il filtre les
sites web, limite le temps d'écran, impose la recherche sécurisée et verrouille les
réglages des navigateurs, pour chaque compte de l'ordinateur.

> [!WARNING]
> KidWarden est une préversion (release candidate). Essayez-le d'abord sur une
> machine de test.

![Temps d'écran dans KidWarden : limites et plages horaires du compte d'un enfant](docs/images/screen-time-fr.png)

## Fonctions

- **Filtrage web** : listes noires par catégorie (adulte, logiciels malveillants,
  hameçonnage…), vos propres sites et adresses IP bloqués ou permis, ou une liste
  blanche seule.
- **Un profil par enfant** : trois profils prêts à l'emploi (Enfant, Collégien et Ado), à
  modifier, à copier et à donner à chaque compte.
- **Temps d'écran** : plages horaires pour chaque jour, temps de session et temps web
  maximum, avec des avertissements à l'écran avant la fin. « Mon temps restant », dans le
  menu des applications, dit à l'enfant ce qu'il lui reste.
- **Recherche sécurisée** : Google, YouTube, Bing, DuckDuckGo, Ecosia, Brave Search,
  Qwant et Lilo.
- **Plus difficile à contourner** : un pare-feu par compte renvoie les requêtes DNS
  vers le filtre, et les politiques des navigateurs coupent le DNS sur HTTPS.
- **Interface graphique et ligne de commande** : modifier un réglage demande le mot de
  passe d'un administrateur.
- **Quatre langues** : français, anglais, espagnol et italien.

![Profils de filtrage de KidWarden : Enfant, Collégien et Ado](docs/images/profiles-fr.png)

## Installation

Les paquets sont prévus pour les PC 64 bits (x86_64). Désinstallez d'abord CTparental
si vous l'utilisez : les deux logiciels se disputent l'adresse du résolveur.

Téléchargez les paquets `kidwarden` et `kidwarden-gui` de votre distribution depuis la
[page des versions](https://github.com/Guillaumeb4731/kidwarden/releases), puis lancez
la commande correspondante dans le dossier de téléchargement :

| Distribution | Commande |
|---|---|
| Debian 13+, Ubuntu, Mint | `sudo apt install ./kidwarden*_amd64.deb` |
| Fedora | `sudo dnf install ./kidwarden*.x86_64.rpm` |
| Arch, CachyOS | `sudo pacman -U ./kidwarden*.pkg.tar.zst` |

Testé sur Fedora 45 (GNOME), Ubuntu 26.04 (GNOME), Debian 13 (Xfce), Linux Mint 22.3
(Cinnamon) et CachyOS (KDE Plasma). Les autres versions et distributions n'ont pas encore
été essayées. Debian 12 n'est pas prise en charge : elle ne fournit pas `dnscrypt-proxy`.

Pour vérifier vos téléchargements, placez le fichier `SHA256SUMS` de la même version
dans le dossier et lancez `sha256sum -c --ignore-missing SHA256SUMS`.

Pour mettre à jour, téléchargez les nouveaux paquets et relancez la même commande. Vos
réglages sont gardés.

## Premiers pas

1. Ouvrez **KidWarden** depuis le menu des applications et entrez le mot de passe d'un
   administrateur.
2. Dans **Comptes et horaires**, choisissez un profil de filtrage pour chaque enfant :
   Enfant, Collégien, Ado ou un profil à vous. Le filtrage démarre de lui-même après
   l'installation, une fois les listes téléchargées. Il s'applique à tous les comptes, sauf
   aux administrateurs, avec le profil Collégien tant que vous n'en choisissez pas un autre.
3. Activez les limites de temps pour le compte de votre enfant et réglez ses horaires.

Votre enfant doit avoir son propre compte, sans droits d'administrateur. Les comptes
administrateurs ne sont jamais verrouillés ni coupés par les limites de temps.

Pour vérifier que tout fonctionne :

```sh
kidwardenctl status
```

## Limites connues

- Opera et Vivaldi, ainsi que Firefox, LibreWolf et Zen en Flatpak, ne lisent pas les
  politiques des navigateurs. KidWarden signale ceux qu'il connaît. Le pare-feu renvoie
  toujours leurs requêtes DNS ordinaires vers le filtre et, en mode liste noire, bloque
  les serveurs DNS sur HTTPS connus.
- La catégorie `adult` bloque tous les blogs Blogspot, même ceux qui n'ont rien d'adulte.
  Ajoutez l'adresse d'un blog aux domaines toujours permis pour y donner accès.
- Le filtrage bloque des sites entiers, pas des pages précises d'un site permis.
- Hors du mode liste blanche stricte, un site reste joignable directement par son
  adresse IP si cette adresse n'est pas bloquée.
- KidWarden n'arrête pas une personne qui connaît le mot de passe d'un administrateur
  ou qui démarre l'ordinateur sur une clé USB. Pour ce second cas,
  [protégez le démarrage](docs/DEMARRAGE.md) par un mot de passe au BIOS et au chargeur
  de démarrage.

## Vie privée

KidWarden ne demande pas de compte en ligne et n'envoie aucune statistique. Les réglages
et les compteurs de temps restent sur l'ordinateur, et le journal des requêtes DNS est
désactivé par défaut. Il se connecte :

- aux serveurs qui fournissent les listes de filtrage : université Toulouse Capitole,
  GitHub, pgl.yoyo.org et le projet Tor ;
- aux serveurs DNS que vous choisissez, par une connexion chiffrée. Par défaut, ce sont
  ceux de Google et de Cloudflare ; vous pouvez
  [les changer](docs/CONFIGURATION.md#serveurs-dns).

## Désinstallation

| Distribution | Commande |
|---|---|
| Debian, Ubuntu, Mint | `sudo apt purge kidwarden-gui kidwarden` |
| Fedora | `sudo dnf remove kidwarden-gui kidwarden` |
| Arch, CachyOS | `sudo pacman -R kidwarden-gui kidwarden` |

Les règles du pare-feu et les politiques des navigateurs sont retirées, et les comptes
verrouillés par KidWarden sont déverrouillés. Sur Fedora et Arch, vos réglages restent
dans `/etc/kidwarden`.

## Documentation

- [Configuration et ligne de commande](docs/CONFIGURATION.md)
- [Protéger le démarrage](docs/DEMARRAGE.md)
- [Architecture et fonctionnement](docs/ARCHITECTURE.md)
- [Compilation, paquets et publication](docs/DEVELOPPEMENT.md)
- [Vérifications et suite prévue](docs/AVANCEMENT.md)
- [Journal des versions](CHANGELOG.md) (en anglais)

## Contribuer

Signalez un bug ou proposez une idée dans les
[tickets](https://github.com/Guillaumeb4731/kidwarden/issues), en français ou en
anglais. Indiquez votre distribution et le résultat de `kidwardenctl status`. Pour
proposer du code ou une traduction, lisez [CONTRIBUTING.md](CONTRIBUTING.md). Signalez
un problème de sécurité en privé, comme l'explique [SECURITY.md](SECURITY.md).

## Remerciements

KidWarden est écrit en Rust, avec une interface Tauri et Svelte. Il reprend les fonctions
des scripts shell de [CTparental](https://gitlab.com/marsat/CTparental), de Guillaume
Marsat. Le filtrage s'appuie sur
[dnscrypt-proxy](https://github.com/DNSCrypt/dnscrypt-proxy) et sur les listes de
l'[université Toulouse Capitole](https://dsi.ut-capitole.fr/blacklists/).

## Licence

[GPL-3.0-or-later](LICENSE)
