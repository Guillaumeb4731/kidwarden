# Changelog

Changes that matter to users. Every version is on the
[releases page](https://github.com/Guillaumeb4731/kidwarden/releases).

## Unreleased

- “My time left” has its own icon, with a clock, to tell it apart from KidWarden in the
  applications menu.

## 1.0.0-rc.3 (2027-01-02)

- Settings from the 0.1.0 versions are no longer converted: the daemon refuses their
  configuration file, and so does importing one. Settings saved by 1.0.0-rc.1 and rc.2 still
  work.

## 1.0.0-rc.2 (2027-01-02)

- The three supplied profiles (Child, Preteen and Teen) can no longer be deleted, only edited,
  copied and reset. One deleted with 1.0.0-rc.1 comes back as first installed.

## 1.0.0-rc.1 (2027-01-02)

- New: filtering profiles. Each child can have their own rules: categories, sites, addresses
  and safe search. Three profiles are supplied (Child, Preteen and Teen); you can edit them,
  copy them and create your own, 16 at most.
- Updating keeps your filtering: it becomes the “My filtering” profile, used by default. The
  previous settings file is kept as `/etc/kidwarden/kidwarden.toml.v1`.
- New installations start with the Preteen profile, which also blocks social networks,
  messaging, forums, file hosting and lingerie sites.
- `kidwardenctl`: new `profiles`, `profile` and `user` commands. They replace `mode` and
  `strict`, which are now set for each profile.
- Each profile has its own DNS resolver, which runs only when one of its accounts is logged
  in. Two children logged in at once with two blocklist profiles need about 280 MB more
  memory.
- Fixed: on Arch and CachyOS, removing KidWarden left its firewall rules in place until the
  next restart, and filtered accounts could no longer open websites.

## 0.1.0-rc.16 (2027-01-02)

- Fixed: on Arch and CachyOS, removing KidWarden left its firewall rules in place until the
  next restart, and filtered accounts could no longer open websites.

## 0.1.0-rc.15 (2027-01-01)

- Fixed: adult Blogspot blogs were not blocked, although the filtering lists name millions
  of them. The `adult` category now blocks every Blogspot blog; add a blog to the always
  allowed domains to give access to it.
- Fixed: the `adult` category now blocks every `.adult`, `.porn`, `.sex` and `.xxx` site, as
  the Toulouse list asks. Only the sites listed by name were blocked.
- Fixed: a few listed names with a misplaced hyphen were ignored.
- The `adultsearchengine` category now covers more search engines, such as Startpage, Mojeek,
  Dogpile and all Yandex addresses.
- Fixed: safe search could be avoided through other DuckDuckGo, Bing and Google addresses.

## 0.1.0-rc.14 (2027-01-01)

- Browser policies now also apply to the Flatpak versions of Chrome, Chromium, Brave and
  Edge, which were reported as out of reach.
- They also apply to LibreWolf and Zen installed from a package.
- The Flatpak versions of Zen and Vivaldi are now reported as out of reach.
- Fixed: under KDE, LibreWolf could be reported although it was not installed.
- Fixed: the policy file of an uninstalled browser was not removed. Neither was the copy of
  the distribution's own Firefox policies when KidWarden was removed.

## 0.1.0-rc.13 (2027-01-01)

- Fixed: with the SDDM login screen (KDE), the screen stayed black after time limits closed a
  session, and nobody could log in until the computer was restarted.
- A session opened outside the allowed hours is now closed within a few seconds, instead of
  up to a minute.
- Accounts with automatic login under KDE are now refused outside the allowed hours. Under
  GNOME, they are still logged in for a few seconds when the computer starts.

## 0.1.0-rc.12 (2027-01-01)

- Fixed: outside the allowed hours, an account without a password (as Linux Mint allows)
  could log in again for a few seconds at a time. The account now also expires until it is
  allowed again. Accounts with automatic login under GNOME or KDE are still logged in
  briefly when the computer starts, then logged out.
- After a new installation, the filtering lists are downloaded right away instead of two
  minutes later.

## 0.1.0-rc.11 (2027-01-01)

- The “Status” page advises protecting startup with a password in the BIOS and on the boot
  loader, and links to a new [step-by-step guide](docs/DEMARRAGE.en.md).
- The “Development version” notice is gone from the “Status” page.

## 0.1.0-rc.10 (2027-01-01)

- New “Backup” page: export the settings to a file, and import them, for example on another
  computer. The file is the same as with `kidwardenctl config show` and `config apply`.

## 0.1.0-rc.9 (2027-01-01)

- “My time left” in the applications menu (or `kidwardenctl time-left`) tells children how
  much computer and browsing time they have left, without a password.
- The time used by other accounts is no longer visible without an administrator password:
  `kidwardenctl hours` now asks for it.

## 0.1.0-rc.8 (2027-01-01)

- Blocked addresses now apply to filtered accounts only, no longer to administrators and
  the whole system.
- The guest account and accounts from a directory (LDAP, Active Directory, systemd-homed)
  are filtered by default.
- Fixed a way around the filter: programs run by a filtered account under its subordinate
  user IDs (containers, `unshare`) were not filtered.

## 0.1.0-rc.7 (2027-01-01)

- The built-in categories `ctparental` and `wctparental` are now called `kidwarden_pub`
  and `kidwarden_systeme`. Existing settings are converted.

## 0.1.0-rc.6 (2027-01-01)

- Fixed settings that could not be saved (“unknown category”) when a selected category no
  longer exists in the lists. It is now shown, marked “not downloaded”, and can be unchecked.

## 0.1.0-rc.5 (2026-12-31)

- The Toulouse filtering lists are now downloaded over HTTPS, with FTP as a fallback.
  Filtering can start on networks that block FTP, and the lists are protected in transit.
- Filtering is now active before the network comes up. Until now, a filtered account had
  about five seconds of unfiltered access each time the computer started.
- Fixed a rare case where a filtered account could get an unfiltered DNS answer.
- **Administrators are no longer filtered by default.** Check this if your child uses an
  administrator account: KidWarden shows a warning when no account is filtered. An account
  that loses its administrator rights is filtered again.
- The general “Privileged accounts” switch is gone. Each account now has its own
  “Privileged” setting, which always applies. Accounts marked as privileged while the
  switch was off stay filtered, unless they are administrators.
- Time limits can no longer be turned on for administrators, who were never locked anyway.
  They no longer get time warnings.

## 0.1.0-rc.4 (2026-12-31)

- Blocked addresses: IP addresses and networks that no account can reach.
- Allowed addresses now also work in blocklist mode.
- Addresses that do not count as web time. **Local networks are now excluded by default**:
  a router or a home server no longer uses up web time.

## 0.1.0-rc.3 (2026-12-31)

- Strict allowlist: accounts can only reach the IP addresses of allowed sites.
- Allowed addresses, for a home server or a printer in strict allowlist mode.

## 0.1.0-rc.2 (2026-12-31)

- Each time warning now replaces the previous one instead of waiting behind it.

## 0.1.0-rc.1 (2026-12-30)

First public pre-release: web filtering by category, per-account firewall, screen time
limits, safe search, browser policies, graphical app and command line, in English, French,
Spanish and Italian. Packages for deb, rpm and Arch.
