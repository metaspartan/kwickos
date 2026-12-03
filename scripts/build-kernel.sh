#!/bin/bash
set -euo pipefail
ARCH=${1:?arch}; FLAVOR=${2:?flavor}; KVER=${3:-${KVER:-}}
SRC=${SRC:-/src}; OUT=${OUT:-/out}; BUILD=${BUILD:-/build}; CACHE=${CACHE:-/cache}
mkdir -p "$BUILD" "$CACHE"
. "$SRC/scripts/kernel-fetch.sh"

if [ -z "$KVER" ]; then
  KVER=$(curl -fsSL https://www.kernel.org/releases.json | jq -r '[.releases[]|select(.moniker=="stable" and .iseol==false)][0].version')
fi
echo ">> kernel $KVER ($ARCH/$FLAVOR)"

TARBALL="$CACHE/linux-$KVER.tar.xz"
if [ ! -f "$TARBALL" ]; then
  kernel_fetch_verified "$KVER" "$TARBALL" || exit 1
fi
KSRC="$BUILD/src/linux-$KVER"
if [ ! -f "$KSRC/Makefile" ]; then
  mkdir -p "$BUILD/src"; tar -C "$BUILD/src" -xf "$TARBALL"
fi

case "$ARCH" in
  amd64)   KARCH=x86_64; CROSS=;                    IMG=arch/x86/boot/bzImage; FRAG=x86_64 ;;
  arm64)   KARCH=arm64;  CROSS=aarch64-linux-gnu-;  IMG=arch/arm64/boot/Image; FRAG=arm64 ;;
  riscv64) KARCH=riscv;  CROSS=riscv64-linux-gnu-;  IMG=arch/riscv/boot/Image; FRAG=riscv64 ;;
  *) echo "unknown arch $ARCH"; exit 1 ;;
esac
O="$BUILD/kernel-$ARCH-$FLAVOR"
mkdir -p "$O"
M=(make -C "$KSRC" O="$O" ARCH="$KARCH" CROSS_COMPILE="$CROSS" -j"$(nproc)" KBUILD_BUILD_USER=kwick KBUILD_BUILD_HOST=kwickos)

FR="$O/fragments"; mkdir -p "$FR"
XF=""; [ -f "$SRC/config/kernel/$FLAVOR-$FRAG.config" ] && XF="$FLAVOR-$FRAG"
for f in common "$FRAG" "$FLAVOR" $XF; do sed 's/\r$//' "$SRC/config/kernel/$f.config" > "$FR/$f.config"; done

KINIT="$OUT/$ARCH/userland/kinit"
[ -n "${CONFIG_ONLY:-}" ] || [ -x "$KINIT" ] || { echo "missing $KINIT - build userland first"; exit 1; }
cat > "$O/initramfs.list" <<EOF
dir /dev 0755 0 0
nod /dev/console 0600 0 0 c 5 1
dir /proc 0755 0 0
dir /sys 0755 0 0
dir /run 0755 0 0
dir /newroot 0755 0 0
file /init $KINIT 0755 0 0
EOF
echo "CONFIG_INITRAMFS_SOURCE=\"$O/initramfs.list\"" > "$FR/initramfs.config"

if [ "$FLAVOR" = virt ]; then BASE=tinyconfig; else BASE=defconfig; fi
"${M[@]}" $BASE >/dev/null
DEB=""
case "$KARCH" in x86_64) KDIR=x86 ;; *) KDIR=$KARCH ;; esac
if [ "$FLAVOR" = generic ] && [ -f "$SRC/config/kernel/debian-$FRAG.config" ]; then
  sed 's/\r$//' "$SRC/config/kernel/debian-$FRAG.config" > "$FR/debian-all.config"
  python3 "$SRC/scripts/kernel-debian.py" raise "$FR/debian-all.config" "$O/.config" "$FR/debian.config"
  DEB="$FR/debian.config"
fi
"$KSRC/scripts/kconfig/merge_config.sh" -m -O "$O" "$O/.config" ${DEB:+"$DEB"} "$FR"/common.config "$FR/$FRAG.config" "$FR/$FLAVOR.config" ${XF:+"$FR/$XF.config"} "$FR/initramfs.config" >/dev/null
"${M[@]}" olddefconfig >/dev/null

