import importlib.machinery
import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import unittest

sys.dont_write_bytecode = True

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs")
SCRIPT = os.path.abspath(os.path.join(ROOT, "usr", "lib", "kwick", "bluez"))
WRAPPER = os.path.abspath(os.path.join(ROOT, "usr", "bin", "kwick-bluetooth"))
FIX = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixtures", "bluetooth")

_loader = importlib.machinery.SourceFileLoader("kwick_bluez", SCRIPT)
_spec = importlib.util.spec_from_loader("kwick_bluez", _loader)
bz = importlib.util.module_from_spec(_spec)
_loader.exec_module(bz)
POSIX = os.name == "posix"


def load(name):
    with open(os.path.join(FIX, name), encoding="utf-8") as f:
        return json.load(f)


class Objects(unittest.TestCase):
    def setUp(self):
        self.cards = bz.parse_cards(load("pw-dump.json"))
        self.st = bz.parse_objects(load("objects.json"), self.cards, (False, False))

    def test_adapter(self):
        st = self.st
        self.assertTrue(st["service"])
        self.assertTrue(st["available"])
        self.assertEqual((st["name"], st["address"], st["powered"], st["discoverable"], st["discovering"]), ("Carsen's KwickOS", "5C:F3:70:11:22:33", True, False, True))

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
        kb = devs[1]
        self.assertEqual((kb["kind"], kb["battery"], kb["input"], kb["audio"], kb["profiles"]), ("keyboard", -1, True, False, []))

    def test_nearby_devices_skip_nameless(self):
        near = self.st["nearby"]
        self.assertEqual([d["name"] for d in near], ["Pixel 9", "JBL Flip 6"])
        self.assertEqual(near[0]["kind"], "phone")
        self.assertTrue(near[0]["files"])
        self.assertEqual(near[1]["kind"], "speaker")
        self.assertTrue(near[1]["audio"])

    def test_empty_and_blocked(self):
        st = bz.parse_objects({}, {}, (True, True))
        self.assertFalse(st["available"])
        self.assertTrue(st["blocked"])
        self.assertTrue(st["hard_blocked"])
        self.assertEqual(st["devices"], [])

    def test_class_and_appearance(self):
        self.assertEqual(bz.kind_of("", 0x240404), "headphones")
        self.assertEqual(bz.kind_of("", 0x240414), "speaker")
        self.assertEqual(bz.kind_of("", 0x002540), "keyboard")
        self.assertEqual(bz.kind_of("", 0x002580), "mouse")
        self.assertEqual(bz.kind_of("", 0x002508), "gamepad")
        self.assertEqual(bz.kind_of("", 0x5A020C), "phone")
        self.assertEqual(bz.kind_of("", 0x1C010C), "computer")
        self.assertEqual(bz.kind_of("", 0x000704), "watch")
        self.assertEqual(bz.kind_of("", 0, 0x00C1), "watch")
        self.assertEqual(bz.kind_of("", 0, 0x03C2), "mouse")
        self.assertEqual(bz.kind_of("", 0, 0x0941), "headphones")
        self.assertEqual(bz.kind_of("input-gaming"), "gamepad")
        self.assertEqual(bz.kind_of("something-new"), "bluetooth")

    def test_cards_ignore_other_devices(self):
        self.assertEqual(list(self.cards), ["AC:80:0A:12:34:56"])
        self.assertEqual(self.cards["AC:80:0A:12:34:56"]["id"], 58)


