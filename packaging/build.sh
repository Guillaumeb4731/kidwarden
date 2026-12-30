#!/bin/sh
# Construit les paquets deb, rpm et Arch de KidWarden dans packaging/out.
#
# - pages de l'interface (Svelte) : npm, sur la machine ;
# - binaires, .deb et .rpm : conteneur Debian 12 (packaging/Dockerfile), pour une
#   glibc ancienne utilisable partout ;
# - paquets Arch : makepkg, sur la machine si elle en a un, sinon dans un conteneur
#   archlinux (packaging/arch/container.sh).
#
# Les versions viennent de packaging/version.sh.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
src=$(dirname "$here")
out=$here/out
version=$(sh "$here/version.sh")
version_deb=$(sh "$here/version.sh" --deb)
version_arch=$(sh "$here/version.sh" --arch)

(cd "$src/gui/ui" && { [ -d node_modules ] || npm ci; } && npm run build)

docker build -q -t kidwarden-build "$here" >/dev/null
rm -rf "$out"
mkdir -p "$out"
docker run --rm \
    -v "$src:/src:ro" \
    -v "$out:/out" \
    -v kidwarden-cargo-registry:/usr/local/cargo/registry \
    -v kidwarden-target:/target \
    -e KW_VERSION="$version" -e KW_PKG_VERSION="$version_deb" -e HOST_IDS="$(id -u):$(id -g)" \
    kidwarden-build sh /src/packaging/inside.sh

if command -v makepkg >/dev/null; then
    work=$(mktemp -d)
    cp "$here/arch/PKGBUILD" "$here/arch/kidwarden.install" "$work/"
    (cd "$work" && KW_STAGE="$out/stage" KW_VERSION="$version_arch" PKGDEST="$out" \
        makepkg -f --nodeps >/dev/null)
    rm -rf "$work"
else
    docker run --rm \
        -v "$src:/src:ro" \
        -v "$out:/out" \
        -e KW_VERSION="$version_arch" -e HOST_IDS="$(id -u):$(id -g)" \
        archlinux:latest sh /src/packaging/arch/container.sh
fi
rm -rf "$out/stage"
ls -l "$out"
