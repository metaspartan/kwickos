#!/bin/bash
set -uo pipefail
ARCH=${1:?arch}
HERE=$(cd "$(dirname "$0")" && pwd)
case $ARCH in
  amd64)   MODES="microvm ram direct efi iso"; ls /usr/share/OVMF/OVMF32_VARS_4M.fd >/dev/null 2>&1 && MODES="$MODES efi32 iso32" ;;
  arm64)   MODES="ram direct efi iso" ;;
  riscv64) MODES="ram direct" ;;
esac
[ -w /dev/kvm ] && [ "$ARCH" = "$(dpkg --print-architecture)" ] || export TIMEOUT=${TIMEOUT:-600}
fail=0
for m in $MODES; do
  out=$(TAIL=${TAIL:-40} bash "$HERE/boot-test.sh" "$ARCH" "$m" "${RUNCMD:-}")
  if [ $? -eq 0 ]; then grep '^RESULT' <<<"$out"; else echo "$out"; fail=1; fi
done
ISO="${OUT:-/out}/amd64/kwickos-amd64.iso"
if [ "$ARCH" = amd64 ] && [ -w /dev/kvm ] && [ -f "$ISO" ]; then
  bash "$HERE/boot-speed.sh" "$ISO" 1 || fail=1
fi
exit $fail
