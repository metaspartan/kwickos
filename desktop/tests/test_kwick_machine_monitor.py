import importlib.machinery
import importlib.util
import io
import json
import os
import shutil
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs")
SCRIPT = os.path.abspath(os.path.join(ROOT, "usr", "bin", "kwick-machine-stats"))
WRAPPER = os.path.join(ROOT, "usr", "bin", "kwick-machine-monitor")
DATA = os.path.join(ROOT, "usr", "share", "kwick", "machine-monitor")
LAUNCHER = os.path.join(ROOT, "usr", "share", "applications", "kwick-machine-monitor.desktop")
KEYS = os.path.join(ROOT, "usr", "share", "kwick", "keys", "defaults.json")
ICONS = os.path.join(ROOT, "usr", "share", "icons")

_loader = importlib.machinery.SourceFileLoader("kwick_machine_stats", SCRIPT)
_spec = importlib.util.spec_from_loader("kwick_machine_stats", _loader)
ka = importlib.util.module_from_spec(_spec)
_loader.exec_module(ka)
POSIX = os.name == "posix"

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
  eth0: 100000    1000    0    0    0     0          0         0    20000     200    0    0    0     0       0          0
 wlan0:      0       0    0    0    0     0          0         0        0       0    0    0    0     0       0          0
"""

NET_DEV_2 = """Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo:  9000      90    0    0    0     0          0         0     9000      90    0    0    0     0       0          0
  eth0: 300000    1200    0    0    0     0          0         0    30000     250    0    0    0     0       0          0
 wlan0:   1000       4    0    0    0     0          0         0     2000       8    0    0    0     0       0          0
"""

AMD_FDINFO = """pos:	0
flags:	02100002
mnt_id:	26
ino:	1067
drm-driver:	amdgpu
drm-client-id:	17
drm-pdev:	0000:03:00.0
pasid:	32790
drm-memory-vram:	123456 KiB
drm-memory-gtt: 	2048 KiB
drm-memory-cpu: 	0 KiB
amd-memory-visible-vram:	100 KiB
drm-engine-gfx:	5000000000 ns
drm-engine-compute:	0 ns
drm-engine-dec:	0 ns
"""

I915_FDINFO = """pos:	0
flags:	02100002
drm-driver:	i915
drm-client-id:	4
drm-pdev:	0000:00:02.0
drm-total-system0:	32 MiB
drm-resident-system0:	24 MiB
drm-engine-render:	2000000000 ns
drm-engine-copy:	0 ns
drm-engine-video:	800000000 ns
drm-engine-capacity-video:	2
"""

PCI_IDS = """# comment
1002  Advanced Micro Devices, Inc. [AMD/ATI]
	73bf  Navi 21 [Radeon RX 6800/6800 XT / 6900 XT]
		1002 0e3a  Radeon RX 6900 XT
	744c  Navi 31 [Radeon RX 7900 XT/7900 XTX/7900M]
8086  Intel Corporation
	46a6  Alder Lake-P GT2 [Iris Xe Graphics]
