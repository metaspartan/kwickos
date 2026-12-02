import json
import os
import subprocess
import threading
import time
import unittest

from devstubs import BIN, ROOT, Base

HOLD = os.path.join(ROOT, "usr", "lib", "kwick", "awake-hold")


class AwakeTest(Base):
    script = "kwick-awake"

    def setUp(self):
        super().setUp()
        self.env["KWICK_AWAKE_HOLD"] = HOLD

    def tearDown(self):
        self.run_tool("off", check=False)
        super().tearDown()

    def status(self):
        return json.loads(self.run_tool("status", "--json").stdout)

    def held(self):
        return self.run_tool("held", check=False).returncode == 0

    def test_on_for_a_duration_and_off(self):
        self.assertFalse(self.held())
        start = int(time.time())
        out = self.run_tool("on", "1h").stdout
        self.assertIn("keep-awake: on until", out)
        s = self.status()
        self.assertTrue(s["on"])
        self.assertTrue(s["display"])
        self.assertTrue(abs(s["until"] - (start + 3600)) <= 3)
        self.assertTrue(self.held())
        self.run_tool("off")
        self.assertFalse(self.held())
        self.assertFalse(self.status()["on"])

    def test_durations(self):
        for arg, secs in (("2h30m", 9000), ("90", 5400), ("45m", 2700), ("1d", 86400)):
            start = int(time.time())
            self.run_tool("on", arg)
            self.assertTrue(abs(self.status()["until"] - (start + secs)) <= 3, arg)
        self.run_tool("on")
        self.assertEqual(self.status()["until"], 0)
        for bad in ("abc", "0", "10x", "8d", "24:00", "7:5"):
            self.assertNotEqual(self.run_tool("on", bad, check=False).returncode, 0, bad)

    def test_system_only_lets_the_display_sleep(self):
        self.run_tool("on", "--system")
        self.assertFalse(self.status()["display"])

    def test_expires_and_restarts_idle_timers_on_tiling(self):
        self.session("sway")
        self.run_tool("on", "2s")
        self.assertTrue(self.held())
        for _ in range(80):
            if not self.held():
                break
            time.sleep(0.1)
        self.assertFalse(self.held())
        for _ in range(30):
            if "pkill" in self.calls():
                break
            time.sleep(0.1)
        self.assertIn("-x swayidle", self.calls())

    def test_toggle(self):
        self.run_tool("toggle")
        self.assertTrue(self.held())
        self.run_tool("toggle")
        self.assertFalse(self.held())

    def test_caffeinate_style_command(self):
        inner = "sh %s held && echo awake" % os.path.join(BIN, "kwick-awake")
        out = self.run_tool("-i", "sh", "-c", inner).stdout
        self.assertEqual(out.strip(), "awake")
        self.assertFalse(self.held())
        rc = self.run_tool("sh", "-c", "exit 3", check=False).returncode
        self.assertEqual(rc, 3)

    def test_wait_for_process(self):
        p = subprocess.Popen(["sleep", "1"])
        threading.Thread(target=p.wait, daemon=True).start()
        try:
            t = time.time()
            self.run_tool("-w", str(p.pid))
            self.assertLess(time.time() - t, 12)
            self.assertFalse(self.held())
        finally:
            p.wait()
        self.assertNotEqual(self.run_tool("-w", "999999", check=False).returncode, 0)


if __name__ == "__main__":
    unittest.main()
