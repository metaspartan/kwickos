#!/bin/sh
set --
for d in "${XDG_DATA_HOME:-$HOME/.local/share}/applications" /usr/local/share/applications /usr/share/applications; do
  for f in "$d"/*.desktop; do
    [ -e "$f" ] && set -- "$@" "$f"
  done
done
[ $# -gt 0 ] || exit 0
awk -F= '
  function flush() { if (f != "" && !h && t == "Application" && n != "") { id = f; sub(/.*\//, "", id); print id "|" n "|" i } }
  FNR == 1 { flush(); f = FILENAME; s = 0; n = ""; i = ""; h = 0; t = "" }
  /^\[/ { s = ($0 == "[Desktop Entry]") }
  s && $1 == "Name" && n == "" { n = substr($0, 6) }
  s && $1 == "Icon" && i == "" { i = $2 }
  s && $1 == "NoDisplay" && $2 == "true" { h = 1 }
  s && $1 == "Hidden" && $2 == "true" { h = 1 }
  s && $1 == "Type" { t = $2 }
  END { flush() }' "$@" | awk -F'|' '!s[$1]++' | sort -t'|' -k2 -f
