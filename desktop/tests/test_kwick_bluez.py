import json
import os
import platform
import shutil
import subprocess
import sys
import tempfile
import time
import unittest

sys.dont_write_bytecode = True

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
WRAPPER = os.path.join(REPO, "desktop", "rootfs", "usr", "bin", "kwick-bluetooth")
FIX = os.path.join(HERE, "fixtures", "bluetooth")
POSIX = os.name == "posix"


def find_bin():
    p = os.environ.get("KWICK_BLUEZ_BIN")
    if p:
        return p if os.access(p, os.X_OK) else None
    crate = os.path.join(REPO, "src", "rust", "bluez", "target")
    triple = {"x86_64": "x86_64-unknown-linux-gnu", "amd64": "x86_64-unknown-linux-gnu", "aarch64": "aarch64-unknown-linux-gnu",
              "arm64": "aarch64-unknown-linux-gnu", "riscv64": "riscv64gc-unknown-linux-gnu"}.get(platform.machine().lower(), "")
    for p in (os.path.join(crate, "release", "bluez"), os.path.join(crate, triple, "release", "bluez")):
        if POSIX and os.path.isfile(p) and os.access(p, os.X_OK):
            return p
    return None


BIN = find_bin()
NEEDS_BIN = unittest.skipUnless(BIN, "the bluez helper is not built (cargo build --release in src/rust/bluez)")


def load(name):
    with open(os.path.join(FIX, name), encoding="utf-8") as f:
        return json.load(f)


