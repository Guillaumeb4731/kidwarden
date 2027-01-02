# Vérifications et suite prévue

Ce qui a été essayé en conditions réelles, ce qui ne l'a pas été, et ce qui reste à faire.
Les nouveautés de chaque version sont dans le [CHANGELOG](../CHANGELOG.md).
Retour au [README](../README.fr.md).

## Vérifié sur de vraies installations

Ces essais ont eu lieu dans des machines virtuelles, au fil des préversions : ils n'ont pas
tous été refaits à chaque version. Une case vide veut dire « non vérifié ».

| | Fedora 45 (GNOME) | Ubuntu 26.04 (GNOME) | CachyOS (KDE Plasma) | Linux Mint 22.3 (Cinnamon) | Debian 13 (Xfce) |
|---|:---:|:---:|:---:|:---:|:---:|
| Installation des paquets | ✓ | ✓ | ✓ | ✓ | ✓ |
| Désinstallation des paquets | ✓ | ✓ | ✓ | ✓ | ✓ |
| Filtrage DNS et pare-feu | ✓ (avec firewalld) | ✓ | ✓ (avec ufw) | ✓ | ✓ |
| Politiques des navigateurs, recherche sécurisée | ✓ | ✓ (snaps) | ✓ (politiques) | ✓ (Firefox) | ✓ (Firefox ESR) |
| Temps web : décompte et coupure | ✓ | ✓ | ✓ | ✓ | |
| Horaires : verrouillage et fermeture de session | ✓ | ✓ | ✓ | ✓ | ✓ |
| Avertissements à l'écran | ✓ | ✓ | ✓ | ✓ | ✓ |
| Profils de filtrage | ✓ | ✓ | ✓ | ✓ | ✓ |
| Liste blanche stricte | ✓ | ✓ | ✓ | ✓ | ✓ |
| Adresses bloquées, permises, hors du temps web | ✓ | ✓ | ✓ | | |
| Traductions | ✓ | ✓ | | | |

Détail des essais :

- **Autorisation** (Fedora) : administrateur accepté, mauvais mot de passe refusé.
- **Filtrage** (Fedora) : un compte filtré est redirigé même s'il interroge 8.8.8.8, ses
  adresses bloquées et le port 853 sont rejetés ; root et les comptes privilégiés passent.
- **Comptes privilégiés** (Fedora et Ubuntu, mise à jour depuis la rc.4) : anciens réglages
  convertis, administrateurs exemptés, filtrés de nouveau quand ils perdent leurs droits ou
  sur un choix fait dans l'interface ; un administrateur « limité » n'est pas verrouillé.
- **Comptes filtrés par défaut** (Fedora et Ubuntu) : compte tout juste créé, uid inconnu et
  conteneurs d'un compte filtré bloqués aussitôt ; ceux d'un administrateur, root et les
  services passent. Compte invité créé par le script de LightDM (Ubuntu) filtré en une à deux
  secondes. Comptes systemd-homed (Fedora) : l'administrateur est exempté, l'autre est filtré
  et sa session fermée à la fin de son temps.
- **Démarrage** (Fedora et Ubuntu) : dix essais par seconde sous des comptes filtrés dès
  l'arrivée du réseau, aucun ne passe ; pareil en liste blanche stricte, sans résolveur et
  sans démon. Rien n'est chargé quand le filtrage est désactivé.
- **Horaires** (Fedora, vraie session) : navigation coupée au bout du temps web, compte
  verrouillé et session fermée à la fin de la plage, déverrouillage quand les horaires
  changent.
- **Verrouillage** (Fedora, Ubuntu et Linux Mint) : hors horaires, un compte sans mot de
  passe est refusé (Mint) et l'écran de connexion reste utilisable par les autres ; la
  connexion automatique marche de nouveau au démarrage du matin ; la date d'expiration
  d'origine est rendue, aussi à la désinstallation.
- **Fermeture des sessions** (GDM sur Fedora et Ubuntu, LightDM sur Mint, SDDM et Plasma
  Login sur CachyOS) : l'écran de connexion revient, même si un programme refuse de
  s'arrêter ; session ssh fermée aussi (Ubuntu). Sous GDM, une session ouverte
  automatiquement hors horaires est fermée en une à trois secondes ; ailleurs, elle est
  refusée.
- **Linux Mint** : mise à jour depuis la rc.4, interface ouverte depuis le menu avec le mot de
  passe d'un administrateur, export des réglages, « Mon temps restant ».
- **Debian** (rc.14, paquets publiés, Xfce et LightDM) : interface ouverte depuis la liste des
  applications, réglages enregistrés et exportés, « Mon temps restant », session fermée en
  neuf secondes malgré un programme qui refuse de s'arrêter, connexion refusée ensuite, purge
  d'un compte verrouillé, réinstallation.
