#!/bin/bash
set -euo pipefail

SRC=${SRC:-/src}
OUT=${OUT:-/out}
BUILD=${BUILD:-/build}
ARCH=arm64
BOARD=""
FIRMWARE=${FIRMWARE:-drivers}
UBOOT_IDBLOADER=""
UBOOT_ITB=""
UBOOT_BIN=""
UBOOT_SEEK_KB=""
BOOTMB=${BOOTMB:-256}
ROOTMB=${ROOTMB:-}
KEEP_IMG=${KEEP_IMG:-}
GAP_MIB=16

usage() {
  cat <<'EOF'
usage: mksbcimage.sh [options]

  --arch ARCH              target architecture: arm64 or riscv64 (default: arm64)
  --board ID               board ID from sbc/boards.json (default: generic SBC)
  --firmware SET           firmware set: drivers, headless, or none (default: drivers)
  --uboot-idbloader FILE   write Rockchip idbloader.img at 32 KiB (sector 64)
  --uboot-itb FILE         write Rockchip u-boot.itb at 8192 KiB (sector 16384)
  --uboot-bin FILE         write monolithic U-Boot image at --uboot-seek-kb (default: board offset or 32 KiB)
  --uboot-seek-kb KB       offset in KiB for --uboot-bin
  --boot-mb N              boot/ESP FAT32 partition size in MiB (default: 256)
  --root-mb N              ext4 rootfs partition size in MiB (auto-sized by default)
  --out DIR                output directory (default: /out)
  --keep-img               keep uncompressed .img alongside .img.zst
  -h, --help               show this help
EOF
}

while [ $# -gt 0 ]; do
  case $1 in
    --arch) ARCH=${2:?--arch needs a value}; shift 2 ;;
    --board) BOARD=${2:?--board needs a value}; shift 2 ;;
    --firmware) FIRMWARE=${2:?--firmware needs a value}; shift 2 ;;
    --uboot-idbloader) UBOOT_IDBLOADER=${2:?--uboot-idbloader needs a value}; shift 2 ;;
    --uboot-itb) UBOOT_ITB=${2:?--uboot-itb needs a value}; shift 2 ;;
    --uboot-bin) UBOOT_BIN=${2:?--uboot-bin needs a value}; shift 2 ;;
    --uboot-seek-kb) UBOOT_SEEK_KB=${2:?--uboot-seek-kb needs a value}; shift 2 ;;
    --boot-mb) BOOTMB=${2:?--boot-mb needs a value}; shift 2 ;;
    --root-mb) ROOTMB=${2:?--root-mb needs a value}; shift 2 ;;
    --out) OUT=${2:?--out needs a value}; shift 2 ;;
    --keep-img) KEEP_IMG=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "mksbcimage.sh: unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
done

case $ARCH in
  arm64)
    EFINAME=BOOTAA64.EFI
    ROOTTYPE=B921B045-1DF0-41C3-AF44-4C6F280D3FAE
    ;;
  riscv64)
    EFINAME=BOOTRISCV64.EFI
    ROOTTYPE=72EC70A6-CF74-40E6-BD49-4BDA08E8F224
    ;;
  *)
    echo "mksbcimage.sh: unsupported arch: $ARCH (use arm64 or riscv64)" >&2
    exit 2
    ;;
esac

R0="$BUILD/rootfs-$ARCH"
D="$OUT/$ARCH"
K="$D/kernel-generic"
KFLAVOR=generic
if [ ! -f "$K/vmlinuz" ]; then
  K="$D/kernel-virt"
  KFLAVOR=virt
fi
POOL="$OUT/repo/pool/main"
KDEB=$(ls -t "$POOL"/linux-image-kwick-"$KFLAVOR"_*_"$ARCH".deb 2>/dev/null | head -n 1 || true)
[ -d "$R0" ] && [ -f "$K/vmlinuz" ] && [ -f "$K/version" ] || {
  echo "need the $ARCH rootfs and generic $ARCH kernel in $D" >&2
  exit 1
}

KREL=$(cat "$K/version")
TAG=${BOARD:+-$BOARD}
W="$BUILD/img-$ARCH-sbc$TAG"
rm -rf "$W"
mkdir -p "$W/boot/EFI/BOOT" "$W/boot/extlinux" "$W/boot/dtbs/$KREL"
R="$W/rootfs"
cp -a "$R0" "$R"

