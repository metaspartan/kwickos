import json
import os
import queue
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from rustbin import needs_rust_bin, rust_bin

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs")
REPO = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
CRATE = os.path.join(REPO, "src", "rust", "kwick-machine-stats")
INSTALL = "usr/bin/kwick-machine-stats"
BIN = rust_bin(INSTALL)
WRAPPER = os.path.join(ROOT, "usr", "bin", "kwick-machine-monitor")
DATA = os.path.join(ROOT, "usr", "share", "kwick", "machine-monitor")
LAUNCHER = os.path.join(ROOT, "usr", "share", "applications", "kwick-machine-monitor.desktop")
KEYS = os.path.join(ROOT, "usr", "share", "kwick", "keys", "defaults.json")
ICONS = os.path.join(ROOT, "usr", "share", "icons")
POSIX = os.name == "posix"
HZ = os.sysconf("SC_CLK_TCK") if POSIX else 100
PAGE = os.sysconf("SC_PAGE_SIZE") if POSIX else 4096
PF_KTHREAD = 0x00200000
PCI_IDS = ("/usr/share/misc/pci.ids", "/usr/share/hwdata/pci.ids", "/usr/share/pci.ids")

PROC_STAT_1 = """cpu  1000 0 500 8000 100 0 0 0 0 0
cpu0 500 0 250 4000 50 0 0 0 0 0
cpu1 500 0 250 4000 50 0 0 0 0 0
intr 12345 0 0
ctxt 50000
btime 1700000000
processes 900
procs_running 2
procs_blocked 0
"""

PROC_STAT_2 = """cpu  1300 0 600 8500 100 0 0 0 0 0
cpu0 700 0 300 4100 50 0 0 0 0 0
cpu1 600 0 300 4400 50 0 0 0 0 0
intr 12400 0 0
ctxt 51000
procs_running 1
procs_blocked 0
"""

MEMINFO = """MemTotal:        8000000 kB
MemFree:         1000000 kB
MemAvailable:    3000000 kB
Buffers:          200000 kB
Cached:          2500000 kB
SwapCached:        10000 kB
Active:          3000000 kB
AnonPages:       3500000 kB
Mlocked:           10000 kB
SwapTotal:       4000000 kB
SwapFree:        3000000 kB
Dirty:              1000 kB
Shmem:            300000 kB
Slab:             400000 kB
SReclaimable:     250000 kB
SUnreclaim:       150000 kB
KernelStack:       20000 kB
PageTables:        40000 kB
Committed_AS:   10000000 kB
CommitLimit:     8000000 kB
HugePages_Total:       0
"""

DISKSTATS_1 = """   7       0 loop0 100 0 2000 10 0 0 0 0 0 20 30 0 0 0 0
   8       0 sda 1000 10 20000 500 2000 20 40000 900 0 1500 1400 0 0 0 0
   8       1 sda1 900 10 18000 450 1900 20 38000 850 0 1400 1300 0 0 0 0
 259       0 nvme0n1 10 0 80 1 0 0 0 0 0 1 1 0 0 0 0
 252       0 zram0 50 0 400 0 60 0 480 0 0 2 2 0 0 0 0
"""

DISKSTATS_2 = """   7       0 loop0 100 0 2000 10 0 0 0 0 0 20 30 0 0 0 0
   8       0 sda 1100 10 22048 600 2100 20 44096 1000 0 2000 1600 0 0 0 0
   8       1 sda1 1000 10 20048 550 2000 20 42096 950 0 1900 1500 0 0 0 0
 259       0 nvme0n1 10 0 80 1 0 0 0 0 0 1 1 0 0 0 0
 252       0 zram0 50 0 400 0 60 0 480 0 0 2 2 0 0 0 0
"""

NET_DEV_1 = """Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo:  5000      50    0    0    0     0          0         0     5000      50    0    0    0     0       0          0
  kweth0: 100000    1000    0    0    0     0          0         0    20000     200    0    0    0     0       0          0
 kwlan0:      0       0    0    0    0     0          0         0        0       0    0    0    0     0       0          0
"""

NET_DEV_2 = """Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo:  9000      90    0    0    0     0          0         0     9000      90    0    0    0     0       0          0
  kweth0: 300000    1200    0    0    0     0          0         0    30000     250    0    0    0     0       0          0
 kwlan0:   1000       4    0    0    0     0          0         0     2000       8    0    0    0     0       0          0
"""

AMD_FDINFO = """pos:	0
flags:	02100002
drm-driver:	amdgpu
drm-client-id:	17
drm-pdev:	0000:03:00.0
drm-memory-vram:	123456 KiB
drm-memory-gtt: 	2048 KiB
drm-engine-gfx:	5000000000 ns
drm-engine-compute:	0 ns
"""

I915_FDINFO = """pos:	0
drm-driver:	i915
drm-client-id:	4
drm-pdev:	0000:00:02.0
drm-total-system0:	32 MiB
drm-resident-system0:	24 MiB
drm-engine-render:	2000000000 ns
drm-engine-video:	800000000 ns
drm-engine-capacity-video:	2
"""


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)


def stat_line(pid, comm, ppid=1, utime=0, stime=0, threads=1, start=1000, rss=100, flags=0, state="S", nice=0):
    f = [state, str(ppid), "0", "0", "0", "0", str(flags), "0", "0", "0", "0", str(utime), str(stime), "0", "0", "20", str(nice), str(threads),
         "0", str(start), "1000000", str(rss)] + ["0"] * 30
    return "%d (%s) %s\n" % (pid, comm, " ".join(f))


