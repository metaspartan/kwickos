#!/bin/sh
SRC=${SRC:-$(cd "$(dirname "$0")/.." && pwd)}
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
fails=0
ok() { echo "ok   $*"; }
bad() { echo "FAIL $*"; fails=$((fails + 1)); }
check() { if [ "$2" = "$3" ]; then ok "$1"; else bad "$1"; printf '  got:  %s\n  want: %s\n' "$2" "$3"; fi; }

mkdir -p "$T/bin"
cat >"$T/bin/nmcli" <<'EOS'
#!/bin/sh
case "$*" in
  "-t -f RUNNING general status") echo running ;;
  "-t -f NAME,UUID,TYPE,STATE connection show")
    printf '%s\n' 'Home Wi\:Fi:u1:802-11-wireless:activated' 'wg-office:u3:wireguard:activated' 'Work VPN:u4:vpn:' 'Back\\slash\:x:u5:vpn:activating' ;;
  "-t connection show uuid u3") printf '%s\n' 'connection.id:wg-office' 'IP4.ADDRESS[1]:10.8.0.2/24' ;;
  "-t connection show uuid u4") printf '%s\n' 'vpn.service-type:org.freedesktop.NetworkManager.openvpn' ;;
  "-t connection show uuid u5") printf '%s\n' 'vpn.service-type:org.freedesktop.NetworkManager.openconnect' ;;
esac
EOS
chmod +x "$T/bin/nmcli"
TAB=$(printf '\t')

sed '/^cmd=\${1:-}$/,$d' "$SRC/rootfs/usr/bin/kwick-vpn" >"$T/lib.sh"
. "$T/lib.sh"

PATH=$T/bin:$PATH
check "nm_fields unescapes colons and backslashes" "$(nm_fields NAME,UUID,TYPE,STATE connection show | sed -n '1p;4p')" "Home Wi:Fi${TAB}u1${TAB}802-11-wireless${TAB}activated
Back\\slash:x${TAB}u5${TAB}vpn${TAB}activating"
check "profiles from NetworkManager" "$(profiles)" "Back\\slash:x${TAB}openconnect${TAB}connecting${TAB}
wg-office${TAB}wireguard${TAB}connected${TAB}10.8.0.2
Work VPN${TAB}openvpn${TAB}disconnected${TAB}"

tunnel_ifaces() { printf '%s\n' tun0 wg-office mullvad0 tailscale0; }
rows="wg-office${TAB}wireguard${TAB}connected${TAB}10.8.0.2"
check "extra tunnels skip known profiles" "$(extra_tunnels "$rows")" "tun0
mullvad0
tailscale0"
rows="$rows
Work VPN${TAB}openvpn${TAB}connected${TAB}"
check "extra tunnels skip tun when an OpenVPN profile is up" "$(extra_tunnels "$rows")" "mullvad0
tailscale0"
check "extra tunnels with no profiles" "$(extra_tunnels "")" "tun0
wg-office
mullvad0
tailscale0"
check "waybar while connecting" "$(cmd_waybar)" '{"text":"VPN","alt":"connecting","class":"connecting","tooltip":"VPN: Connecting to Back\\slash:x…\nClick to connect or disconnect, right-click for VPN Settings"}'

for d in /sys/class/net/*; do
  [ -r "$d/uevent" ] || continue
  n=${d##*/}
  if grep -qx 'DEVTYPE=wireguard' "$d/uevent"; then want=yes; else want=no; fi
  if is_wg_iface "$n"; then got=yes; else got=no; fi
  check "is_wg_iface $n" "$got" "$want"
done
if is_wg_iface kwick-no-such-iface 2>/dev/null; then bad "missing interface is not wireguard"; else ok "missing interface is not wireguard"; fi

[ $fails -eq 0 ] && echo "all passed" || { echo "$fails failed"; exit 1; }
