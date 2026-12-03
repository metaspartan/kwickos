#!/bin/bash
set -euo pipefail
ARCH=${1:?arch}; KVER=${2:-}
SRC=${SRC:-/src}; BUILD=${BUILD:-/build}; CACHE=${CACHE:-/cache}
SUITE=${DEBIAN_SUITE:-trixie}
. "$SRC/scripts/kernel-fetch.sh"
[ -n "$KVER" ] || KVER=$(tr -d '\r\n' < "$SRC/KERNEL_VERSION")
case "$ARCH" in
  amd64)   KARCH=x86;   FRAG=x86_64 ;;
  arm64)   KARCH=arm64; FRAG=arm64 ;;
  riscv64) KARCH=riscv; FRAG=riscv64 ;;
  *) echo "unknown arch $ARCH"; exit 1 ;;
esac
mkdir -p "$BUILD/src" "$CACHE"
TARBALL="$CACHE/linux-$KVER.tar.xz"
[ -f "$TARBALL" ] || kernel_fetch_verified "$KVER" "$TARBALL"
KSRC="$BUILD/src/linux-$KVER"
[ -f "$KSRC/Makefile" ] || tar -C "$BUILD/src" -xf "$TARBALL"

W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
chmod 755 "$W"
export DEBIAN_FRONTEND=noninteractive
[ "$(dpkg --print-architecture)" = "$ARCH" ] || dpkg --add-architecture "$ARCH"
grep -qs "$SUITE" /etc/apt/sources.list.d/debian.sources || { echo "builder is not Debian $SUITE"; exit 1; }
apt-get update -qq
PKG=$(apt-cache depends "linux-image-$ARCH:$ARCH" | awk '/Depends: linux-image-[0-9]/ { sub(/:.*/, "", $2); print $2; exit }')
[ -n "$PKG" ] || { echo "no linux-image-$ARCH in $SUITE"; exit 1; }
(cd "$W" && apt-get download -qq "$PKG:$ARCH")
dpkg-deb --fsys-tarfile "$W"/*.deb | tar -C "$W" -x --wildcards './boot/config-*'
CFG=$(ls "$W"/boot/config-*)
echo ">> $PKG ($(basename "$CFG"))"
python3 "$SRC/scripts/kernel-debian.py" generate "$KSRC" "$KARCH" "$CFG" "$SRC/config/kernel/debian-$FRAG.config"
