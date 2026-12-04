#!/bin/bash
set -euo pipefail
ARCH=${1:?arch}
OUT=${OUT:-/out}; BUILD=${BUILD:-/build}
R0="$BUILD/rootfs-$ARCH"; D="$OUT/$ARCH"
W="$BUILD/img-$ARCH"; rm -rf "$W"; mkdir -p "$W"
KV="$D/kernel-virt"; KG="$D/kernel-generic"
[ -d "$R0" ] && [ -f "$KV/vmlinuz" ] || { echo "need rootfs and virt kernel"; exit 1; }
case $ARCH in
  amd64)   EFINAME=BOOTX64.EFI;     ROOTTYPE=4F68BCE3-E8CD-4DB1-96E7-FBCAF984B709 ;;
  arm64)   EFINAME=BOOTAA64.EFI;    ROOTTYPE=B921B045-1DF0-41C3-AF44-4C6F280D3FAE ;;
  riscv64) EFINAME=BOOTRISCV64.EFI; ROOTTYPE=72EC70A6-CF74-40E6-BD49-4BDA08E8F224 ;;
esac
efibin() { if [ -f "$1/vmlinuz.efi" ]; then echo "$1/vmlinuz.efi"; else echo "$1/vmlinuz"; fi; }
EFIV=$(efibin "$KV")
cp "$EFIV" "$D/kwickos-$ARCH.efi"
SRC=${SRC:-/src}
kdeb() {
  local t="$W/kpkg-$2"
  mkdir -p "$t/$ARCH"; cp -a "$1" "$t/$ARCH/kernel-$2"
  OUT=$t SRC=$SRC bash "$SRC/scripts/mkkernelpkg.sh" "$ARCH" "$2" >/dev/null
  ls "$t"/repo/pool/main/linux-image-kwick-"$2"_*.deb
}
. "$SRC/scripts/deb.sh"
. "$SRC/scripts/live-boot.sh"
register() {
  local R=$1 deb
  shift
  for deb in $(deb_base_pkgs "$ARCH" "$W/basepkg" "$D/kwickos-rootfs-$ARCH.tar.gz") "$@"; do deb_register "$R" "$deb"; done
  deb_core_links "$R"
  deb_check_deps "$R"
}
RD="$W/rootfs-disk"; cp -a "$R0" "$RD"
register "$RD" "$(kdeb "$KV" virt)"
ln -sf /usr/lib/systemd/system/kwick-growroot.service "$RD/etc/systemd/system/multi-user.target.wants/kwick-growroot.service"

( cd "$R0" && find . -mindepth 1 | LC_ALL=C sort | cpio --quiet -o -H newc -R 0:0 ) | zstd -19 -T"${SOURCE_DATE_EPOCH:-$(date +%s)}" -q > "$D/kwickos-$ARCH-initramfs.cpio.zst"

ROOTMB=${ROOTMB:-1024}; ESPMB=48
mke2fs -q -t ext4 -L kwick-root -E root_owner=0:0 -d "$RD" "$W/root.ext4" "${ROOTMB}M"
mkfs.vfat -n KWICK-ESP -C "$W/esp.vfat" $((ESPMB * 1024)) >/dev/null
mmd -i "$W/esp.vfat" ::/EFI ::/EFI/BOOT ::/EFI/kwick
mcopy -i "$W/esp.vfat" "$EFIV" "::/EFI/BOOT/$EFINAME"
if [ "$ARCH" = amd64 ]; then
  cat > "$W/grub-ia32.cfg" <<'EOF'
set timeout=1
set default=0
serial --unit=0 --speed=115200
terminal_input console serial
terminal_output console serial
regexp --set=1:root '^\(([^)]*)\)' "$cmdpath"
if [ ! -f /EFI/BOOT/BOOTX64.EFI ]; then search --no-floppy --label --set=root KWICK-ESP; fi
menuentry "KwickOS" {
	linux /EFI/BOOT/BOOTX64.EFI
}
EOF
  if grub_ia32_image "$W/bootia32.efi" "$W/grub-ia32.cfg"; then
    mcopy -i "$W/esp.vfat" "$W/bootia32.efi" ::/EFI/BOOT/BOOTIA32.EFI
    echo ">> 32-bit UEFI: the disk image carries EFI/BOOT/BOOTIA32.EFI"
  else
    echo "note: no grub-efi-ia32-bin in this builder, the disk image does not start on 32-bit UEFI firmware"
  fi
