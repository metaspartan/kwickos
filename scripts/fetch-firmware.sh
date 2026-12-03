#!/bin/bash
set -euo pipefail
ARCH=${1:?arch}; ROOT=${2:?root}; SET=${3:-headless}
SRC=${SRC:-/src}
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/deb.sh"
[ "${KWICK_FIRMWARE:-1}" = 0 ] && { echo ">> firmware: skipped (KWICK_FIRMWARE=0)"; exit 0; }
PARTS=()
case $SET in
  headless)
    PKGS=(firmware-linux-free firmware-bnx2 firmware-bnx2x firmware-qlogic firmware-netxen)
    PARTS=("firmware-realtek:rtl_nic" "firmware-misc-nonfree:tigon cxgb3 cxgb4 3com advansys" "firmware-intel-misc:e100 intel/ice")
    ;;
  drivers)
    PKGS=(firmware-linux-free firmware-misc-nonfree firmware-realtek firmware-iwlwifi firmware-atheros firmware-ath9k-htc
          firmware-carl9170 firmware-zd1211 firmware-brcm80211 firmware-mediatek firmware-libertas firmware-ti-connectivity
          firmware-intel-misc firmware-bnx2 firmware-bnx2x firmware-qlogic firmware-netxen firmware-myricom firmware-cavium
          bluez-firmware wireless-regdb)
    ;;
  *) echo "fetch-firmware: unknown set $SET (headless or drivers)" >&2; exit 2 ;;
esac
UNPACK=()
if [ "$ARCH" = amd64 ]; then
  PKGS+=(amd64-microcode)
  UNPACK=(intel-microcode)
fi
MIRROR=${DEBIAN_MIRROR:-http://deb.debian.org/debian}
SECMIRROR=${DEBIAN_SECURITY_MIRROR:-http://deb.debian.org/debian-security}
A=$(mktemp -d)
trap 'rm -rf "$A"' EXIT
mkdir -p "$A/state/lists/partial" "$A/cache/archives/partial" "$A/debs"
: > "$A/state/status"
printf 'deb %s trixie main non-free-firmware\ndeb %s trixie-updates main non-free-firmware\ndeb %s trixie-security main non-free-firmware\n' \
  "$MIRROR" "$MIRROR" "$SECMIRROR" > "$A/sources.list"
APT=(apt-get -q -o APT::Architecture="$ARCH" -o APT::Architectures="$ARCH" -o Dir::Etc::SourceList="$A/sources.list"
     -o Dir::Etc::SourceParts=/nonexistent -o Dir::State="$A/state" -o Dir::State::status="$A/state/status"
     -o Dir::Cache="$A/cache" -o Debug::NoLocking=true -o Acquire::Retries=3 -o APT::Sandbox::User=root)
PARTPKGS=()
for p in "${PARTS[@]}"; do PARTPKGS+=("${p%%:*}"); done
"${APT[@]}" update >/dev/null
(cd "$A/debs" && "${APT[@]}" download "${PKGS[@]}" "${UNPACK[@]}" "${PARTPKGS[@]}" >/dev/null)
before=$(du -sk "$ROOT/usr/lib/firmware" 2>/dev/null | cut -f1 || true); before=${before:-0}
installed() { grep -qx "Package: $1" "$ROOT/var/lib/dpkg/status" 2>/dev/null; }
for p in "${PKGS[@]}"; do
  installed "$p" && continue
  deb=$(ls "$A/debs/${p}_"*.deb | head -n 1)
  deb_register "$ROOT" "$deb"
done
unpack() {
  local deb=$1 x
  x=$(mktemp -d)
  dpkg-deb -x "$deb" "$x"
  shift
  mkdir -p "$ROOT/usr/lib/firmware"
  if [ $# -eq 0 ]; then
    cp -a "$x/usr/lib/firmware/." "$ROOT/usr/lib/firmware/"
  else
    for d in "$@"; do
      [ -e "$x/usr/lib/firmware/$d" ] || continue
      mkdir -p "$ROOT/usr/lib/firmware/$(dirname "$d")"
      cp -a "$x/usr/lib/firmware/$d" "$ROOT/usr/lib/firmware/$(dirname "$d")/"
    done
  fi
  rm -rf "$x"
}
for p in "${UNPACK[@]}"; do
  deb=$(ls "$A/debs/${p}_"*.deb | head -n 1)
  unpack "$deb"
  echo "unpacked $p $(dpkg-deb -f "$deb" Version) (its iucode-tool dependency needs glibc, so apt does not track it here)"
done
for e in "${PARTS[@]}"; do
  p=${e%%:*}
  installed "$p" && continue
  deb=$(ls "$A/debs/${p}_"*.deb | head -n 1)
  unpack "$deb" ${e#*:}
  echo "unpacked ${e#*:} from $p $(dpkg-deb -f "$deb" Version) (the rest installs on demand: kwick-hwcheck install)"
done
after=$(du -sk "$ROOT/usr/lib/firmware" | cut -f1)
echo ">> firmware ($SET): ${#PKGS[@]} packages, /usr/lib/firmware grew by $(( (after - before) / 1024 )) MiB"