if [ -z "$KDEB" ]; then
  mkdir -p "$W/kpkg/$ARCH"
  cp -a "$K" "$W/kpkg/$ARCH/kernel-$KFLAVOR"
  OUT="$W/kpkg" SRC="$SRC" bash "$SRC/scripts/mkkernelpkg.sh" "$ARCH" "$KFLAVOR" >/dev/null
  KDEB=$(ls -t "$W/kpkg/repo/pool/main"/linux-image-kwick-"$KFLAVOR"_*_"$ARCH".deb 2>/dev/null | head -n 1 || true)
fi

. "$SRC/scripts/deb.sh"
if [ -n "$KDEB" ]; then
  for deb in $(deb_base_pkgs "$ARCH" "$W/basepkg" "$D/kwickos-rootfs-$ARCH.tar.gz") "$KDEB"; do
    deb_register "$R" "$deb"
  done
else
  for deb in $(deb_base_pkgs "$ARCH" "$W/basepkg" "$D/kwickos-rootfs-$ARCH.tar.gz"); do
    deb_register "$R" "$deb"
  done
  mkdir -p "$R/usr/lib/kwick/kernels/$KREL"
  cp "$K/vmlinuz" "$R/usr/lib/kwick/kernels/$KREL/vmlinuz"
  [ -f "$K/vmlinuz.efi" ] && cp "$K/vmlinuz.efi" "$R/usr/lib/kwick/kernels/$KREL/vmlinuz.efi"
  [ -d "$K/dtbs" ] && cp -a "$K/dtbs" "$R/usr/lib/kwick/kernels/$KREL/dtbs"
fi
deb_core_links "$R"
deb_check_deps "$R"

if [ "$FIRMWARE" != none ]; then
  bash "$SRC/scripts/fetch-firmware.sh" "$ARCH" "$R" "$FIRMWARE"
fi

mkdir -p "$R/usr/sbin" "$R/usr/share/kwick/sbc" "$R/boot" "$R/var/lib/kwick" "$R/etc/systemd/system/multi-user.target.wants"
install -m 755 "$SRC/sbc/rootfs/usr/sbin/kwick-sbc-boot" "$R/usr/sbin/kwick-sbc-boot"
sed -i 's/\r$//' "$R/usr/sbin/kwick-sbc-boot"
install -m 644 "$SRC/sbc/boards.json" "$R/usr/share/kwick/sbc/boards.json"
sed -i 's/\r$//' "$R/usr/share/kwick/sbc/boards.json"

printf 'LABEL=KWICKSBC\t/boot\tvfat\tdefaults,noatime\t0\t0\n' >> "$R/etc/fstab"
ln -sf /usr/lib/systemd/system/kwick-growroot.service "$R/etc/systemd/system/multi-user.target.wants/kwick-growroot.service"
echo "${BOARD:-generic}" > "$R/etc/kwick-edition-sbc"

if [ -d "$K/dtbs" ]; then
  cp -a "$K/dtbs/." "$W/boot/dtbs/$KREL/"
  cp -a "$K/dtbs/." "$W/boot/dtbs/"
fi

EFISRC="$K/vmlinuz.efi"
[ -f "$EFISRC" ] || EFISRC="$K/vmlinuz"
cp "$EFISRC" "$W/boot/EFI/BOOT/$EFINAME"

SBC_ARGS=(--release "$KREL" --boot-dir "$W/boot" --kernel "$K/vmlinuz" --root "LABEL=kwick-root")
[ -n "$BOARD" ] && SBC_ARGS+=(--board "$BOARD")
KWICK_SBC_ROOT="$R" KWICK_SBC_BOARDS="$R/usr/share/kwick/sbc/boards.json" KWICK_KDIR="$R/usr/lib/kwick/kernels" \
  sh "$R/usr/sbin/kwick-sbc-boot" sync "${SBC_ARGS[@]}"

mkdir -p "$W/boot/boot/extlinux"
cp "$W/boot/extlinux/extlinux.conf" "$W/boot/boot/extlinux/extlinux.conf"

if [ -n "$BOARD" ]; then
  BDTB=$(KWICK_SBC_BOARDS="$R/usr/share/kwick/sbc/boards.json" sh "$R/usr/sbin/kwick-sbc-boot" detect --board "$BOARD" | awk '$1 == "dtb" { print $2 }')
  if [ -n "$BDTB" ] && [ "$BDTB" != auto ]; then
    [ -f "$W/boot/dtbs/$KREL/$BDTB" ] || { echo "boot partition lacks board DTB: dtbs/$KREL/$BDTB" >&2; exit 1; }
    grep -q "FDT /dtbs/$KREL/$BDTB" "$W/boot/extlinux/extlinux.conf" || { echo "extlinux.conf missing FDT for $BOARD" >&2; exit 1; }
  fi