fi
truncate -s "$((1 + ESPMB + ROOTMB + 1))M" "$W/disk.img"
sfdisk -q "$W/disk.img" <<EOF
label: gpt
first-lba: 2048
start=1MiB, size=${ESPMB}MiB, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B, name="EFI System"
start=$((1 + ESPMB))MiB, size=${ROOTMB}MiB, type=$ROOTTYPE, name="kwick-root"
EOF
dd if="$W/esp.vfat" of="$W/disk.img" bs=1M seek=1 conv=notrunc,sparse status=none
dd if="$W/root.ext4" of="$W/disk.img" bs=1M seek=$((1 + ESPMB)) conv=notrunc,sparse status=none
mv "$W/disk.img" "$D/kwickos-$ARCH.img"
qemu-img convert -c -O qcow2 "$D/kwickos-$ARCH.img" "$D/kwickos-$ARCH.qcow2"

KI=$KV; KF=virt; [ -f "$KG/vmlinuz" ] && KI=$KG && KF=generic
RI="$W/rootfs-iso"; cp -a "$R0" "$RI"
register "$RI" "$(kdeb "$KI" $KF)"
bash "$SRC/scripts/fetch-firmware.sh" "$ARCH" "$RI" headless
EFII=$(efibin "$KI")
uki_build "$ARCH" "$EFII" "$W/live-efi.efi" kwick.live && EFII="$W/live-efi.efi"
live_slim_kernels "$RI"
IA32=""
live_ia32 "$ARCH" "$W" && IA32="$W/bootia32.efi"
live_esp "$W/efiboot.img" "$EFII" "$EFINAME" "$IA32"
live_iso() {
  local name=$1 label=${2:-} lr="$W/live"
  rm -rf "$lr"; mkdir -p "$lr/kwick"
  live_erofs "$KI/config" "$lr/kwick/root.erofs" "$RI"
  echo "KwickOS $(cat "$RI/etc/kwick-release" 2>/dev/null)${label:+ $label} live ($(cat "$KI/version"))" > "$lr/kwick/README"
  [ -z "$IA32" ] || cp "$KI/vmlinuz" "$lr/kwick/vmlinuz"
  xorriso -as mkisofs -quiet -V KWICKOS -J -joliet-long -r \
    -append_partition 2 0xef "$W/efiboot.img" -appended_part_as_gpt \
    -e --interval:appended_partition_2:all:: -no-emul-boot \
    -o "$D/$name" "$lr" 2>/dev/null
  echo ">> $name: $(stat -c %s "$D/$name") bytes"
}
echo headless > "$RI/etc/kwick-edition"
live_iso "kwickos-$ARCH.iso"
EXTRA=()
if [ "${KWICK_HEADLESS_DRIVERS:-0}" != 0 ]; then
  bash "$SRC/scripts/fetch-firmware.sh" "$ARCH" "$RI" drivers
  live_iso "kwickos-$ARCH-headless-drivers.iso" drivers
  EXTRA+=("$D/kwickos-$ARCH-headless-drivers.iso")
fi
if [ "${KWICK_HEADLESS_SERVER:-1}" != 0 ]; then
  bash "$SRC/scripts/fetch-firmware.sh" "$ARCH" "$RI" drivers
  bash "$SRC/scripts/mkserver-packages.sh" "$ARCH" "$RI"
  live_iso "kwickos-$ARCH-server.iso" server
  EXTRA+=("$D/kwickos-$ARCH-server.iso")
fi
rm -rf "$W"
ls -l "$D"/kwickos-$ARCH.{efi,img,qcow2,iso} "$D/kwickos-$ARCH-initramfs.cpio.zst" ${EXTRA[@]+"${EXTRA[@]}"}
