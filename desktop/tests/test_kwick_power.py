import json
import os
import shutil
import subprocess
import tempfile
import time
import unittest

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs")
SCRIPT = os.path.abspath(os.path.join(ROOT, "usr", "bin", "kwick-power"))
AWAKE = os.path.abspath(os.path.join(ROOT, "usr", "bin", "kwick-awake"))

DBUS = r'''#!/bin/sh
state=${KWICK_TEST_PPD:?}
echo "dbus-send $*" >> "$state.log"
case "$*" in
  *Properties.Set*) v=$(printf '%s\n' "$@" | sed -n 's/^variant:string://p'); echo "$v" > "$state" ;;
  *ActiveProfile*) printf 'method return\n   variant       string "%s"\n' "$(cat "$state")" ;;
  *Profiles*) printf 'method return\n   variant       array [\n      array [\n         dict entry(\n            string "Profile"\n            variant                   string "power-saver"\n         )\n         dict entry(\n            string "Driver"\n            variant                   string "placeholder"\n         )\n      ]\n      array [\n         dict entry(\n            string "Profile"\n            variant                   string "balanced"\n         )\n      ]\n%s   ]\n' "$( [ -f "$state.noperf" ] || printf '      array [\n         dict entry(\n            string "Profile"\n            variant                   string "performance"\n         )\n      ]\n')" ;;
esac
exit 0
'''


def write(path, value):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(str(value) + "\n")


def read(path):
    with open(path) as f:
        return f.read().strip()


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.sys = os.path.join(self.tmp, "sys")
        self.proc = os.path.join(self.tmp, "proc")
        self.psu = os.path.join(self.sys, "class", "power_supply")
        os.makedirs(self.psu)
        self.bin = os.path.join(self.tmp, "bin")
        os.makedirs(self.bin)
        with open(os.path.join(self.bin, "dbus-send"), "w") as f:
            f.write(DBUS)
        os.chmod(os.path.join(self.bin, "dbus-send"), 0o755)
        self.ppd = os.path.join(self.tmp, "ppd")
        write(self.ppd, "balanced")
        write(os.path.join(self.proc, "sys", "vm", "dirty_writeback_centisecs"), 500)
        write(os.path.join(self.proc, "cmdline"), "root=/dev/vda2 quiet")
        write(os.path.join(self.proc, "swaps"), "Filename Type Size Used Priority\n/dev/zram0 partition 4000000 0 100")
        write(os.path.join(self.sys, "power", "state"), "freeze mem")
        write(os.path.join(self.sys, "power", "image_size"), 3000000000)
        self.upower = os.path.join(self.tmp, "upower")
        os.makedirs(self.upower)
        self.env = dict(os.environ)
        self.env.update({
            "PATH": self.bin + os.pathsep + os.environ.get("PATH", ""),
            "KWICK_SYS": self.sys,
            "KWICK_PROC": self.proc,
            "KWICK_POWER_CONF": os.path.join(self.tmp, "etc", "power.conf"),
            "KWICK_POWER_RUN": os.path.join(self.tmp, "run"),
            "KWICK_POWER_STATE": os.path.join(self.tmp, "state"),
            "KWICK_UPOWER_HISTORY": self.upower,
            "KWICK_POWERDEVILRC": os.path.join(self.tmp, "powerdevilrc"),
            "KWICK_TEST_PPD": self.ppd,
            "TZ": "UTC",
        })

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def run_power(self, *args, check=True):
        p = subprocess.run(["sh", SCRIPT] + list(args), env=self.env, capture_output=True, text=True, timeout=30)
        if check and p.returncode != 0:
            self.fail("kwick-power %s failed: %s %s" % (" ".join(args), p.stdout, p.stderr))
        return p

    def status(self):
        return json.loads(self.run_power("status", "--json").stdout)

    def ac(self, online, kind="Mains", name="AC"):
        d = os.path.join(self.psu, name)
        write(os.path.join(d, "type"), kind)
        write(os.path.join(d, "online"), 1 if online else 0)

    def battery(self, name="BAT0", status="Discharging", now=30000000, full=50000000, design=60000000, power=10000000, limit=True):
        d = os.path.join(self.psu, name)
        write(os.path.join(d, "type"), "Battery")
        write(os.path.join(d, "present"), 1)
        write(os.path.join(d, "status"), status)
        write(os.path.join(d, "energy_now"), now)
        write(os.path.join(d, "energy_full"), full)
        write(os.path.join(d, "energy_full_design"), design)
        write(os.path.join(d, "power_now"), power)
        write(os.path.join(d, "capacity"), int(now * 100 / full))
        write(os.path.join(d, "cycle_count"), 123)
        write(os.path.join(d, "technology"), "Li-poly")
        write(os.path.join(d, "manufacturer"), "SMP\"")
        write(os.path.join(d, "model_name"), "5B10W13930")
        if limit:
            write(os.path.join(d, "charge_control_end_threshold"), 100)
            write(os.path.join(d, "charge_control_start_threshold"), 0)
        return d

    def conf(self):
        try:
            with open(self.env["KWICK_POWER_CONF"]) as f:
                return dict(l.strip().split("=", 1) for l in f if "=" in l)
        except FileNotFoundError:
            return {}

