#!/bin/bash
set -uo pipefail
ISO=${1:?usage: boot-speed.sh KWICKOS_ISO [RUNS]  (amd64 live ISO; KVM recommended)}
RUNS=${2:-3}
BUDGET_MS=${BUDGET_MS:-600}
TIMEOUT=${TIMEOUT:-90}
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
xorriso -osirrox on -indev "$ISO" -extract /kwick/vmlinuz "$W/vmlinuz" >/dev/null 2>&1
if [ ! -s "$W/vmlinuz" ]; then
  xorriso -osirrox on -indev "$ISO" -extract /kwick/root.erofs "$W/root.erofs" >/dev/null 2>&1
  KV=$(dump.erofs --ls --path=/usr/lib/kwick/kernels "$W/root.erofs" | awk '/FILENAME/ {f=1; next} f && $3 ~ /^[0-9]/ {print $3}' | sort -V | tail -1)
  dump.erofs --cat --path="/usr/lib/kwick/kernels/$KV/vmlinuz" "$W/root.erofs" > "$W/vmlinuz"
  rm -f "$W/root.erofs"
fi
[ -s "$W/vmlinuz" ] || { echo "boot-speed: no kernel found in $ISO"; exit 2; }
ACCEL=tcg; CPU=max; [ -w /dev/kvm ] && ACCEL=kvm && CPU=host
CHECK='grep+-q+/sys/fs/bpf+/proc/mounts&&grep+-q+/sys/fs/cgroup+/proc/mounts&&grep+-qx+/sbin/modprobe+/proc/sys/kernel/modprobe&&echo+SPEED-CHECKS-OK;poweroff+-f'
fail=0
ok() { printf 'ok    %s\n' "$1"; }
bad() { printf 'FAIL  %s\n' "$1"; fail=1; }
readys=""
for i in $(seq "$RUNS"); do
  L="$W/serial-$i.log"
  timeout "$TIMEOUT" qemu-system-x86_64 -M q35,accel=$ACCEL -cpu $CPU -m 512 -smp 2 -nographic -no-reboot -monitor none \
    -nic user,model=virtio-net-pci -kernel "$W/vmlinuz" -append "console=ttyS0 kwick.debug $(printf 'kwick.run=%s' "$CHECK")" \
    -drive file="$ISO",media=cdrom,if=none,id=cd,readonly=on -device virtio-scsi-pci -device scsi-cd,drive=cd \
    -serial stdio </dev/null 2>&1 | tr -d '\r' > "$L"
  grep -q '^SPEED-CHECKS-OK' "$L" && ok "run $i: bpf and cgroup2 mounted, kernel.modprobe restored" || bad "run $i: mount or modprobe checks failed"
  s=$(sed -n 's/.*stage1: start (entered at \([0-9]*\) ms).*/\1/p' "$L" | head -1); r=$(sed -n 's/.*ready in \([0-9]*\) ms.*/\1/p' "$L" | head -1)
  if [ -n "$s" ] && [ -n "$r" ]; then
    d=$((r - s))
    readys="$readys $r"
    [ "$d" -le "$BUDGET_MS" ] && ok "run $i: init to ready $d ms (budget $BUDGET_MS), ready at $r ms" || bad "run $i: init to ready took $d ms (budget $BUDGET_MS)"
  else
    bad "run $i: no kinit debug timeline on the console"
    tail -20 "$L"
  fi
  grep -q 'stage1: coldplug started' "$L" && grep -q 'coldplug: [0-9]* modaliases' "$L" && ok "run $i: coldplug ran" || bad "run $i: coldplug did not run"
done
[ -n "$readys" ] && echo "kinit ready (ms since kernel start):$readys"
exit $fail
