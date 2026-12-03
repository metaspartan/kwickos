#!/bin/bash
set -euo pipefail
ARCH=${1:?arch}; ROOT=${2:?root}; SET=${3:-headless}
SRC=${SRC:-/src}
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/deb.sh"
[ "${KWICK_FIRMWARE:-1}" = 0 ] && { echo ">> firmware: skipped (KWICK_FIRMWARE=0)"; exit 0; }
case $SET in
  headless)
    PKGS=(firmware-linux-free firmware-misc-nonfree firmware-realtek firmware-iwlwifi firmware-atheros firmware-brcm80211
          firmware-mediatek firmware-libertas firmware-ti-connectivity firmware-intel-misc firmware-bnx2 firmware-bnx2x
          firmware-qlogic firmware-netxen firmware-myricom firmware-cavium wireless-regdb)
    ;;
  *) echo "fetch-firmware: unknown set $SET" >&2; exit 2 ;;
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
"${APT[@]}" update >/dev/null
(cd "$A/debs" && "${APT[@]}" download "${PKGS[@]}" "${UNPACK[@]}" >/dev/null)
before=$(du -sk "$ROOT/usr/lib/firmware" 2>/dev/null | cut -f1 || true); before=${before:-0}
for p in "${PKGS[@]}"; do
  deb=$(ls "$A/debs/${p}_"*.deb | head -n 1)
  deb_register "$ROOT" "$deb"
done
for p in "${UNPACK[@]}"; do
  deb=$(ls "$A/debs/${p}_"*.deb | head -n 1)
  x=$(mktemp -d)
  dpkg-deb -x "$deb" "$x"
  mkdir -p "$ROOT/usr/lib/firmware"
  cp -a "$x/usr/lib/firmware/." "$ROOT/usr/lib/firmware/"
  rm -rf "$x"
  echo "unpacked $p $(dpkg-deb -f "$deb" Version) (its iucode-tool dependency needs glibc, so apt does not track it here)"
done
after=$(du -sk "$ROOT/usr/lib/firmware" | cut -f1)
echo ">> firmware: ${#PKGS[@]} packages registered, ${#UNPACK[@]} unpacked, /usr/lib/firmware grew by $(( (after - before) / 1024 )) MiB"
