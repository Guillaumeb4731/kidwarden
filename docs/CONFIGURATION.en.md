# Configuration

KidWarden configuration file and command line.
**English** | [Français](CONFIGURATION.md) · Back to the [README](../README.md).

The graphical app is enough for everyday use. The file and the command are useful for
backing up settings, copying them to another computer or remote administration.

## The `kidwarden.toml` file

The file is `/etc/kidwarden/kidwarden.toml`. Example:

```toml
version = 1

[filtering]
enabled = true
mode = "blacklist"
blacklist = ["adult", "malware", "phishing"]
blocked_domains = ["example.com"]
allowed_domains = ["wikipedia.org"]

[safesearch]
google = true
youtube = true

[time_limits]
enabled = true

[users.child]
time_limits = true

[users.child.schedule.monday]
minutes = 120
web_minutes = 60
hours = ["08:00-12:00", "14:00-20:00"]
```

A missing key takes its default value. An unknown key is rejected.

### Filtering: `[filtering]`

| Key | Default | Purpose |
|---|---|---|
| `enabled` | `true` | turns filtering on |
| `mode` | `"blacklist"` | `"blacklist"`: everything is allowed except what is blocked; `"whitelist"`: everything is blocked except what is allowed |
| `blacklist` | 29 categories | categories blocked in blocklist mode |
| `whitelist` | `[]` | categories allowed in allowlist mode |
| `blocked_domains` | `[]` | sites that are always blocked, with their subdomains |
| `allowed_domains` | `[]` | sites that are always allowed, with their subdomains |
| `strict_whitelist` | `false` | in allowlist mode, also rejects direct access by IP address |
| `allowed_addresses` | `[]` | addresses or networks that can always be reached, for example `"192.168.1.20"` or `"192.168.1.0/24"` |
| `blocked_addresses` | `[]` | addresses or networks blocked for filtered accounts; they take priority over allowed addresses |

`kidwardenctl categories` lists the category names and descriptions.

### Safe search: `[safesearch]`

`google`, `youtube`, `bing`, `duckduckgo`, `qwant`, `brave`, `ecosia` and `lilo` are all
`true` by default.

### Browsers: `[browsers]`

| Key | Default | Purpose |
|---|---|---|
| `block_doh` | `true` | turns off DNS over HTTPS in browsers, which would bypass the filter |

### DNS servers

`[dns]` section:

| Key | Default | Purpose |
|---|---|---|
| `servers` | `["google", "cloudflare"]` | servers to use, by their name in the [dnscrypt-proxy public list](https://dnscrypt.info/public-servers); 1 to 16 |
| `log` | `false` | logs requests in `/var/log/kidwarden-dnscrypt` |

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
| `privileged` | depends on the account's rights | `true`: this account is not filtered; `false`: it is |
| `time_limits` | `false` | applies time limits to this account, if `[time_limits]` is on |

Without the `privileged` key, an administrator (member of `wheel`, `sudo` or `admin`) is
not filtered and other accounts are. An account that loses its rights is filtered again
within a minute. `time_limits` has no effect on an administrator.

The guest account and accounts from a directory (LDAP, Active Directory, systemd-homed) are
filtered from their first connection. A directory account appears in the interface once it
has logged in; time limits close its sessions without locking its password.

The `[privileged]` section of versions up to 0.1.0-rc.4 is converted at startup.

Limits are set for each day in `[users.NAME.schedule.DAY]`, from `monday` to `sunday`. A
missing day has no limit.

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
| `categories`, `users` | known categories, accounts on this computer |
| `config show` | shows the configuration |
| `config check FILE` | checks a file without applying it |
| `config apply FILE` | checks then applies a file |
| `config edit` | edits the configuration in `$EDITOR` |
| `filter on\|off` | turns filtering on or suspends it |
| `mode blacklist\|whitelist` | changes the filtering mode |
| `strict on\|off` | turns the strict allowlist on or off |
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
