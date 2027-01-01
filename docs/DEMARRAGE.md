# Protéger le démarrage

Empêcher un enfant de contourner KidWarden au démarrage de l'ordinateur.
[English](DEMARRAGE.en.md) | **Français** · Retour au [README](../README.fr.md).

KidWarden protège le système une fois démarré. Avant cela, deux contournements restent
possibles :

- démarrer sur une clé USB, où KidWarden n'existe pas ;
- modifier les options de démarrage pour obtenir les droits d'administrateur sans mot de
  passe.

Le mot de passe du BIOS bloque le premier, celui du chargeur de démarrage le second.
**Il faut les deux : l'un sans l'autre ne suffit pas.**

## Avant de commencer

- **Notez les deux mots de passe hors de l'ordinateur.** Un mot de passe de BIOS oublié peut
  obliger à passer par le fabricant.
- Préparez une clé USB d'installation de votre distribution : elle permet de réparer le
  démarrage si une étape tourne mal.
- GRUB lit le clavier comme un clavier américain (QWERTY). Sur un clavier français, prenez un
  mot de passe sans `a`, `q`, `z`, `w`, `m`, ni chiffre, ni accent, ni ponctuation.

## 1. Le BIOS (UEFI)

Les menus changent d'un fabricant à l'autre ; cherchez ces réglages :

1. Au démarrage, appuyez plusieurs fois sur la touche indiquée à l'écran, souvent `F2`,
   `Suppr`, `F10` ou `Échap`.
2. Dans **Security** (Sécurité), définissez le mot de passe **Administrator** ou
   **Supervisor**. Le mot de passe **User** ou **Power-on** est différent : il serait demandé à
   chaque démarrage.
3. Dans **Boot** (Démarrage), mettez le disque interne en premier, puis désactivez le démarrage
   sur USB, sur CD et par le réseau. Désactivez aussi le menu de choix du démarrage (**Boot
   menu**, souvent `F12`) si le réglage existe.
4. Enregistrez et quittez.

Pour vérifier, redémarrez avec une clé USB d'installation branchée : l'ordinateur doit démarrer
sur son disque, et le BIOS doit demander le mot de passe.

## 2. Le chargeur de démarrage

Après ces étapes, l'ordinateur démarre comme avant, sans rien demander. Seule la modification
des options de démarrage demande le nom `root` et le mot de passe choisi.

### Fedora

```sh
sudo grub2-setpassword
```

### Ubuntu, Debian, Linux Mint

1. Calculez l'empreinte du mot de passe, puis copiez la partie qui commence par
   `grub.pbkdf2` :

   ```sh
   grub-mkpasswd-pbkdf2
   ```

2. Créez le fichier `/etc/grub.d/01_password`, par exemple avec
   `sudo nano /etc/grub.d/01_password`. Remplacez `EMPREINTE` par le texte copié :

   ```sh
   #!/bin/sh
   cat <<'EOF'
   set superusers="root"
   export superusers
   password_pbkdf2 root EMPREINTE
   set menuentry_id_option="--unrestricted $menuentry_id_option"
   export menuentry_id_option
   EOF
   ```

   La ligne `menuentry_id_option` est indispensable : sans elle, le mot de passe serait demandé
   à chaque démarrage.

3. Retirez du menu le mode de dépannage (« recovery mode »), qui donne les droits
   d'administrateur, puis appliquez le tout :

   ```sh
   sudo chmod 700 /etc/grub.d/01_password
   sudo mkdir -p /etc/default/grub.d
   echo 'GRUB_DISABLE_RECOVERY="true"' | sudo tee /etc/default/grub.d/password.cfg
   sudo update-grub
   ```

### Arch, CachyOS

Regardez d'abord quel chargeur est installé.

- **GRUB** : suivez les étapes d'Ubuntu, avec deux différences. Écrivez la ligne
  `GRUB_DISABLE_RECOVERY="true"` dans `/etc/default/grub`, et remplacez `update-grub` par
  `sudo grub-mkconfig -o /boot/grub/grub.cfg`.
- **systemd-boot** : il n'a pas de mot de passe, mais la ligne `editor no` dans son fichier
  `loader/loader.conf`, sur la partition de démarrage, interdit de modifier les options
  ([documentation](https://man7.org/linux/man-pages/man5/loader.conf.5.html)).
- **Limine** : de même, avec la ligne `editor_enabled: no` en tête de `limine.conf`
  ([documentation](https://codeberg.org/Limine/Limine/src/branch/trunk/CONFIG.md)).

### Vérifier

Redémarrez une première fois sans rien toucher : le système doit démarrer normalement.
Redémarrez ensuite en ouvrant le menu de GRUB (touche `Échap` ou `Maj` s'il est caché) et
appuyez sur `e` : GRUB doit demander un nom et un mot de passe.

### Revenir en arrière

- Fedora : `sudo rm /boot/grub2/user.cfg`
- Ubuntu, Debian, Mint :
  `sudo rm /etc/grub.d/01_password /etc/default/grub.d/password.cfg`, puis `sudo update-grub`

## Ce qui a été essayé

| Système | État |
|---|---|
| Fedora 45, GRUB 2.12 | essayé : démarrage, modification, mauvais mot de passe, retrait |
| Ubuntu 26.04, GRUB 2.14 | essayé : démarrage, ancien noyau, modification, retrait |
| Linux Mint 22.3, GRUB 2.12 | essayé : démarrage, modification, mauvais mot de passe |
| Debian 13, GRUB 2.12 | essayé : démarrage, modification, mauvais mot de passe, retrait |
| Arch, CachyOS (GRUB, systemd-boot, Limine) | pas essayé ; d'après la documentation |

Ces essais ont eu lieu dans des machines virtuelles. Les réglages du BIOS n'ont pas été
essayés : ils dépendent de chaque ordinateur.

## Limites

Une personne qui ouvre l'ordinateur peut sortir le disque ou, sur certains modèles, effacer le
mot de passe du BIOS. Seul le chiffrement du disque, choisi à l'installation du système, protège
de la lecture ou de la modification du disque sur un autre ordinateur.
