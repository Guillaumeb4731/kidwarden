#!/bin/sh
# Range les fichiers installés par les paquets, communs aux trois formats :
#   stage.sh DOSSIER_DES_BINAIRES DESTINATION
# DESTINATION/kidwarden : démon, kidwardenctl, services, polkit, « Mon temps restant »,
#   documentation
# DESTINATION/kidwarden-gui : interface Tauri, lanceur et icônes
set -eu
bin=$1
dest=$2
src=$(cd "$(dirname "$0")/.." && pwd)

rm -rf "$dest"
d=$dest/kidwarden
install -Dm755 "$bin/kidwardend" "$d/usr/bin/kidwardend"
install -Dm755 "$bin/kidwardenctl" "$d/usr/bin/kidwardenctl"
install -Dm644 "$src/dist/kidwardend.service" "$d/usr/lib/systemd/system/kidwardend.service"
install -Dm644 "$src/dist/kidwarden-firewall.service" "$d/usr/lib/systemd/system/kidwarden-firewall.service"
install -Dm644 "$src/dist/kidwarden-dnscrypt@.service" "$d/usr/lib/systemd/system/kidwarden-dnscrypt@.service"
install -Dm644 "$src/dist/org.kidwarden.policy" "$d/usr/share/polkit-1/actions/org.kidwarden.policy"
# entrée de menu des comptes limités : sans l'interface, donc avec sa propre icône
install -Dm644 "$src/dist/kidwarden-time-left.desktop" "$d/usr/share/applications/kidwarden-time-left.desktop"
install -Dm644 "$src/gui/icons/time-left.svg" "$d/usr/share/icons/hicolor/scalable/apps/kidwarden-time-left.svg"
install -Dm644 "$src/gui/icons/time-left.png" "$d/usr/share/icons/hicolor/256x256/apps/kidwarden-time-left.png"
install -Dm644 "$src/README.md" "$d/usr/share/doc/kidwarden/README.md"
install -Dm644 "$src/LICENSE" "$d/usr/share/licenses/kidwarden/LICENSE"

g=$dest/kidwarden-gui
install -Dm755 "$bin/kidwarden" "$g/usr/bin/kidwarden"
install -Dm644 "$src/dist/kidwarden.desktop" "$g/usr/share/applications/kidwarden.desktop"
install -Dm644 "$src/gui/icons/icon.svg" "$g/usr/share/icons/hicolor/scalable/apps/kidwarden.svg"
install -Dm644 "$src/gui/icons/icon.png" "$g/usr/share/icons/hicolor/256x256/apps/kidwarden.png"
