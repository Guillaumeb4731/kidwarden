# Avancement

Ce qui est fait, vérifié et prévu dans KidWarden.
Retour au [README](../README.fr.md).

Fait :

- fondations :
  - configuration TOML et sa validation ;
  - démon, socket et autorisation polkit ;
  - `kidwardenctl` ;
  - interface (état, catégories, domaines, recherche sécurisée, comptes et horaires,
    mises à jour).
- listes de filtrage : téléchargement, préparation, mise à jour automatique.
- résolveur filtrant : fichiers de dnscrypt-proxy, service piloté par le démon,
  surveillance.
- pare-feu : table nftables des comptes filtrés.
- horaires : décompte, verrouillage, fermeture des sessions, avertissements.
- navigateurs : autorité de certification locale, magasin du système, politiques de
  Firefox et de Chromium.
- recherche sécurisée de Brave Search, Qwant et Lilo : redirections servies par le
  démon en HTTPS.
- tests :
  - tests unitaires ;
  - tests d'intégration du démon réel ;
  - polkit vérifié sur Fedora : administrateur accepté, mauvais mot de passe refusé ;
  - téléchargement réel des listes sous systemd, vérifié sur Fedora ;
  - résolveur et pare-feu vérifiés sur Fedora (avec firewalld) : un compte filtré
    est redirigé même s'il interroge 8.8.8.8, ses adresses bloquées et le port 853
    sont rejetés, root et les comptes privilégiés passent.
  - horaires vérifiés sur Fedora avec une vraie session : décompte, navigation
    coupée au bout du temps web, compte verrouillé et session fermée à la fin de la
    plage, déverrouillage quand les horaires changent.
  - avertissements des horaires vus dans une session GNOME, sur Fedora 45 et Ubuntu
    26.04 : chacun remplace le précédent, deux de la même minute sont réunis, et un
    avertissement fermé n'empêche pas le suivant. Vus aussi sous KDE Plasma (CachyOS).
  - navigateurs vérifiés sur Fedora 45 (Firefox 162, Chromium 159) : politiques
    chargées (`about:policies`, `chrome://policy`), autorité approuvée par les deux
    navigateurs et par OpenSSL, certificat hors de la contrainte de noms refusé,
    `policies.json` de l'administrateur rendu intact au retrait.
  - recherche sécurisée vérifiée sur Fedora 45 avec un compte filtré : Firefox et
    Chromium arrivent sur `safe.search.brave.com` et `www.qwantjunior.com` sans
    alerte de certificat ; root garde les vrais moteurs.
  - navigateurs et recherche sécurisée vérifiés aussi sur Ubuntu 26.04, avec les
    snaps de Firefox (154) et de Chromium (159) : politiques chargées, autorité
    approuvée, redirections suivies, retrait propre (`update-ca-certificates
    --fresh`).
  - liste blanche stricte vérifiée sur Fedora 45 et Ubuntu 26.04 : site permis
    accessible, accès direct par adresse refusé (sauf root), adresse refermée quand le
    site est retiré, accès retrouvé après un redémarrage du démon et refus maintenu
    quand il est arrêté.
  - adresses vérifiées sur Fedora 45, Ubuntu 26.04 et CachyOS : adresse bloquée refusée
    à tous les comptes, root compris ; adresse permise joignable malgré sa catégorie ;
    serveur du réseau local non décompté, et joignable une fois le temps web épuisé.
  - sur CachyOS (Arch, KDE Plasma, ufw actif) : paquets installés, réglages de la liste
    blanche stricte dans l'interface, et Firefox en mode strict (Wikipédia avec ses
    images ; site interdit et accès direct par adresse refusés).
  - paquets vérifiés sur Fedora 45 (rpm) et Ubuntu 26.04 (deb), sur des machines
    neuves : service démarré, `resolve` retiré, listes, résolveur et pare-feu en
    place ; mise à jour, puis désinstallation (et purge) qui remettent
    `nsswitch.conf` et retirent politiques, autorité et table nftables. Paquets
    Arch installés et retirés dans un conteneur.
- paquets `kidwarden` et `kidwarden-gui` : deb, rpm, Arch.
- traductions : français, anglais, espagnol et italien pour l'interface,
  `kidwardenctl`, les messages du démon et le catalogue des catégories.
  - vérifiées sur Fedora 45 et Ubuntu 26.04 (paquets) : `kidwardenctl` dans les
    quatre langues et ses replis (`LANGUAGE`, locale C, langue non traduite),
    problèmes de configuration dans la langue du client, journal du démon dans
    celle du système, interface en espagnol et en italien (catégories comprises).

À faire : le reste du shell (paragraphes « Reste du shell non repris » de [ARCHITECTURE.md](ARCHITECTURE.md)), et :

- l'export et l'import de la configuration dans l'interface (`-exp`, `-imp`) ;
  `kidwardenctl config show` et `config apply` le font en ligne de commande ;
- la synchronisation entre un serveur et des postes clients (`-srvon`, `-syncon`,
  `-csync`) ;
- le mot de passe de GRUB (`-grubPon`), qui dépend du chargeur de démarrage.
