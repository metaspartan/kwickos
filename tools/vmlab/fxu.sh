#!/bin/sh
p=$(pgrep -u "$(id -u)" -x plasmashell | head -1)
[ -n "$p" ] || p=$(pgrep -u "$(id -u)" -x kwin_wayland | head -1)
env=$(mktemp)
tr '\0' '\n' < "/proc/$p/environ" | grep -E '^[A-Za-z_][A-Za-z0-9_]*=' | grep -vE '^(PWD|OLDPWD|SHLVL|_)=' > "$env"
while IFS= read -r line; do
  export "$line"
done < "$env"
rm -f "$env"
cd "$HOME" || exit 1
if [ "$1" = -f ]; then
  exec sh -c "$(base64 -d "$2")"
fi
exec sh -c "$(printf %s "$1" | base64 -d)"
