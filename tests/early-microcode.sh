#!/bin/bash
SRC=${SRC:-$(cd "$(dirname "$0")/.." && pwd)}
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
fail=0
ok() { printf 'ok    %s\n' "$1"; }
bad() { printf 'FAIL  %s\n' "$1"; fail=1; }
command -v cpio >/dev/null || { echo "needs cpio"; exit 2; }
sed 's/\r$//' "$SRC/rootfs/usr/lib/kwick/ucode-img" > "$W/ucode-img"
U() { sh "$W/ucode-img" "$@"; }

R=$W/root
mkdir -p "$R/usr/lib/firmware/intel-ucode" "$R/usr/lib/firmware/amd-ucode"
printf 'INTEL-9A-03' > "$R/usr/lib/firmware/intel-ucode/06-9a-03"
printf 'INTEL-9A-03-EARLY' > "$R/usr/lib/firmware/intel-ucode/06-9a-03.initramfs"
printf 'INTEL-8C-01' > "$R/usr/lib/firmware/intel-ucode/06-8c-01"
printf 'AMD-17' > "$R/usr/lib/firmware/amd-ucode/microcode_amd_fam17h.bin"
printf 'AMD-19' > "$R/usr/lib/firmware/amd-ucode/microcode_amd_fam19h.bin"
printf 'SIG' > "$R/usr/lib/firmware/amd-ucode/microcode_amd_fam19h.bin.asc"

unpack() { rm -rf "$W/x"; mkdir -p "$W/x"; (cd "$W/x" && cpio -id --quiet < "$1"); }

U "$W/all.img" "$R" --all && ok "--all writes an image" || bad "--all failed ($?)"
unpack "$W/all.img"
[ "$(cat "$W/x/kernel/x86/microcode/GenuineIntel.bin")" = "INTEL-8C-01INTEL-9A-03INTEL-9A-03-EARLY" ] && ok "--all concatenates every Intel file, .initramfs ones included" || bad "GenuineIntel.bin is '$(cat "$W/x/kernel/x86/microcode/GenuineIntel.bin")'"
[ "$(cat "$W/x/kernel/x86/microcode/AuthenticAMD.bin")" = "AMD-17AMD-19" ] && ok "--all concatenates the AMD containers and skips signatures" || bad "AuthenticAMD.bin is '$(cat "$W/x/kernel/x86/microcode/AuthenticAMD.bin")'"
[ "$(cpio -t --quiet < "$W/all.img" | head -n 1)" = kernel ] && ok "the cpio starts with the kernel/ directory" || bad "unexpected first cpio entry"
od -An -c -N6 "$W/all.img" | grep -q '0   7   0   7   0   1' && ok "uncompressed newc, as early loading needs" || bad "not an uncompressed newc cpio"

printf 'processor\t: 0\nvendor_id\t: GenuineIntel\ncpu family\t: 6\nmodel\t\t: 154\nstepping\t: 3\n' > "$W/intel"
KWICK_UCODE_CPUINFO=$W/intel U "$W/host.img" "$R" && ok "host mode writes an image" || bad "host mode failed"
unpack "$W/host.img"
[ "$(cat "$W/x/kernel/x86/microcode/GenuineIntel.bin")" = "INTEL-9A-03INTEL-9A-03-EARLY" ] && ok "host mode keeps only this processor's Intel files" || bad "host GenuineIntel.bin is '$(cat "$W/x/kernel/x86/microcode/GenuineIntel.bin")'"
[ -e "$W/x/kernel/x86/microcode/AuthenticAMD.bin" ] && bad "an Intel host got AMD microcode" || ok "an Intel host gets no AMD microcode"

printf 'vendor_id\t: AuthenticAMD\ncpu family\t: 25\nmodel\t\t: 80\nstepping\t: 0\n' > "$W/amd"
KWICK_UCODE_CPUINFO=$W/amd U "$W/amd.img" "$R" && unpack "$W/amd.img"
[ "$(ls "$W/x/kernel/x86/microcode")" = AuthenticAMD.bin ] && ok "an AMD host gets only AuthenticAMD.bin" || bad "AMD host image holds: $(ls "$W/x/kernel/x86/microcode" | tr '\n' ' ')"

printf 'processor\t: 0\nCPU implementer\t: 0x41\n' > "$W/arm"
KWICK_UCODE_CPUINFO=$W/arm U "$W/arm.img" "$R"; rc=$?
[ "$rc" = 3 ] && [ ! -e "$W/arm.img" ] && ok "other processors exit 3 without an image" || bad "arm64 cpuinfo gave exit $rc"
printf 'vendor_id\t: GenuineIntel\ncpu family\t: 6\nmodel\t\t: 183\nstepping\t: 1\n' > "$W/intel2"
KWICK_UCODE_CPUINFO=$W/intel2 U "$W/none.img" "$R"; rc=$?
[ "$rc" = 3 ] && ok "a processor without an update exits 3" || bad "no-update Intel gave exit $rc"
U "$W/empty.img" "$W/nothing" --all; rc=$?
[ "$rc" = 3 ] && ok "a root without microcode packages exits 3" || bad "empty root gave exit $rc"

ini="/EFI/kwick/ucode.img /EFI/kwick/k/generic-7.3.4/initrd.img"
[ "${ini##* }" = /EFI/kwick/k/generic-7.3.4/initrd.img ] && ok "kwick-snapshot checks the last initrd of a GRUB entry" || bad "last initrd parsing"
grep -q 'initrd_ok "$base${ini##\* }"' "$SRC/rootfs/usr/sbin/kwick-snapshot" && ok "kwick-snapshot uses it" || bad "kwick-snapshot still checks the whole initrd list"
grep -q 'ucode_files' "$SRC/rootfs/usr/sbin/kwick-kernel" && grep -q 'entry_initrds' "$SRC/rootfs/usr/sbin/kwick-kernel" && ok "kwick-kernel writes ucode.img and lists it first" || bad "kwick-kernel lost the microcode initrd"
grep -q 'initrd_list' "$SRC/rootfs/usr/sbin/kwick-install" && ok "kwick-install lists ucode.img before the initramfs" || bad "kwick-install lost the microcode initrd"

if [ -f /usr/lib/systemd/boot/efi/linuxx64.efi.stub ] && command -v objcopy >/dev/null && command -v objdump >/dev/null; then
  . "$SRC/scripts/live-boot.sh"
  head -c 100000 /dev/zero > "$W/kernel"
  LIVE_UCODE=$W/all.img uki_build amd64 "$W/kernel" "$W/uki.efi" kwick.live >/dev/null
  objdump -h "$W/uki.efi" | awk '{ print $2 }' | grep -x '.ucode' >/dev/null && ok "the live EFI image carries a .ucode section" || bad "no .ucode section in the live EFI image"
  uki_build amd64 "$W/kernel" "$W/plain.efi" kwick.live >/dev/null
  objdump -h "$W/plain.efi" | awk '{ print $2 }' | grep -x '.ucode' >/dev/null && bad "a .ucode section without LIVE_UCODE" || ok "no .ucode section without LIVE_UCODE"
else
  echo "skip  live EFI image checks (no systemd EFI stub or binutils here)"
fi
exit $fail