class Fixture(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp(prefix="kwick-machine-")
        self.proc = os.path.join(self.dir, "proc")
        self.sys = os.path.join(self.dir, "sys")
        self.share = os.path.join(self.dir, "share")
        self.config = os.path.join(self.dir, "config")
        os.makedirs(self.proc)
        os.makedirs(self.sys)
        write(os.path.join(self.proc, "stat"), PROC_STAT_1)
        write(os.path.join(self.proc, "meminfo"), MEMINFO)
        write(os.path.join(self.proc, "loadavg"), "0.52 0.58 0.59 3/712 12345\n")
        write(os.path.join(self.proc, "uptime"), "1234.5 100.0\n")
        write(os.path.join(self.proc, "diskstats"), "")
        write(os.path.join(self.proc, "net", "dev"), "")
        write(os.path.join(self.proc, "self", "mounts"), "")
        self.force_quit = os.path.join(self.dir, "missing-force-quit")

    def tearDown(self):
        shutil.rmtree(self.dir, ignore_errors=True)

    def p(self, *parts):
        return os.path.join(self.dir, *parts)

    def env(self, **extra):
        e = dict(os.environ)
        e.update(KWICK_PROC=self.proc, KWICK_SYS=self.sys, KWICK_FORCE_QUIT=self.force_quit, XDG_CONFIG_HOME=self.config,
                 XDG_DATA_HOME=self.share, XDG_DATA_DIRS=self.p("no-data-dirs"), HOME=self.p("home"), PATH="/usr/bin:/bin")
        e.update(extra)
        return e

    def run_bin(self, *args, env=None, timeout=30):
        return subprocess.run([BIN] + list(args), env=env or self.env(), capture_output=True, text=True, timeout=timeout)

    def snapshot(self, *args):
        r = self.run_bin("snapshot", "--json", *args)
        self.assertEqual(r.returncode, 0, r.stderr)
        return json.loads(r.stdout)

    def add(self, pid, comm, argv, exe=None, **kw):
        d = os.path.join(self.proc, str(pid))
        write(os.path.join(d, "stat"), stat_line(pid, comm, **kw))
        write(os.path.join(d, "statm"), "%d %d %d 1 0 1 0\n" % (kw.get("rss", 100) * 2, kw.get("rss", 100), 10))
        write(os.path.join(d, "cmdline"), "\0".join(argv) + ("\0" if argv else ""))
        if exe and not os.path.lexists(os.path.join(d, "exe")):
            os.symlink(exe, os.path.join(d, "exe"))
        return d

    def serve(self, **extra):
        return Server(self, self.env(**extra))


class Server:
    def __init__(self, test, env):
        self.p = subprocess.Popen([BIN, "serve"], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        self.q = queue.Queue()
        test.addCleanup(self.close)
        threading.Thread(target=self.pump, daemon=True).start()

    def pump(self):
        for line in self.p.stdout:
            self.q.put(line)
        self.q.put(None)

    def send(self, obj):
        self.p.stdin.write((obj if isinstance(obj, str) else json.dumps(obj)).encode() + b"\n")
        self.p.stdin.flush()

    def raw(self, timeout=15):
        line = self.q.get(timeout=timeout)
        if line is None:
            raise EOFError("server exited")
        return line

    def next(self, kind="tick", timeout=15, where=None):
        deadline = time.monotonic() + timeout
        while True:
            line = self.raw(max(0.1, deadline - time.monotonic()))
            obj = json.loads(line)
            if obj.get("type") == kind and (where is None or where(obj)):
                return obj

    def close(self):
        if self.p.poll() is None:
            try:
                self.send({"cmd": "quit"})
                self.p.wait(timeout=5)
            except (OSError, subprocess.TimeoutExpired, ValueError):
                self.p.kill()
                self.p.wait()
        for f in (self.p.stdin, self.p.stdout, self.p.stderr):
            try:
                f.close()
            except OSError:
                pass


def near(test, got, want, rel=0.12):
    test.assertTrue(abs(got - want) <= abs(want) * rel + 0.15, "%r is not near %r" % (got, want))


@needs_rust_bin(INSTALL)
class CliTests(Fixture):
    def test_help_and_usage(self):
        r = self.run_bin("--help")
        self.assertEqual(r.returncode, 0)
        self.assertTrue(r.stdout.startswith("usage: kwick-machine-stats serve "))
        self.assertIn("kwick-machine-stats snapshot [--json] [--names]", r.stdout)
        self.assertIn("kwick-machine-stats signal [--force] PID:START...", r.stdout)
        self.assertEqual(self.run_bin().stdout, r.stdout)
        self.assertEqual(self.run_bin("help").returncode, 0)
        bad = self.run_bin("bogus")
        self.assertEqual(bad.returncode, 2)
        self.assertEqual(bad.stdout, r.stdout)

    def test_text_snapshot(self):
        self.add(100, "busy", ["busy"])
        r = self.run_bin("snapshot")
        self.assertEqual(r.returncode, 0, r.stderr)
        lines = r.stdout.splitlines()
        self.assertTrue(lines[0].startswith("CPU      Processor, 2 logical processors: 0.0% (user 0.0%, system 0.0%)"), lines[0])
        self.assertEqual(lines[1], "Memory   5.1 GB of 8.2 GB used, 2.7 GB cached, swap 1.0 GB")
        self.assertEqual(lines[-1], "     100 busy                       0.0%% %10s" % ("%.1f KB" % (90 * PAGE / 1000.0)))


@needs_rust_bin(INSTALL)
class CpuTests(Fixture):
    def test_split_between_ticks(self):
        s = self.serve()
        s.send({"cmd": "interval", "value": 0.5})
        hello = s.next("hello")
        self.assertEqual(hello["info"]["cpu"]["logical"], 2)
        first = s.next()
        self.assertEqual(first["cpu"]["total"], 0.0)
        self.assertEqual(first["cpu"]["idle"], 100.0)
        write(os.path.join(self.proc, "stat"), PROC_STAT_2)
        t = s.next(where=lambda t: t["cpu"]["total"] != 0.0)
        c = t["cpu"]
        self.assertEqual((c["user"], c["system"], c["idle"], c["total"], c["iowait"], c["steal"]), (33.3, 11.1, 55.6, 44.4, 0.0, 0.0))
        self.assertEqual(c["cores"], [71.4, 27.3])
        self.assertGreater(c["ctxt"], 0)

    def test_loadavg_uptime_threads(self):
        c = self.snapshot()["cpu"]
        self.assertEqual(c["load"], [0.52, 0.58, 0.59])
        self.assertEqual(c["threads"], 712)
        self.assertEqual(c["uptime"], 1234)
        self.assertEqual(c["cores"], [0.0, 0.0])
        write(os.path.join(self.proc, "loadavg"), "")
        c = self.snapshot()["cpu"]
        self.assertEqual((c["load"], c["threads"]), ([0.0, 0.0, 0.0], 0))


@needs_rust_bin(INSTALL)
class CpuInfoTests(Fixture):
    def model(self, text):
        write(os.path.join(self.proc, "cpuinfo"), text)
        return self.snapshot()["info"]["cpu"]

    def test_model_x86(self):
        m = self.model("processor\t: 0\nmodel name\t: Intel(R) Core(TM) i7-1165G7 CPU @ 2.80GHz\nphysical id\t: 0\ncore id\t: 0\n"
                       "cpu MHz\t\t: 2800.000\nflags\t\t: fpu vme hypervisor sse\n\nprocessor\t: 1\nmodel name\t: Intel(R) Core(TM) i7-1165G7 CPU @ 2.80GHz\n"
                       "physical id\t: 0\ncore id\t: 1\n")
        self.assertEqual(m["model"], "Intel Core i7-1165G7")
        self.assertTrue(m["vm"])
        self.assertEqual((m["cores"], m["sockets"], m["mhz"], m["logical"]), (2, 1, 2800.0, 2))
        self.assertEqual(list(m), ["model", "vm", "sockets", "cores", "mhz", "logical", "caches", "max_mhz"])

    def test_model_amd_riscv_device_tree(self):
        self.assertEqual(self.model("model name\t: AMD Ryzen 7 5800X 8-Core Processor\n")["model"], "AMD Ryzen 7 5800X")
        self.assertEqual(self.model("processor\t: 0\nhart\t\t: 0\nisa\t\t: rv64imafdcv_zicbom\nmmu\t\t: sv39\nuarch\t\t: spacemit,x60\n")["model"],
                         "RISC-V rv64imafdcv")
        write(os.path.join(self.proc, "device-tree", "model"), "Raspberry Pi 5 Model B Rev 1.0\0")
        m = self.model("processor\t: 0\nBogoMIPS\t: 48.00\n")
        self.assertEqual(m["model"], "Raspberry Pi 5 Model B Rev 1.0")
        self.assertEqual((m["sockets"], m["cores"], m["mhz"]), (1, 0, 0.0))

    def test_caches_freq_and_temp(self):
        base = os.path.join(self.sys, "devices", "system", "cpu")
        for i, cpu in enumerate(("cpu0", "cpu1")):
            for idx, level, ctype, size, shared in (("index0", "1", "Data", "48K", cpu[3:]), ("index1", "1", "Instruction", "32K", cpu[3:]),
                                                    ("index2", "2", "Unified", "1280K", cpu[3:]), ("index3", "3", "Unified", "12288K", "0-1")):
                d = os.path.join(base, cpu, "cache", idx)
                write(os.path.join(d, "level"), level)
                write(os.path.join(d, "type"), ctype)
                write(os.path.join(d, "size"), size)
                write(os.path.join(d, "shared_cpu_list"), shared)
            d = os.path.join(base, cpu, "cpufreq")
            write(os.path.join(d, "scaling_cur_freq"), str((1200000, 2400000)[i]))
            write(os.path.join(d, "cpuinfo_max_freq"), str((3000000, 4200000)[i]))
        h0 = os.path.join(self.sys, "class", "hwmon", "hwmon0")
        write(os.path.join(h0, "name"), "acpitz")
        write(os.path.join(h0, "temp1_input"), "40000")
        h1 = os.path.join(self.sys, "class", "hwmon", "hwmon1")
        write(os.path.join(h1, "name"), "coretemp")
        write(os.path.join(h1, "temp1_input"), "61000")
        write(os.path.join(h1, "temp1_label"), "Core 0")
        write(os.path.join(h1, "temp2_input"), "65000")
        write(os.path.join(h1, "temp2_label"), "Package id 0")
        t = self.snapshot()
        c = t["info"]["cpu"]["caches"]
        self.assertEqual(c["L1"], 2 * (48 + 32) * 1024)
        self.assertEqual(c["L2"], 2 * 1280 * 1024)
        self.assertEqual(c["L3"], 12288 * 1024)
        self.assertEqual(t["info"]["cpu"]["max_mhz"], 4200)
        self.assertEqual((t["cpu"]["freq"], t["cpu"]["freqs"]), (1800, [1200, 2400]))
        self.assertEqual(t["cpu"]["temp"], 65.0)

    def test_temp_thermal_zone_fallback_and_none(self):
        self.assertIsNone(self.snapshot()["cpu"]["temp"])
        z = os.path.join(self.sys, "class", "thermal", "thermal_zone0")
        write(os.path.join(z, "type"), "cpu-thermal")
        write(os.path.join(z, "temp"), "52000")
        t = self.snapshot()
        self.assertEqual(t["cpu"]["temp"], 52.0)
        self.assertIsNone(t["cpu"]["freq"])
        self.assertNotIn("freqs", t["cpu"])


@needs_rust_bin(INSTALL)
class MemoryTests(Fixture):
    def test_summary(self):
        write(os.path.join(self.sys, "block", "zram0", "mm_stat"), "%d %d %d 0 0 0 0 0 0\n" % (900 << 20, 300 << 20, 320 << 20))
        write(os.path.join(self.sys, "block", "zram1", "mm_stat"), "garbage\n")
        write(os.path.join(self.proc, "pressure", "memory"), "some avg10=0.00 avg60=0.00 avg300=0.00 total=1\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=1\n")
        s = self.snapshot()["mem"]
        k = 1024
        self.assertEqual(list(s), ["total", "used", "avail", "free", "app", "wired", "cached", "buffers", "shmem", "dirty", "compressed", "zram_orig",
                                   "zram", "swap_total", "swap_used", "committed", "commit_limit", "pressure", "level", "psi"])
        self.assertEqual(s["total"], 8000000 * k)
        self.assertEqual(s["used"], 5000000 * k)
        self.assertEqual(s["app"], (3500000 + 300000) * k)
        self.assertEqual(s["wired"], (150000 + 20000 + 40000 + 10000) * k)
        self.assertEqual(s["cached"], (2500000 + 200000 + 250000 - 300000) * k)
        self.assertEqual(s["swap_used"], (4000000 - 3000000 - 10000) * k)
        self.assertEqual((s["compressed"], s["zram_orig"], s["zram"]), (320 << 20, 900 << 20, True))
        self.assertEqual((s["committed"], s["commit_limit"]), (10000000 * k, 8000000 * k))
        self.assertEqual(s["level"], "normal")
        self.assertEqual(s["pressure"], 53.1)
        self.assertEqual(s["psi"], 0.0)

    def test_pressure_levels(self):
        psi = os.path.join(self.proc, "pressure", "memory")
        for some, full, level, pressure in ((12.0, 1.0, "warning", 53.1), (40.0, 15.0, "critical", 80.0), (10.0, 20.0, "critical", 80.0)):
            write(psi, "some avg10=%.2f avg60=0 avg300=0 total=1\nfull avg10=%.2f avg60=0 avg300=0 total=1\n" % (some, full))
            s = self.snapshot()["mem"]
            self.assertEqual((s["level"], s["pressure"], s["psi"]), (level, pressure, some))
        os.remove(psi)
        write(os.path.join(self.proc, "meminfo"), MEMINFO.replace("MemAvailable:    3000000", "MemAvailable:     200000"))
        s = self.snapshot()["mem"]
        self.assertEqual((s["level"], s["psi"], s["zram"]), ("critical", -1, False))

    def test_no_available_field(self):
        write(os.path.join(self.proc, "meminfo"), "MemTotal: 1000\nMemFree: 100\nCached: 200\nBuffers: 50\n")
        s = self.snapshot()["mem"]
        self.assertEqual((s["avail"], s["used"]), (350, 650))


@needs_rust_bin(INSTALL)
class DiskTests(Fixture):
    def make_block(self, name, size, model="", rot=0, removable=0, device=True):
        b = os.path.join(self.sys, "block", name)
        write(os.path.join(b, "size"), str(size))
        write(os.path.join(b, "queue", "rotational"), str(rot))
        write(os.path.join(b, "removable"), str(removable))
        if device:
            write(os.path.join(b, "device", "model"), model)

    def test_physical_and_info(self):
        self.make_block("sda", 2000, "WDC WD10EZEX", rot=1)
        write(os.path.join(self.sys, "block", "sda", "device", "vendor"), "ATA     ")
        self.make_block("nvme0n1", 0, "Empty")
        self.make_block("nvme1n1", 4000, "Samsung SSD 980 PRO 1TB")
        self.make_block("vda", 4000, "", device=False)
        self.make_block("sdb", 100, "Stick", removable=1)
        self.make_block("loop0", 100, device=False)
        self.make_block("zram0", 100, device=False)
        write(os.path.join(self.proc, "diskstats"), DISKSTATS_1 + " 259 1 nvme1n1 1 0 8 0 0 0 0 0 0 0 0 0 0 0 0\n 253 0 vda 1 0 8 0 0 0 0 0 0 0 0 0 0 0 0\n"
              "   8 16 sdb 1 0 8 0 0 0 0 0 0 0 0 0 0 0 0\n   8 32 sdz 1 0 8 0 0 0 0 0 0 0 0 0 0 0 0\n")
        d = self.snapshot()["disks"]
        self.assertEqual([x["name"] for x in d], ["nvme1n1", "sda", "vda", "sdb"])
        by = {x["name"]: x for x in d}
        self.assertEqual(list(by["sda"]), ["name", "model", "size", "kind", "removable", "r", "w", "busy", "resp", "rt", "wt"])
        self.assertEqual((by["sda"]["model"], by["sda"]["kind"], by["sda"]["size"]), ("WDC WD10EZEX", "HDD", 2000 * 512))
        self.assertEqual((by["sda"]["rt"], by["sda"]["wt"], by["sda"]["busy"], by["sda"]["resp"]), (20000 * 512, 40000 * 512, 0.0, 0.0))
        self.assertEqual(by["nvme1n1"]["kind"], "NVMe SSD")
        self.assertEqual(by["vda"]["kind"], "Virtual disk")
        self.assertEqual((by["sdb"]["kind"], by["sdb"]["removable"]), ("Removable", True))

    def test_rates(self):
        self.make_block("sda", 2000, "Disk")
        write(os.path.join(self.proc, "diskstats"), DISKSTATS_1)
        s = self.serve()
        s.send({"cmd": "interval", "value": 0.5})
        a = s.next()
        write(os.path.join(self.proc, "diskstats"), DISKSTATS_2)
        b = s.next()
        dt = b["t"] - a["t"]
        d = b["disks"][0]
        near(self, d["r"], 2048 * 512 / dt)
        near(self, d["w"], 4096 * 512 / dt)
        near(self, d["busy"], min(100.0, 500 / (dt * 10)))
        self.assertEqual(d["resp"], 1.0)
        self.assertIsInstance(d["r"], int)
        self.assertIsInstance(d["busy"], float)

    @unittest.skipUnless(POSIX, "symlinks")
    def test_volumes(self):
        self.make_block("sda", 1000, "Disk")
        dev = os.path.join(self.sys, "devices", "pci", "block", "sda", "sda1")
        os.makedirs(dev)
        os.makedirs(os.path.join(self.sys, "class", "block"))
        os.symlink(dev, os.path.join(self.sys, "class", "block", "sda1"))
        stick = self.p("My Stick")
        os.makedirs(stick)
        write(os.path.join(self.proc, "self", "mounts"),
              "/dev/sda1 / ext4 rw 0 0\nproc /proc proc rw 0 0\ntmpfs /tmp tmpfs rw 0 0\n/dev/sda1 /tmp ext4 rw 0 0\n"
              "/dev/sdb1 %s exfat rw 0 0\n/dev/loop3 /snap/core/1 squashfs ro 0 0\nserver:/x %s nfs4 rw 0 0\n/dev/sdc1 /nonexistent-kwick ext4 rw 0 0\n"
              % (stick.replace(" ", "\\040"), self.dir))
        s = self.serve()
        s.next("hello")
        s.send({"cmd": "view"})
        v = s.next(where=lambda t: "volumes" in t)["volumes"]
        self.assertEqual([x["point"] for x in v], ["/", stick, self.dir])
        self.assertEqual(list(v[0]), ["source", "point", "fs", "total", "used", "free", "disk"])
        if not os.path.exists("/dev/sda1"):
            self.assertEqual(v[0]["disk"], "sda")
        self.assertEqual(v[2]["disk"], "")
        self.assertGreater(v[0]["total"], 0)


@needs_rust_bin(INSTALL)
class NetTests(Fixture):
    def iface(self, name, device=True, oper=None, speed=None, wireless=False):
        b = os.path.join(self.sys, "class", "net", name)
        os.makedirs(os.path.join(b, "device") if device else b, exist_ok=True)
        if wireless:
            os.makedirs(os.path.join(b, "wireless"))
        if oper:
            write(os.path.join(b, "operstate"), oper)
        if speed:
            write(os.path.join(b, "speed"), speed)

    def test_kinds_and_meta(self):
        self.iface("kweth0", oper="up", speed="1000")
        self.iface("kwlan0", oper="down", speed="-1", wireless=True)
        self.iface("kwdock0", device=False, oper="unknown")
        self.iface("wg9", device=False, oper="unknown")
        write(os.path.join(self.sys, "class", "net", "kweth0", "address"), "00:11:22:33:44:55\n")
        write(os.path.join(self.proc, "net", "dev"), NET_DEV_1 + "kwdock0: 1 1 0 0 0 0 0 0 1 1 0 0 0 0 0 0\n   wg9: 1 1 0 0 0 0 0 0 1 1 0 0 0 0 0 0\n")
        n = self.snapshot()["net"]
        self.assertEqual([(x["name"], x["kind"]) for x in n], [("kweth0", "ethernet"), ("kwlan0", "wifi"), ("wg9", "vpn"), ("kwdock0", "virtual")])
        e = n[0]
        self.assertEqual(list(e), ["name", "kind", "up", "speed", "mac", "ip", "rx", "tx", "rxp", "txp", "rxt", "txt", "rxpt", "txpt"])
        self.assertEqual((e["up"], e["speed"], e["mac"], e["ip"], e["rxt"], e["txpt"]), (True, 1000, "00:11:22:33:44:55", "", 100000, 200))
        self.assertEqual((n[1]["up"], n[1]["speed"]), (False, None))
        self.assertEqual((n[2]["up"], n[3]["up"]), (True, False))

    def test_rates(self):
        self.iface("kweth0", oper="up", speed="1000")
        write(os.path.join(self.proc, "net", "dev"), NET_DEV_1)
        s = self.serve()
        s.send({"cmd": "interval", "value": 0.5})
        a = s.next()
        write(os.path.join(self.proc, "net", "dev"), NET_DEV_2)
        b = s.next()
        dt = b["t"] - a["t"]
        e = b["net"][0]
        near(self, e["rx"], 200000 / dt)
        near(self, e["tx"], 10000 / dt)
        near(self, e["rxp"], 200 / dt)
        near(self, e["txp"], 50 / dt)


@needs_rust_bin(INSTALL)
class ProcessTests(Fixture):
    def rows(self, t):
        return {r["p"]: r for r in t["procs"]}

    def test_names_and_parsing(self):
        self.add(42, "Web (Content) x", ["/opt/web/content"], ppid=7, utime=30, stime=12, threads=9, start=555, rss=200, nice=-5, state="R")
        self.add(43, "plasma-systemmo", ["/usr/bin/plasma-systemmonitor"])
        self.add(44, "python3", ["/usr/bin/python3", "-I", "/usr/bin/kwick-store", "serve"])
        self.add(45, "bash", ["bash"])
        self.add(46, "", [], exe="/usr/bin/foo (deleted)")
        self.add(47, "python3", ["python3", "-c", "import time\nwhile True: pass"])
        self.add(48, "python3", ["python3", "-m", "http.server"])
        self.add(49, "sh", ["sh", "-c", "while :; do :; done"])
        self.add(50, "kwick-machine-s", ["/usr/bin/python3", "-I", "/usr/bin/kwick-machine-stats", "serve"], exe="/usr/bin/python3.13")
        self.add(51, "a\nb", ["x y"])
        self.add(52, "Ünïcode", ["/usr/bin/ünï", "arg"])
        write(os.path.join(self.proc, "53", "stat"), "garbage")
        rows = self.rows(self.snapshot())
        names = {p: rows[p]["n"] for p in range(42, 53)}
        self.assertEqual(names, {42: "Web (Content) x", 43: "plasma-systemmonitor", 44: "kwick-store", 45: "bash", 46: "foo", 47: "python3",
                                 48: "http.server", 49: "sh", 50: "kwick-machine-stats", 51: "a b", 52: "Ünïcode"})
        self.assertNotIn(53, rows)
        r = rows[42]
        self.assertEqual(list(r), ["p", "t", "n", "u", "c", "ct", "m", "th", "s", "ni", "e", "ea", "g", "gm", "cmd", "sys", "mine", "self"])
        self.assertEqual((r["t"], r["th"], r["s"], r["ni"], r["ct"], r["m"]), ("42:555", 9, "R", -5, 42 // HZ, (200 - 10) * PAGE))
        self.assertEqual((r["c"], r["e"], r["ea"], r["g"], r["gm"]), (0.0, 0.0, 0.0, 0.0, 0))
        self.assertEqual(rows[47]["cmd"], "python3 -c import time\nwhile True: pass")
        self.assertEqual(rows[52]["cmd"], "/usr/bin/ünï arg")
        self.assertFalse(r["self"])
        r = self.run_bin("snapshot", "--json")
        self.assertIn("Ünïcode", r.stdout)
        self.assertIn('"n": "a b"', r.stdout)

    def test_cpu_kernel_and_session(self):
        self.add(100, "firefox-esr", ["/usr/lib/firefox-esr/firefox-esr"], utime=100, threads=40, rss=1000)
        self.add(101, "Isolated Web Co", ["/usr/lib/firefox-esr/firefox-esr", "-contentproc"], ppid=100, utime=10, threads=20, rss=500)
        self.add(200, "kworker/0:1", [], ppid=2, flags=PF_KTHREAD, utime=5, threads=1)
        self.add(201, "kthreadd", [], ppid=0, utime=1, threads=1)
        self.add(300, "agetty", ["/sbin/agetty", "tty1"], utime=50)
        s = self.serve()
        s.send({"cmd": "interval", "value": 0.5})
        s.send({"cmd": "view", "procs": True})
        a = s.next(where=lambda t: "procs" in t)
        self.add(100, "firefox-esr", ["/usr/lib/firefox-esr/firefox-esr"], utime=100 + HZ, threads=40, rss=1000)
        self.add(101, "Isolated Web Co", ["/usr/lib/firefox-esr/firefox-esr", "-contentproc"], ppid=100, utime=10 + HZ // 2, threads=20, rss=500)
        self.add(200, "kworker/0:1", [], ppid=2, flags=PF_KTHREAD, utime=5 + HZ // 4)
        b = s.next(where=lambda t: "procs" in t)
        dt = b["t"] - a["t"]
        rows = self.rows(b)
        near(self, rows[100]["c"], 100.0 / dt)
        near(self, rows[101]["c"], 50.0 / dt)
        self.assertNotIn(200, rows)
        self.assertNotIn(201, rows)
        k = rows[0]
        self.assertEqual(list(k), ["p", "pp", "t", "n", "u", "uid", "c", "ct", "m", "rss", "th", "s", "ni", "e", "ea", "g", "gm", "cmd", "sys", "mine",
                                   "self", "kernel"])
        self.assertEqual((k["n"], k["cmd"], k["th"], k["kernel"], k["t"]), ("kernel", "2 kernel threads", 2, True, "0:0"))
        near(self, k["c"], 25.0 / dt)
        self.assertTrue(rows[300]["sys"])
        near(self, rows[100]["e"], rows[100]["c"], 0.01)
        self.assertTrue(0 < rows[100]["ea"] < rows[100]["c"])
        self.assertEqual(rows[100]["m"], (1000 - 10) * PAGE)
        self.assertEqual(rows[100]["mine"], os.getuid() == os.stat(self.proc).st_uid)

    def test_apps_from_desktop_files(self):
        write(os.path.join(self.share, "applications", "firefox-esr.desktop"),
              "[Desktop Entry]\nType=Application\nName=Firefox\nIcon=firefox-esr\nExec=/usr/lib/firefox-esr/firefox-esr %u\n")
        write(os.path.join(self.share, "applications", "kwick-helper.desktop"),
              "[Desktop Entry]\nType=Application\nName=Helper\nIcon=helper\nExec=kwick-helper\nNoDisplay=true\n")
        icon = os.path.join(self.share, "icons", "hicolor", "scalable", "apps", "firefox-esr.svg")
        write(icon, "<svg/>")
        self.force_quit = self.p("force-quit")
        write(self.force_quit, "")
        self.add(100, "firefox-esr", ["/usr/lib/firefox-esr/firefox-esr"])
        self.add(101, "Isolated Web Co", ["/usr/lib/firefox-esr/firefox-esr", "-contentproc"], ppid=100)
        self.add(102, "crashhelper", ["/opt/crash/helper"], ppid=101)
        self.add(400, "kwick-helper", ["/usr/bin/kwick-helper"])
        self.add(500, "kwin_wayland", ["/usr/bin/kwin_wayland"])
        s = self.serve()
        s.send({"cmd": "interval", "value": 0.5})
        s.send({"cmd": "view", "procs": True})
        t = s.next(where=lambda t: t.get("named"), timeout=20)
        rows = self.rows(t)
        self.assertEqual((rows[100]["n"], rows[100]["a"], rows[100]["an"], rows[100]["lead"], rows[100]["i"]), ("Firefox", "firefox-esr", "Firefox", True, icon))
        self.assertEqual((rows[101]["n"], rows[101]["a"], rows[101]["lead"]), ("Isolated Web Co", "firefox-esr", False))
        self.assertEqual((rows[102]["a"], rows[102]["lead"]), ("firefox-esr", False))
        self.assertNotIn("a", rows[400])
        self.assertNotIn("i", rows[400])
        self.assertEqual(list(rows[100])[-4:], ["i", "a", "an", "lead"])
        self.assertTrue(rows[500]["sys"])

    def test_gone_and_reused(self):
        self.add(100, "a", ["a"], utime=1000, start=1)
        self.add(101, "b", ["b"])
        s = self.serve()
        s.send({"cmd": "interval", "value": 0.5})
        s.send({"cmd": "view", "procs": True})
        a = s.next(where=lambda t: "procs" in t)
        self.assertEqual(sorted(self.rows(a)), [100, 101])
        shutil.rmtree(os.path.join(self.proc, "101"))
        shutil.rmtree(os.path.join(self.proc, "100"))
        self.add(100, "b", ["b"], utime=10, start=2)
        b = s.next(where=lambda t: "procs" in t)
        rows = self.rows(b)
        self.assertEqual(sorted(rows), [100])
        self.assertEqual((rows[100]["n"], rows[100]["c"], rows[100]["t"]), ("b", 0.0, "100:2"))

    def test_io_rates(self):
        d = self.add(100, "a", ["a"])
        write(os.path.join(d, "io"), "read_bytes: 1000\nwrite_bytes: 0\n")
        self.add(101, "b", ["b"])
        s = self.serve()
        s.send({"cmd": "interval", "value": 0.5})
        s.send({"cmd": "view", "procs": True, "io": True})
        a = s.next(where=lambda t: "procs" in t)
        write(os.path.join(d, "io"), "read_bytes: 5000\nwrite_bytes: 2000\n")
        b = s.next(where=lambda t: "procs" in t)
        r = self.rows(b)[100]
        dt = b["t"] - a["t"]
        self.assertEqual((r["rb"], r["wb"]), (5000, 2000))
        near(self, r["rr"], 4000 / dt)
        near(self, r["wr"], 2000 / dt)
        self.assertNotIn("rb", self.rows(b)[101])


@needs_rust_bin(INSTALL)
class GpuTests(Fixture):
    def make_amd(self, busy=True):
        dev = os.path.join(self.sys, "devices", "pci0000:00", "0000:03:00.0")
        write(os.path.join(dev, "uevent"), "DRIVER=amdgpu\nPCI_ID=1002:73BF\n")
        write(os.path.join(dev, "vendor"), "0x1002")
        write(os.path.join(dev, "device"), "0x73bf")
        if busy:
            write(os.path.join(dev, "gpu_busy_percent"), "37")
        write(os.path.join(dev, "mem_info_vram_used"), str(2 << 30))
        write(os.path.join(dev, "mem_info_vram_total"), str(16 << 30))
        write(os.path.join(dev, "mem_info_gtt_used"), str(100 << 20))
        write(os.path.join(dev, "hwmon", "hwmon3", "temp1_input"), "54000")
        write(os.path.join(dev, "hwmon", "hwmon3", "power1_average"), "45000000")
        write(os.path.join(dev, "hwmon", "hwmon3", "freq1_input"), "2100000000")
        drm = os.path.join(self.sys, "class", "drm")
        os.makedirs(os.path.join(drm, "card1"))
        os.makedirs(os.path.join(drm, "card1-DP-1"))
        os.makedirs(os.path.join(drm, "renderD128"))
        os.symlink(dev, os.path.join(drm, "card1", "device"))

    @unittest.skipUnless(POSIX, "symlinks")
    def test_find_and_sample_amd(self):
        self.make_amd()
        t = self.snapshot()
        g = t["info"]["gpus"]
        self.assertEqual(len(g), 1)
        self.assertEqual((g[0]["card"], g[0]["vendor"], g[0]["driver"], g[0]["pdev"]), ("card1", "AMD", "amdgpu", "0000:03:00.0"))
        if not any(os.path.exists(p) for p in PCI_IDS):
            self.assertEqual(g[0]["name"], "AMD GPU (amdgpu)")
        s = t["gpus"][0]
        self.assertEqual(list(s), ["busy", "vram_used", "vram_total", "gtt_used", "gtt_total", "freq", "max_freq", "temp", "power", "card", "name",
                                   "vendor", "driver", "src", "shared"])
        self.assertEqual((s["busy"], s["vram_used"], s["vram_total"], s["gtt_used"], s["gtt_total"]), (37, 2 << 30, 16 << 30, 100 << 20, None))
        self.assertEqual((s["temp"], s["power"], s["freq"], s["max_freq"], s["src"], s["shared"]), (54.0, 45.0, 2100, None, "sysfs", False))
        self.assertIsInstance(s["temp"], float)

    @unittest.skipUnless(POSIX, "symlinks")
    def test_intel_freq_from_card(self):
        dev = os.path.join(self.sys, "devices", "pci0000:00", "0000:00:02.0")
        write(os.path.join(dev, "uevent"), "DRIVER=i915\n")
        write(os.path.join(dev, "vendor"), "0x8086")
        write(os.path.join(dev, "device"), "0x46a6")
        card = os.path.join(self.sys, "class", "drm", "card0")
        write(os.path.join(card, "gt_act_freq_mhz"), "650")
        write(os.path.join(card, "gt_max_freq_mhz"), "1300")
        os.symlink(dev, os.path.join(card, "device"))
        r = self.run_bin("snapshot", "--json")
        t = json.loads(r.stdout)
        if not any(os.path.exists(p) for p in PCI_IDS):
            self.assertEqual(t["info"]["gpus"][0]["name"], "Intel GPU (i915)")
        s = t["gpus"][0]
        self.assertEqual((s["busy"], s["freq"], s["max_freq"], s["vram_total"], s["shared"], s["src"]), (None, 650, 1300, None, True, "fdinfo"))
        r = self.run_bin("snapshot")
        self.assertIn("utilization not available", r.stdout)

    def test_no_gpus(self):
        t = self.snapshot()
        self.assertEqual((t["gpus"], t["info"]["gpus"]), ([], []))

    @unittest.skipUnless(POSIX, "symlinks")
    def test_clients(self):
        self.make_amd(busy=False)
        for pid, text in ((10, AMD_FDINFO), (11, I915_FDINFO)):
            d = self.add(pid, "game%d" % pid, ["game%d" % pid])
            os.makedirs(os.path.join(d, "fd"))
            os.symlink("/dev/dri/renderD128", os.path.join(d, "fd", "5"))
            os.symlink("/dev/dri/renderD128", os.path.join(d, "fd", "6"))
            os.symlink("/dev/null", os.path.join(d, "fd", "0"))
            write(os.path.join(d, "fdinfo", "5"), text)
            write(os.path.join(d, "fdinfo", "6"), text)
        self.add(12, "idle", ["idle"])
        os.makedirs(os.path.join(self.proc, "12", "fd"))
        rows = {r["p"]: r for r in self.snapshot()["procs"]}
        self.assertEqual((rows[10]["gm"], rows[11]["gm"], rows[12]["gm"]), (123456 * 1024, 24 * 1048576, 0))
        s = self.serve()
        s.send({"cmd": "interval", "value": 1.0})
        s.send({"cmd": "view", "procs": True, "gpuprocs": True})
        a = s.next(where=lambda t: "procs" in t)
        for pid, text, old, new in ((10, AMD_FDINFO, "5000000000 ns", "5250000000 ns"), (11, I915_FDINFO, "800000000 ns", "1800000000 ns")):
            for fd in ("5", "6"):
                write(os.path.join(self.proc, str(pid), "fdinfo", fd), text.replace(old, new))
        b = s.next(where=lambda t: "procs" in t)
        dt = b["t"] - a["t"]
        rows = {r["p"]: r for r in b["procs"]}
        near(self, rows[10]["g"], 25.0 / dt)
        near(self, rows[11]["g"], min(100.0, 50.0 / dt))
        near(self, rows[10]["e"], rows[10]["g"] * 1.5, 0.05)
        g = b["gpus"][0]
        self.assertEqual((g["src"], g["clients"]), ("fdinfo", 1))
        near(self, g["busy"], 25.0 / dt)
        self.assertEqual(list(g["engines"]), ["gfx", "compute"])
        self.assertEqual(list(g)[9:11], ["engines", "clients"])


@needs_rust_bin(INSTALL)
class BatteryTests(Fixture):
    def supply(self, name, **values):
        d = os.path.join(self.sys, "class", "power_supply", name)
        for k, v in values.items():
            write(os.path.join(d, k), str(v))

    def test_energy_discharging(self):
        self.supply("BAT0", type="Battery", status="Discharging", capacity=50, energy_now=25000000, energy_full=50000000,
                    energy_full_design=60000000, power_now=10000000, cycle_count=120, manufacturer="SMP", model_name="L19M3PD6")
        self.supply("AC", type="Mains", online=0)
        self.supply("hidpp_battery_0", type="Battery", scope="Device", capacity=10)
        t = self.snapshot()
        self.assertTrue(t["info"]["battery"])
        self.assertEqual(t["battery"], {"level": 50, "status": "Discharging", "plugged": False, "power": 10.0, "remaining": 9000, "health": 83,
                                        "cycles": 120, "energy": 25.0, "full": 50.0, "design": 60.0, "model": "SMP L19M3PD6"})
        self.assertIn("Battery  50% discharging", self.run_bin("snapshot").stdout)

    def test_charge_charging(self):
        self.supply("BAT1", type="Battery", status="Charging", capacity=80, charge_now=4000000, charge_full=5000000,
                    charge_full_design=5000000, current_now=1000000, voltage_now=10000000)
        self.supply("ADP1", type="Mains", online=1)
        b = self.snapshot()["battery"]
        self.assertEqual((b["level"], b["plugged"], b["power"], b["remaining"], b["health"], b["cycles"], b["model"]), (80, True, 10.0, 3600, 100, None, ""))

    def test_none(self):
        self.supply("AC", type="Mains", online=1)
        t = self.snapshot()
        self.assertIsNone(t["battery"])
        self.assertFalse(t["info"]["battery"])


@needs_rust_bin(INSTALL)
class SignalTests(Fixture):
    def test_cli_refusals_and_tokens(self):
        write(os.path.join(self.proc, "4242", "stat"), stat_line(4242, "x", start=77))
        write(os.path.join(self.proc, "9", "stat"), stat_line(9, "kworker", start=5, flags=PF_KTHREAD))
        r = self.run_bin("signal", "1:1")
        self.assertEqual(r.returncode, 1)
        self.assertEqual(r.stderr, "kwick-machine-stats: 1:1: This process can’t be ended.\n")
        r = self.run_bin("signal", "x", "4242:78", "9:5", "--force")
        self.assertEqual(r.returncode, 2)
        self.assertEqual(r.stderr, "kwick-machine-stats: not a PID:START token: x\n")
        self.assertEqual(self.run_bin("signal", "4242:78").returncode, 0)
        self.assertEqual(self.run_bin("signal").returncode, 0)

    @unittest.skipUnless(POSIX, "signals")
    def test_really_signals_child(self):
        child = subprocess.Popen(["sleep", "30"])
        try:
            with open("/proc/%d/stat" % child.pid, encoding="utf-8") as f:
                start = f.read().rsplit(")", 1)[1].split()[19]
            env = self.env()
            del env["KWICK_PROC"]
            r = self.run_bin("signal", "%d:%s" % (child.pid, start), env=env)
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertEqual(child.wait(timeout=5), -15)
        finally:
            if child.poll() is None:
                child.kill()
                child.wait()


@needs_rust_bin(INSTALL)
class ServerTests(Fixture):
    def test_hello_interval_view_and_quit(self):
        write(os.path.join(self.config, "kwick", "layout"), "windows")
        write(os.path.join(self.config, "kwick", "appearance"), "light")
        write(os.path.join(self.config, "kwick", "colors.json"), '{"dark": {"accent": "#0a84ff", "n": 1.0}}')
        s = self.serve()
        hello = json.loads(s.raw())
        self.assertEqual(list(hello), ["layout", "appearance", "colors", "type", "info", "interval"])
        self.assertEqual((hello["type"], hello["layout"], hello["appearance"], hello["interval"]), ("hello", "windows", "light", 1.0))
        self.assertEqual(hello["colors"], {"dark": {"accent": "#0a84ff", "n": 1.0}})
        self.assertEqual(list(hello["info"]), ["cpu", "mem_total", "host", "os", "gpus", "battery", "nvidia"])
        self.assertEqual(hello["info"]["mem_total"], 8000000 * 1024)
        s.send("not json")
        s.send("[1]")
        s.send({"cmd": "nope"})
        s.send({"cmd": "interval", "value": 3})
        s.send({"cmd": "interval", "value": "0.5"})
        t = s.next()
        self.assertEqual(t["interval"], 0.5)
        self.assertNotIn("procs", t)
        self.assertEqual(list(t)[:3], ["type", "t", "dt"])
        self.assertNotIn("volumes", t)
        s.send({"cmd": "view", "procs": True, "gpu": False})
        t = s.next(where=lambda t: "procs" in t)
        self.assertNotIn("gpus", t)
        self.assertIn("volumes", t)
        self.assertEqual(list(t)[-3:], ["procs", "named", "interval"])
        t = s.next()
        self.assertNotIn("volumes", t)
        self.assertIsInstance(t["dt"], float)
        s.send({"cmd": "quit"})
        self.assertEqual(s.p.wait(timeout=5), 0)

    def test_signal_appearance_and_history_replies(self):
        write(os.path.join(self.proc, "4242", "stat"), stat_line(4242, "x", start=77))
        s = self.serve()
        s.next("hello")
        s.send({"cmd": "signal", "id": 3, "force": True, "targets": [[1, 1], [4242, 78], "junk", ["abc", 1]]})
        reply = s.next("signal")
        self.assertEqual(reply, {"type": "signal", "id": 3, "force": True, "results": [
            {"pid": 1, "error": "This process can’t be ended.", "perm": False}, {"pid": 4242, "error": "", "perm": False},
            {"pid": "abc", "error": "That process could not be found.", "perm": False}], "perm": False, "error": "This process can’t be ended."})
        s.send({"cmd": "signal"})
        self.assertEqual(s.next("signal"), {"type": "signal", "id": None, "force": False, "results": [], "perm": False, "error": ""})
        s.send({"cmd": "appearance"})
        a = s.next("appearance")
        self.assertEqual(a, {"layout": "macos", "appearance": "dark", "colors": {}, "type": "appearance"})
        s.send({"cmd": "battery-history"})
        self.assertEqual(s.next("battery-history"), {"type": "battery-history", "history": None})

    def test_exits_on_stdin_eof(self):
        s = self.serve()
        s.next("hello")
        s.p.stdin.close()
        self.assertEqual(s.p.wait(timeout=5), 0)

    def test_tick_shape(self):
        write(os.path.join(self.proc, "net", "dev"), NET_DEV_1)
        s = self.serve()
        info = s.next("hello")["info"]
        self.assertEqual(info["cpu"]["logical"], 2)
        self.assertFalse(info["battery"])
        self.assertEqual(info["gpus"], [])
        t = s.next()
        self.assertEqual(list(t), ["type", "t", "dt", "cpu", "mem", "disks", "net", "gpus", "battery", "interval"])
        self.assertEqual(list(t["cpu"]), ["total", "user", "system", "idle", "iowait", "steal", "cores", "load", "threads", "procs", "uptime", "ctxt",
                                          "freq", "temp"])
        self.assertEqual(t["cpu"]["procs"], 0)
        self.assertEqual(t["mem"]["total"], 8000000 * 1024)
        self.assertEqual((t["gpus"], t["battery"]), ([], None))


class PackagingTests(unittest.TestCase):
    def test_backend_is_rust(self):
        self.assertFalse(os.path.exists(os.path.join(ROOT, "usr", "bin", "kwick-machine-stats")))
        with open(os.path.join(CRATE, "install-path"), encoding="utf-8") as f:
            self.assertEqual(f.read().split(), [INSTALL])
        with open(os.path.join(CRATE, "Cargo.toml"), encoding="utf-8") as f:
            self.assertIn('name = "kwick-machine-stats"', f.read())
        self.assertTrue(os.path.isfile(os.path.join(CRATE, "Cargo.lock")))

    def test_no_comments_in_backend(self):
        src = os.path.join(CRATE, "src")
        for n in sorted(os.listdir(src)):
            with open(os.path.join(src, n), encoding="utf-8") as f:
                lines = f.read().splitlines()
            self.assertFalse([l for l in lines if l.strip().startswith(("//", "/*"))], n)

    def test_wrapper(self):
        with open(WRAPPER, encoding="utf-8") as f:
            text = f.read()
        self.assertTrue(text.startswith("#!/bin/sh"))
        self.assertIn("KWICK_APP_QML", text)
        self.assertIn("kwick-settings-app", text)
        self.assertIn("Machine Monitor", text)
        self.assertIn("exec kwick-machine-stats snapshot", text)
        self.assertTrue(os.path.isfile(os.path.join(DATA, "Main.qml")))

    def test_qml_files_listed(self):
        names = sorted(n for n in os.listdir(DATA) if n.endswith(".qml"))
        with open(os.path.join(DATA, "qmldir"), encoding="utf-8") as f:
            qmldir = f.read()
        self.assertIn("singleton Look", qmldir)
        for n in names:
            with open(os.path.join(DATA, n), encoding="utf-8") as f:
                text = f.read()
            self.assertEqual(text.count("{"), text.count("}"), n)
            self.assertNotIn("//", text.replace("://", ""), n)
        with open(os.path.join(DATA, "Mon.qml"), encoding="utf-8") as f:
            self.assertIn('"/usr/bin/kwick-machine-stats"', f.read())

    def test_launcher(self):
        with open(LAUNCHER, encoding="utf-8") as f:
            text = f.read()
        self.assertIn("Name=Machine Monitor\n", text)
        self.assertIn("GenericName=System Monitor\n", text)
        keywords = text.lower().split("keywords=")[1].split("\n")[0].split(";")
        self.assertIn("task manager", keywords)
        self.assertIn("activity monitor", keywords)
        self.assertNotIn("Name[", text)
        self.assertIn("Exec=kwick-machine-monitor", text)
        self.assertIn("Icon=kwick-machine-monitor", text)

    def test_icons(self):
        for theme in ("KwickOS", "KwickOS-Fluent", "KwickOS-Linux", "hicolor"):
            p = os.path.join(ICONS, theme, "scalable", "apps", "kwick-machine-monitor.svg")
            with open(p, encoding="utf-8") as f:
                self.assertIn("<svg", f.read())

    def test_shortcut(self):
        with open(KEYS, encoding="utf-8") as f:
            keys = json.load(f)
        a = [x for x in keys["actions"] if x["id"] == "machine-monitor"]
        self.assertEqual(len(a), 1)
        self.assertEqual(a[0]["command"], "kwick-machine-monitor")
        self.assertEqual(a[0]["keys"].get("kde/windows"), ["Ctrl+Shift+Esc"])
        self.assertNotIn("macos", a[0]["keys"])


if __name__ == "__main__":
    unittest.main()
