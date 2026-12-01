#!/bin/sh
SRC=${SRC:-$(cd "$(dirname "$0")/.." && pwd)}
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
fails=0
ok() { echo "ok   $*"; }
bad() { echo "FAIL $*"; fails=$((fails + 1)); }

sed '/^for a in "\$@"; do$/,$d' "$SRC/rootfs/usr/sbin/kwick-update" >"$T/lib.sh"
KWICK_UPDATE_DIR=$T/var
KWICK_UPDATE_CONF=$T/update.conf
KWICK_KEEPFLAG=$T/keep
KWICK_KSTATE=$T/kstate
KWICK_ARCH_CLI=$T/none
KWICK_DEBSEC=$T/none
KWICK_POWER_SUPPLY=$T/psu
export KWICK_UPDATE_DIR KWICK_UPDATE_CONF KWICK_KEEPFLAG KWICK_KSTATE KWICK_ARCH_CLI KWICK_DEBSEC KWICK_POWER_SUPPLY
. "$T/lib.sh"
mkdir -p "$VAR"

need_root() { :; }
mkdir -p "$T/bin"
for c in dpkg dpkg-query apt-cache; do printf '#!/bin/sh\nexit 0\n' >"$T/bin/$c"; done
cat >"$T/bin/apt-get" <<'EOS'
#!/bin/sh
case "$*" in
"-s upgrade") printf '%s\n' "$PLAN" ;;
*) echo "E: Sub-process /usr/bin/dpkg returned an error code (1)"; exit "$APT_RC" ;;
esac
EOS
cat >"$T/bin/flatpak" <<'EOS'
#!/bin/sh
case $1 in
remote-ls) printf 'org.example.App\tstable\t2.0\t1.0 MB\tExample\n' ;;
update) [ "$2" = --appstream ] || exit "$FLATPAK_RC" ;;
esac
EOS
chmod 755 "$T/bin/"*
PATH=$T/bin:$PATH
APT_RC=0
FLATPAK_RC=0
export APT_RC FLATPAK_RC PLAN

PLAN='Inst libc6 [2.41-11] (2.41-12 Debian:13.2/stable, Debian-Security:13/stable-security [amd64])
Inst kwick-core [0.7.3] (0.7.4 KwickOS:stable [all])
Inst foo [1.0] (1.1 Debian:13.2/stable [amd64]) []
Inst bar [1.0] (1.1 Debian:13.2/stable, KwickOS:stable [amd64])'
collect_apt >"$T/apt.out"
sec_of() { awk -F'\t' -v n="$1" '$2 == n { print $4 "/" $7 }' "$T/apt.out"; }
[ "$(sec_of libc6)" = 2.41-12/1 ] && ok "a security update also in the point release counts as security" || bad "libc6: $(sec_of libc6)"
[ "$(sec_of kwick-core)" = 0.7.4/1 ] && ok "KwickOS packages install automatically" || bad "kwick-core: $(sec_of kwick-core)"
[ "$(sec_of foo)" = 1.1/0 ] && ok "a plain Debian update is not security" || bad "foo: $(sec_of foo)"
[ "$(sec_of bar)" = 1.1/1 ] && ok "a package in both Debian and KwickOS counts as KwickOS" || bad "bar: $(sec_of bar)"

PLAN='Inst foo [1.0] (1.1 Debian:13.2/stable [amd64])'
APT_RC=100
FLATPAK_RC=0
rm -f "$VAR/updates" "$VAR/job"
(cmd_upgrade all) >/dev/null 2>&1
r=$?
[ "$r" = 1 ] && ok "a failed system update is not hidden by a working Flatpak update" || bad "upgrade exit $r, result: $(cat "$VAR/result")"
grep -q '^upgrade 1 ' "$VAR/result" && ok "the result records the failure" || bad "result: $(cat "$VAR/result")"

APT_RC=0
rm -f "$VAR/updates" "$VAR/job"
(cmd_upgrade all) >/dev/null 2>&1
r=$?
[ "$r" = 0 ] && grep -q '^upgrade 0 ' "$VAR/result" && ok "a working update reports success" || bad "upgrade exit $r, result: $(cat "$VAR/result")"

cat >"$T/bin/apt-mark" <<'EOS'
#!/bin/sh
case $1 in
showmanual) printf 'firefox-esr\nbar\n' ;;
*) echo "$*" >>"$MARKLOG" ;;
esac
EOS
chmod 755 "$T/bin/apt-mark"
MARKLOG=$T/mark.log
export MARKLOG
PLAN='Inst libc6 [2.41-11] (2.41-12 Debian-Security:13/stable-security [amd64])
Inst bar [1.0] (1.1 KwickOS:stable [amd64])
Inst libnew (1.0 KwickOS:stable [amd64])
Inst foo [1.0] (1.1 Debian:13.2/stable [amd64])'
rm -f "$VAR/updates" "$VAR/job" "$MARKLOG"
(cmd_upgrade security) >/dev/null 2>&1
[ "$(cat "$MARKLOG" 2>/dev/null)" = "auto libc6 libnew" ] && ok "security updates keep automatically installed packages automatic" || bad "apt-mark calls: $(cat "$MARKLOG" 2>/dev/null)"

mkdir -p "$T/psu/hidpp_battery_0"
echo Battery >"$T/psu/hidpp_battery_0/type"
echo Device >"$T/psu/hidpp_battery_0/scope"
on_battery && bad "a wireless mouse battery made a desktop count as on battery" || ok "device batteries do not count as running on battery"
mkdir -p "$T/psu/BAT0"
echo Battery >"$T/psu/BAT0/type"
echo System >"$T/psu/BAT0/scope"
on_battery && ok "a laptop without AC is on battery" || bad "laptop battery not detected"
mkdir -p "$T/psu/AC"
echo Mains >"$T/psu/AC/type"
echo 1 >"$T/psu/AC/online"
on_battery && bad "a laptop on AC counted as on battery" || ok "a laptop on AC is not on battery"

sleep 30 &
other=$!
printf '%s upgrade 1\n' "$other" >"$VAR/job"
[ -z "$(job_pid)" ] && ok "a stale job file whose PID now belongs to another program is ignored" || bad "job_pid returned $(job_pid) for an unrelated process"
kill "$other" 2>/dev/null
printf '%s upgrade 1\n' "$$" >"$VAR/job"
[ "$(job_pid)" = "$$" ] && ok "a running kwick-update task is found" || bad "job_pid missed the running task"

[ "$fails" = 0 ] && echo "KWICK-UPDATE UNIT: PASS" || { echo "KWICK-UPDATE UNIT: FAIL ($fails)"; exit 1; }
