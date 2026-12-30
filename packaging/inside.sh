#!/bin/sh
# Dans le conteneur de packaging/Dockerfile : compile, range, fait les .deb et .rpm.
# KW_VERSION : version SemVer, pour les noms de fichiers ; KW_PKG_VERSION : version
# des paquets (~ au lieu de -). GitHub remplace le « ~ » dans le nom des fichiers
# d'une release, d'où les noms avec un tiret.
set -eu
export CARGO_TARGET_DIR=/target
# copie de travail : la compilation de l'interface écrit dans gui/gen
rm -rf /build && mkdir /build
tar -C /src --exclude=./target --exclude=./gui/ui/node_modules --exclude=./packaging/out -cf - . \
    | tar -C /build -xf -
cd /build
cargo build --locked --release -p kidwardend -p kidwardenctl -p kidwarden-gui --features kidwarden-gui/custom-protocol
stage=/out/stage
sh packaging/stage.sh /target/release "$stage"

# deb
for p in kidwarden kidwarden-gui; do
    tree=/tmp/deb-$p
    rm -rf "$tree" && cp -a "$stage/$p" "$tree"
    mkdir -p "$tree/DEBIAN"
    ctl=packaging/deb/control
    [ "$p" = kidwarden-gui ] && ctl=packaging/deb/control-gui
    size=$(du -sk "$tree" | cut -f1)
    sed -e "s/@VERSION@/$KW_PKG_VERSION-1/g" -e "s/@SIZE@/$size/" "$ctl" > "$tree/DEBIAN/control"
    if [ "$p" = kidwarden ]; then
        install -m755 packaging/deb/postinst packaging/deb/prerm packaging/deb/postrm "$tree/DEBIAN/"
    fi
    dpkg-deb --root-owner-group -Zxz --build "$tree" "/out/${p}_$KW_VERSION-1_amd64.deb" >/dev/null
done

# rpm
rpmbuild -bb --quiet \
    --define "_topdir /tmp/rpmbuild" --define "_stage $stage" \
    --define "kw_version $KW_PKG_VERSION" --define "_build_id_links none" \
    packaging/rpm/kidwarden.spec
for p in kidwarden kidwarden-gui; do
    cp "/tmp/rpmbuild/RPMS/x86_64/$p-$KW_PKG_VERSION-1.x86_64.rpm" "/out/$p-$KW_VERSION-1.x86_64.rpm"
done

chown -R "$HOST_IDS" /out
