#!/bin/bash
# deb.sh VERSION : packs target/release/turbomusic-egui-trial as out/turbomusic-egui-trial-VERSION.deb. Its own name, so it never touches TurboMusic.
set -euo pipefail
cd "$(dirname "$0")/.."
v=$1; n=turbomusic-egui-trial; d=$(mktemp -d); trap 'rm -r "$d"' EXIT
install -Dm755 target/release/$n "$d/usr/bin/$n"
install -Dm644 assets/icon.svg "$d/usr/share/icons/hicolor/scalable/apps/$n.svg"
install -Dm644 LICENSE "$d/usr/share/doc/$n/copyright"
install -Dm644 /dev/stdin "$d/usr/share/applications/$n.desktop" <<X
[Desktop Entry]
Type=Application
Name=TurboMusic (egui trial)
Comment=A small try-out of the native desktop app
Exec=$n
Icon=$n
StartupWMClass=$n
Categories=AudioVideo;Audio;Player;
X
install -Dm644 /dev/stdin "$d/DEBIAN/control" <<X
Package: $n
Version: $v
Architecture: amd64
Maintainer: TurboNZL <noreply@github.com>
Installed-Size: $(du -sk "$d/usr" | cut -f1)
Depends: libc6 (>= 2.35), libasound2 | libasound2t64, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libvulkan1
Section: sound
Priority: optional
Description: TurboMusic, egui trial
 A throwaway try-out of TurboMusic as a native desktop program. It only reads from the server.
X
chmod 755 "$d" "$d/DEBIAN"
mkdir -p out
dpkg-deb --root-owner-group --build "$d" "out/$n-$v.deb"
