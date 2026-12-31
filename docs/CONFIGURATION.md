# Configuration

Fichier de configuration et ligne de commande de KidWarden.
Retour au [README](../README.fr.md).

## Fichier `kidwarden.toml`

Le fichier est `/etc/kidwarden/kidwarden.toml`, et
[core/src/config.rs](../core/src/config.rs) le documente champ par champ.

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
