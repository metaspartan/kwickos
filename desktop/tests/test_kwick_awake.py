import json
import os
import shutil
import signal
import subprocess
import tempfile
import threading
import time
import unittest

from devstubs import BIN, Base
from rustbin import needs_rust_bin, rust_bin

HOLD = rust_bin("usr/lib/kwick/awake-hold")


def no_bus(tmp):
    return {"DBUS_SESSION_BUS_ADDRESS": "unix:path=" + os.path.join(tmp, "no-session-bus"),
            "DBUS_SYSTEM_BUS_ADDRESS": "unix:path=" + os.path.join(tmp, "no-system-bus")}


class AwakeTest(Base):
    script = "kwick-awake"

    def setUp(self):
        super().setUp()
        self.env.update(no_bus(self.tmp))
        self.env["KWICK_AWAKE_HOLD"] = HOLD or os.path.join(self.tmp, "no-awake-hold")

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

    @needs_rust_bin("usr/lib/kwick/awake-hold")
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

    @needs_rust_bin("usr/lib/kwick/awake-hold")
    def test_runs_the_hold_binary(self):
        self.run_tool("on", "1h")
        pid = self.conf_pid()
        with open("/proc/%s/cmdline" % pid, "rb") as f:
            argv = f.read().split(b"\0")
        self.assertEqual(argv[0].decode(), HOLD)
        self.assertIn(b"--until", argv)
        self.assertEqual(argv[argv.index(b"--reason") + 1], b"Keep Awake is on")

    def conf_pid(self):
        with open(os.path.join(self.runtime, "kwick", "awake")) as f:
            return dict(l.rstrip("\n").split("=", 1) for l in f if "=" in l)["pid"]


@needs_rust_bin("usr/lib/kwick/awake-hold")
class HoldTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.env = dict(os.environ, **no_bus(self.tmp))
        self.procs = []

    def tearDown(self):
        for p in self.procs:
            if p.poll() is None:
                p.kill()
                p.wait()
        shutil.rmtree(self.tmp, ignore_errors=True)

    def start(self, *args):
        p = subprocess.Popen([HOLD] + list(args), env=self.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        self.procs.append(p)
        return p

    def finish(self, p, timeout=15):
        out, err = p.communicate(timeout=timeout)
        return p.returncode, out, err

    def test_until_in_the_past_exits_at_once(self):
        t = time.time()
        self.assertEqual(self.finish(self.start("--until", str(int(t) - 5))), (0, b"", b""))
        self.assertLess(time.time() - t, 3)

    def test_until_ends_the_hold(self):
        t = time.time()
        p = self.start("--until", str(int(t) + 2), "--display", "no", "--reason", "Test")
        time.sleep(0.5)
        self.assertIsNone(p.poll())
        self.assertEqual(self.finish(p), (0, b"", b""))
        self.assertLess(time.time() - t, 4)
        self.assertGreaterEqual(time.time(), int(t) + 2)

    def test_watched_process(self):
        w = subprocess.Popen(["sleep", "1"])
        self.procs.append(w)
        t = time.time()
        p = self.start("--pid", str(w.pid))
        time.sleep(0.3)
        self.assertIsNone(p.poll())
        w.wait()
        self.assertEqual(self.finish(p), (0, b"", b""))
        self.assertLess(time.time() - t, 8)
        self.assertEqual(self.finish(self.start("--pid", "999999")), (0, b"", b""))

    def test_signals_exit_cleanly(self):
        for sig in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
            p = self.start("--until", "0", "--pid", "0")
            time.sleep(0.3)
            self.assertIsNone(p.poll())
            p.send_signal(sig)
            self.assertEqual(self.finish(p, 5), (0, b"", b""), sig)

    def test_unset_bus_addresses(self):
        env = dict(self.env, XDG_RUNTIME_DIR=self.tmp)
        env.pop("DBUS_SESSION_BUS_ADDRESS")
        env.pop("DBUS_SYSTEM_BUS_ADDRESS")
        p = subprocess.Popen([HOLD, "--until", str(int(time.time()) + 1)], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        self.procs.append(p)
        self.assertEqual(self.finish(p), (0, b"", b""))

    def test_bad_number_fails(self):
        code, out, err = self.finish(self.start("--until", "soon"))
        self.assertEqual(code, 1)
        self.assertIn(b"invalid literal for int()", err)


if __name__ == "__main__":
    unittest.main()
