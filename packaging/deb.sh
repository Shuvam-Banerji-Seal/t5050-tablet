#!/bin/sh
# Builds a Debian package into dist/. Run it on the oldest release you want to support.
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
root=$(mktemp -d); trap 'rm -rf "$root"' EXIT
packaging/stage.sh "$root"
install -Dm644 LICENSE "$root/usr/share/doc/t5050-tablet/copyright"
mkdir -p "$root/DEBIAN" dist
glibc=$(dpkg-query -W -f='${Version}' libc6 | cut -d- -f1)
cat > "$root/DEBIAN/control" <<C
Package: t5050-tablet
Version: $version
Architecture: amd64
Maintainer: Shuvam Banerji Seal <118100973+Shuvam-Banerji-Seal@users.noreply.github.com>
Section: utils
Priority: optional
Depends: libc6 (>= $glibc), libgcc-s1, libgtk-4-1 (>= 4.14), libadwaita-1-0 (>= 1.5)
Recommends: pkexec
Homepage: https://github.com/Shuvam-Banerji-Seal/t5050-tablet
Description: driver and settings app for the Cyberwolf T5050 graphics tablet
 Makes the pen buttons, pressure, tablet buttons and dial work, and lets you
 set what each of them does. Unofficial.
C
cat > "$root/DEBIAN/postinst" <<'C'
#!/bin/sh
set -e
if [ "$1" = configure ] && command -v udevadm >/dev/null; then
  udevadm control --reload || true
  udevadm trigger --action=add --subsystem-match=hidraw --subsystem-match=input --subsystem-match=misc || true
fi
C
chmod 755 "$root/DEBIAN/postinst"
dpkg-deb --root-owner-group --build "$root" "dist/t5050-tablet_${version}_amd64.deb"
