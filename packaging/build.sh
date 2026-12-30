#!/bin/sh
# Construit les paquets deb, rpm et Arch de KidWarden dans packaging/out.
#
# - pages de l'interface (Svelte) : npm, sur la machine ;
# - binaires, .deb et .rpm : conteneur Debian 12 (packaging/Dockerfile), pour une
#   glibc ancienne utilisable partout ;
# - paquet Arch : makepkg, sur la machine si elle en a un (sinon ignoré).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
src=$(dirname "$here")
out=$here/out
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$src/Cargo.toml" | head -1)

(cd "$src/gui/ui" && { [ -d node_modules ] || npm ci; } && npm run build)

docker build -q -t kidwarden-build "$here" >/dev/null
rm -rf "$out"
mkdir -p "$out"
docker run --rm \
    -v "$src:/src:ro" \
    -v "$out:/out" \
    -v kidwarden-cargo-registry:/usr/local/cargo/registry \
    -v kidwarden-target:/target \
    -e KW_VERSION="$version" -e HOST_IDS="$(id -u):$(id -g)" \
    kidwarden-build sh /src/packaging/inside.sh

if command -v makepkg >/dev/null; then
    work=$(mktemp -d)
    cp "$here/arch/PKGBUILD" "$here/arch/kidwarden.install" "$work/"
    (cd "$work" && KW_STAGE="$out/stage" KW_VERSION="$version" PKGDEST="$out" \
        makepkg -f --nodeps >/dev/null)
    rm -rf "$work"
fi
rm -rf "$out/stage"
ls -l "$out"