- **Avertissements** : chacun remplace le précédent, deux de la même minute sont réunis,
  et un avertissement fermé n'empêche pas le suivant.
- **Mon temps restant** (Fedora et Ubuntu, session GNOME d'un enfant) : notification affichée
  depuis l'entrée de menu, remplacée au clic suivant ; l'enfant ne reçoit que son propre temps
  et `kidwardenctl hours` lui demande un mot de passe.
- **Export et import** (Fedora et Ubuntu) : fichier écrit, relu et enregistré depuis la page
  « Sauvegarde » ; compte et catégorie inconnus ignorés, mauvais fichier refusé.
- **Protection du démarrage** (Fedora, Ubuntu, Linux Mint et Debian) : étapes de la page
  [Protéger le démarrage](DEMARRAGE.md) suivies telles quelles ; démarrage normal sans mot de
  passe, modification refusée sans lui, retour en arrière.
- **Navigateurs** (Fedora : Firefox 162, Chromium 159 ; Ubuntu : snaps de Firefox 154 et
  de Chromium 159) : politiques chargées, autorité approuvée, retrait propre. Sur Fedora,
  un certificat hors de la contrainte de noms est refusé et le `policies.json` de
  l'administrateur est rendu intact.
  Sur CachyOS, les Flatpak de Chrome 159, Chromium 159, Brave 1.101 et Edge 159 montrent
  les quatre politiques dans `chrome://policy` ; LibreWolf 162 et Zen 1.28, en paquet,
  chargent celles de Firefox. Le Flatpak de Vivaldi n'en lit aucune.
  Flatpak de Chrome et de Chromium essayés aussi sur Fedora et Ubuntu, après une mise à
  jour depuis la rc.13.
- **Recherche sécurisée** : Firefox et Chromium arrivent sur `safe.search.brave.com` et
  `www.qwantjunior.com` sans alerte de certificat ; root garde les vrais moteurs.
- **Liste blanche stricte** : site permis accessible, accès direct par adresse refusé
  (sauf root), adresse refermée quand le site est retiré, accès retrouvé après un
  redémarrage du démon et refus maintenu quand il est arrêté. Sur CachyOS, Firefox affiche
  Wikipédia avec ses images.
- **Adresses** : adresse bloquée refusée aux comptes filtrés seulement ; adresse permise
  joignable malgré sa catégorie ; serveur du réseau local non décompté, et joignable une
  fois le temps web épuisé.
- **Paquets** (Fedora et Ubuntu, machines neuves) : service démarré, `resolve` retiré,
  listes, résolveur et pare-feu en place ; mise à jour, puis désinstallation (et purge) qui
  remettent `nsswitch.conf` et retirent politiques, autorité et table nftables.
- **Profils de filtrage** (les cinq systèmes) : mise à jour depuis la 0.1.0-rc.15 sans
  changement pour les comptes ; deux comptes connectés avec deux profils, chacun avec ses
  règles, y compris en liste blanche stricte et après un redémarrage ; passage d'un enfant à
  l'autre en trois à quatre secondes ; retrait complet. Sur CachyOS, profils copiés,
  renommés, donnés à un compte, réinitialisés et supprimés depuis l'interface et
  `kidwardenctl`.
- **Traductions** : `kidwardenctl` dans les quatre langues et ses replis, journal du démon
  dans la langue du système, interface en espagnol et en italien.

La CI lance aussi les tests unitaires et les tests d'intégration du démon à chaque
changement.

## Pas encore vérifié

- la page des profils dans l'interface ailleurs que sur CachyOS ;
- les comptes d'un serveur LDAP ou Active Directory, et une vraie session invité ;
- les adresses IPv6 dans une installation complète (les règles l'ont été en réseau isolé) ;
- une navigation longue en liste blanche stricte ;
- la protection du démarrage ailleurs que sur Fedora, Ubuntu, Linux Mint et Debian.

## À faire

Fonction de CTparental encore absente :

| Fonction | Option de CTparental | Remarque |
|---|---|---|
| Mot de passe de GRUB | `-grubPon` | KidWarden ne le pose pas lui-même : la page « État » le conseille, avec celui du BIOS, et renvoie à [Protéger le démarrage](DEMARRAGE.md) |

Volontairement non repris : le pare-feu complet (`IPRULES`), qui sort du contrôle parental,
les journaux du pare-feu et des sessions sur un an (`-logon`), et la synchronisation entre un
serveur et des postes (`-srvon`, `-syncon`, `-csync`), sans besoin connu pour l'instant.
