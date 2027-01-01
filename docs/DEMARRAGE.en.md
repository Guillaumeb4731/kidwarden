# Protecting startup

Keep a child from getting around KidWarden while the computer starts.
**English** | [Français](DEMARRAGE.md) · Back to the [README](../README.md).

KidWarden protects the system once it is running. Before that, there are two ways around it:

- starting from a USB stick, where KidWarden does not exist;
- changing the startup options to get administrator rights without a password.

The BIOS password blocks the first one, the boot loader password the second.
**You need both: one without the other is not enough.**

## Before you start

- **Write both passwords down somewhere other than the computer.** If you forget a BIOS
  password, you may have to contact the manufacturer.
- Have an installation USB stick for your distribution ready: you can use it to repair startup
  if a step goes wrong.
- GRUB reads the keyboard as a US (QWERTY) keyboard. If yours is different, choose a password
  made only of letters that are in the same place on both.

## 1. The BIOS (UEFI)

Menus differ between manufacturers; look for these settings:

1. As the computer starts, press the key shown on screen several times, often `F2`, `Del`,
   `F10` or `Esc`.
2. Under **Security**, set the **Administrator** or **Supervisor** password. The **User** or
   **Power-on** password is different: it would be asked for at every startup.
3. Under **Boot**, put the internal disk first, then turn off starting from USB, CD and the
   network. Also turn off the **Boot menu** (often `F12`) if there is a setting for it.
4. Save and exit.

To check, restart with an installation USB stick plugged in: the computer must start from its
own disk, and the BIOS must ask for the password.

## 2. The boot loader

After these steps, the computer starts as before, without asking for anything. Only changing
the startup options requires the name `root` and the password you chose.

### Fedora

```sh
sudo grub2-setpassword
```

### Ubuntu, Debian, Linux Mint

1. Compute the password hash, then copy the part that starts with `grub.pbkdf2`:

   ```sh
   grub-mkpasswd-pbkdf2
   ```

2. Create the file `/etc/grub.d/01_password`, for example with
   `sudo nano /etc/grub.d/01_password`. Replace `HASH` with the text you copied:

   ```sh
   #!/bin/sh
   cat <<'EOF'
   set superusers="root"
   export superusers
   password_pbkdf2 root HASH
   set menuentry_id_option="--unrestricted $menuentry_id_option"
   export menuentry_id_option
   EOF
   ```

   The `menuentry_id_option` line is essential: without it, the password would be asked for at
   every startup.

3. Remove recovery mode from the menu, since it gives administrator rights, then apply
   everything:

   ```sh
   sudo chmod 700 /etc/grub.d/01_password
   sudo mkdir -p /etc/default/grub.d
   echo 'GRUB_DISABLE_RECOVERY="true"' | sudo tee /etc/default/grub.d/password.cfg
   sudo update-grub
   ```

### Arch, CachyOS

First check which boot loader is installed.

- **GRUB**: follow the Ubuntu steps, with two differences. Put the line
  `GRUB_DISABLE_RECOVERY="true"` in `/etc/default/grub`, and replace `update-grub` with
  `sudo grub-mkconfig -o /boot/grub/grub.cfg`.
- **systemd-boot**: it has no password, but the line `editor no` in its `loader/loader.conf`
  file, on the boot partition, prevents the options from being changed
  ([documentation](https://man7.org/linux/man-pages/man5/loader.conf.5.html)).
- **Limine**: likewise, with the line `editor_enabled: no` at the top of `limine.conf`
  ([documentation](https://codeberg.org/Limine/Limine/src/branch/trunk/CONFIG.md)).

### Check

Restart once without touching anything: the system must start normally. Then restart and open
the GRUB menu (`Esc` or `Shift` if it is hidden) and press `e`: GRUB must ask for a name and a
password.

### Undo

- Fedora: `sudo rm /boot/grub2/user.cfg`
- Ubuntu, Debian, Mint:
  `sudo rm /etc/grub.d/01_password /etc/default/grub.d/password.cfg`, then `sudo update-grub`

## What has been tested

| System | Status |
|---|---|
| Fedora 45, GRUB 2.12 | tested: startup, editing, wrong password, undo |
| Ubuntu 26.04, GRUB 2.14 | tested: startup, older kernel, editing, undo |
| Linux Mint 22.3, GRUB 2.12 | tested: startup, editing, wrong password |
| Debian 13, GRUB 2.12 | tested: startup, editing, wrong password, undo |
| Arch, CachyOS (GRUB, systemd-boot, Limine) | not tested; based on the documentation |

These tests were done in virtual machines. The BIOS settings were not tested: they depend on
each computer.

## Limits

Someone who opens the computer can take the disk out or, on some models, clear the BIOS
password. Only disk encryption, chosen when the system is installed, prevents the disk from
being read or changed on another computer.