class Base(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()
        os.chmod(self.d, 0o700)
        self.env = dict(os.environ, XDG_RUNTIME_DIR=self.d, DBUS_SYSTEM_BUS_ADDRESS="unix:path=" + os.path.join(self.d, "nobus"))
        self.env.pop("KWICK_BLUEZ_FIXTURE", None)

    def tearDown(self):
        shutil.rmtree(self.d)

    def run_bz(self, *args, env=None, timeout=30):
        e = dict(self.env)
        e.update(env or {})
        return subprocess.run([BIN] + list(args), capture_output=True, text=True, env=e, timeout=timeout)

    def fixture(self, **fx):
        p = os.path.join(self.d, "fx.json")
        with open(p, "w", encoding="utf-8") as f:
            json.dump(fx, f)
        return {"KWICK_BLUEZ_FIXTURE": p}

    def state(self, **fx):
        r = self.run_bz("state", env=self.fixture(**fx))
        self.assertEqual(r.returncode, 0, r.stderr)
        return json.loads(r.stdout)


@NEEDS_BIN
class Objects(Base):
    def setUp(self):
        super().setUp()
        self.st = self.state(objects=load("objects.json"), **{"pw-dump": load("pw-dump.json")})

    def test_adapter(self):
        st = self.st
        self.assertTrue(st["service"])
        self.assertTrue(st["available"])
        self.assertEqual((st["name"], st["address"], st["powered"], st["discoverable"], st["discovering"]), ("Carsen's KwickOS", "5C:F3:70:11:22:33", True, False, True))
        self.assertEqual(st["discoverable_timeout"], 180)
        self.assertEqual(list(st), ["service", "available", "adapter", "address", "name", "powered", "discoverable", "discoverable_timeout",
                                    "discovering", "blocked", "hard_blocked", "devices", "nearby", "audio_profiles"])

    def test_paired_devices(self):
        devs = self.st["devices"]
        self.assertEqual([d["name"] for d in devs], ["Carsen's Headphones", "Keyboard K380"])
        hp = devs[0]
        self.assertEqual((hp["kind"], hp["kind_label"], hp["battery"], hp["connected"], hp["audio"], hp["trusted"]), ("headphones", "Headphones", 80, True, True, True))
        self.assertEqual(hp["system_name"], "WH-1000XM5")
        self.assertEqual(hp["profile"], "a2dp-sink-ldac")
        self.assertEqual([p["name"] for p in hp["profiles"]], ["a2dp-sink-ldac", "a2dp-sink", "headset-head-unit"])
        self.assertEqual(hp["profiles"][0]["label"], "High Quality (A2DP) · LDAC")
        self.assertEqual(hp["profiles"][2]["label"], "Headset with Microphone (HFP) · mSBC")
        self.assertEqual(hp["card"], 58)
        kb = devs[1]
        self.assertEqual((kb["kind"], kb["battery"], kb["input"], kb["audio"], kb["profiles"], kb["card"]), ("keyboard", -1, True, False, [], None))

    def test_nearby_devices_skip_nameless(self):
        near = self.st["nearby"]
        self.assertEqual([d["name"] for d in near], ["Pixel 9", "JBL Flip 6"])
        self.assertEqual(near[0]["kind"], "phone")
        self.assertTrue(near[0]["files"])
        self.assertEqual(near[1]["kind"], "speaker")
        self.assertTrue(near[1]["audio"])

    def test_audio_profiles_follow_the_cards(self):
        self.assertTrue(self.st["audio_profiles"])
        st = self.state(objects=load("objects.json"))
        self.assertFalse(st["audio_profiles"])
        self.assertEqual(st["devices"][0]["profiles"], [])

    def test_empty_and_blocked(self):
        st = self.state(objects={}, blocked=True, hard_blocked=True)
        self.assertFalse(st["available"])
        self.assertTrue(st["blocked"])
        self.assertTrue(st["hard_blocked"])
        self.assertEqual(st["devices"], [])
        self.assertEqual(st["adapter"], "")

    def test_output_is_python_style_json(self):
        r = self.run_bz("state", env=self.fixture(objects=load("objects.json"), **{"pw-dump": load("pw-dump.json")}))
        self.assertTrue(r.stdout.startswith('{"service": true, "available": true, '))
        self.assertIn("\\u00b7", r.stdout)


@NEEDS_BIN
class Pairing(Base):
    addr = "D0:03:4B:01:02:03"

    def path(self, kind):
        return os.path.join(self.d, "kwick-bluetooth", "D0_03_4B_01_02_03." + kind)

    def test_prompt_reply_files(self):
        r = self.run_bz("reply", self.addr, "yes")
        self.assertEqual((r.returncode, r.stdout), (0, "ok\n"), r.stderr)
        self.assertEqual(os.stat(os.path.join(self.d, "kwick-bluetooth")).st_mode & 0o777, 0o700)
        with open(self.path("reply")) as f:
            self.assertEqual(f.read(), "yes")
        with open(self.path("prompt"), "w") as f:
            json.dump({"type": "confirm", "code": "482913"}, f)
        out = self.run_bz("prompt", self.addr, "--timeout", "2").stdout
        self.assertEqual(json.loads(out)["code"], "482913")
        self.assertFalse(os.path.exists(self.path("prompt")))
        with open(self.path("done"), "w") as f:
            json.dump({"done": True, "ok": True}, f)
        later = str(int(time.time() + 60))
        self.assertEqual(json.loads(self.run_bz("prompt", self.addr, "--timeout", "1", "--since", later).stdout)["type"], "none")
        self.assertTrue(json.loads(self.run_bz("prompt", self.addr, "--timeout", "1", "--since", "0").stdout)["done"])

    def test_cancel_writes_a_cancel_reply(self):
        r = self.run_bz("cancel", self.addr.lower())
        self.assertEqual(r.returncode, 0, r.stderr)
        with open(self.path("reply")) as f:
            self.assertEqual(f.read(), "cancel")

    def test_bad_input(self):
        r = self.run_bz("reply", self.addr, "yes; rm -rf")
        self.assertEqual(r.returncode, 2)
        self.assertIn("kwick-bluetooth: reply takes yes, no, cancel or a PIN", r.stderr)
        self.assertEqual(self.run_bz("prompt", "not-an-address", "--timeout", "1").returncode, 2)
        self.assertEqual(self.run_bz("profile", "AA").returncode, 2)
        self.assertEqual(self.run_bz("profile", "nope", "a2dp-sink").returncode, 2)
        r = self.run_bz()
        self.assertEqual(r.returncode, 2)
        self.assertIn("missing command", r.stderr)


@NEEDS_BIN
class NoBus(Base):
    def test_state_without_a_bus_is_graceful(self):
        r = self.run_bz("state")
        self.assertEqual(r.returncode, 0, r.stderr)
        st = json.loads(r.stdout)
        self.assertEqual(list(st), ["service", "available", "reason", "devices", "nearby", "blocked", "hard_blocked"])
        self.assertFalse(st["available"])
        self.assertFalse(st["service"])
        self.assertEqual(st["reason"], "The system message bus is not running")

    def test_commands_need_the_bus(self):
        r = self.run_bz("power", "on")
        self.assertEqual(r.returncode, 1)
        self.assertIn("cannot reach the system bus", r.stderr)

    def test_watch_times_out(self):
        t = time.time()
        r = self.run_bz("watch", "--timeout", "1")
        self.assertEqual(r.stdout, "timeout\n")
        self.assertLess(time.time() - t, 5)

    def test_fixture_waits(self):
        r = self.run_bz("scan", "--seconds", "1", env=self.fixture(objects={}))
        self.assertEqual(r.stdout, "timeout\n")
        r = self.run_bz("power", "on", env=self.fixture(objects={}))
        self.assertEqual(r.stdout, "ok\n")


@NEEDS_BIN
@unittest.skipUnless(POSIX and shutil.which("sh"), "needs a POSIX shell")
class Wrapper(Base):
    def setUp(self):
        super().setUp()
        self.env["KWICK_BLUEZ"] = BIN

    def run_bt(self, *args, env=None):
        e = dict(self.env)
        e.update(env or {})
        return subprocess.run(["sh", WRAPPER] + list(args), capture_output=True, text=True, env=e, timeout=30)

    def test_new_commands_go_to_the_bluez_helper(self):
        r = self.run_bt("reply", "AC:80:0A:12:34:56", "0000")
        self.assertEqual(r.returncode, 0, r.stderr)
        with open(os.path.join(self.d, "kwick-bluetooth", "AC_80_0A_12_34_56.reply")) as f:
            self.assertEqual(f.read(), "0000")
        self.assertEqual(self.run_bt("reply", "AC:80:0A:12:34:56", "bad;value").returncode, 2)

    def test_fixture_state(self):
        r = self.run_bt("state", env=self.fixture(objects=load("objects.json"), **{"pw-dump": load("pw-dump.json")}))
        self.assertEqual(r.returncode, 0, r.stderr)
        st = json.loads(r.stdout)
        self.assertEqual(st["devices"][0]["battery"], 80)
        self.assertTrue(st["audio_profiles"])

    def test_state_without_a_bus_is_graceful(self):
        r = self.run_bt("state")
        self.assertEqual(r.returncode, 0, r.stderr)
        st = json.loads(r.stdout)
        self.assertFalse(st["available"])
        self.assertFalse(st["service"])
        self.assertTrue(st["reason"])


@unittest.skipUnless(POSIX and shutil.which("sh"), "needs a POSIX shell")
class Usage(unittest.TestCase):
    def test_usage_lists_new_commands(self):
        out = subprocess.run(["sh", WRAPPER, "help"], capture_output=True, text=True, timeout=30).stdout
        for c in ("state", "watch", "pair", "reply", "discoverable", "profile"):
            self.assertIn("  " + c, out)

    def test_wrapper_runs_the_helper_directly(self):
        with open(WRAPPER, encoding="utf-8") as f:
            text = f.read()
        self.assertIn('exec "${KWICK_BLUEZ:-/usr/lib/kwick/bluez}" "$cmd" "$@"', text)
        self.assertNotIn("python3", text)


if __name__ == "__main__":
    unittest.main()
