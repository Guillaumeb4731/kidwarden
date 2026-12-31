<p align="center"><img src="gui/icons/icon.png" width="128" alt="KidWarden logo"></p>

# KidWarden – Parental control for Linux

**English** | [Français](README.fr.md)

**KidWarden** is a free, open-source parental control app for Linux. It filters
websites, limits screen time, enforces safe search and locks down browser settings,
for each user account on the computer.

> [!WARNING]
> KidWarden is a pre-release (release candidate). Try it on a test machine first.

<!-- Screenshot: add docs/screenshot.png, then uncomment the next line.
![KidWarden main window](docs/screenshot.png)
-->

## Features

- **Web filtering**: blocklists by category (adult, malware, phishing…), your own
  blocked and allowed sites, or an allowlist-only mode.
- **Screen time**: allowed hours for each day, maximum session time and maximum web
  time, with on-screen warnings before time runs out.
- **Safe search**: Google, YouTube, Bing, DuckDuckGo, Ecosia, Brave Search, Qwant
  and Lilo.
- **Harder to bypass**: a per-account firewall redirects DNS requests to the filter,
  and browser policies turn off DNS over HTTPS.
- **Graphical app and command line**: changes require an administrator password.
- **Four languages**: English, French, Spanish and Italian.

## Installation

Packages are for 64-bit PCs (x86_64). Uninstall CTparental first if you use it: both
tools need the same resolver address.

Download the `kidwarden` and `kidwarden-gui` packages for your distribution from the
[releases page](https://github.com/Guillaumeb4731/kidwarden/releases), then run the
matching command in the download folder:

| Distribution | Command |
|---|---|
| Debian, Ubuntu, Mint | `sudo apt install ./kidwarden*_amd64.deb` |
| Fedora | `sudo dnf install ./kidwarden*.x86_64.rpm` |
| Arch, CachyOS | `sudo pacman -U ./kidwarden*.pkg.tar.zst` |

Tested on Fedora 45, Ubuntu 26.04 and CachyOS.

## Getting started

1. Open **KidWarden** from the applications menu and enter an administrator password.
2. Check the blocked categories. Filtering is on as soon as KidWarden is installed,
   for every user account, yours included. To exempt your own account, turn on
   privileged accounts and mark it as privileged.
3. Turn on time limits for your child's account and set its hours.

Your child should have their own account, without administrator rights. Administrator
accounts are never locked or cut off by time limits.

To check that everything is running:

```sh
kidwardenctl status
```

## Known limits

- Flatpak browsers, LibreWolf, Vivaldi and Opera do not read the browser policies.
  KidWarden reports them. The firewall still redirects their DNS requests and blocks
  known DNS-over-HTTPS servers.
- Outside strict allowlist mode, a site can still be reached directly by IP address
  unless that address is blocked.

## Uninstall

| Distribution | Command |
|---|---|
| Debian, Ubuntu, Mint | `sudo apt purge kidwarden-gui kidwarden` |
| Fedora | `sudo dnf remove kidwarden-gui kidwarden` |
| Arch, CachyOS | `sudo pacman -R kidwarden-gui kidwarden` |

This removes the firewall rules and browser policies, and unlocks accounts locked by
KidWarden. On Fedora and Arch, your settings stay in `/etc/kidwarden`.

## Documentation

The technical documentation is in French:

- [Configuration and command line](docs/CONFIGURATION.md)
- [Architecture and internals](docs/ARCHITECTURE.md)
- [Building, packaging and releasing](docs/DEVELOPPEMENT.md)
- [Progress and roadmap](docs/AVANCEMENT.md)

## Contributing

Bug reports and ideas are welcome in the
[issues](https://github.com/Guillaumeb4731/kidwarden/issues), in English or French.
Please include your distribution and the output of `kidwardenctl status`.

KidWarden is written in Rust, with a Tauri and Svelte interface. It aims to replace
the CTparental shell scripts.

## License

[GPL-3.0-or-later](LICENSE)