fi

[ -f "$W/boot/extlinux/extlinux.conf" ] || { echo "boot partition lacks extlinux/extlinux.conf" >&2; exit 1; }
[ -f "$W/boot/EFI/BOOT/$EFINAME" ] || { echo "boot partition lacks EFI/BOOT/$EFINAME" >&2; exit 1; }
grep -q 'LABEL=kwick-root' "$W/boot/extlinux/extlinux.conf"

USEDMB=$(( $(du -sm "$R" | cut -f1) ))
if [ -z "$ROOTMB" ]; then
  ROOTMB=$(( USEDMB * 13 / 10 + 256 ))
fi
[ "$ROOTMB" -ge 1024 ] || ROOTMB=1024

mkfs.vfat -F 32 -n KWICKSBC -C "$W/boot.vfat" $((BOOTMB * 1024)) >/dev/null
mcopy -s -i "$W/boot.vfat" "$W"/boot/* ::/
mke2fs -q -t ext4 -L kwick-root -E root_owner=0:0 -d "$R" "$W/root.img" "${ROOTMB}M"

TOTALMB=$((GAP_MIB + BOOTMB + ROOTMB + 2))
truncate -s "${TOTALMB}M" "$W/disk.img"
sfdisk -q "$W/disk.img" <<EOF
label: gpt
unit: sectors
first-lba: 32768
start=${GAP_MIB}MiB, size=${BOOTMB}MiB, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B, name="EFI System", attrs=LegacyBIOSBootable
start=$((GAP_MIB + BOOTMB))MiB, size=${ROOTMB}MiB, type=$ROOTTYPE, name="kwick-root"
EOF

dd if="$W/boot.vfat" of="$W/disk.img" bs=1M seek=$GAP_MIB conv=notrunc,sparse status=none
dd if="$W/root.img" of="$W/disk.img" bs=1M seek=$((GAP_MIB + BOOTMB)) conv=notrunc,sparse status=none

if [ -n "$UBOOT_IDBLOADER" ]; then
  [ -f "$UBOOT_IDBLOADER" ] || { echo "idbloader not found: $UBOOT_IDBLOADER" >&2; exit 1; }
  dd if="$UBOOT_IDBLOADER" of="$W/disk.img" bs=512 seek=64 conv=notrunc,fsync status=none
fi
if [ -n "$UBOOT_ITB" ]; then
  [ -f "$UBOOT_ITB" ] || { echo "u-boot.itb not found: $UBOOT_ITB" >&2; exit 1; }
  dd if="$UBOOT_ITB" of="$W/disk.img" bs=512 seek=16384 conv=notrunc,fsync status=none
fi
if [ -n "$UBOOT_BIN" ]; then
  [ -f "$UBOOT_BIN" ] || { echo "u-boot binary not found: $UBOOT_BIN" >&2; exit 1; }
  seek_kb=$UBOOT_SEEK_KB
  if [ -z "$seek_kb" ] && [ -n "$BOARD" ]; then
    seek_kb=$(KWICK_SBC_BOARDS="$R/usr/share/kwick/sbc/boards.json" sh "$R/usr/sbin/kwick-sbc-boot" detect --board "$BOARD" | awk '$1 == "uboot_kb" { print $2 }')
  fi
  [ -n "$seek_kb" ] || seek_kb=32
  dd if="$UBOOT_BIN" of="$W/disk.img" bs=1K seek="$seek_kb" conv=notrunc,fsync status=none
fi

IMG="$D/kwickos-$ARCH-sbc$TAG.img"
mkdir -p "$D"
mv "$W/disk.img" "$IMG"
rm -f "$IMG.zst"
zstd -T0 -19 -q "$IMG" -o "$IMG.zst"
[ -n "$KEEP_IMG" ] || rm -f "$IMG"
rm -rf "$W"
ls -l "$D"/kwickos-$ARCH-sbc$TAG.img*
echo ">> sbc image ${BOARD:-generic} $KREL done (gap ${GAP_MIB} MiB, boot ${BOOTMB} MiB, root ${ROOTMB} MiB, grows on first boot)"
