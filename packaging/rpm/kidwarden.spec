# Paquets rpm de KidWarden, à partir des fichiers rangés par packaging/stage.sh
# (binaires déjà compilés) : rpmbuild -bb --define "_stage DOSSIER" kidwarden.spec

Name:           kidwarden
Version:        %{kw_version}
Release:        1
Summary:        Contrôle parental : filtrage DNS, pare-feu, horaires
License:        GPL-3.0-or-later
URL:            https://github.com/Guillaumeb4731/kidwarden
ExclusiveArch:  x86_64

Requires:       systemd
Requires:       dnscrypt-proxy
Requires:       nftables
Requires:       polkit
Requires:       ca-certificates
Requires:       p11-kit-trust
Requires:       shadow-utils
Recommends:     kidwarden-gui

%description
Le démon kidwardend filtre les noms de domaine (listes de l'université Toulouse
Capitole, dnscrypt-proxy), renvoie le DNS des comptes filtrés au résolveur par
le pare-feu (nftables), applique les horaires et le temps maximum des comptes,
pose les politiques des navigateurs et sert la recherche sécurisée. kidwardenctl
le règle en ligne de commande.

%package gui
Summary:        Contrôle parental : interface graphique
Requires:       kidwarden = %{version}-%{release}

%description gui
Interface d'administration de KidWarden : état, catégories, domaines, recherche
sécurisée, comptes et horaires. Les réglages sont enregistrés par le démon
kidwardend après authentification d'un administrateur (polkit).

%prep
%build

%install
cp -a %{_stage}/kidwarden/. %{buildroot}/
cp -a %{_stage}/kidwarden-gui/. %{buildroot}/

%post
systemctl daemon-reload || :
# retrait de « resolve » de /etc/nsswitch.conf
kidwardend --setup || :
if [ "$1" -eq 1 ]; then
    systemctl enable --now kidwardend.service || :
else
    # réactivé s'il l'est : une ancienne version n'activait pas kidwarden-firewall.service
    if systemctl is-enabled -q kidwardend.service; then systemctl enable kidwardend.service || :; fi
    systemctl try-restart kidwardend.service || :
fi

%preun
if [ "$1" -eq 0 ]; then
    systemctl disable --now kidwardend.service || :
    # politiques des navigateurs, autorité, pare-feu, nsswitch.conf, comptes
    kidwardend --uninstall || :
fi

%postun
systemctl daemon-reload || :
if [ "$1" -eq 0 ]; then
    rm -rf /var/lib/kidwarden /var/cache/kidwarden-dnscrypt /var/log/kidwarden-dnscrypt \
        /var/cache/private/kidwarden-dnscrypt /var/log/private/kidwarden-dnscrypt
fi

%files
/usr/bin/kidwardend
/usr/bin/kidwardenctl
/usr/lib/systemd/system/kidwardend.service
/usr/lib/systemd/system/kidwarden-dnscrypt@.service
/usr/lib/systemd/system/kidwarden-firewall.service
/usr/share/polkit-1/actions/org.kidwarden.policy
/usr/share/applications/kidwarden-time-left.desktop
/usr/share/icons/hicolor/scalable/apps/kidwarden-time-left.svg
/usr/share/icons/hicolor/256x256/apps/kidwarden-time-left.png
%dir /usr/share/doc/kidwarden
%doc /usr/share/doc/kidwarden/README.md
%dir /usr/share/licenses/kidwarden
%license /usr/share/licenses/kidwarden/LICENSE

%files gui
/usr/bin/kidwarden
/usr/share/applications/kidwarden.desktop
/usr/share/icons/hicolor/scalable/apps/kidwarden.svg
/usr/share/icons/hicolor/256x256/apps/kidwarden.png
