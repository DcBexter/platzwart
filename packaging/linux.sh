#!/bin/sh
# Baut .deb, .rpm und .tar.gz aus target/release/platzwart, platzwart-cli daneben und dist/LIZENZEN.txt (.github/lizenzen.py).
# Aufruf: packaging/linux.sh 0.2.0
set -eu
version=${1:?Version fehlt}
cd "$(dirname "$0")/.."
bin=${BIN:-target/release/platzwart}
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
chmod 755 "$root"

install -Dm755 "$bin" "$root/usr/bin/platzwart"
install -Dm755 "$bin-cli" "$root/usr/bin/platzwart-cli"
install -Dm644 packaging/icon.png "$root/usr/share/icons/hicolor/256x256/apps/platzwart.png"
install -Dm644 packaging/icon.svg "$root/usr/share/icons/hicolor/scalable/apps/platzwart.svg"
install -Dm644 packaging/platzwart.desktop "$root/usr/share/applications/platzwart.desktop"
install -Dm644 LICENSE "$root/usr/share/doc/platzwart/copyright"
install -Dm644 dist/LIZENZEN.txt "$root/usr/share/doc/platzwart/LIZENZEN.txt"
# die jüngste Fassung der C-Bibliothek, die eines der Programme verlangt
glibc=$(objdump -T "$bin" "$bin-cli" | sed -n 's/.*GLIBC_\([0-9.]*\)).*/\1/p' | sort -Vu | tail -1)
echo "glibc $glibc"
tar -C "$root/usr" --owner=0 --group=0 -czf dist/Platzwart-Linux-x86_64.tar.gz bin share

# Fenster- und Grafikbibliotheken lädt das Programm erst beim Start, ldd zeigt sie nicht.
mkdir "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<CONTROL
Package: platzwart
Version: $version
Architecture: amd64
Maintainer: DcBexter <2346602+DcBexter@users.noreply.github.com>
Section: utils
Priority: optional
Homepage: https://github.com/DcBexter/platzwart
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: libc6 (>= $glibc), libgcc-s1, libwayland-client0, libwayland-cursor0, libwayland-egl1, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libegl1, libvulkan1
Recommends: mesa-vulkan-drivers, fontconfig, dbus, xdg-utils, xdg-desktop-portal | zenity, pkexec | policykit-1
Description: Shows which files and folders take up the most space
CONTROL
dpkg-deb --root-owner-group --build "$root" dist/Platzwart-Linux-amd64.deb

# Fedora, openSUSE und Verwandte. Namen von Bibliotheken statt Paketen: die heißen überall gleich.
rm -r "$root/DEBIAN"
spec="$root/platzwart.spec"
cat > "$spec" <<SPEC
Name: platzwart
Version: $version
Release: 1
Summary: Shows which files and folders take up the most space
License: MIT
URL: https://github.com/DcBexter/platzwart
Requires: libwayland-client.so.0()(64bit), libwayland-cursor.so.0()(64bit), libwayland-egl.so.1()(64bit)
Requires: libxkbcommon.so.0()(64bit), libxkbcommon-x11.so.0()(64bit), libX11.so.6()(64bit), libX11-xcb.so.1()(64bit)
Requires: libXcursor.so.1()(64bit), libXi.so.6()(64bit), libEGL.so.1()(64bit), libvulkan.so.1()(64bit)
Recommends: mesa-vulkan-drivers, fontconfig, xdg-utils, xdg-desktop-portal, polkit
%description
Shows which files and folders take up the most space
%install
cp -a $root/usr %{buildroot}/
%files
/usr/bin/platzwart
/usr/bin/platzwart-cli
/usr/share/applications/platzwart.desktop
/usr/share/icons/hicolor/256x256/apps/platzwart.png
/usr/share/icons/hicolor/scalable/apps/platzwart.svg
%license /usr/share/doc/platzwart/copyright
%doc /usr/share/doc/platzwart/LIZENZEN.txt
%dir /usr/share/doc/platzwart
SPEC
rpmbuild -bb --quiet --target x86_64 --define "_topdir $root/top" \
  --define "_rpmdir $root/out" --define "_rpmfilename Platzwart-Linux-x86_64.rpm" \
  --define "__os_install_post %{nil}" --define "_build_id_links none" "$spec"
cp "$root/out/Platzwart-Linux-x86_64.rpm" dist/
