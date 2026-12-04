#!/bin/sh
set -u
here=$(cd "$(dirname "$0")" && pwd)
cfg=${XDG_CONFIG_HOME:-$HOME/.config}
walls=${KWICK_WALLPAPERS:-/usr/share/wallpapers}

dark() { [ "$(cat "$cfg/kwick/appearance" 2>/dev/null)" != light ]; }

pick() {
  for sub in $(dark && echo images_dark) images; do
    d="$1/contents/$sub"
    [ -d "$d" ] || continue
    f=$(ls "$d" 2>/dev/null | awk -F'[x.]' '$1 ~ /^[0-9]+$/ { print $1, $0 }' | sort -n | awk '$1 >= 960 { print $2; exit } { last = $2 } END { if (NR && last != "") print last }' | head -n 1)
    [ -n "$f" ] && { printf '%s\n' "$d/$f"; return; }
  done
}

wallpaper() {
  f=$cfg/plasma-org.kde.plasma.desktop-appletsrc
  [ -f "$f" ] || return 0
  v=$(awk '
    /^\[/ { g = $0; c = ""; if (g ~ /^\[Containments\]\[[0-9]+\]/) { split(g, a, "]"); c = substr(a[2], 2) } next }
    c == "" { next }
    g ~ /^\[Containments\]\[[0-9]+\]$/ && /^lastScreen=/ { s[c] = substr($0, 12) }
    g ~ /^\[Containments\]\[[0-9]+\]$/ && /^wallpaperplugin=/ { p[c] = substr($0, 17) }
    g ~ /\[Wallpaper\]\[org\.kde\.image\]\[General\]$/ && /^Image=/ { img[c] = substr($0, 7) }
    g ~ /\[Wallpaper\]\[org\.kwickos\.procedural\]\[General\]$/ && /^Wallpaper=/ { live[c] = substr($0, 11) }
    END {
      best = ""; bs = 1e9
      for (k in p) {
        v = ""
        if (p[k] == "org.kde.image") v = img[k]
        else if (p[k] == "org.kwickos.procedural" && live[k] != "") v = "live:" live[k]
        if (v == "") continue
        n = (k in s) ? s[k] + 0 : 999
        if (n < bs) { bs = n; best = v }
      }
      print best
    }' "$f")
  case $v in
    live:*) pick "$walls/KwickLive-${v#live:}" ;;
    file://*) v=${v#file://} ;;
  esac
  case $v in
    live:*|'') ;;
    *) if [ -d "$v" ]; then pick "${v%/}"; elif [ -f "$v" ]; then printf '%s\n' "$v"; fi ;;
  esac
}

edid() {
  for d in /sys/class/drm/card*-*; do
    [ -s "$d/edid" ] || continue
    n=${d##*/}
    n=${n#card*-}
    m=$(od -An -tu1 -v "$d/edid" | tr -s ' ' '\n' | awk 'NF { b[i++] = $1 } END { for (o = 54; o <= 108; o += 18) if (b[o] == 0 && b[o + 1] == 0 && b[o + 3] == 252) { s = ""; for (j = o + 5; j < o + 18; j++) { if (b[j] == 10) break; s = s sprintf("%c", b[j]) } sub(/ +$/, "", s); print s; exit } }')
    printf '%s|%s\n' "$n" "$m"
  done
}

light() {
  ls /sys/bus/iio/devices/*/in_illuminance* >/dev/null 2>&1 && command -v monitor-sensor >/dev/null 2>&1 && echo yes || echo no
}

state() {
  echo "[json]"
  timeout 20 kscreen-doctor -j 2>/dev/null | tr -d '\n'
  echo
  echo "[info]"
  timeout 20 kscreen-doctor -o 2>/dev/null | sed 's/\x1b\[[0-9;]*m//g'
  echo "[edid]"
  edid
  echo "[wallpaper]"
  wallpaper
  echo "[light]"
  light
  echo "[auto]"
  [ "$(cat "$cfg/kwick/auto-brightness" 2>/dev/null)" = on ] && echo on || echo off
  echo "[icc]"
  for d in "${XDG_DATA_HOME:-$HOME/.local/share}/icc" /usr/share/color/icc /var/lib/colord/icc; do
    [ -d "$d" ] && find "$d" -maxdepth 2 -type f \( -name '*.icc' -o -name '*.icm' -o -name '*.ICC' -o -name '*.ICM' \) 2>/dev/null
  done | head -n 40
}

case ${1:-state} in
  state) state ;;
  sig)
    cat /sys/class/drm/card*-*/status 2>/dev/null | tr '
' ' '
    for f in "$cfg/kwinoutputconfig.json" "$cfg/kwick/appearance" "$cfg/plasma-org.kde.plasma.desktop-appletsrc"; do
      stat -c '%Y.%s ' "$f" 2>/dev/null
    done
    echo
    ;;
  identify)
    pkill -f "$here/../Identify.qml" 2>/dev/null
    qml=$(command -v qml6 || command -v qml) || exit 1
    labels=${2:-}
    [ -n "$labels" ] || labels='{}'
    QT_QPA_PLATFORM=wayland QT_WAYLAND_SHELL_INTEGRATION=layer-shell QT_QUICK_CONTROLS_STYLE=Basic QML_XHR_ALLOW_FILE_READ=1 \
      setsid timeout 15 "$qml" "$here/../Identify.qml" -- "$labels" </dev/null >/dev/null 2>&1 &
    ;;
  auto)
    mkdir -p "$cfg/kwick"
    if [ "${2:-}" = on ]; then
      echo on > "$cfg/kwick/auto-brightness"
      [ -x /usr/lib/kwick/auto-brightness ] && setsid /usr/lib/kwick/auto-brightness </dev/null >/dev/null 2>&1 &
    else
      echo off > "$cfg/kwick/auto-brightness"
    fi
    ;;
  *) echo "usage: displays.sh [state|sig|identify JSON|auto on|off]" >&2; exit 2 ;;
esac