class PowerTest(Base):
    def test_no_battery_is_a_noop(self):
        self.ac(True)
        self.assertEqual(self.run_power("has-battery", check=False).returncode, 1)
        s = self.status()
        self.assertFalse(s["battery"])
        self.assertEqual(s["percent"], -1)
        p = self.run_power("daemon", check=False)
        if os.getuid() == 0:
            self.assertEqual(p.returncode, 0)
            self.assertIn("no system battery", p.stdout)
        self.run_power("apply", check=os.getuid() == 0)
        self.assertEqual(read(self.ppd), "balanced")
        self.assertFalse(os.path.exists(os.path.join(self.tmp, "state", "history.tsv")))

    def test_peripheral_battery_is_not_a_system_battery(self):
        d = self.battery(name="hidpp_battery_0", limit=False)
        write(os.path.join(d, "scope"), "Device")
        self.assertEqual(self.run_power("has-battery", check=False).returncode, 1)
        self.assertFalse(self.status()["battery"])

    def test_status_on_battery(self):
        self.ac(False)
        self.battery()
        self.assertEqual(self.run_power("has-battery", check=False).returncode, 0)
        self.assertEqual(self.run_power("on-battery", check=False).returncode, 0)
        s = self.status()
        self.assertTrue(s["battery"])
        self.assertFalse(s["ac"])
        self.assertEqual(s["state"], "discharging")
        self.assertEqual(s["percent"], 60)
        self.assertEqual(s["health"], 83)
        self.assertEqual(s["cycles"], 123)
        self.assertEqual(s["watts"], 10.0)
        self.assertEqual(s["minutes"], 180)
        self.assertEqual(s["vendor"], "SMP")
        self.assertEqual(s["design_wh"], 60.0)
        self.assertTrue(s["charge_limit"]["supported"])
        self.assertEqual(s["charge_limit"]["setting"], "off")
        self.assertEqual(s["charge_limit"]["end"], 80)
        self.assertEqual(s["profile"], "balanced")
        self.assertEqual(s["profiles"], ["power-saver", "balanced", "performance"])
        self.assertEqual(s["low_power_at"], 20)
        self.assertEqual(s["hibernate"], "unsupported")
        self.assertIsNone(s["last_sleep"])
        self.assertIn("Battery: 60%", self.run_power("status").stdout)

    def test_charging_time_counts_to_the_limit(self):
        self.ac(True)
        d = self.battery(status="Charging", now=30000000, full=50000000, power=20000000)
        write(os.path.join(d, "charge_control_end_threshold"), 80)
        s = self.status()
        self.assertTrue(s["ac"])
        self.assertEqual(s["state"], "charging")
        self.assertEqual(s["minutes"], 30)
        self.assertEqual(s["charge_limit"]["current_end"], 80)

    def test_charge_based_battery_and_usb_c_power(self):
        self.ac(True, kind="USB", name="ucsi-source-psy-USBC000:001")
        d = os.path.join(self.psu, "CMB0")
        write(os.path.join(d, "type"), "Battery")
        write(os.path.join(d, "status"), "Not charging")
        write(os.path.join(d, "charge_now"), 2000000)
        write(os.path.join(d, "charge_full"), 4000000)
        write(os.path.join(d, "charge_full_design"), 5000000)
        write(os.path.join(d, "voltage_min_design"), 11550000)
        write(os.path.join(d, "current_now"), 0)
        write(os.path.join(d, "voltage_now"), 12000000)
        s = self.status()
        self.assertTrue(s["battery"])
        self.assertTrue(s["ac"])
        self.assertEqual(s["state"], "not-charging")
        self.assertEqual(s["percent"], 50)
        self.assertEqual(s["health"], 80)
        self.assertEqual(s["full_wh"], 46.2)
        self.assertFalse(s["charge_limit"]["supported"])

    def test_history_24h_from_upower(self):
        now = 1700000000 // 3600 * 3600 + 1800
        self.env["KWICK_POWER_NOW"] = str(now)
        t0 = now // 3600 * 3600 + 3600 - 86400
        old = os.path.join(self.upower, "history-charge-OLD-40.00-1.dat")
        with open(old, "w") as f:
            f.write("%d\t50.000\tdischarging\n" % (t0 - 900000))
        cur = os.path.join(self.upower, "history-charge-5B10W13930-57.00-77.dat")
        rows = [
            (t0 - 600, 90, "discharging"),
            (t0 + 600, 88, "discharging"),
            (t0 + 1200, 85, "discharging"),
            (t0 + 3600 + 60, 80, "discharging"),
            (t0 + 3600 + 1200, 82, "charging"),
            (t0 + 3600 + 2400, 95, "charging"),
            (t0 + 7200 + 100, 100, "fully-charged"),
            (t0 + 86400 + 100, 99, "discharging"),
        ]
        with open(cur, "w") as f:
            for t, v, s in rows:
                f.write("%d\t%.3f\t%s\n" % (t, v, s))
        with open(os.path.join(self.upower, "history-rate-5B10W13930-57.00-77.dat"), "w") as f:
            f.write("%d\t8.000\tdischarging\n%d\t12.000\tdischarging\n%d\t30.000\tcharging\n" % (t0 + 600, t0 + 1200, t0 + 3700))
        h = json.loads(self.run_power("history", "--hours", "24", "--json").stdout)
        self.assertEqual(h["source"], "upower")
        self.assertEqual(h["to"] - h["from"], 86400)
        self.assertEqual(h["from"], t0)
        self.assertEqual(len(h["buckets"]), 24)
        self.assertEqual(h["buckets"][0]["used"], 3.0)
        self.assertEqual(h["buckets"][1]["used"], 5.0)
        self.assertEqual(h["buckets"][1]["charged"], 15.0)
        self.assertEqual(h["buckets"][2]["charged"], 5.0)
        self.assertEqual(h["buckets"][0]["watts"], 10.0)
        self.assertEqual(h["buckets"][2]["level"], 100.0)
        self.assertEqual(h["buckets"][5]["level"], -1)
        self.assertEqual(h["used"], 8.0)
        self.assertEqual(h["watts"], 10.0)
        self.assertEqual(h["points"][0], [t0, 90.0, 0])
        self.assertEqual(h["points"][-1], [t0 + 7200 + 100, 100.0, 1])
        self.assertTrue(all(p[0] < h["to"] for p in h["points"]))

    def test_history_10_days_merges_kwick_samples(self):
        day = 86400
        now = 1700000000 // day * day + 43200
        self.env["KWICK_POWER_NOW"] = str(now)
        first = now // day * day + day - 10 * day
        os.makedirs(os.path.join(self.tmp, "state"))
        with open(os.path.join(self.tmp, "state", "history.tsv"), "w") as f:
            f.write("%d\t100\tdischarging\t6.0\n" % (first + 100))
            f.write("%d\t70\tdischarging\t9.0\n" % (first + 7200))
            f.write("%d\t60\tdischarging\t9.0\n" % (first + day + 100))
            f.write("%d\t40\tdischarging\t9.0\n" % (first + 9 * day + 100))
            f.write("garbage line\n")
        h = json.loads(self.run_power("history", "--days", "10", "--json").stdout)
        self.assertEqual(h["source"], "kwick")
        self.assertEqual(h["bucket"], day)
        self.assertEqual(len(h["buckets"]), 10)
        self.assertEqual(h["buckets"][0]["used"], 30.0)
        self.assertEqual(h["buckets"][1]["used"], 10.0)
        self.assertEqual(h["buckets"][9]["used"], 20.0)
        self.assertEqual(h["used"], 60.0)
        self.assertEqual(h["buckets"][0]["watts"], 7.5)

    def test_history_without_data(self):
        h = json.loads(self.run_power("history", "--json").stdout)
        self.assertEqual(h["points"], [])
        self.assertEqual(len(h["buckets"]), 24)
        self.assertEqual(h["used"], 0.0)
        self.assertNotEqual(self.run_power("history", "--hours", "x", check=False).returncode, 0)

    def test_hibernate_state(self):
        self.assertEqual(self.run_power("hibernate").stdout.strip(), "unsupported")
        write(os.path.join(self.sys, "power", "state"), "freeze mem disk")
        self.assertEqual(self.run_power("hibernate").stdout.strip(), "no-resume")
        write(os.path.join(self.proc, "cmdline"), "root=/dev/vda2 resume=UUID=abc resume_offset=1234")
        self.assertEqual(self.run_power("hibernate").stdout.strip(), "no-swap")
        write(os.path.join(self.proc, "swaps"), "Filename Type Size Used Priority\n/dev/zram0 partition 4000000 0 100\n/swapfile file 8000000 0 -2")
        self.assertEqual(self.run_power("hibernate").stdout.strip(), "ready")

    def test_sleep_hook_records_drain(self):
        self.ac(False)
        d = self.battery(now=40000000)
        self.env["KWICK_POWER_NOW"] = "1000"
        self.run_power("sleep-hook", "pre", "suspend")
        write(os.path.join(d, "energy_now"), 39000000)
        self.env["KWICK_POWER_NOW"] = str(1000 + 4 * 3600)
        self.run_power("sleep-hook", "post", "suspend")
        s = self.status()["last_sleep"]
        self.assertEqual(s["minutes"], 240)
        self.assertEqual(s["used"], 2.0)
        self.assertEqual(s["per_hour"], 0.5)
        self.assertEqual(s["mode"], "suspend")

    def test_set_rejects_bad_values(self):
        for args in (("charge-limit", "maybe"), ("charge-limit-end", "40"), ("charge-limit-end", "x"), ("profile-ac", "turbo"),
                     ("low-power-at", "3"), ("low-power-at", "90"), ("tuning", "yes"), ("unknown", "1"), ("charge-limit",)):
            self.assertNotEqual(self.run_power("set", *args, check=False).returncode, 0, args)
        self.assertEqual(self.conf(), {})

    def test_usb_pd_and_usb_c_power_sources_detected_as_ac(self):
        self.battery(status="Charging")
        for kind in ("USB_PD", "USB_PD_DRP", "USB_C", "USB_DCP"):
            self.ac(True, kind=kind, name="ucsi0")
            self.assertTrue(self.status()["ac"], kind)
            self.ac(False, kind=kind, name="ucsi0")
            self.assertFalse(self.status()["ac"], kind)

    def test_awake_held_display_distinguishes_system_only(self):
        e = dict(self.env, XDG_RUNTIME_DIR=self.tmp, KWICK_AWAKE_HOLD=os.path.join(self.tmp, "no-hold"))
        try:
            r = subprocess.run(["sh", AWAKE, "on", "--system"], env=e, capture_output=True, text=True, timeout=15)
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertEqual(subprocess.run(["sh", AWAKE, "held"], env=e, capture_output=True, timeout=15).returncode, 0)
            self.assertNotEqual(subprocess.run(["sh", AWAKE, "held", "--display"], env=e, capture_output=True, timeout=15).returncode, 0)
            r2 = subprocess.run(["sh", AWAKE, "on"], env=e, capture_output=True, text=True, timeout=15)
            self.assertEqual(r2.returncode, 0, r2.stderr)
            self.assertEqual(subprocess.run(["sh", AWAKE, "held"], env=e, capture_output=True, timeout=15).returncode, 0)
            self.assertEqual(subprocess.run(["sh", AWAKE, "held", "--display"], env=e, capture_output=True, timeout=15).returncode, 0)
        finally:
            subprocess.run(["sh", AWAKE, "off"], env=e, capture_output=True, timeout=15)

    def test_sleep_hook_post_clears_tuned_key_and_reapplies_charge_limit(self):
        self.ac(False)
        bat = self.battery()
        os.makedirs(os.path.dirname(self.env["KWICK_POWER_CONF"]), exist_ok=True)
        write(self.env["KWICK_POWER_CONF"], "charge_limit=on\ncharge_limit_end=80")
        run = self.env["KWICK_POWER_RUN"]
        write(os.path.join(run, "tuned"), "battery")
        write(os.path.join(run, "key"), "battery:0")
        write(os.path.join(bat, "charge_control_end_threshold"), 100)
        self.run_power("sleep-hook", "post", "suspend")
        self.assertFalse(os.path.exists(os.path.join(run, "tuned")))
        self.assertFalse(os.path.exists(os.path.join(run, "key")))
        self.assertEqual(read(os.path.join(bat, "charge_control_end_threshold")), "80")

    def test_session_uses_display_held_restores_dpms_and_hibernate(self):
        self.ac(True)
        bat = self.battery(status="Charging")
        write(os.path.join(self.sys, "power", "state"), "freeze mem disk")
        write(os.path.join(self.proc, "cmdline"), "root=/dev/vda2 resume=UUID=abc")
        write(os.path.join(self.proc, "swaps"), "Filename Type Size Used Priority\n/swapfile file 8000000 0 -2")
        log = os.path.join(self.tmp, "session.log")
        for tool in ("swaymsg", "loginctl", "notify-send"):
            p = os.path.join(self.bin, tool)
            with open(p, "w") as f:
                f.write("#!/bin/sh\necho \"%s $*\" >> \"%s\"\n" % (tool, log))
            os.chmod(p, 0o755)
        swayidle = os.path.join(self.bin, "swayidle")
        with open(swayidle, "w") as f:
            f.write("#!/bin/sh\necho \"swayidle $*\" >> \"%s\"\nexec sleep 60\n" % log)
        os.chmod(swayidle, 0o755)
        e = dict(self.env, KWICK_POWER_SESSION_TICK="1")
        e.pop("WAYLAND_DISPLAY", None)
        proc = subprocess.Popen(["sh", SCRIPT, "session", "sway"], env=e, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            for _ in range(50):
                if os.path.exists(log) and "swayidle" in read(log):
                    break
                time.sleep(0.05)
            write(os.path.join(self.psu, "AC", "online"), 0)
            write(os.path.join(bat, "status"), "Discharging")
            for _ in range(60):
                if os.path.exists(log) and "suspend-then-hibernate" in read(log):
                    break
                time.sleep(0.05)
        finally:
            proc.terminate()
            proc.wait(timeout=10)
        logged = read(log)
        self.assertIn("kwick-awake held --display || swaylock -f", logged)
        self.assertIn("kwick-awake held || loginctl suspend-then-hibernate", logged)
        self.assertIn("swaymsg output * power on", logged)


@unittest.skipUnless(os.getuid() == 0, "applying settings needs root")
class PowerApplyTest(Base):
    def test_profiles_follow_power_source_and_remember_changes(self):
        self.ac(True)
        bat = self.battery(status="Charging")
        self.run_power("set", "profile-ac", "performance")
        self.assertEqual(read(self.ppd), "performance")
        self.assertEqual(self.conf()["profile_ac"], "performance")
        write(os.path.join(self.psu, "AC", "online"), 0)
        write(os.path.join(bat, "status"), "Discharging")
        self.run_power("apply")
        self.assertEqual(read(self.ppd), "balanced")
        write(self.ppd, "power-saver")
        self.run_power("apply")
        self.assertEqual(self.conf()["profile_battery"], "power-saver")
        write(os.path.join(self.psu, "AC", "online"), 1)
        write(os.path.join(bat, "status"), "Charging")
        self.run_power("apply")
        self.assertEqual(read(self.ppd), "performance")
        write(os.path.join(self.psu, "AC", "online"), 0)
        write(os.path.join(bat, "status"), "Discharging")
        self.run_power("apply")
        self.assertEqual(read(self.ppd), "power-saver")

    def test_missing_performance_falls_back_to_balanced(self):
        self.ac(True)
        self.battery(status="Charging")
        write(self.ppd + ".noperf", 1)
        write(self.ppd, "power-saver")
        os.makedirs(os.path.dirname(self.env["KWICK_POWER_CONF"]))
        write(self.env["KWICK_POWER_CONF"], "profile_ac=performance")
        self.run_power("apply")
        self.assertEqual(read(self.ppd), "balanced")

    def test_low_power_mode_at_threshold_until_plugged_in(self):
        self.ac(False)
        bat = self.battery(now=10000000)
        self.run_power("apply")
        self.assertEqual(read(self.ppd), "power-saver")
        self.assertTrue(self.status()["low_power"])
        write(os.path.join(bat, "energy_now"), 13000000)
        self.run_power("apply")
        self.assertEqual(read(self.ppd), "power-saver")
        write(os.path.join(self.psu, "AC", "online"), 1)
        write(os.path.join(bat, "status"), "Charging")
        self.run_power("apply")
        self.assertEqual(read(self.ppd), "balanced")
        self.assertFalse(self.status()["low_power"])
        self.assertNotIn("profile_battery", self.conf())
        self.run_power("set", "low-power-at", "0")
        write(os.path.join(self.psu, "AC", "online"), 0)
        write(os.path.join(bat, "status"), "Discharging")
        self.run_power("apply")
        self.assertEqual(read(self.ppd), "balanced")

    def test_charge_limit_and_top_up_once(self):
        self.ac(True)
        bat = self.battery(status="Charging")
        end = os.path.join(bat, "charge_control_end_threshold")
        start = os.path.join(bat, "charge_control_start_threshold")
        self.run_power("set", "charge-limit", "on")
        self.assertEqual(read(end), "80")
        self.assertEqual(read(start), "75")
        self.run_power("set", "charge-limit-end", "90")
        self.assertEqual(read(end), "90")
        self.run_power("set", "charge-limit", "once")
        self.assertEqual(read(end), "100")
        self.assertTrue(self.status()["charge_limit"]["once"])
        self.run_power("apply")
        self.assertEqual(read(end), "100")
        write(os.path.join(self.psu, "AC", "online"), 0)
        write(os.path.join(bat, "status"), "Discharging")
        self.run_power("apply")
        self.assertEqual(read(end), "90")
        self.assertFalse(self.status()["charge_limit"]["once"])
        self.run_power("set", "charge-limit", "off")
        self.assertEqual(read(end), "100")
        self.assertEqual(read(start), "0")

    def test_battery_tuning_is_undone_on_ac(self):
        self.ac(True)
        bat = self.battery(status="Charging")
        pci = os.path.join(self.sys, "bus", "pci", "devices")
        drivers = os.path.join(self.sys, "bus", "pci", "drivers")
        for dev, drv, ctl in (
            ("0000:00:1f.4", "i801_smbus", "on"),
            ("0000:00:14.3", "iwlwifi", "on"),
            ("0000:02:00.0", "custom_nic", "on"),
            ("0000:03:00.0", "unknown_wifi", "on"),
            ("0000:00:0d.0", "xhci_hcd", "on"),
            ("0000:01:00.0", "nvme", "auto"),
        ):
            write(os.path.join(pci, dev, "power", "control"), ctl)
            os.makedirs(os.path.join(drivers, drv), exist_ok=True)
            os.symlink(os.path.join(drivers, drv), os.path.join(pci, dev, "driver"))
        os.makedirs(os.path.join(pci, "0000:02:00.0", "net", "wlan0"), exist_ok=True)
        write(os.path.join(pci, "0000:03:00.0", "class"), "0x028000")
        hda = os.path.join(self.sys, "module", "snd_hda_intel", "parameters", "power_save")
        write(hda, 0)
        wb = os.path.join(self.proc, "sys", "vm", "dirty_writeback_centisecs")
        self.run_power("apply")
        write(os.path.join(self.psu, "AC", "online"), 0)
        write(os.path.join(bat, "status"), "Discharging")
        self.run_power("apply")
        ctl = lambda d: read(os.path.join(pci, d, "power", "control"))
        self.assertEqual(ctl("0000:00:1f.4"), "auto")
        self.assertEqual(ctl("0000:00:14.3"), "on")
        self.assertEqual(ctl("0000:02:00.0"), "on")
        self.assertEqual(ctl("0000:03:00.0"), "on")
        self.assertEqual(ctl("0000:00:0d.0"), "on")
        self.assertEqual(read(hda), "1")
        self.assertEqual(read(wb), "1500")
        write(os.path.join(self.psu, "AC", "online"), 1)
        write(os.path.join(bat, "status"), "Charging")
        self.run_power("apply")
        self.assertEqual(ctl("0000:00:1f.4"), "on")
        self.assertEqual(ctl("0000:01:00.0"), "auto")
        self.assertEqual(read(hda), "0")
        self.assertEqual(read(wb), "500")
        self.run_power("set", "tuning", "off")
        write(os.path.join(self.psu, "AC", "online"), 0)
        write(os.path.join(bat, "status"), "Discharging")
        self.run_power("apply")
        self.assertEqual(ctl("0000:00:1f.4"), "on")
        self.assertEqual(read(wb), "500")

    def test_apply_records_history_samples(self):
        self.ac(False)
        self.battery()
        self.env["KWICK_POWER_NOW"] = "5000"
        self.run_power("apply")
        self.env["KWICK_POWER_NOW"] = "5100"
        self.run_power("apply")
        self.env["KWICK_POWER_NOW"] = "5700"
        self.run_power("apply")
        rows = read(os.path.join(self.tmp, "state", "history.tsv")).splitlines()
        self.assertEqual(rows[:2], ["5000\t60\tdischarging\t10.0", "5700\t60\tdischarging\t10.0"])

    def test_daemon_ticks_and_kick_wakes_it(self):
        self.ac(False)
        self.battery()
        self.env["KWICK_POWER_TICK"] = "30"
        p = subprocess.Popen(["sh", SCRIPT, "daemon"], env=self.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        try:
            run = os.path.join(self.tmp, "run")
            for _ in range(100):
                if os.path.exists(os.path.join(run, "sleep.pid")):
                    break
                time.sleep(0.05)
            self.assertTrue(self.status()["service"])
            write(self.ppd, "performance")
            self.env["KWICK_PROC"] = "/proc"
            self.run_power("kick")
            for _ in range(100):
                if self.conf().get("profile_battery") == "performance":
                    break
                time.sleep(0.05)
            self.assertEqual(self.conf().get("profile_battery"), "performance")
        finally:
            p.terminate()
            p.communicate(timeout=10)

    def test_pci_denylist_and_classes_protect_sdio_lpss_and_usb(self):
        self.ac(False)
        self.battery()
        pci = os.path.join(self.sys, "bus", "pci", "devices")
        drivers = os.path.join(self.sys, "bus", "pci", "drivers")
        cases = (
            ("0000:00:1f.4", "i801_smbus", "0x0c0500", "auto"),
            ("0000:00:1a.0", "sdhci-pci", "0x080501", "on"),
            ("0000:00:15.0", "intel-lpss", "0x0c8000", "on"),
            ("0000:00:15.1", "i2c-designware-pci", "0x0c8000", "on"),
            ("0000:00:16.0", "8250_lpss", "0x078000", "on"),
            ("0000:00:14.0", "dwc3-pci", "0x0c0330", "on"),
            ("0000:00:1b.0", "custom_sd", "0x080500", "on"),
            ("0000:00:1c.0", "custom_usb", "0x0c0320", "on"),
            ("0000:00:1d.0", "custom_lpss", "0x0c8000", "on"),
        )
        for dev, drv, cls, _ in cases:
            write(os.path.join(pci, dev, "power", "control"), "on")
            write(os.path.join(pci, dev, "class"), cls)
            os.makedirs(os.path.join(drivers, drv), exist_ok=True)
            os.symlink(os.path.join(drivers, drv), os.path.join(pci, dev, "driver"))
        self.run_power("apply")
        for dev, _, _, want in cases:
            self.assertEqual(read(os.path.join(pci, dev, "power", "control")), want, dev)

    def test_mode_cmd_kicks_running_daemon(self):
        self.ac(False)
        self.battery()
        self.env["KWICK_POWER_TICK"] = "30"
        self.env["KWICK_PROC"] = "/proc"
        p = subprocess.Popen(["sh", SCRIPT, "daemon"], env=self.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        try:
            run = os.path.join(self.tmp, "run")
            for _ in range(100):
                if os.path.exists(os.path.join(run, "sleep.pid")):
                    break
                time.sleep(0.05)
            self.run_power("mode", "performance")
            for _ in range(100):
                if self.conf().get("profile_battery") == "performance":
                    break
                time.sleep(0.05)
            self.assertEqual(self.conf().get("profile_battery"), "performance")
        finally:
            p.terminate()
            p.communicate(timeout=10)


if __name__ == "__main__":
    unittest.main()
