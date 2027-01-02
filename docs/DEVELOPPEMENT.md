# Développement et paquets

Compiler, essayer, empaqueter et publier KidWarden.
Retour au [README](../README.fr.md).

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
- active `kidwardend.service`, et avec lui `kidwarden-firewall.service`, puis le démarre
  (une mise à jour le redémarre seulement).

À la désinstallation, il arrête le service et appelle `kidwardend --uninstall`, qui
déverrouille les comptes verrouillés par les horaires, supprime la table nftables et ses
règles enregistrées,
arrête le résolveur, retire les politiques des navigateurs et l'autorité de
certification, et remet la ligne `hosts:` d'origine. `/var/lib/kidwarden` est
supprimé (à la purge pour le deb) ; `/etc/kidwarden` est gardé, sauf purge du deb.
pacman 7.1 lance ces scripts dans un espace réseau séparé : `--uninstall` rejoint d'abord
celui du système, sinon `nft` n'y trouverait pas la table.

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
sudo install -m644 dist/kidwardend.service dist/kidwarden-dnscrypt@.service \
    dist/kidwarden-firewall.service /etc/systemd/system/
sudo install -m644 dist/org.kidwarden.policy /usr/share/polkit-1/actions/
sudo install -m644 dist/kidwarden.desktop /usr/share/applications/
sudo install -m644 gui/icons/icon.png /usr/share/icons/hicolor/256x256/apps/kidwarden.png
sudo systemctl daemon-reload && sudo systemctl enable --now kidwardend
```

Le résolveur demande le paquet `dnscrypt-proxy`. `kidwarden-dnscrypt@.service` ne
s'active pas : c'est le démon qui le démarre. Sur une machine où CTparental est
installé, arrêter d'abord `CTparentaldnscrypt-proxy`, qui écoute sur la même adresse.
