#!/bin/sh
# Paquets Arch dans un conteneur archlinux, pour une machine sans makepkg (la CI).
# makepkg refuse root : il tourne sous un compte créé pour l'occasion.
set -eu
pacman -Syu --noconfirm --needed base-devel >/dev/null
useradd -m build
install -d -o build /tmp/work /tmp/pkg
cp /src/packaging/arch/PKGBUILD /src/packaging/arch/kidwarden.install /tmp/work/
cd /tmp/work
runuser -u build -- env KW_STAGE=/out/stage KW_VERSION="$KW_VERSION" PKGDEST=/tmp/pkg \
    makepkg -f --nodeps >/dev/null
cp /tmp/pkg/*.pkg.tar.* /out/
chown "$HOST_IDS" /out/*.pkg.tar.*
