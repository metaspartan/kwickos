import json
import os
import time
import unittest

from devstubs import Base

ZONES = "# zone\nUS\t+404251-0740023\tAmerica/New_York\tEastern\nUS\t+415100-0873900\tAmerica/Chicago\tCentral\nNO,SJ\t+5955+01045\tEurope/Oslo\nAQ\t-7750+16636\tAntarctica/McMurdo\n"

WLSUNSET = r'''#!/bin/sh
echo "wlsunset $*" >> "${KWICK_TEST_STORE:?}/calls"
exec sleep 300
'''

JUNE_15_2025_1506_UTC = 1750000000


def minutes(hm):
    h, m = hm.split(":")
    return int(h) * 60 + int(m)


class NightTest(Base):
    script = "kwick-night"

    def setUp(self):
        super().setUp()
        zi = os.path.join(self.tmp, "zoneinfo")
        os.makedirs(zi)
        with open(os.path.join(zi, "zone1970.tab"), "w") as f:
            f.write(ZONES)
        self.env["KWICK_ZONEINFO"] = zi
        self.env["KWICK_TZ"] = "America/Chicago"
        self.stub("wlsunset", WLSUNSET)

    def wait_call(self, text):
        for _ in range(50):
            if text in self.calls():
                return
            time.sleep(0.1)
        self.assertIn(text, self.calls())

    def status(self):
        return json.loads(self.run_tool("status", "--json").stdout)

    def test_location_from_time_zone(self):
        self.assertEqual(self.run_tool("location").stdout.split(), ["41.85", "-87.65"])
        self.env["KWICK_TZ"] = "Europe/Oslo"
        self.assertEqual(self.run_tool("location").stdout.split(), ["59.92", "10.75"])
        self.env["KWICK_TZ"] = "Mars/Olympus"
        self.assertNotEqual(self.run_tool("location", check=False).returncode, 0)

    def test_sunrise_and_sunset_match_the_almanac(self):
        self.env["KWICK_NOW"] = str(JUNE_15_2025_1506_UTC)
        rise, sset = self.run_tool("sun").stdout.split()
        self.assertLess(abs(minutes(rise) - minutes("10:15")), 6)
        self.assertLess(abs(minutes(sset) - minutes("01:29")), 6)
        self.env["KWICK_TZ"] = "Antarctica/McMurdo"
        self.assertEqual(self.run_tool("sun").stdout.split(), ["never", "never"])
        self.env["KWICK_NOW"] = str(JUNE_15_2025_1506_UTC + 183 * 86400)
        self.assertEqual(self.run_tool("sun").stdout.split(), ["always", "always"])

    def test_kde_schedules(self):
        self.session("kde")
        self.run_tool("schedule", "sunset")
        self.assertEqual(self.kcfg("kwinrc", "NightColor", "Mode"), "Location")
        self.assertEqual(self.kcfg("kwinrc", "NightColor", "LatitudeFixed"), "41.85")
        self.assertEqual(self.kcfg("kwinrc", "NightColor", "LongitudeFixed"), "-87.65")
        self.assertEqual(self.kcfg("kwinrc", "NightColor", "Active"), "true")
        self.assertEqual(self.kcfg("kwinrc", "NightColor", "NightTemperature"), "4250")
        self.run_tool("from", "21:30")
        self.run_tool("to", "6:45")
        self.run_tool("schedule", "custom")
        self.assertEqual(self.kcfg("kwinrc", "NightColor", "Mode"), "Timings")
        self.assertEqual(self.kcfg("kwinrc", "NightColor", "EveningBeginFixed"), "2130")
        self.assertEqual(self.kcfg("kwinrc", "NightColor", "MorningBeginFixed"), "0645")
        self.run_tool("warmth", "100")
        self.assertEqual(self.kcfg("kwinrc", "NightColor", "NightTemperature"), "2500")
        self.run_tool("on")
        self.assertEqual(self.kcfg("kwinrc", "NightColor", "Mode"), "Constant")
        self.assertTrue(self.status()["active"])
        self.run_tool("toggle")
        self.assertEqual(self.kcfg("kwinrc", "NightColor", "Active"), "false")
        self.assertEqual(self.status()["schedule"], "off")

    def test_kde_sunset_without_location_uses_evening_hours(self):
        self.session("kde")
        self.env["KWICK_TZ"] = "Etc/Unknown"
        self.run_tool("schedule", "sunset")
        self.assertEqual(self.kcfg("kwinrc", "NightColor", "Mode"), "Timings")
        self.assertEqual(self.kcfg("kwinrc", "NightColor", "EveningBeginFixed"), "1900")

    def test_gnome_schedules(self):
        self.session("gnome")
        c = "org.gnome.settings-daemon.plugins.color"
        self.run_tool("schedule", "sunset")
        self.assertEqual(self.gs(c, "night-light-last-coordinates"), "(41.85, -87.65)")
        self.assertEqual(self.gs(c, "night-light-schedule-automatic"), "true")
        self.assertEqual(self.gs(c, "night-light-enabled"), "true")
        self.assertEqual(self.gs(c, "night-light-temperature"), "uint32 4250")
        self.run_tool("from", "21:30")
        self.run_tool("schedule", "custom")
        self.assertEqual(self.gs(c, "night-light-schedule-automatic"), "false")
        self.assertEqual(self.gs(c, "night-light-schedule-from"), "21.5000")
        self.assertEqual(self.gs(c, "night-light-schedule-to"), "7.0000")
        self.run_tool("schedule", "always")
        self.assertEqual(self.gs(c, "night-light-schedule-from"), "0.0")
        self.assertEqual(self.gs(c, "night-light-schedule-to"), "0.0")
        self.run_tool("off")
        self.assertEqual(self.gs(c, "night-light-enabled"), "false")

    def test_tiling_runs_wlsunset(self):
        self.session("sway")
        self.run_tool("schedule", "custom")
        pidfile = os.path.join(self.runtime, "kwick", "night.pid")
        self.assertTrue(os.path.exists(pidfile))
        with open(pidfile) as f:
            pid = int(f.read())
        self.wait_call("wlsunset -t 4250 -T 6500 -S 07:00 -s 22:00")
        self.run_tool("schedule", "always")
        self.wait_call("wlsunset -t 4250 -T 4251")
        self.run_tool("schedule", "off")
        self.assertFalse(os.path.exists(pidfile))
        self.assertTrue(self.wait_gone(pid), "wlsunset %d still running" % pid)

    @staticmethod
    def wait_gone(pid, timeout=5.0):
        end = time.time() + timeout
        while time.time() < end:
            try:
                with open("/proc/%d/stat" % pid) as f:
                    state = f.read().rsplit(")", 1)[1].split()[0]
            except OSError:
                return True
            if state in ("Z", "X"):
                return True
            time.sleep(0.05)
        return False

    def test_session_starts_wlsunset_only_when_scheduled(self):
        self.session("hyprland")
        self.run_tool("session")
        self.assertNotIn("wlsunset", self.calls())

    def test_active_follows_custom_hours(self):
        self.run_tool("schedule", "custom")
        midnight = JUNE_15_2025_1506_UTC - (15 * 3600 + 6 * 60 + 40)
        for hour, want in ((23, True), (3, True), (7, False), (12, False), (22, True)):
            self.env["KWICK_NOW"] = str(midnight + hour * 3600 + 60)
            self.assertEqual(self.status()["active"], want, hour)

    def test_rejects_bad_values(self):
        for args in (("schedule", "dusk"), ("from", "25:00"), ("to", "7pm"), ("warmth", "101"), ("warmth", "-1")):
            self.assertNotEqual(self.run_tool(*args, check=False).returncode, 0, args)
        self.assertEqual(self.conf("night"), {})

    def test_status_json(self):
        s = self.status()
        self.assertEqual(s["schedule"], "off")
        self.assertEqual(s["warmth"], 50)
        self.assertEqual(s["latitude"], 41.85)
        self.assertEqual(s["session"], "none")
        self.assertFalse(s["supported"])


if __name__ == "__main__":
    unittest.main()
