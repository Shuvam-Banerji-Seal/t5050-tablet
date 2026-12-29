#!/bin/sh
# Lays out the built files under a directory, as they go in a system package.
set -eu
cd "$(dirname "$0")/.."
root=$1
id=io.github.shuvam_banerji_seal.T5050Tablet
install -Dm755 -t "$root/usr/bin" target/release/t5050d target/release/t5050-tablet
install -Dm644 -t "$root/usr/lib/udev/rules.d" data/70-t5050-tablet.rules
install -Dm644 -t "$root/usr/share/applications" "data/$id.desktop"
install -Dm644 -t "$root/usr/share/icons/hicolor/scalable/apps" "data/$id.svg"
install -Dm644 -t "$root/usr/share/metainfo" "data/$id.metainfo.xml"
mkdir -p "$root/usr/lib/systemd/user"
sed 's|@bindir@|/usr/bin|' data/t5050.service > "$root/usr/lib/systemd/user/t5050.service"
chmod 644 "$root/usr/lib/systemd/user/t5050.service"
