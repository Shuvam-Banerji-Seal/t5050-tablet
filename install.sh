#!/bin/sh
# Installs T5050 Tablet for the current user (default) or for everyone.
#   ./install.sh               into ~/.local, asks for sudo once for the udev rule
#   ./install.sh --system      into /usr/local, needs sudo
#   ./install.sh --uninstall   removes a user install (add --system for a system one)
#   ./install.sh --no-udev     skips the udev rule
set -eu
here=$(cd "$(dirname "$0")" && pwd)
id=io.github.shuvam_banerji_seal.T5050Tablet
system= remove= udev=1
for a in "$@"; do case $a in
  --system) system=1;; --uninstall) remove=1;; --no-udev) udev=;;
  *) sed -n '2,6s/^# \{0,1\}//p' "$0"; exit 2;;
esac; done
if [ "$system" ]; then prefix=/usr/local units=/etc/systemd/user as=sudo
else prefix=$HOME/.local units=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user as=; fi
rule=/etc/udev/rules.d/70-t5050-tablet.rules

if [ "$remove" ]; then
  systemctl --user disable --now t5050.service 2>/dev/null || true
  $as rm -f "$prefix/bin/t5050d" "$prefix/bin/t5050-tablet" "$units/t5050.service" \
    "$prefix/share/applications/$id.desktop" "$prefix/share/icons/hicolor/scalable/apps/$id.svg" "$prefix/share/metainfo/$id.metainfo.xml"
  if [ "$udev" ] && [ -e "$rule" ]; then sudo rm -f "$rule"; fi
  systemctl --user daemon-reload || true
  echo "Removed. Your settings are still in ~/.config/t5050."
  exit
fi

bin=$here/bin
[ -x "$bin/t5050d" ] || bin=$here/target/release
[ -x "$bin/t5050d" ] || { echo "Build it first: cargo build --release" >&2; exit 1; }
tmp=$(mktemp); trap 'rm -f "$tmp"' EXIT
sed "s|@bindir@|$prefix/bin|" "$here/data/t5050.service" > "$tmp"
$as install -Dm755 -t "$prefix/bin" "$bin/t5050d" "$bin/t5050-tablet"
$as install -Dm644 "$tmp" "$units/t5050.service"
sed "s|^Exec=.*|Exec=$prefix/bin/t5050-tablet|" "$here/data/$id.desktop" > "$tmp"
$as install -Dm644 "$tmp" "$prefix/share/applications/$id.desktop"
$as install -Dm644 -t "$prefix/share/icons/hicolor/scalable/apps" "$here/data/$id.svg"
$as install -Dm644 -t "$prefix/share/metainfo" "$here/data/$id.metainfo.xml"
# Some menus read these caches instead of the files.
if command -v update-desktop-database >/dev/null; then $as update-desktop-database -q "$prefix/share/applications" || true; fi
if [ -e "$prefix/share/icons/hicolor/icon-theme.cache" ]; then $as gtk-update-icon-cache -q -t -f "$prefix/share/icons/hicolor" || true; fi
if [ "$udev" ] && ! cmp -s "$here/data/70-t5050-tablet.rules" "$rule"; then
  echo "Allowing your account to read the tablet needs sudo:"
  sudo install -m644 "$here/data/70-t5050-tablet.rules" "$rule"
  sudo udevadm control --reload
  sudo udevadm trigger --action=add --subsystem-match=hidraw --subsystem-match=input --subsystem-match=misc
fi
systemctl --user daemon-reload
systemctl --user enable t5050.service
systemctl --user restart t5050.service
echo "Done. Open “T5050 Tablet” from your app menu."