REQ="DEVTMPFS BLK_DEV_INITRD VIRTIO_PCI VIRTIO_BLK VIRTIO_NET VIRTIO_CONSOLE EXT4_FS EROFS_FS OVERLAY_FS
     TMPFS UNIX INET IPV6 CGROUPS MEMCG NAMESPACES USER_NS SECCOMP_FILTER NF_TABLES BLK_DEV_LOOP
     ISO9660_FS EFI_STUB SQUASHFS FUSE_FS VIRTIO_FS NET_9P_VIRTIO PRINTK BINFMT_ELF BINFMT_SCRIPT FUTEX EPOLL"
case $ARCH in amd64) REQ="$REQ SERIAL_8250_CONSOLE BLK_DEV_SR PVH KVM_GUEST EFI_MIXED EFI_HANDOVER_PROTOCOL";; arm64) REQ="$REQ SERIAL_AMBA_PL011_CONSOLE";; riscv64) REQ="$REQ SERIAL_8250_CONSOLE SERIAL_OF_PLATFORM";; esac
dropped=""
for f in "$FR"/common.config "$FR/$FRAG.config" "$FR/$FLAVOR.config" ${XF:+"$FR/$XF.config"}; do
  while IFS= read -r l; do
    case "$l" in CONFIG_*=y|CONFIG_*=m) grep -qx "${l%=*}=[ym]" "$O/.config" || dropped="$dropped ${l%=*}";; esac
  done < "$f"
done
[ -z "$dropped" ] || echo "note: options not applied (unavailable on this arch/version or unmet deps):$dropped"
if [ -n "$DEB" ]; then
  python3 "$SRC/scripts/kernel-debian.py" check ${DEBIAN_CHECK_STRICT:+--strict} --known "$SRC/config/kernel/debian-$FRAG.known" \
    "$KSRC" "$KDIR" "$O/.config" "$FR/debian-all.config" \
    "$FR"/common.config "$FR/$FRAG.config" "$FR/$FLAVOR.config" ${XF:+"$FR/$XF.config"} > "$O/debian-check.txt" || { cat "$O/debian-check.txt"; exit 1; }
  tail -n "${DEBIAN_CHECK_LINES:-15}" "$O/debian-check.txt"
fi
missing=""
for o in $REQ; do grep -q "^CONFIG_$o=y" "$O/.config" || missing="$missing $o"; done
[ -z "$missing" ] || { echo "!! required kernel options missing:$missing"; exit 1; }

if [ -n "${CONFIG_ONLY:-}" ]; then cp "$O/.config" "$OUT/config-$ARCH-$FLAVOR"; echo ">> config only: $OUT/config-$ARCH-$FLAVOR"; exit 0; fi
T0=$(date +%s)
TARGETS=$(basename $IMG)
case $ARCH in arm64|riscv64) TARGETS="$TARGETS vmlinuz.efi";; esac
[ "$FLAVOR" = generic ] && TARGETS="$TARGETS modules"
[ "$FLAVOR" = generic ] && [ "$ARCH" = riscv64 ] && TARGETS="$TARGETS dtbs"
"${M[@]}" $TARGETS > "$O/build.log" 2>&1 || { tail -40 "$O/build.log"; exit 1; }
echo ">> built in $(( $(date +%s) - T0 ))s"

D="$OUT/$ARCH/kernel-$FLAVOR"
rm -rf "$D"; mkdir -p "$D"
cp "$O/$IMG" "$D/vmlinuz"
[ -f "$O/arch/$KARCH/boot/vmlinuz.efi" ] && cp "$O/arch/$KARCH/boot/vmlinuz.efi" "$D/vmlinuz.efi"
[ "$ARCH" = amd64 ] && cp "$O/vmlinux" "$D/vmlinux" && strip "$D/vmlinux" 2>/dev/null || true
cp "$O/.config" "$D/config"
KREL=$(cat "$O/include/config/kernel.release")
echo "$KREL" > "$D/version"
if [ "$FLAVOR" = generic ]; then
  MD="$O/modroot"; rm -rf "$MD"
  "${M[@]}" INSTALL_MOD_PATH="$MD" INSTALL_MOD_STRIP=1 modules_install >/dev/null
  rm -f "$MD/lib/modules/$KREL/build" "$MD/lib/modules/$KREL/source"
  tar -C "$MD" -c lib | zstd -19 -T0 -q -o "$D/modules.tar.zst"
fi
if [ "$FLAVOR" = generic ] && [ "$ARCH" = riscv64 ]; then
  "${M[@]}" INSTALL_DTBS_PATH="$D/dtbs" dtbs_install >/dev/null
fi
ls -l "$D"
echo ">> $KREL done"
