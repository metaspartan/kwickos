import json
import os
import time
import unittest

from devstubs import Base

SUNDAY = 1749945600
FRIDAY = SUNDAY - 2 * 86400
SATURDAY = SUNDAY - 86400


def at(day, hour, minute=0):
    return str(day + hour * 3600 + minute * 60)


class FocusTest(Base):
    script = "kwick-focus"

    def setUp(self):
        super().setUp()
        self.env["KWICK_FOCUS_NO_DAEMON"] = "1"

    def status(self):
        return json.loads(self.run_tool("status", "--json").stdout)

    def test_kde_on_off_and_timed(self):
        self.session("kde")
        self.env["KWICK_NOW"] = at(SUNDAY, 15)
        self.run_tool("on")
        self.assertEqual(self.kcfg("plasmanotifyrc", "DoNotDisturb", "Until"), "2026,06,16,15,00,00")
        s = self.status()
        self.assertTrue(s["on"])
        self.assertEqual(s["until"], 0)
        self.run_tool("on", "30")
        self.assertEqual(self.kcfg("plasmanotifyrc", "DoNotDisturb", "Until"), "2025,06,15,15,30,00")
        s = self.status()
        self.assertEqual(s["until"], int(at(SUNDAY, 15, 30)))
        self.assertEqual(s["until_text"], "15:30")
        self.run_tool("on", "tomorrow")
        self.assertEqual(self.kcfg("plasmanotifyrc", "DoNotDisturb", "Until"), "2025,06,16,07,00,00")
        self.run_tool("on", "18:15")
        self.assertEqual(self.kcfg("plasmanotifyrc", "DoNotDisturb", "Until"), "2025,06,15,18,15,00")
        self.run_tool("off")
        self.assertIsNone(self.kcfg("plasmanotifyrc", "DoNotDisturb", "Until"))
        self.assertFalse(self.status()["on"])

    def test_kde_expired_until_is_off(self):
        self.session("kde")
        self.env["KWICK_NOW"] = at(SUNDAY, 15)
        self.run_tool("on", "10")
        self.env["KWICK_NOW"] = at(SUNDAY, 15, 11)
        self.assertFalse(self.status()["on"])

    def test_gnome_and_tiling_backends(self):
        self.session("gnome")
        self.run_tool("on")
        self.assertEqual(self.gs("org.gnome.desktop.notifications", "show-banners"), "false")
        self.assertTrue(self.status()["on"])
        self.run_tool("toggle")
        self.assertEqual(self.gs("org.gnome.desktop.notifications", "show-banners"), "true")
        self.session("sway")
        self.run_tool("on")
        self.assertIn("makoctl mode -a do-not-disturb", self.calls())
        self.assertTrue(self.status()["on"])
        self.run_tool("off")
        self.assertIn("makoctl mode -r do-not-disturb", self.calls())
        self.assertFalse(self.status()["on"])

    def test_schedule_on_kde_sets_until_window_end(self):
        self.session("kde")
        self.run_tool("schedule", "on")
        self.env["KWICK_NOW"] = at(SUNDAY, 21, 59)
        self.run_tool("tick")
        self.assertIsNone(self.kcfg("plasmanotifyrc", "DoNotDisturb", "Until"))
        self.env["KWICK_NOW"] = at(SUNDAY, 22, 0)
        self.run_tool("tick")
        self.assertEqual(self.kcfg("plasmanotifyrc", "DoNotDisturb", "Until"), "2025,06,16,07,00,00")
        self.assertTrue(self.status()["in_schedule"])

    def test_schedule_on_gnome_turns_off_only_what_it_turned_on(self):
        self.session("gnome")
        self.run_tool("schedule", "on")
        self.run_tool("from", "09:00")
        self.run_tool("to", "17:00")
        self.env["KWICK_NOW"] = at(SUNDAY, 8)
        self.run_tool("tick")
        self.assertIsNone(self.gs("org.gnome.desktop.notifications", "show-banners"))
        self.env["KWICK_NOW"] = at(SUNDAY, 9)
        self.run_tool("tick")
        self.assertEqual(self.gs("org.gnome.desktop.notifications", "show-banners"), "false")
        self.env["KWICK_NOW"] = at(SUNDAY, 17)
        self.run_tool("tick")
        self.assertEqual(self.gs("org.gnome.desktop.notifications", "show-banners"), "true")
        self.env["KWICK_NOW"] = at(SUNDAY, 20)
        self.run_tool("on")
        self.env["KWICK_NOW"] = at(SUNDAY + 86400, 9)
        self.run_tool("tick")
        self.env["KWICK_NOW"] = at(SUNDAY + 86400, 17)
        self.run_tool("tick")
        self.assertEqual(self.gs("org.gnome.desktop.notifications", "show-banners"), "false")

    def test_days_and_overnight_windows(self):
        self.run_tool("schedule", "on")
        self.run_tool("days", "weekdays")
        cases = ((FRIDAY, 23, True), (SATURDAY, 3, True), (SATURDAY, 23, False), (SUNDAY, 3, False), (SUNDAY, 23, False), (SUNDAY + 86400, 23, True), (FRIDAY, 12, False))
        for day, hour, want in cases:
            self.env["KWICK_NOW"] = at(day, hour)
            self.assertEqual(self.status()["in_schedule"], want, (day, hour))
        self.assertEqual(self.status()["days"], ["mon", "tue", "wed", "thu", "fri"])
        self.run_tool("days", "sun,sat")
        self.assertEqual(self.conf("focus")["days"], "sat,sun")

    def test_timed_dnd_ends_on_tick(self):
        self.session("gnome")
        self.env["KWICK_NOW"] = at(SUNDAY, 10)
        self.run_tool("on", "30")
        self.env["KWICK_NOW"] = at(SUNDAY, 10, 20)
        self.run_tool("tick")
        self.assertEqual(self.gs("org.gnome.desktop.notifications", "show-banners"), "false")
        self.env["KWICK_NOW"] = at(SUNDAY, 10, 31)
        self.run_tool("tick")
        self.assertEqual(self.gs("org.gnome.desktop.notifications", "show-banners"), "true")
        self.assertEqual(self.conf("focus")["until"], "0")

    def test_rejects_bad_values(self):
        for args in (("on", "0"), ("on", "soon"), ("on", "25:00"), ("from", "7pm"), ("days", "funday"), ("days", ""), ("schedule", "maybe")):
            self.assertNotEqual(self.run_tool(*args, check=False).returncode, 0, args)

    def test_restore_after_tiling_login(self):
        self.session("hyprland")
        self.run_tool("on")
        os.remove(os.path.join(self.store, "mako"))
        self.run_tool("restore")
        self.assertTrue(self.status()["on"])
        self.run_tool("off")
        os.remove(os.path.join(self.store, "mako"))
        before = self.calls().count("mode -a")
        self.run_tool("restore")
        self.assertEqual(self.calls().count("mode -a"), before)

    def test_schedule_daemon_starts_and_stops(self):
        self.session("sway")
        del self.env["KWICK_FOCUS_NO_DAEMON"]
        pidfile = os.path.join(self.runtime, "kwick", "focus.pid")
        self.run_tool("schedule", "on")
        for _ in range(50):
            if os.path.exists(pidfile):
                break
            time.sleep(0.1)
        with open(pidfile) as f:
            pid = int(f.read())
        os.kill(pid, 0)
        self.run_tool("schedule", "off")
        time.sleep(0.3)
        self.assertFalse(os.path.exists(pidfile))
        self.run_tool("session")
        self.assertFalse(os.path.exists(pidfile))


if __name__ == "__main__":
    unittest.main()
