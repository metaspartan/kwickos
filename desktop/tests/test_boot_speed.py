import os
import re
import shutil
import subprocess
import tempfile
import unittest

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs")
UNITS = os.path.join(ROOT, "usr", "lib", "systemd", "system")
LIB = os.path.join(ROOT, "usr", "lib", "kwick")


def unit_value(name, key):
    with open(os.path.join(UNITS, name)) as f:
        for line in f:
            if line.startswith(key + "="):
                return line.split("=", 1)[1].strip()
    return None


class UdevTrigger(unittest.TestCase):
    def test_graphics_and_input_are_triggered_first(self):
        cmd = unit_value("kwick-udev-trigger.service", "ExecStart")
        m = re.search(r"--prioritized-subsystem=(\S+)", cmd)
        self.assertIsNotNone(m, "the device trigger no longer puts the GPU and input devices first")
        first = m.group(1).split(",")
        self.assertEqual(first[:2], ["drm", "graphics"], "the GPU must come first: logind marks seat0 graphical from it and SDDM waits for that")
        self.assertIn("input", first)

    def test_every_device_is_still_triggered_and_settled(self):
        cmd = unit_value("kwick-udev-trigger.service", "ExecStart")
        self.assertIn("udevadm trigger --type=subsystems --action=add", cmd)
        self.assertRegex(cmd, r"\|\| udevadm trigger --type=devices --action=add;", "udevadm without --prioritized-subsystem must fall back to a plain trigger")
        self.assertIn("udevadm settle", cmd)
        self.assertNotIn("--subsystem-match", cmd, "a subsystem filter would leave devices untriggered")


@unittest.skipUnless(os.name == "posix" and shutil.which("sh"), "needs a posix shell")
class WaitFor(unittest.TestCase):
    def run_wait_for(self, *args, path_dir=None):
        env = dict(os.environ)
        if path_dir:
            env["PATH"] = path_dir + ":" + env["PATH"]
        return subprocess.run(["sh", os.path.join(LIB, "wait-for")] + list(args), env=env, timeout=30, capture_output=True)

    def test_polls_quickly_and_keeps_a_20_second_limit(self):
        with open(os.path.join(LIB, "wait-for")) as f:
            text = f.read()
        for n, d in re.findall(r"n=(\d+) d=([0-9.]+)", text):
            self.assertLessEqual(float(d), 0.05, "a slow poll interval delays every service that waits")
            self.assertAlmostEqual(int(n) * float(d), 20.0, places=3)

    def test_logind_ready_returns_at_once(self):
        tmp = tempfile.mkdtemp(prefix="kwick-waitfor-")
        self.addCleanup(shutil.rmtree, tmp)
        stub = os.path.join(tmp, "dbus-send")
        with open(stub, "w") as f:
            f.write("#!/bin/sh\nexit 0\n")
        os.chmod(stub, 0o755)
        r = self.run_wait_for("logind", path_dir=tmp)
        self.assertEqual(r.returncode, 0)


@unittest.skipUnless(os.name == "posix" and shutil.which("sh"), "needs a posix shell")
class SleepHook(unittest.TestCase):
    def test_no_battery_suspend_starts_no_helpers(self):
        tmp = tempfile.mkdtemp(prefix="kwick-sleep-")
        self.addCleanup(shutil.rmtree, tmp)
        psu = os.path.join(tmp, "power_supply", "AC")
        os.makedirs(psu)
        with open(os.path.join(psu, "type"), "w") as f:
            f.write("Mains\n")
        with open(os.path.join(psu, "online"), "w") as f:
            f.write("1\n")
        bindir = os.path.join(tmp, "bin")
        os.makedirs(bindir)
        log = os.path.join(tmp, "spawned")
        for name in ("awk", "sed", "cat", "grep"):
            p = os.path.join(bindir, name)
            with open(p, "w") as f:
                f.write('#!/bin/sh\necho %s >> "%s"\nexit 1\n' % (name, log))
            os.chmod(p, 0o755)
        run = os.path.join(tmp, "run")
        env = dict(os.environ, PATH=bindir + ":" + os.environ["PATH"], KWICK_POWER_SUPPLY=os.path.join(tmp, "power_supply"),
                   KWICK_POWER_RUN=run, KWICK_POWER_CONF=os.path.join(tmp, "power.conf"), KWICK_POWER_STATE=os.path.join(tmp, "state"))
        script = os.path.join(ROOT, "usr", "bin", "kwick-power")
        for phase in ("pre", "post"):
            r = subprocess.run(["sh", script, "sleep-hook", phase, "suspend"], env=env, timeout=30, capture_output=True)
            self.assertEqual(r.returncode, 0, r.stderr)
        self.assertFalse(os.path.exists(log), "suspend and resume without a battery should not start helpers")
        self.assertFalse(os.path.exists(os.path.join(run, "sleep-pre")))


if __name__ == "__main__":
    unittest.main()