10de  NVIDIA Corporation
"""


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)


def stat_line(pid, comm, ppid=1, utime=0, stime=0, threads=1, start=1000, rss=100, flags=0, state="S"):
    f = [state, str(ppid), "0", "0", "0", "0", str(flags), "0", "0", "0", "0", str(utime), str(stime), "0", "0", "20", "0", str(threads),
         "0", str(start), "1000000", str(rss)] + ["0"] * 30
    return "%d (%s) %s\n" % (pid, comm, " ".join(f))


class Tmp(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp(prefix="kwick-machine-")
        self.proc = os.path.join(self.dir, "proc")
        self.sys = os.path.join(self.dir, "sys")
        os.makedirs(self.proc)
        os.makedirs(self.sys)

    def tearDown(self):
        shutil.rmtree(self.dir, ignore_errors=True)


class CpuTests(unittest.TestCase):
    def test_parse_stat(self):
        s = ka.parse_cpu_stat(PROC_STAT_1)
        self.assertEqual(s["total"][:4], [1000, 0, 500, 8000])
        self.assertEqual(s["ids"], [0, 1])
        self.assertEqual(len(s["cores"]), 2)
        self.assertEqual(s["ctxt"], 50000)
        self.assertEqual(s["running"], 2)

    def test_split(self):
        a, b = ka.parse_cpu_stat(PROC_STAT_1), ka.parse_cpu_stat(PROC_STAT_2)
        u = ka.cpu_split(a["total"], b["total"])
        self.assertAlmostEqual(u["user"], 33.3, places=1)
        self.assertAlmostEqual(u["system"], 11.1, places=1)
        self.assertAlmostEqual(u["idle"], 55.6, places=1)
        self.assertAlmostEqual(u["total"], 44.4, places=1)
        c0 = ka.cpu_split(a["cores"][0], b["cores"][0])
        c1 = ka.cpu_split(a["cores"][1], b["cores"][1])
        self.assertAlmostEqual(c0["total"], 71.4, places=1)
        self.assertAlmostEqual(c1["total"], 27.3, places=1)

    def test_split_without_history(self):
        self.assertEqual(ka.cpu_split(None, [1, 2, 3, 4, 0, 0, 0, 0])["idle"], 100.0)
        self.assertEqual(ka.cpu_split([1] * 8, [1] * 8)["total"], 0.0)

    def test_loadavg(self):
        load, threads = ka.parse_loadavg("0.52 0.58 0.59 3/712 12345\n")
        self.assertEqual(load, [0.52, 0.58, 0.59])
        self.assertEqual(threads, 712)
        self.assertEqual(ka.parse_loadavg(""), ([0.0, 0.0, 0.0], 0))


class CpuInfoTests(Tmp):
    def test_model_x86(self):
        write(os.path.join(self.proc, "cpuinfo"), "processor\t: 0\nmodel name\t: Intel(R) Core(TM) i7-1165G7 CPU @ 2.80GHz\nphysical id\t: 0\ncore id\t: 0\n"
              "cpu MHz\t\t: 2800.000\nflags\t\t: fpu vme hypervisor sse\n\nprocessor\t: 1\nmodel name\t: Intel(R) Core(TM) i7-1165G7 CPU @ 2.80GHz\n"
              "physical id\t: 0\ncore id\t: 1\n")
        m = ka.cpu_model(self.proc, self.sys)
        self.assertEqual(m["model"], "Intel Core i7-1165G7")
        self.assertTrue(m["vm"])
        self.assertEqual(m["cores"], 2)
        self.assertEqual(m["sockets"], 1)

    def test_model_amd_strips_core_count(self):
        write(os.path.join(self.proc, "cpuinfo"), "model name\t: AMD Ryzen 7 5800X 8-Core Processor\n")
        self.assertEqual(ka.cpu_model(self.proc, self.sys)["model"], "AMD Ryzen 7 5800X")

    def test_model_riscv(self):
        write(os.path.join(self.proc, "cpuinfo"), "processor\t: 0\nhart\t\t: 0\nisa\t\t: rv64imafdcv_zicbom\nmmu\t\t: sv39\nuarch\t\t: spacemit,x60\n")
        self.assertEqual(ka.cpu_model(self.proc, self.sys)["model"], "RISC-V rv64imafdcv")

    def test_model_device_tree(self):
        write(os.path.join(self.proc, "cpuinfo"), "processor\t: 0\nBogoMIPS\t: 48.00\n")
        write(os.path.join(self.proc, "device-tree", "model"), "Raspberry Pi 5 Model B Rev 1.0\0")
        self.assertEqual(ka.cpu_model(self.proc, self.sys)["model"], "Raspberry Pi 5 Model B Rev 1.0")

    def test_caches_count_shared_once(self):
        base = os.path.join(self.sys, "devices", "system", "cpu")
        for cpu in ("cpu0", "cpu1"):
            for idx, level, ctype, size, shared in (("index0", "1", "Data", "48K", cpu[3:]), ("index1", "1", "Instruction", "32K", cpu[3:]),
                                                    ("index2", "2", "Unified", "1280K", cpu[3:]), ("index3", "3", "Unified", "12288K", "0-1")):
                d = os.path.join(base, cpu, "cache", idx)
                write(os.path.join(d, "level"), level)
                write(os.path.join(d, "type"), ctype)
                write(os.path.join(d, "size"), size)
                write(os.path.join(d, "shared_cpu_list"), shared)
        c = ka.cpu_caches(self.sys)
        self.assertEqual(c["L1"], 2 * (48 + 32) * 1024)
        self.assertEqual(c["L2"], 2 * 1280 * 1024)
        self.assertEqual(c["L3"], 12288 * 1024)

    def test_temp_prefers_package(self):
        h0 = os.path.join(self.sys, "class", "hwmon", "hwmon0")
        write(os.path.join(h0, "name"), "acpitz")
        write(os.path.join(h0, "temp1_input"), "40000")
        h1 = os.path.join(self.sys, "class", "hwmon", "hwmon1")
        write(os.path.join(h1, "name"), "coretemp")
        write(os.path.join(h1, "temp1_input"), "61000")
        write(os.path.join(h1, "temp1_label"), "Core 0")
        write(os.path.join(h1, "temp2_input"), "65000")
        write(os.path.join(h1, "temp2_label"), "Package id 0")
        self.assertEqual(ka.find_cpu_temp(self.sys), os.path.join(h1, "temp2_input"))
        self.assertEqual(ka.milli(ka.read_int(ka.find_cpu_temp(self.sys))), 65.0)

    def test_temp_thermal_zone_fallback(self):
        z = os.path.join(self.sys, "class", "thermal", "thermal_zone0")
        write(os.path.join(z, "type"), "cpu-thermal")
        write(os.path.join(z, "temp"), "52000")
        self.assertEqual(ka.find_cpu_temp(self.sys), os.path.join(z, "temp"))

    def test_no_temp(self):
        self.assertEqual(ka.find_cpu_temp(self.sys), "")

    def test_freq_paths(self):
        for i, (cur, mx) in enumerate(((1200000, 3000000), (2400000, 4200000))):
            d = os.path.join(self.sys, "devices", "system", "cpu", "cpu%d" % i, "cpufreq")
            write(os.path.join(d, "scaling_cur_freq"), str(cur))
            write(os.path.join(d, "cpuinfo_max_freq"), str(mx))
        paths, maxf = ka.cpu_freq_paths([0, 1], self.sys)
        self.assertEqual(len(paths), 2)
        self.assertEqual(maxf, 4200)


class MemoryTests(Tmp):
    def test_meminfo(self):
        m = ka.parse_meminfo(MEMINFO)
        self.assertEqual(m["MemTotal"], 8000000 * 1024)
        self.assertEqual(m["HugePages_Total"], 0)

    def test_summary(self):
        s = ka.memory_summary(ka.parse_meminfo(MEMINFO), {"devices": 1, "orig": 900 << 20, "compr": 300 << 20, "used": 320 << 20},
                              {"some": 0.0, "full": 0.0})
        k = 1024
        self.assertEqual(s["total"], 8000000 * k)
        self.assertEqual(s["used"], 5000000 * k)
        self.assertEqual(s["app"], (3500000 + 300000) * k)
        self.assertEqual(s["wired"], (150000 + 20000 + 40000 + 10000) * k)
        self.assertEqual(s["cached"], (2500000 + 200000 + 250000 - 300000) * k)
        self.assertEqual(s["swap_used"], (4000000 - 3000000 - 10000) * k)
        self.assertEqual(s["compressed"], 320 << 20)
        self.assertTrue(s["zram"])
        self.assertEqual(s["level"], "normal")
        self.assertAlmostEqual(s["pressure"], 100 - 37.5 * 1.25, places=1)

    def test_pressure_levels(self):
        mi = ka.parse_meminfo(MEMINFO)
        self.assertEqual(ka.memory_summary(mi, None, {"some": 12.0, "full": 1.0})["level"], "warning")
        self.assertEqual(ka.memory_summary(mi, None, {"some": 40.0, "full": 15.0})["level"], "critical")
        low = dict(mi, MemAvailable=200000 * 1024)
        self.assertEqual(ka.memory_summary(low, None, {})["level"], "critical")
        self.assertEqual(ka.memory_summary(mi, None, {"some": 40.0, "full": 15.0})["pressure"], 80.0)
        self.assertEqual(ka.memory_summary(mi, None, {"some": 10.0, "full": 20.0})["pressure"], 80.0)

    def test_psi(self):
        p = ka.parse_psi("some avg10=1.50 avg60=0.80 avg300=0.20 total=1234\nfull avg10=0.25 avg60=0.00 avg300=0.00 total=99\n")
        self.assertEqual(p, {"some": 1.5, "full": 0.25})
        self.assertEqual(ka.parse_psi(None), {})

    def test_zram(self):
        write(os.path.join(self.sys, "block", "zram0", "mm_stat"), "104857600 31457280 33554432 0 33554432 10 0 100 0\n")
        write(os.path.join(self.sys, "block", "zram1", "mm_stat"), "garbage\n")
        write(os.path.join(self.sys, "block", "sda", "size"), "100")
        z = ka.parse_zram(self.sys)
        self.assertEqual(z, {"devices": 1, "orig": 104857600, "compr": 31457280, "used": 33554432})

    def test_no_available_field(self):
        s = ka.memory_summary({"MemTotal": 1000, "MemFree": 100, "Cached": 200, "Buffers": 50})
        self.assertEqual(s["avail"], 350)
        self.assertEqual(s["used"], 650)


class DiskTests(Tmp):
    def make_block(self, name, size, model="", rot=0, removable=0, device=True):
        b = os.path.join(self.sys, "block", name)
        write(os.path.join(b, "size"), str(size))
        write(os.path.join(b, "queue", "rotational"), str(rot))
        write(os.path.join(b, "removable"), str(removable))
        if device:
            write(os.path.join(b, "device", "model"), model)

    def test_parse(self):
        d = ka.parse_diskstats(DISKSTATS_1)
        self.assertEqual(d["sda"]["rsec"], 20000)
        self.assertEqual(d["sda"]["wsec"], 40000)
        self.assertEqual(d["sda"]["busy"], 1500)
        self.assertIn("loop0", d)

    def test_physical(self):
        self.make_block("sda", 1000, "Samsung SSD 870")
        self.make_block("nvme0n1", 0, "Empty")
        self.make_block("loop0", 100, device=False)
        self.make_block("zram0", 100, device=False)
        self.assertTrue(ka.physical_disk("sda", self.sys))
        self.assertFalse(ka.physical_disk("nvme0n1", self.sys))
        self.assertFalse(ka.physical_disk("loop0", self.sys))
        self.assertFalse(ka.physical_disk("zram0", self.sys))
        self.assertFalse(ka.physical_disk("sdz", self.sys))

    def test_info(self):
        self.make_block("sda", 2000, "WDC WD10EZEX", rot=1)
        write(os.path.join(self.sys, "block", "sda", "device", "vendor"), "ATA     ")
        self.make_block("nvme0n1", 4000, "Samsung SSD 980 PRO 1TB")
        self.make_block("vda", 4000, "", device=False)
        i = ka.disk_info("sda", self.sys)
        self.assertEqual(i["model"], "WDC WD10EZEX")
        self.assertEqual(i["kind"], "HDD")
        self.assertEqual(i["size"], 2000 * 512)
        self.assertEqual(ka.disk_info("nvme0n1", self.sys)["kind"], "NVMe SSD")
        self.assertEqual(ka.disk_info("vda", self.sys)["kind"], "Virtual disk")

    def test_rates(self):
        self.make_block("sda", 2000, "Disk")
        self.make_block("nvme0n1", 0, "Empty")
        s = ka.Sampler(self.proc, self.sys)
        write(os.path.join(self.proc, "diskstats"), DISKSTATS_1)
        s.disks(0.0, 0.0)
        write(os.path.join(self.proc, "diskstats"), DISKSTATS_2)
        out = s.disks(2.0, 2.0)
        self.assertEqual([d["name"] for d in out], ["sda"])
        d = out[0]
        self.assertEqual(d["r"], 2048 * 512 // 2)
        self.assertEqual(d["w"], 4096 * 512 // 2)
        self.assertEqual(d["busy"], 25.0)
        self.assertEqual(d["resp"], round(200 / 200, 1))

    def test_mounts(self):
        text = ("/dev/sda2 / ext4 rw 0 0\nproc /proc proc rw 0 0\ntmpfs /run tmpfs rw 0 0\n/dev/sda1 /boot/efi vfat rw 0 0\n"
                "/dev/sda2 /home ext4 rw 0 0\n/dev/sdb1 /media/me/My\\040Stick exfat rw 0 0\n/dev/loop3 /snap/core/1 squashfs ro 0 0\n"
                "server:/x /mnt/nfs nfs4 rw 0 0\n")
        m = ka.parse_mounts(text)
        self.assertEqual([x["point"] for x in m], ["/", "/boot/efi", "/media/me/My Stick", "/mnt/nfs"])

    @unittest.skipUnless(POSIX, "symlinks")
    def test_disk_of_partition(self):
        self.make_block("sda", 1000, "Disk")
        dev = os.path.join(self.sys, "devices", "pci", "block", "sda", "sda1")
        os.makedirs(dev)
        os.makedirs(os.path.join(self.sys, "class", "block"))
        os.symlink(dev, os.path.join(self.sys, "class", "block", "sda1"))
        devdir = os.path.join(self.dir, "dev")
        os.makedirs(devdir)
        write(os.path.join(devdir, "sda1"), "")
        self.assertEqual(ka.disk_of(os.path.join(devdir, "sda1"), self.sys), "")
        self.assertEqual(ka.disk_of("/dev/sda1", self.sys), "sda")
        self.assertEqual(ka.disk_of("server:/x", self.sys), "")


class NetTests(Tmp):
    def test_parse(self):
        n = ka.parse_net_dev(NET_DEV_1)
        self.assertEqual(n["eth0"], {"rx": 100000, "rxp": 1000, "tx": 20000, "txp": 200})
        self.assertIn("lo", n)

    def test_kind(self):
        for name in ("eth0", "wlan0", "docker0", "wg0"):
            os.makedirs(os.path.join(self.sys, "class", "net", name))
        os.makedirs(os.path.join(self.sys, "class", "net", "eth0", "device"))
        os.makedirs(os.path.join(self.sys, "class", "net", "wlan0", "device"))
        os.makedirs(os.path.join(self.sys, "class", "net", "wlan0", "wireless"))
        self.assertEqual(ka.iface_kind("eth0", self.sys), "ethernet")
        self.assertEqual(ka.iface_kind("wlan0", self.sys), "wifi")
        self.assertEqual(ka.iface_kind("docker0", self.sys), "virtual")
        self.assertEqual(ka.iface_kind("wg0", self.sys), "vpn")

    def test_rates(self):
        for name in ("eth0", "wlan0"):
            b = os.path.join(self.sys, "class", "net", name)
            os.makedirs(os.path.join(b, "device"))
            write(os.path.join(b, "operstate"), "up" if name == "eth0" else "down")
            write(os.path.join(b, "speed"), "1000" if name == "eth0" else "-1")
        os.makedirs(os.path.join(self.sys, "class", "net", "wlan0", "wireless"))
        s = ka.Sampler(self.proc, self.sys)
        write(os.path.join(self.proc, "net", "dev"), NET_DEV_1)
        s.network(0.0, True)
        write(os.path.join(self.proc, "net", "dev"), NET_DEV_2)
        out = s.network(2.0, False)
        self.assertEqual([n["name"] for n in out], ["eth0", "wlan0"])
        e = out[0]
        self.assertEqual((e["rx"], e["tx"], e["rxp"], e["txp"]), (100000, 5000, 100, 25))
        self.assertTrue(e["up"])
        self.assertEqual(e["speed"], 1000)
        self.assertFalse(out[1]["up"])
        self.assertIsNone(out[1]["speed"])
        self.assertEqual(out[1]["kind"], "wifi")


class ProcessParseTests(unittest.TestCase):
    def test_stat_with_odd_comm(self):
        s = ka.parse_pid_stat(stat_line(42, "Web (Content) x", ppid=7, utime=30, stime=12, threads=9, start=555, rss=200))
        self.assertEqual(s["comm"], "Web (Content) x")
        self.assertEqual((s["ppid"], s["utime"], s["stime"], s["threads"], s["start"], s["rss"]), (7, 30, 12, 9, 555, 200))
        self.assertIsNone(ka.parse_pid_stat("garbage"))
        self.assertIsNone(ka.parse_pid_stat(None))

    def test_statm(self):
        self.assertEqual(ka.parse_statm("1000 300 100 1 0 200 0\n"), (300, 100))
        self.assertEqual(ka.parse_statm(""), (0, 0))

    def test_io(self):
        io_text = "rchar: 100\nwchar: 200\nsyscr: 1\nsyscw: 2\nread_bytes: 4096\nwrite_bytes: 8192\ncancelled_write_bytes: 0\n"
        self.assertEqual(ka.parse_pid_io(io_text), {"rchar": 100, "wchar": 200, "read_bytes": 4096, "write_bytes": 8192})

    def test_display_name(self):
        self.assertEqual(ka.display_name("plasma-systemmo", ["/usr/bin/plasma-systemmonitor"], "/usr/bin/plasma-systemmonitor"),
                         "plasma-systemmonitor")
        self.assertEqual(ka.display_name("python3", ["/usr/bin/python3", "-I", "/usr/bin/kwick-store", "serve"], ""), "kwick-store")
        self.assertEqual(ka.display_name("bash", ["bash"], ""), "bash")
        self.assertEqual(ka.display_name("", [], "/usr/bin/foo"), "foo")
        self.assertEqual(ka.display_name("python3", ["python3", "-c", "import time\nwhile True: pass"], ""), "python3")
        self.assertEqual(ka.display_name("python3", ["python3", "-m", "http.server"], ""), "http.server")
        self.assertEqual(ka.display_name("sh", ["sh", "-c", "while :; do :; done"], ""), "sh")
        self.assertEqual(ka.display_name("kwick-machine-s", ["/usr/bin/python3", "-I", "/usr/bin/kwick-machine-stats", "serve"],
                                         "/usr/bin/python3.13"), "kwick-machine-stats")
        self.assertEqual(ka.display_name("a\nb", ["x y"], ""), "a b")


class FakeNames:
    ready = True
    started = True

    def __init__(self, table):
        self.table = table

    def find(self, base, comm):
        for k in (base, comm):
            if k and k.lower() in self.table:
                return self.table[k.lower()]
        return None

    def icon(self, name):
        return "/icons/%s.svg" % name if name else ""

    def session(self, comm, base, argv):
        return comm in ("plasmashell", "systemd")


class ProcessSampleTests(Tmp):
    def add(self, pid, comm, argv, **kw):
        d = os.path.join(self.proc, str(pid))
        write(os.path.join(d, "stat"), stat_line(pid, comm, **kw))
        write(os.path.join(d, "statm"), "%d %d %d 1 0 1 0\n" % (kw.get("rss", 100) * 2, kw.get("rss", 100), 10))
        write(os.path.join(d, "cmdline"), "\0".join(argv) + ("\0" if argv else ""))
        return d

    def test_cpu_memory_and_apps(self):
        names = FakeNames({"firefox-esr": {"id": "firefox-esr", "Name": "Firefox", "Icon": "firefox-esr"},
                           "kwick-helper": {"id": "kwick-helper", "Name": "Helper", "Icon": "helper", "NoDisplay": "true"}})
        self.add(100, "firefox-esr", ["/usr/lib/firefox-esr/firefox-esr"], utime=100, threads=40, rss=1000)
        self.add(101, "Isolated Web Co", ["/usr/lib/firefox-esr/firefox-esr", "-contentproc"], ppid=100, utime=10, threads=20, rss=500)
        self.add(200, "kworker/0:1", [], ppid=2, flags=ka.PF_KTHREAD, utime=5)
        self.add(201, "kthreadd", [], ppid=0, utime=1)
        self.add(300, "plasmashell", ["/usr/bin/plasmashell"], utime=50)
        self.add(400, "kwick-helper", ["/usr/bin/kwick-helper"], utime=0)
        p = ka.Procs(self.proc, names, me=999)
        first = p.sample(now=10.0)
        self.assertTrue(all(r["c"] == 0 for r in first))
        self.add(100, "firefox-esr", ["/usr/lib/firefox-esr/firefox-esr"], utime=100 + ka.HZ, threads=40, rss=1000)
        self.add(101, "Isolated Web Co", ["/usr/lib/firefox-esr/firefox-esr", "-contentproc"], ppid=100, utime=10 + ka.HZ // 2, threads=20, rss=500)
        self.add(200, "kworker/0:1", [], ppid=2, flags=ka.PF_KTHREAD, utime=5 + ka.HZ // 4)
        rows = {r["p"]: r for r in p.sample(now=11.0)}
        self.assertEqual(rows[100]["c"], 100.0)
        self.assertEqual(rows[101]["c"], 50.0)
        self.assertEqual(rows[100]["n"], "Firefox")
        self.assertEqual(rows[100]["a"], "firefox-esr")
        self.assertTrue(rows[100]["lead"])
        self.assertEqual(rows[101]["a"], "firefox-esr")
        self.assertFalse(rows[101]["lead"])
        self.assertEqual(rows[101]["n"], "Isolated Web Co")
        self.assertEqual(rows[101]["i"], "/icons/firefox-esr.svg")
        self.assertEqual(rows[100]["m"], (1000 - 10) * ka.PAGE)
        self.assertEqual(rows[100]["th"], 40)
        self.assertNotIn(200, rows)
        self.assertNotIn(201, rows)
        self.assertTrue(rows[0]["kernel"])
        self.assertEqual(rows[0]["c"], 25.0)
        self.assertTrue(rows[300]["sys"])
        self.assertNotIn("a", rows[400])
        self.assertEqual(rows[100]["e"], 100.0)
        self.assertEqual(rows[100]["ea"], 50.0)
        self.assertEqual(rows[100]["t"], "100:1000")

    def test_gone_processes_are_forgotten(self):
        self.add(100, "a", ["a"])
        self.add(101, "b", ["b"])
        p = ka.Procs(self.proc, None, me=999)
        p.sample(now=1.0)
        shutil.rmtree(os.path.join(self.proc, "101"))
        rows = p.sample(now=2.0)
        self.assertEqual([r["p"] for r in rows], [100])
        self.assertEqual(set(p.info), {"100:1000"})

    def test_reused_pid_is_new_process(self):
        self.add(100, "a", ["a"], utime=1000, start=1)
        p = ka.Procs(self.proc, None, me=999)
        p.sample(now=1.0)
        self.add(100, "b", ["b"], utime=10, start=2)
        rows = p.sample(now=2.0)
        self.assertEqual(rows[0]["n"], "b")
        self.assertEqual(rows[0]["c"], 0.0)

    def test_io_rates(self):
        d = self.add(100, "a", ["a"])
        write(os.path.join(d, "io"), "read_bytes: 1000\nwrite_bytes: 0\n")
        p = ka.Procs(self.proc, None, me=999)
        p.sample(now=1.0, want_io=True)
        write(os.path.join(d, "io"), "read_bytes: 5000\nwrite_bytes: 2000\n")
        r = p.sample(now=3.0, want_io=True)[0]
        self.assertEqual((r["rr"], r["wr"], r["rb"], r["wb"]), (2000, 1000, 5000, 2000))

    def test_gpu_column(self):
        self.add(100, "game", ["game"])
        p = ka.Procs(self.proc, None, me=999)
        r = p.sample(now=1.0, gpu={100: {"busy": 40.0, "mem": 4096, "pdev": "x"}})[0]
        self.assertEqual((r["g"], r["gm"], r["e"]), (40.0, 4096, 60.0))


class GpuTests(Tmp):
    def test_fdinfo_amd(self):
        f = ka.parse_fdinfo(AMD_FDINFO)
        self.assertEqual(f["driver"], "amdgpu")
        self.assertEqual(f["pdev"], "0000:03:00.0")
        self.assertEqual(f["client"], "17")
        self.assertEqual(f["engines"]["gfx"], 5000000000)
        self.assertEqual(f["mem"], 123456 * 1024)

    def test_fdinfo_i915(self):
        f = ka.parse_fdinfo(I915_FDINFO)
        self.assertEqual(f["capacity"], {"video": 2})
        self.assertEqual(f["mem"], 24 * 1048576)
        self.assertNotIn("capacity-video", f["engines"])

    def test_engine_busy(self):
        self.assertEqual(ka.engine_busy({"gfx": 0}, {"gfx": 500000000}, 1000000000), 50.0)
        self.assertEqual(ka.engine_busy({"video": 0}, {"video": 1000000000}, 1000000000, {"video": 2}), 50.0)
        self.assertEqual(ka.engine_busy({"gfx": 10}, {"gfx": 5}, 1000000000), 0.0)
        self.assertEqual(ka.engine_busy({}, {"gfx": 5}, 0), 0.0)
        self.assertEqual(ka.engine_busy({"gfx": 0}, {"gfx": 5000000000}, 1000000000), 100.0)

    def test_pci_name(self):
        ids = os.path.join(self.dir, "pci.ids")
        write(ids, PCI_IDS)
        self.assertEqual(ka.pci_name("0x1002", "0x73bf", (ids,)), ("Advanced Micro Devices, Inc. [AMD/ATI]", "Navi 21 [Radeon RX 6800/6800 XT / 6900 XT]"))
        self.assertEqual(ka.pci_name("8086", "46a6", (ids,))[1], "Alder Lake-P GT2 [Iris Xe Graphics]")
        self.assertEqual(ka.pci_name("10de", "2684", (ids,)), ("NVIDIA Corporation", ""))
        self.assertEqual(ka.pci_name("ffff", "0001", (ids,)), ("", ""))
        self.assertEqual(ka.pci_name("1002", "73bf", (os.path.join(self.dir, "missing"),)), ("", ""))

    def test_friendly(self):
        self.assertEqual(ka.friendly_gpu("", "Navi 21 [Radeon RX 6800/6800 XT / 6900 XT]", "1002", "amdgpu"), "AMD Radeon RX 6800/6800 XT / 6900 XT")
        self.assertEqual(ka.friendly_gpu("", "Alder Lake-P GT2 [Iris Xe Graphics]", "8086", "i915"), "Intel Iris Xe Graphics")
        self.assertEqual(ka.friendly_gpu("NVIDIA Corporation", "", "10de", "nvidia"), "NVIDIA GPU (nvidia)")
        self.assertEqual(ka.friendly_gpu("", "", "", "virtio_gpu"), "GPU (virtio_gpu)")

    def make_amd(self):
        ids = os.path.join(self.dir, "pci.ids")
        write(ids, PCI_IDS)
        dev = os.path.join(self.sys, "devices", "pci0000:00", "0000:03:00.0")
        write(os.path.join(dev, "uevent"), "DRIVER=amdgpu\nPCI_ID=1002:73BF\n")
        write(os.path.join(dev, "vendor"), "0x1002")
        write(os.path.join(dev, "device"), "0x73bf")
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
        return ids

    @unittest.skipUnless(POSIX, "symlinks")
    def test_find_and_sample_amd(self):
        ids = self.make_amd()
        gpus = ka.find_gpus(self.sys, (ids,))
        self.assertEqual(len(gpus), 1)
        g = gpus[0]
        self.assertEqual((g["card"], g["vendor"], g["driver"], g["pdev"]), ("card1", "AMD", "amdgpu", "0000:03:00.0"))
        self.assertEqual(g["name"], "AMD Radeon RX 6800/6800 XT / 6900 XT")
        s = ka.gpu_device_sample(g)
        self.assertEqual(s["busy"], 37)
        self.assertEqual(s["vram_used"], 2 << 30)
        self.assertEqual(s["vram_total"], 16 << 30)
        self.assertEqual(s["temp"], 54.0)
        self.assertEqual(s["power"], 45.0)
        self.assertEqual(s["freq"], 2100)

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
        g = ka.find_gpus(self.sys, ())[0]
        self.assertEqual(g["name"], "Intel GPU (i915)")
        s = ka.gpu_device_sample(g)
        self.assertIsNone(s["busy"])
        self.assertEqual((s["freq"], s["max_freq"]), (650, 1300))
        self.assertIsNone(s["vram_total"])

    def test_no_gpus(self):
        self.assertEqual(ka.find_gpus(self.sys, ()), [])

    @unittest.skipUnless(POSIX, "symlinks")
    def test_clients(self):
        for pid, text in ((10, AMD_FDINFO), (11, I915_FDINFO)):
            d = os.path.join(self.proc, str(pid))
            os.makedirs(os.path.join(d, "fd"))
            os.symlink("/dev/dri/renderD128", os.path.join(d, "fd", "5"))
            os.symlink("/dev/dri/renderD128", os.path.join(d, "fd", "6"))
            os.symlink("/dev/null", os.path.join(d, "fd", "0"))
            write(os.path.join(d, "fdinfo", "5"), text)
            write(os.path.join(d, "fdinfo", "6"), text)
        os.makedirs(os.path.join(self.proc, "12", "fd"))
        c = ka.GpuClients(self.proc)
        c.last_scan = 0
        c.scan()
        self.assertEqual({k: sorted(v) for k, v in c.fds.items()}, {10: ["5", "6"], 11: ["5", "6"]})
        per_pid, dev = c.sample(now=100.0)
        self.assertEqual(per_pid[10]["busy"], 0.0)
        self.assertEqual(per_pid[10]["mem"], 123456 * 1024)
        write(os.path.join(self.proc, "10", "fdinfo", "5"), AMD_FDINFO.replace("5000000000 ns", "5250000000 ns"))
        write(os.path.join(self.proc, "10", "fdinfo", "6"), AMD_FDINFO.replace("5000000000 ns", "5250000000 ns"))
        write(os.path.join(self.proc, "11", "fdinfo", "5"), I915_FDINFO.replace("800000000 ns", "1800000000 ns"))
        write(os.path.join(self.proc, "11", "fdinfo", "6"), I915_FDINFO.replace("800000000 ns", "1800000000 ns"))
        c.last_scan = 100.0
        per_pid, dev = c.sample(now=101.0)
        self.assertEqual(per_pid[10]["busy"], 25.0)
        self.assertEqual(per_pid[11]["busy"], 50.0)
        self.assertEqual(dev["0000:03:00.0"]["busy"], 25.0)
        self.assertEqual(dev["0000:03:00.0"]["clients"], 1)
        self.assertEqual(dev["0000:00:02.0"]["engines"]["video"], 50.0)

    def test_nvidia_line(self):
        v = ka.parse_nvidia_line("0, NVIDIA GeForce RTX 4070, 23, 1536, 12282, 48, 31.50, 2475, 3105, 00000000:01:00.0")
        self.assertEqual(v["name"], "NVIDIA GeForce RTX 4070")
        self.assertEqual(v["busy"], 23.0)
        self.assertEqual(v["vram_used"], 1536 * 1048576)
        self.assertEqual(v["vram_total"], 12282 * 1048576)
        self.assertEqual(v["power"], 31.5)
        self.assertEqual(v["bus"], "00000000:01:00.0")
        n = ka.parse_nvidia_line("0, Tesla, [N/A], 10, 100, 40, [N/A], 100, 200, 00000000:02:00.0")
        self.assertIsNone(n["busy"])
        self.assertIsNone(n["power"])
        self.assertIsNone(ka.parse_nvidia_line("garbage"))
        self.assertTrue(ka.bus_match("00000000:01:00.0", "0000:01:00.0"))
        self.assertFalse(ka.bus_match("00000000:01:00.0", "0000:02:00.0"))


class BatteryTests(Tmp):
    def supply(self, name, **values):
        d = os.path.join(self.sys, "class", "power_supply", name)
        for k, v in values.items():
            write(os.path.join(d, k), str(v))
        return d

    def test_energy_discharging(self):
        self.supply("BAT0", type="Battery", status="Discharging", capacity=50, energy_now=25000000, energy_full=50000000,
                    energy_full_design=60000000, power_now=10000000, cycle_count=120, manufacturer="SMP", model_name="L19M3PD6")
        self.supply("AC", type="Mains", online=0)
        self.supply("hidpp_battery_0", type="Battery", scope="Device", capacity=10)
        bats, ac = ka.battery_paths(self.sys)
        self.assertEqual(len(bats), 1)
        b = ka.battery_sample(bats, ac)
        self.assertEqual(b["level"], 50)
        self.assertFalse(b["plugged"])
        self.assertEqual(b["power"], 10.0)
        self.assertEqual(b["remaining"], 9000)
        self.assertEqual(b["health"], 83)
        self.assertEqual(b["cycles"], 120)
        self.assertEqual(b["model"], "SMP L19M3PD6")

    def test_charge_charging(self):
        self.supply("BAT1", type="Battery", status="Charging", capacity=80, charge_now=4000000, charge_full=5000000,
                    charge_full_design=5000000, current_now=1000000, voltage_now=10000000)
        self.supply("ADP1", type="Mains", online=1)
        bats, ac = ka.battery_paths(self.sys)
        b = ka.battery_sample(bats, ac)
        self.assertEqual(b["level"], 80)
        self.assertTrue(b["plugged"])
        self.assertEqual(b["power"], 10.0)
        self.assertEqual(b["remaining"], 3600)
        self.assertEqual(b["health"], 100)

    def test_none(self):
        self.supply("AC", type="Mains", online=1)
        bats, ac = ka.battery_paths(self.sys)
        self.assertIsNone(ka.battery_sample(bats, ac))


class SignalTests(Tmp):
    def test_refuses_init_and_self(self):
        self.assertNotEqual(ka.send_signal(1, "1", False, self.proc), "")
        self.assertNotEqual(ka.send_signal(55, "1", False, self.proc, me=55), "")
        self.assertNotEqual(ka.send_signal("x", "1", False, self.proc), "")

    def test_mismatched_start_is_ignored(self):
        write(os.path.join(self.proc, "4242", "stat"), stat_line(4242, "x", start=77))
        self.assertTrue(ka.same_process(4242, 77, self.proc))
        self.assertFalse(ka.same_process(4242, 78, self.proc))
        self.assertEqual(ka.send_signal(4242, 78, True, self.proc), "")

    def test_kernel_thread_is_not_same(self):
        write(os.path.join(self.proc, "9", "stat"), stat_line(9, "kworker", start=5, flags=ka.PF_KTHREAD))
        self.assertFalse(ka.same_process(9, 5, self.proc))

    @unittest.skipUnless(POSIX, "signals")
    def test_really_signals_child(self):
        import subprocess
        child = subprocess.Popen(["sleep", "30"])
        try:
            st = ka.parse_pid_stat(ka.read("/proc/%d/stat" % child.pid))
            self.assertEqual(ka.send_signal(child.pid, st["start"], False, "/proc"), "")
            self.assertEqual(child.wait(timeout=5), -15)
        finally:
            if child.poll() is None:
                child.kill()


class ServerTests(Tmp):
    def server(self):
        out = io.StringIO()
        sampler = ka.Sampler(self.proc, self.sys)
        return ka.Server(out=out, inp=io.StringIO(), sampler=sampler), out

    def test_interval_and_view(self):
        s, _ = self.server()
        s.handle(json.dumps({"cmd": "interval", "value": 2}))
        self.assertEqual(s.interval, 2.0)
        s.handle(json.dumps({"cmd": "interval", "value": 3}))
        self.assertEqual(s.interval, 2.0)
        s.handle(json.dumps({"cmd": "view", "procs": True, "gpuprocs": True}))
        self.assertTrue(s.view["procs"])
        self.assertTrue(s.view["gpuprocs"])
        self.assertTrue(s.kick)
        s.handle("not json")
        s.handle("[1]")
        s.handle(json.dumps({"cmd": "quit"}))
        self.assertFalse(s.running)

    def test_signal_reply(self):
        s, out = self.server()
        write(os.path.join(self.proc, "4242", "stat"), stat_line(4242, "x", start=77))
        s.handle(json.dumps({"cmd": "signal", "id": 3, "force": True, "targets": [[1, 1], [4242, 78], "junk"]}))
        reply = json.loads(out.getvalue().strip())
        self.assertEqual(reply["type"], "signal")
        self.assertEqual(reply["id"], 3)
        self.assertTrue(reply["force"])
        self.assertEqual(len(reply["results"]), 2)
        self.assertNotEqual(reply["error"], "")
        self.assertFalse(reply["perm"])

    def test_tick_shape(self):
        write(os.path.join(self.proc, "stat"), PROC_STAT_1)
        write(os.path.join(self.proc, "meminfo"), MEMINFO)
        write(os.path.join(self.proc, "loadavg"), "0.1 0.2 0.3 1/100 5\n")
        write(os.path.join(self.proc, "uptime"), "1234.5 100.0\n")
        write(os.path.join(self.proc, "diskstats"), "")
        write(os.path.join(self.proc, "net", "dev"), NET_DEV_1)
        write(os.path.join(self.proc, "self", "mounts"), "")
        sampler = ka.Sampler(self.proc, self.sys)
        info = sampler.static_info()
        self.assertEqual(info["cpu"]["logical"], 2)
        self.assertFalse(info["battery"])
        self.assertEqual(info["gpus"], [])
        sampler.tick({"procs": False}, 1.0, now=1.0)
        write(os.path.join(self.proc, "stat"), PROC_STAT_2)
        t = sampler.tick({"procs": True}, 1.0, now=2.0)
        self.assertEqual(t["type"], "tick")
        self.assertAlmostEqual(t["cpu"]["total"], 44.4, places=1)
        self.assertEqual(len(t["cpu"]["cores"]), 2)
        self.assertEqual(t["cpu"]["threads"], 100)
        self.assertEqual(t["cpu"]["uptime"], 1234)
        self.assertEqual(t["mem"]["total"], 8000000 * 1024)
        self.assertEqual(t["gpus"], [])
        self.assertIsNone(t["battery"])
        self.assertEqual(t["procs"], [])
        json.dumps(t)


class PackagingTests(unittest.TestCase):
    def test_backend_is_python_isolated(self):
        with open(SCRIPT, encoding="utf-8") as f:
            self.assertEqual(f.readline().strip(), "#!/usr/bin/python3 -I")

    def test_no_comments_in_backend(self):
        with open(SCRIPT, encoding="utf-8") as f:
            lines = f.read().splitlines()[1:]
        self.assertFalse([l for l in lines if l.strip().startswith("#")])

    def test_wrapper(self):
        with open(WRAPPER, encoding="utf-8") as f:
            text = f.read()
        self.assertTrue(text.startswith("#!/bin/sh"))
        self.assertIn("KWICK_APP_QML", text)
        self.assertIn("kwick-settings-app", text)
        self.assertIn("Machine Monitor", text)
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
