# Configuration

KidWarden configuration file and command line.
**English** | [Français](CONFIGURATION.md) · Back to the [README](../README.md).

The graphical app is enough for everyday use. The file and the command are useful for
backing up settings, copying them to another computer or remote administration.

## The `kidwarden.toml` file

The file is `/etc/kidwarden/kidwarden.toml`. Example:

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
blocked_domains = ["example.com"]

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

A missing key takes its default value. An unknown key is rejected.

### Filtering: `[filtering]`

| Key | Default | Purpose |
|---|---|---|
| `enabled` | `true` | turns filtering on |
| `default_profile` | `"collegien"` | profile of filtered accounts for which none is chosen |

### Profiles: `[profiles.ID]`

A profile is a set of filtering rules, given to one or more accounts. `ID` is made of
lower-case letters, digits and `_`, 32 characters at most. There can be 16 profiles. Three
are supplied; you can edit, copy and reset them, but not delete them. The daemon restores any
that is missing from the file:

| Profile | Shown as | Rules |
|---|---|---|
| `enfant` | Child | allowlist: a few French sites for children and the allowed sites of the Toulouse list |
| `collegien` | Preteen | blocklist: 34 categories, including social networks, messaging and forums |
| `ado` | Teen | blocklist: 29 categories, including adult and malicious sites |

| Key | Default | Purpose |
|---|---|---|
| `name` | missing | displayed name, 40 characters at most |
| `mode` | `"blacklist"` | `"blacklist"`: everything is allowed except what is blocked; `"whitelist"`: everything is blocked except what is allowed |
| `blacklist` | 29 categories | categories blocked in blocklist mode |
| `whitelist` | `[]` | categories allowed in allowlist mode |
| `blocked_domains` | `[]` | sites that are always blocked, with their subdomains |
| `allowed_domains` | `[]` | sites that are always allowed, with their subdomains |
| `strict_whitelist` | `false` | in allowlist mode, also rejects direct access by IP address |
| `allowed_addresses` | `[]` | addresses or networks that can always be reached, for example `"192.168.1.20"` or `"192.168.1.0/24"` |
| `blocked_addresses` | `[]` | blocked addresses or networks; they take priority over allowed addresses |

`kidwardenctl categories` lists the category names and descriptions.

### Safe search: `[profiles.ID.safesearch]`

`google`, `youtube`, `bing`, `duckduckgo`, `qwant`, `brave`, `ecosia` and `lilo` are all
`true` by default.

Browser policies apply to the whole computer. They therefore enforce safe search on Google
and YouTube only if every profile in use asks for it. Otherwise only the DNS filter enforces
it, for the accounts concerned.

### Browsers: `[browsers]`

| Key | Default | Purpose |
|---|---|---|
| `block_doh` | `true` | turns off DNS over HTTPS in browsers, which would bypass the filter |

### DNS servers

`[dns]` section:

| Key | Default | Purpose |
|---|---|---|
| `servers` | `["google", "cloudflare"]` | servers to use, by their name in the [dnscrypt-proxy public list](https://dnscrypt.info/public-servers); 1 to 16 |
| `log` | `false` | logs requests, in one folder per profile in `/var/log/kidwarden-dnscrypt` |

### List updates: `[updates]`

| Key | Default | Purpose |
|---|---|---|
| `auto` | `true` | updates the lists automatically |
| `interval_days` | `7` | interval in days, from 1 to 30 |

### Time limits: `[time_limits]`

| Key | Default | Purpose |
|---|---|---|
| `enabled` | `false` | turns on allowed hours and maximum times |
| `uncounted_addresses` | local networks | addresses that do not count as web time and stay reachable when it runs out |

The default local networks are `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`,
`fc00::/7` and `fe80::/10`.

### Accounts: `[users.NAME]`

| Key | Default | Purpose |
|---|---|---|
| `profile` | default profile | filtering profile of this account; giving one to an administrator filters them |
| `privileged` | depends on the account's rights | `true`: this account is not filtered; `false`: it is |
| `time_limits` | `false` | applies time limits to this account, if `[time_limits]` is on |

Without the `profile` and `privileged` keys, an administrator (member of `wheel`, `sudo` or `admin`) is
not filtered and other accounts are. An account that loses its rights is filtered again
within a minute. `time_limits` has no effect on an administrator.

The guest account and accounts from a directory (LDAP, Active Directory, systemd-homed) are
filtered from their first connection. A directory account appears in the interface once it
has logged in; time limits close its sessions without locking its password.

### File from a 0.1.0 version

The 0.1.0 versions had a single set of filtering rules for all accounts. At first start, the
daemon turns it into a profile, `mon_filtrage`, used by default: nothing changes for the
accounts, and the three supplied profiles are added. The old file is kept next to the new one
as `kidwarden.toml.v1`. Importing and `config apply` also accept these old files.

### Limits for each day: `[users.NAME.schedule.DAY]`

`DAY` goes from `monday` to `sunday`. A missing day has no limit.

| Key | Purpose |
|---|---|
| `minutes` | maximum session time for the day |
| `web_minutes` | maximum web time for the day, no more than `minutes` |
| `hours` | allowed time ranges, up to 4; the session is closed at the end time, and `23:59` runs until midnight |

## Editing the file by hand

- **When it applies**: the daemon reads the file again as soon as it changes.
- **Invalid file**: the daemon keeps the previous version and reports the error in
  `kidwardenctl status` and in the app.
- **Conflicts**: if the configuration changed between reading and saving, the save is
  rejected instead of overwriting the other change.

## The `kidwardenctl` command

| Command | Purpose |
|---|---|
| `status` | daemon and filtering status |
| `categories` | known categories |
| `users` | accounts on this computer and their profile |
| `user NAME profile ID` | gives a profile to an account |
| `user NAME default` | removes this choice: default profile, or no filtering for an administrator |
| `user NAME unfiltered` | does not filter this account |
| `profiles` | profiles, their mode and the accounts that use them |
| `profile show ID` | shows a profile |
| `profile copy ID NEW [NAME]` | copies a profile under a new identifier |
| `profile rename ID NAME` | changes the displayed name |
| `profile delete ID` | deletes an added profile nobody uses |
| `profile reset ID` | restores a supplied profile as first installed |
| `profile default ID` | chooses the default profile |
| `profile mode ID blacklist\|whitelist` | changes the mode of a profile |
| `profile strict ID on\|off` | turns the strict allowlist of a profile on or off |
| `config show` | shows the configuration |
| `config check FILE` | checks a file without applying it |
| `config apply FILE` | checks then applies a file |
| `config edit` | edits the configuration in `$EDITOR` |
| `filter on\|off` | turns filtering on or suspends it |
| `time-limits on\|off` | turns time limits on or suspends them |
| `lists`, `lists update` | list status, immediate update |
| `dns`, `firewall`, `browsers`, `safesearch` | status of each part |
| `hours` | time used today by each limited account (administrator password) |
| `time-left` | time left for the account running it, without a password; `--notify` shows it as a notification, like “My time left” in the applications menu |

Reading or changing the configuration requires an administrator password. In a terminal
without a polkit agent (an ssh session for example), `kidwardenctl` starts the
`pkttyagent` text agent to ask for it.

### Back up and restore

In the app, the “Backup” page exports the settings to a file and imports them. Importing
ignores accounts and categories missing from this computer, and changes nothing until you
click “Save”. The file is the same on the command line:

```sh
kidwardenctl config show > kidwarden-backup.toml
kidwardenctl config apply kidwarden-backup.toml
```

On the command line, the accounts named in the file must exist. If they do not, edit the
`[users.NAME]` sections first.
