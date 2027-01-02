<p align="center"><img src="gui/icons/icon.png" width="128" alt="KidWarden logo"></p>

# KidWarden – Parental control for Linux

**English** | [Français](README.fr.md)

[![CI](https://github.com/Guillaumeb4731/kidwarden/actions/workflows/rust.yml/badge.svg?branch=main)](https://github.com/Guillaumeb4731/kidwarden/actions/workflows/rust.yml)
[![Release](https://img.shields.io/github/v/release/Guillaumeb4731/kidwarden?include_prereleases)](https://github.com/Guillaumeb4731/kidwarden/releases)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)](LICENSE)

**KidWarden** is a free, open-source parental control app for Linux. It filters
websites, limits screen time, enforces safe search and locks down browser settings,
for each user account on the computer.

> [!WARNING]
> KidWarden is a pre-release (release candidate). Try it on a test machine first.

![KidWarden screen time settings: daily limits and allowed hours for a child account](docs/images/screen-time-en.png)

## Features

- **Web filtering**: blocklists by category (adult, malware, phishing…), your own
  blocked and allowed sites and IP addresses, or an allowlist-only mode.
- **A profile for each child**: three ready-made profiles (Child, Preteen and Teen) that you
  can edit, copy and give to each account.
- **Screen time**: allowed hours for each day, maximum session time and maximum web
  time, with on-screen warnings before time runs out. “My time left” in the applications
  menu tells children how much they have left.
- **Safe search**: Google, YouTube, Bing, DuckDuckGo, Ecosia, Brave Search, Qwant
  and Lilo.
- **Harder to bypass**: a per-account firewall redirects DNS requests to the filter,
  and browser policies turn off DNS over HTTPS.
- **Graphical app and command line**: changes require an administrator password.
- **Four languages**: English, French, Spanish and Italian.

![KidWarden filtering profiles: Child, Preteen and Teen](docs/images/profiles-en.png)

## Installation

Packages are for 64-bit PCs (x86_64). Uninstall CTparental first if you use it: both
tools need the same resolver address.

Download the `kidwarden` and `kidwarden-gui` packages for your distribution from the
[releases page](https://github.com/Guillaumeb4731/kidwarden/releases), then run the
matching command in the download folder:

| Distribution | Command |
|---|---|
| Debian 13+, Ubuntu, Mint | `sudo apt install ./kidwarden*_amd64.deb` |
| Fedora | `sudo dnf install ./kidwarden*.x86_64.rpm` |
| Arch, CachyOS | `sudo pacman -U ./kidwarden*.pkg.tar.zst` |

Tested on Fedora 45 (GNOME), Ubuntu 26.04 (GNOME), Debian 13 (Xfce), Linux Mint 22.3
(Cinnamon) and CachyOS (KDE Plasma). Other versions and distributions have not been
tested yet. Debian 12 is not supported: it does not provide `dnscrypt-proxy`.

To check your downloads, put `SHA256SUMS` from the same release in the folder and run
`sha256sum -c --ignore-missing SHA256SUMS`.

To update, download the new packages and run the same command. Your settings are kept.

## Getting started

1. Open **KidWarden** from the applications menu and enter an administrator password.
2. In **Accounts and schedules**, choose a filtering profile for each child: Child,
   Preteen, Teen, or your own. Filtering starts by itself after installation, once the lists
   have been downloaded. It applies to every account except administrators, with the Preteen
   profile until you choose another one.
3. Turn on time limits for your child's account and set its hours.

Your child should have their own account, without administrator rights. Administrator
accounts are never locked or cut off by time limits.

To check that everything is running:

```sh
kidwardenctl status
```

## Known limits

- Opera, Vivaldi and the Flatpak versions of Firefox, LibreWolf and Zen do not read the
  browser policies. KidWarden reports those it knows about. The firewall still
  redirects their ordinary DNS requests and, in blocklist mode, blocks known
  DNS-over-HTTPS servers.
- The `adult` category blocks every Blogspot blog, even those with no adult content. Add a
  blog's address to the always allowed domains to give access to it.
- Filtering blocks whole sites, not single pages of an allowed site.
- Outside strict allowlist mode, a site can still be reached directly by IP address
  unless that address is blocked.
- KidWarden cannot stop someone who has the administrator password or who starts the
  computer from a USB stick. To prevent the latter,
  [protect startup](docs/DEMARRAGE.en.md) with a password in the BIOS and on the boot
  loader.

## Privacy

KidWarden has no account and no telemetry. Settings and usage counters stay on the
computer, and DNS request logging is off by default. It connects to:

- the servers that provide the filtering lists: Université Toulouse Capitole, GitHub,
  pgl.yoyo.org and the Tor Project;
- the DNS servers you choose, over an encrypted connection. The defaults are Google and
  Cloudflare; you can [change them](docs/CONFIGURATION.en.md#dns-servers).

## Uninstall

| Distribution | Command |
|---|---|
| Debian, Ubuntu, Mint | `sudo apt purge kidwarden-gui kidwarden` |
| Fedora | `sudo dnf remove kidwarden-gui kidwarden` |
| Arch, CachyOS | `sudo pacman -R kidwarden-gui kidwarden` |

This removes the firewall rules and browser policies, and unlocks accounts locked by
KidWarden. On Fedora and Arch, your settings stay in `/etc/kidwarden`.

## Documentation

- [Configuration and command line](docs/CONFIGURATION.en.md)
- [Protecting startup](docs/DEMARRAGE.en.md)
- [Changelog](CHANGELOG.md)

In French:

- [Architecture and internals](docs/ARCHITECTURE.md)
- [Building, packaging and releasing](docs/DEVELOPPEMENT.md)
- [Test results and roadmap](docs/AVANCEMENT.md)

## Contributing

Bug reports and ideas are welcome in the
[issues](https://github.com/Guillaumeb4731/kidwarden/issues), in English or French.
Please include your distribution and the output of `kidwardenctl status`. To
contribute code or a translation, read [CONTRIBUTING.md](CONTRIBUTING.md). Report
security problems privately, as explained in [SECURITY.md](SECURITY.md).

## Credits

KidWarden is written in Rust, with a Tauri and Svelte interface. It takes over the
features of the [CTparental](https://gitlab.com/marsat/CTparental) shell scripts by
Guillaume Marsat. Filtering relies on
[dnscrypt-proxy](https://github.com/DNSCrypt/dnscrypt-proxy) and on the lists of
[Université Toulouse Capitole](https://dsi.ut-capitole.fr/blacklists/).

## License

[GPL-3.0-or-later](LICENSE)
