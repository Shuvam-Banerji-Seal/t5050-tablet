#!/bin/bash
# Takes a picture of each page, on an invisible display with a simulated tablet.
# Usage: scripts/screenshots.sh [output dir] [light|dark]
# Needs: Xvfb, ImageMagick, python3, dbus-run-session
set -eu
cd "$(dirname "$0")/.."
out=$(realpath -m "${1:-docs}"); theme=${2:-light}; bin=$PWD/target/debug; mkdir -p "$out"
shoot() {
  page=$1; display=$2; box=$(mktemp -d)
  mkdir -p "$box/cfg/t5050" "$box/run"; chmod 700 "$box/run"; mkfifo "$box/tablet"; exec 9<>"$box/tablet"
  [ -z "${CONFIG:-}" ] || cp "$CONFIG" "$box/cfg/t5050/config.toml"
  export XDG_CONFIG_HOME=$box/cfg XDG_STATE_HOME=$box XDG_RUNTIME_DIR=$box/run T5050_DEVICE=$box/tablet T5050_DRY_RUN=1
  Xvfb ":$display" -screen 0 1040x700x24 -nolisten tcp >/dev/null 2>&1 & x=$!
  "$bin/t5050d" >/dev/null 2>&1 & d=$!
  sleep 0.6
  env -u WAYLAND_DISPLAY DISPLAY=":$display" GDK_BACKEND=x11 GSK_RENDERER=cairo GTK_A11Y=none GDK_DEBUG=no-portals ADW_DISABLE_PORTAL=1 GIO_USE_VFS=local ADW_DEBUG_COLOR_SCHEME="prefer-$theme" T5050_PAGE="$page" \
    dbus-run-session -- "$bin/t5050-tablet" >"$out/$page.log" 2>&1 & a=$!
  sleep 3
  python3 - "$box/tablet" <<'P'
import math, struct, sys, time
f = open(sys.argv[1], 'wb', buffering=0)
def pen(t, flags=0x11):
    x = 2600 + 12800 * t; y = 5200 + 3000 * math.sin(t * 9) * (1 - t * .35); p = 150 + 800 * abs(math.sin(t * 7))
    f.write(bytes([1, flags]) + struct.pack('<HHH', int(x), int(y), int(p)) + b'\0\0'); time.sleep(.012)
for i in range(130): pen(i / 130)
f.write(bytes([4, 0, 0, 0, 4, 0, 0, 0])); time.sleep(.02)
for i in range(130, 134): pen(i / 130)
P
  sleep 0.7
  DISPLAY=":$display" import -window root "$out/$page.png"
  kill $a $d 2>/dev/null; sleep 0.2; kill $x 2>/dev/null; exec 9>&-; rm -rf "$box"
}
n=70; for p in buttons pen area; do (shoot $p $n) & n=$((n+1)); done; wait
cat "$out"/*.log | grep -v '^$' | sort | uniq -c; rm -f "$out"/*.log