class Pairing(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()
        self.old = bz.RUNTIME
        bz.RUNTIME = self.d

    def tearDown(self):
        bz.RUNTIME = self.old
        shutil.rmtree(self.d)

    def test_prompts(self):
        self.assertEqual(bz.prompt_for("RequestConfirmation", ("/d", 4821)), {"type": "confirm", "code": "004821", "needs": "confirm"})
        self.assertEqual(bz.prompt_for("DisplayPasskey", ("/d", 123456, 2)), {"type": "display-passkey", "code": "123456", "entered": 2})
        self.assertEqual(bz.prompt_for("DisplayPinCode", ("/d", "0000")), {"type": "display-pin", "code": "0000"})
        self.assertEqual(bz.prompt_for("RequestPinCode", ("/d",))["needs"], "pin")
        self.assertIsNone(bz.prompt_for("Release", ()))

    def test_answers(self):
        self.assertEqual(bz.answer_for("RequestConfirmation", "yes"), ("()", None))
        self.assertIsNone(bz.answer_for("RequestConfirmation", "no"))
        self.assertEqual(bz.answer_for("RequestPinCode", "0000\n"), ("(s)", ("0000",)))
        self.assertEqual(bz.answer_for("RequestPasskey", "123456"), ("(u)", (123456,)))
        self.assertIsNone(bz.answer_for("RequestPasskey", "1234567"))
        self.assertIsNone(bz.answer_for("RequestPinCode", "00;00"))
        self.assertIsNone(bz.answer_for("RequestPinCode", "cancel"))

    def test_prompt_reply_files(self):
        addr = "D0:03:4B:01:02:03"
        f = bz.files(addr)
        bz.write_json(f["prompt"], {"type": "confirm", "code": "482913"})
        self.assertEqual(os.stat(self.d).st_mode & 0o777, 0o700)
        out = self.capture(bz.cmd_prompt, addr, 2)
        self.assertEqual(json.loads(out)["code"], "482913")
        self.assertFalse(os.path.exists(f["prompt"]))
        self.capture(bz.cmd_reply, addr, "yes")
        self.assertEqual(bz.take(f["reply"]), "yes")
        bz.write_json(f["done"], {"done": True, "ok": True})
        old = time.time() + 60
        self.assertEqual(json.loads(self.capture(bz.cmd_prompt, addr, 1, old))["type"], "none")
        self.assertTrue(json.loads(self.capture(bz.cmd_prompt, addr, 1, 0))["done"])
        with self.assertRaises(SystemExit):
            bz.cmd_reply(addr, "yes; rm -rf")
        with self.assertRaises(SystemExit):
            bz.cmd_prompt("not-an-address", 1)

    def capture(self, fn, *args):
        import io
        from contextlib import redirect_stdout
        buf = io.StringIO()
        with redirect_stdout(buf):
            fn(*args)
        return buf.getvalue()


class Misc(unittest.TestCase):
    def test_signal_filter(self):
        self.assertFalse(bz.wanted("org.freedesktop.DBus.Properties", "PropertiesChanged", ("org.bluez.Device1", {"RSSI": -40}, [])))
        self.assertTrue(bz.wanted("org.freedesktop.DBus.Properties", "PropertiesChanged", ("org.bluez.Device1", {"Connected": True}, [])))
        self.assertTrue(bz.wanted("org.freedesktop.DBus.Properties", "PropertiesChanged", ("org.bluez.Adapter1", {"Powered": False}, [])))
        self.assertTrue(bz.wanted("org.freedesktop.DBus.ObjectManager", "InterfacesAdded", ("/x", {})))

    def test_friendly_errors(self):
        self.assertIn("did not answer", bz.friendly("GDBus.Error:org.bluez.Error.Failed: br-connection-page-timeout"))
        self.assertIn("declined", bz.friendly("GDBus.Error:org.bluez.Error.AuthenticationRejected: Authentication Rejected"))
        self.assertIn("hardware switch", bz.friendly("GDBus.Error:org.bluez.Error.Blocked: Blocked through rfkill"))
        self.assertEqual(bz.friendly("GDBus.Error:org.bluez.Error.Weird: odd thing"), "odd thing")

    def test_rfkill(self):
        d = tempfile.mkdtemp()
        old = bz.SYS
        try:
            for n, (typ, soft, hard) in {"rfkill0": ("wlan", "0", "0"), "rfkill1": ("bluetooth", "1", "0")}.items():
                p = os.path.join(d, "class", "rfkill", n)
                os.makedirs(p)
                for k, v in (("type", typ), ("soft", soft), ("hard", hard)):
                    with open(os.path.join(p, k), "w") as f:
                        f.write(v + "\n")
            bz.SYS = d
            self.assertEqual(bz.rfkill_blocked(), (True, False))
            bz.SYS = os.path.join(d, "missing")
            self.assertEqual(bz.rfkill_blocked(), (None, False))
        finally:
            bz.SYS = old
            shutil.rmtree(d)

    def test_options(self):
        self.assertEqual(bz.options(["--seconds", "120", "--tag", "kwickset5"]), {"seconds": "120"})
        self.assertEqual(bz.options(["--timeout", "100", "--since", "1796200000"]), {"timeout": "100", "since": "1796200000"})


@unittest.skipUnless(POSIX and shutil.which("sh"), "needs a POSIX shell")
class Wrapper(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()
        os.chmod(self.d, 0o700)
        self.env = dict(os.environ, KWICK_BLUEZ=SCRIPT, XDG_RUNTIME_DIR=self.d, PYTHONDONTWRITEBYTECODE="1")
        self.env.pop("KWICK_BLUEZ_FIXTURE", None)

    def tearDown(self):
        shutil.rmtree(self.d)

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
        fx = os.path.join(self.d, "fx.json")
        with open(fx, "w") as f:
            json.dump({"objects": load("objects.json"), "pw-dump": load("pw-dump.json")}, f)
        r = self.run_bt("state", env={"KWICK_BLUEZ_FIXTURE": fx})
        self.assertEqual(r.returncode, 0, r.stderr)
        st = json.loads(r.stdout)
        self.assertEqual(st["devices"][0]["battery"], 80)
        self.assertTrue(st["audio_profiles"])

    def test_state_without_a_bus_is_graceful(self):
        r = self.run_bt("state", env={"DBUS_SYSTEM_BUS_ADDRESS": "unix:path=" + os.path.join(self.d, "nobus")})
        self.assertEqual(r.returncode, 0, r.stderr)
        st = json.loads(r.stdout)
        self.assertFalse(st["available"])
        self.assertFalse(st["service"])
        self.assertTrue(st["reason"])

    def test_usage_lists_new_commands(self):
        out = self.run_bt("help").stdout
        for c in ("state", "watch", "pair", "reply", "discoverable", "profile"):
            self.assertIn("  " + c, out)


if __name__ == "__main__":
    unittest.main()
