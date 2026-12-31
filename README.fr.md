<p align="center"><img src="gui/icons/icon.png" width="128" alt="Logo de KidWarden"></p>

# KidWarden – Contrôle parental pour Linux

[English](README.md) | **Français**

**KidWarden** est un logiciel libre de contrôle parental pour Linux. Il filtre les
sites web, limite le temps d'écran, impose la recherche sécurisée et verrouille les
réglages des navigateurs, pour chaque compte de l'ordinateur.

> [!WARNING]
> KidWarden est une préversion (release candidate). Essayez-le d'abord sur une
> machine de test.

<!-- Capture : ajouter docs/screenshot.png, puis décommenter la ligne suivante.
![Fenêtre principale de KidWarden](docs/screenshot.png)
-->

## Fonctions

- **Filtrage web** : listes noires par catégorie (adulte, logiciels malveillants,
  hameçonnage…), vos propres sites bloqués ou permis, ou une liste blanche seule.
- **Temps d'écran** : plages horaires pour chaque jour, temps de session et temps web
  maximum, avec des avertissements à l'écran avant la fin.
- **Recherche sécurisée** : Google, YouTube, Bing, DuckDuckGo, Ecosia, Brave Search,
  Qwant et Lilo.
- **Plus difficile à contourner** : un pare-feu par compte renvoie les requêtes DNS
  vers le filtre, et les politiques des navigateurs coupent le DNS sur HTTPS.
- **Interface graphique et ligne de commande** : modifier un réglage demande le mot de
  passe d'un administrateur.
- **Quatre langues** : français, anglais, espagnol et italien.

## Installation

Les paquets sont prévus pour les PC 64 bits (x86_64). Désinstallez d'abord CTparental
si vous l'utilisez : les deux logiciels se disputent l'adresse du résolveur.

Téléchargez les paquets `kidwarden` et `kidwarden-gui` de votre distribution depuis la
[page des versions](https://github.com/Guillaumeb4731/kidwarden/releases), puis lancez
la commande correspondante dans le dossier de téléchargement :

| Distribution | Commande |
|---|---|
| Debian, Ubuntu, Mint | `sudo apt install ./kidwarden*_amd64.deb` |
| Fedora | `sudo dnf install ./kidwarden*.x86_64.rpm` |
| Arch, CachyOS | `sudo pacman -U ./kidwarden*.pkg.tar.zst` |

Testé sur Fedora 45, Ubuntu 26.04 et CachyOS.

## Premiers pas

1. Ouvrez **KidWarden** depuis le menu des applications et entrez le mot de passe d'un
   administrateur.
2. Vérifiez les catégories bloquées. Le filtrage est actif dès l'installation, pour
   tous les comptes, le vôtre compris. Pour en exempter votre compte, activez les
   comptes privilégiés et marquez-le comme privilégié.
3. Activez les limites de temps pour le compte de votre enfant et réglez ses horaires.

Votre enfant doit avoir son propre compte, sans droits d'administrateur. Les comptes
administrateurs ne sont jamais verrouillés ni coupés par les limites de temps.

Pour vérifier que tout fonctionne :

```sh
kidwardenctl status
```

## Limites connues

- Les navigateurs Flatpak, LibreWolf, Vivaldi et Opera ne lisent pas les politiques
  des navigateurs. KidWarden les signale. Le pare-feu renvoie toujours leurs requêtes DNS
  vers le filtre et bloque les serveurs DNS sur HTTPS connus.
- Hors du mode liste blanche stricte, un site reste joignable directement par son
  adresse IP si cette adresse n'est pas bloquée.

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
- [Architecture et fonctionnement](docs/ARCHITECTURE.md)
- [Compilation, paquets et publication](docs/DEVELOPPEMENT.md)
- [Avancement et suite prévue](docs/AVANCEMENT.md)

## Contribuer

Signalez un bug ou proposez une idée dans les
[tickets](https://github.com/Guillaumeb4731/kidwarden/issues), en français ou en
anglais. Indiquez votre distribution et le résultat de `kidwardenctl status`.

KidWarden est écrit en Rust, avec une interface Tauri et Svelte. Il remplace à terme
les scripts shell de CTparental.

## Licence

[GPL-3.0-or-later](LICENSE)
