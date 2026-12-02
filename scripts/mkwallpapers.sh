#!/bin/bash
set -euo pipefail
export LC_ALL=C.UTF-8
DEST=${1:?destdir}
HERE=$(cd "$(dirname "$0")" && pwd)
SRCDIR=$(cd "${WALLPAPERS_SRC:-$HERE/../wallpapers}" && pwd)
CACHE=${OUT:+$OUT/live-wallpapers}
srchash() {
  { (cd "$SRCDIR" && find . -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum); sha256sum < "$HERE/wallpaper-catalogue.py"; } | sha256sum | cut -d' ' -f1
}
if [ -n "$CACHE" ] && [ -d "$CACHE/usr" ] && [ "$(cat "$CACHE/.source" 2>/dev/null)" = "$(srchash)" ]; then
  mkdir -p "$DEST"
  cp -r --no-preserve=ownership "$CACHE/usr" "$DEST/"
  exit 0
fi
need=
command -v python3 >/dev/null || need="$need python3"
[ -x /usr/lib/qt6/bin/qsb ] || command -v qsb >/dev/null || need="$need qt6-shader-baker"
[ -x /usr/lib/qt6/bin/qmltestrunner ] || command -v qmltestrunner >/dev/null || need="$need qt6-declarative-dev-tools"
command -v xvfb-run >/dev/null || need="$need xvfb xauth"
dpkg -s qml6-module-qtquick qml6-module-qttest libgl1-mesa-dri >/dev/null 2>&1 || need="$need qml6-module-qtquick qml6-module-qttest libgl1-mesa-dri"
if [ -n "$need" ]; then
  apt-get update -qq
  DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends $need
fi
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
LP_NUM_THREADS=${LP_NUM_THREADS:-4} nice -n 19 python3 -B "$HERE/wallpaper-catalogue.py" --src "$SRCDIR" build --dest "$W" --keep-going
mkdir -p "$DEST"
cp -r --no-preserve=ownership "$W/usr" "$DEST/"
if [ -n "$CACHE" ]; then
  rm -rf "$CACHE"
  mkdir -p "$CACHE"
  cp -r "$W/usr" "$CACHE/"
  srchash > "$CACHE/.source"
fi
