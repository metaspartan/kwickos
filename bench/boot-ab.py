import json, os, re, select, statistics, subprocess, sys, tempfile, time

USAGE = "usage: boot-ab.py iso|microvm RUNS NAME=OUTDIR [NAME=OUTDIR ...]  (OUTDIR holds kwickos-amd64.iso or .efi + initramfs)"
if len(sys.argv) < 4:
    sys.exit(USAGE)
MODE, RUNS = sys.argv[1], int(sys.argv[2])
SETS = [a.split("=", 1) for a in sys.argv[3:]]
NET = "kwick.run=while+!+ip+route|grep+-q+default;do+sleep+0.01;done;awk+'{print$1}'+/proc/uptime>/run/netready"
PROBE = ("cat /proc/uptime\n"
         "i=0; while [ ! -s /run/netready ] && [ $i -lt 500 ]; do sleep 0.02; i=$((i+1)); done; "
         "echo __N=$(cat /run/netready) __R=$(cat /run/kinit.ready); "
         "awk '/MemTotal/{t=$2}/MemAvailable/{a=$2}END{print \"__M=\" t-a}' /proc/meminfo; poweroff -f\n")


def kernel_of(out, w):
    k = os.path.join(w, "vmlinuz")
    if not os.path.exists(k):
        subprocess.run(["xorriso", "-osirrox", "on", "-indev", out + "/kwickos-amd64.iso", "-extract", "/kwick/vmlinuz", k], capture_output=True)
    if not os.path.exists(k):
        subprocess.run(["cp", out + "/kernel-generic/vmlinuz", k], check=True)
    return k


def qemu(out, w):
    q = ["nice", "-n", "19", "qemu-system-x86_64", "-m", "512", "-smp", "2", "-nographic", "-no-reboot", "-serial", "stdio"]
    if MODE == "iso":
        return q + ["-M", "q35,accel=kvm", "-cpu", "host", "-monitor", "none", "-nic", "user,model=virtio-net-pci",
                    "-kernel", kernel_of(out, w), "-append", "console=ttyS0 " + NET,
                    "-drive", "file=%s/kwickos-amd64.iso,media=cdrom,if=none,id=cd,readonly=on" % out,
                    "-device", "virtio-scsi-pci", "-device", "scsi-cd,drive=cd"]
    return q + ["-M", "microvm,accel=kvm,isa-serial=on,rtc=on", "-cpu", "host", "-nodefaults", "-no-user-config",
                "-netdev", "user,id=n0", "-device", "virtio-net-device,netdev=n0", "-kernel", out + "/kwickos-amd64.efi",
                "-initrd", out + "/kwickos-amd64-initramfs.cpio.zst", "-append", "console=ttyS0 reboot=t " + NET]


def boot(out, w):
    t0 = time.monotonic()
    p = subprocess.Popen(qemu(out, w), stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, bufsize=0)
    buf, prompt = b"", None
    while time.monotonic() - t0 < 60 and p.poll() is None:
        if select.select([p.stdout], [], [], 0.01)[0]:
            d = os.read(p.stdout.fileno(), 65536)
            if not d:
                break
            buf += d
            if prompt is None and re.search(rb"# $", buf):
                prompt = (time.monotonic() - t0) * 1000
                p.stdin.write(PROBE.encode())
    p.kill()
    p.wait()
    t = buf.decode(errors="replace")
    g = lambda k: (re.findall(r"__%s=([0-9.]+)" % k, t) or [None])[0]
    up = re.findall(r"^([0-9]+\.[0-9]+) [0-9.]+\r?$", t, re.M)
    return {"wall_prompt_ms": prompt, "guest_prompt_s": up[0] if up else None, "net_ready_s": g("N"), "kinit_ready_ms": g("R"), "mem_kib": g("M")}


rows = {n: [] for n, _ in SETS}
for i in range(RUNS):
    for name, out in SETS:
        w = tempfile.mkdtemp(prefix="boot-ab-%s-" % name)
        r = boot(out, w)
        rows[name].append(r)
        print("run", MODE, name, json.dumps(r), flush=True)
keys = ["wall_prompt_ms", "guest_prompt_s", "net_ready_s", "kinit_ready_ms", "mem_kib"]
for name, rs in rows.items():
    cols = []
    for k in keys:
        xs = sorted(float(r[k]) for r in rs if r[k] not in (None, ""))
        if xs:
            cols.append("%s=%g [%g-%g]" % (k, statistics.median(xs), xs[0], xs[-1]))
    print("median", MODE, name, "n=%d" % len(rs), " ".join(cols))
if len(SETS) == 2:
    a, b = rows[SETS[0][0]], rows[SETS[1][0]]
    cols = []
    for k in keys:
        d = sorted(float(x[k]) - float(y[k]) for x, y in zip(a, b) if x[k] not in (None, "") and y[k] not in (None, ""))
        if d:
            cols.append("%s=%g" % (k, statistics.median(d)))
    print("paired median %s-%s:" % (SETS[0][0], SETS[1][0]), " ".join(cols))
