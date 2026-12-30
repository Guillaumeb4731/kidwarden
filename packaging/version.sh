#!/bin/sh
# Version de KidWarden. Référence : Cargo.toml, au format SemVer (0.1.0 ou
# 0.1.0-rc.1) ; le tag git est « v » suivi de cette version.
#
#   version.sh               affiche la version
#   version.sh --deb         la même pour deb et rpm : 0.1.0~rc.1 (~ : avant 0.1.0)
#   version.sh --arch        la même pour Arch : 0.1.0rc1 (tiret interdit)
#   version.sh --check TAG   échoue si TAG ou un des fichiers ne correspond pas
#   version.sh VERSION       écrit VERSION dans tous les fichiers
set -eu
cd "$(dirname "$0")/.."

current() {
    sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1
}

valid() {
    printf '%s\n' "$1" | grep -Eqx '[0-9]+\.[0-9]+\.[0-9]+(-(alpha|beta|rc)\.[0-9]+)?' || {
        echo "version invalide : « $1 » (attendu : 0.1.0 ou 0.1.0-rc.1)" >&2
        exit 1
    }
}

# « fichier version » pour chaque endroit où la version est écrite
versions() {
    echo "Cargo.toml $(current)"
    sed -n '/^name = "kidward/{n;s/^version = "\(.*\)"/Cargo.lock \1/p;}' Cargo.lock
    sed -n 's/^  "version": "\(.*\)",/gui\/tauri.conf.json \1/p' gui/tauri.conf.json
    sed -n 's/^  "version": "\(.*\)",/gui\/ui\/package.json \1/p' gui/ui/package.json
    # en tête, puis dans packages[""]
    sed -n '1,12s/^ *"version": "\(.*\)",/gui\/ui\/package-lock.json \1/p' gui/ui/package-lock.json
}

check() {
    versions | while read -r file v; do
        [ "$v" = "$1" ] || { echo "$file : version $v au lieu de $1" >&2; exit 1; }
    done
}

case "${1-}" in
"") current ;;
--deb) current | sed 's/-/~/' ;;
--arch) current | sed 's/-\([a-z]*\)\./\1/' ;;
--check)
    tag=${2:?tag attendu}
    v=$(current)
    valid "$v"
    [ "$tag" = "v$v" ] || { echo "le tag $tag ne correspond pas à Cargo.toml ($v)" >&2; exit 1; }
    check "$v"
    ;;
-*) sed -n '2,/^set/s/^# \{0,1\}//p' "$0" >&2; exit 2 ;;
*)
    valid "$1"
    sed -i "s/^version = \".*\"/version = \"$1\"/" Cargo.toml
    sed -i "/^name = \"kidward/{n;s/^version = \".*\"/version = \"$1\"/;}" Cargo.lock
    sed -i "s/^  \"version\": \".*\",/  \"version\": \"$1\",/" gui/tauri.conf.json gui/ui/package.json
    sed -i "1,12s/^\( *\)\"version\": \".*\",/\1\"version\": \"$1\",/" gui/ui/package-lock.json
    check "$1"
    ;;
esac
