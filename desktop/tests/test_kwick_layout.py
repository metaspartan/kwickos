import json
import os
import re
import shutil
import subprocess
import tempfile
import unittest

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs")
SCRIPT = os.path.abspath(os.path.join(ROOT, "usr", "bin", "kwick-layout"))

PAYLOADS = [
    "#ff0000;}\nbody{background:url(http://evil/x)}",
    "#ff0000\nforeground=1,2,3",
    "#ff0000\n[Colors:Window]",
    "#12345g",
    "#abc",
    "#aabbccdd",
    "##aabbcc",
    " #aabbcc",
    "#aabbcc ",
    "aabbcc",
    "#aabbcc;touch pwned",
    "#aabbc$(touch pwned)",
    "$(touch pwned)",
    "`touch pwned`",
    "blue;touch pwned",
    "blue\nred",
    "Blue",
    "default\nfoo",
    "../../etc/passwd",
    "#١٢٣٤٥٦",
    "#ff0000 }",
    "#ff0000\x00",
    "rgb(1,2,3)",
    "1,2,3",
    "'; rm -rf ~; '",
    "-e",
    "--help",
    "*",
    "?",
    "[a-z]*",
]


@unittest.skipUnless(os.name == "posix" and shutil.which("sh") and shutil.which("awk"), "needs a posix shell and awk")
class Accent(unittest.TestCase):
    def setUp(self):
        self.home = tempfile.mkdtemp(prefix="kwick-layout-test-")
        self.bin = os.path.join(self.home, "bin")
        os.makedirs(self.bin)
        self.log = os.path.join(self.home, "calls.log")
        for name in ("kwriteconfig6", "gsettings", "plasma-apply-colorscheme", "qdbus6", "dbus-send", "kwick-touch"):
            stub = os.path.join(self.bin, name)
            with open(stub, "w") as f:
                f.write('#!/bin/sh\nprintf "%%s %%s\\n" "%s" "$*" >> "$KWICK_TEST_LOG"\nexit 0\n' % name)
            os.chmod(stub, 0o755)
        self.config = os.path.join(self.home, "config")
        self.cfg = os.path.join(self.config, "kwick")
        os.makedirs(self.cfg)
        self.env = dict(os.environ, HOME=self.home, XDG_CONFIG_HOME=self.config, XDG_DATA_HOME=os.path.join(self.home, "data"),
                        XDG_STATE_HOME=os.path.join(self.home, "state"), XDG_CURRENT_DESKTOP="KDE", KWICK_TEST_LOG=self.log,
                        PATH=self.bin + ":" + os.environ.get("PATH", ""))
        for k in ("SWAYSOCK", "HYPRLAND_INSTANCE_SIGNATURE"):
            self.env.pop(k, None)

    def tearDown(self):
        shutil.rmtree(self.home, ignore_errors=True)

    def run_layout(self, *args):
        p = subprocess.run(["sh", SCRIPT] + list(args), capture_output=True, env=self.env, cwd=self.home, timeout=120)
        return p.returncode, p.stdout.decode("utf-8", "replace"), p.stderr.decode("utf-8", "replace")

    def put(self, name, text):
        with open(os.path.join(self.cfg, name), "wb") as f:
            f.write(text.encode("utf-8"))

    def calls(self):
        try:
            with open(self.log, encoding="utf-8", errors="replace") as f:
                return f.read()
        except OSError:
            return ""

    def assertClean(self):
        self.assertFalse(os.path.exists(os.path.join(self.home, "pwned")))
        self.assertFalse(os.path.exists(os.path.join(self.cfg, "pwned")))
        for line in self.calls().splitlines():
            if line.startswith("kwriteconfig6 ") and ("AccentColor" in line or "DecorationFocus" in line) and not line.endswith("--delete"):
                self.assertRegex(line.split(" ")[-1], r"^\d{1,3},\d{1,3},\d{1,3}$", line)

    def test_layout_names(self):
        self.assertEqual(self.run_layout("name")[1], "Cupertino\n")
        for arg, shown in (("cupertino", "Cupertino"), ("redmond", "Redmond"), ("helsinki", "Helsinki"), ("windows", "Redmond"), ("linux", "Helsinki")):
            self.assertEqual(self.run_layout("name", arg)[1], shown + "\n", arg)
        self.assertNotEqual(self.run_layout("name", "bogus")[0], 0)
        self.put("layout", "windows\n")
        self.assertEqual(self.run_layout()[1], "windows\n")
        self.assertEqual(json.loads(self.run_layout("status", "--json")[1])["name"], "Redmond")
        self.assertIn("usage: kwick-layout [cupertino|redmond|helsinki]", self.run_layout("bogus")[2])

    def test_cli_rejects_crafted_values(self):
        self.put("accent", "green")
        for kind in ("accent", "highlight"):
            for p in [x for x in PAYLOADS if chr(0) not in x]:
                code, out, err = self.run_layout(kind, p)
                self.assertNotEqual(code, 0, repr(p))
                self.assertEqual(self.read(kind), "green" if kind == "accent" else None, repr(p))
        self.assertClean()

    def read(self, name):
        try:
            with open(os.path.join(self.cfg, name), encoding="utf-8") as f:
                return f.read().strip()
        except OSError:
            return None

    def test_cli_accepts_hex_and_normalises(self):
        for given, want in (("#AABBCC", "#aabbcc"), ("#0a84ff", "#0a84ff"), ("blue", "blue"), ("default", "default")):
            code, out, err = self.run_layout("accent", given)
            self.assertEqual(code, 0, given + err)
            self.assertEqual(self.read("accent"), want)
        code, out, err = self.run_layout("highlight", "#00FF00")
        self.assertEqual(code, 0, err)
        self.assertEqual(self.read("highlight"), "#00ff00")

    def test_tampered_config_files_are_ignored(self):
        for p in PAYLOADS:
            self.put("accent", p)
            self.put("highlight", p)
            code, out, err = self.run_layout("colors", "--json")
            self.assertEqual(code, 0, repr(p) + err)
            data = json.loads(out)
            self.assertRegex(data["accent"], r"^(default|[a-z]+|#[0-9a-f]{6})$", repr(p))
            self.assertRegex(data["highlight"], r"^(accent|graphite|[a-z]+|#[0-9a-f]{6})$", repr(p))
            for mode in ("dark", "light"):
                for v in data[mode].values():
                    self.assertRegex(v, r"^(#[0-9a-f]{6}|rgba\(\d+, \d+, \d+, [0-9.]+\))$", repr(p))
            code, out, err = self.run_layout("status", "--json")
            self.assertEqual(code, 0)
            data = json.loads(out)
            self.assertRegex(data["accent"], r"^[a-z0-9#]+$")
            self.assertRegex(data["highlight"], r"^[a-z0-9#]+$")
        self.assertClean()

    def test_custom_accent_reaches_configs_as_numbers_only(self):
        code, out, err = self.run_layout("accent", "#12AB34")
        self.assertEqual(code, 0, err)
        self.assertClean()
        accent = [l for l in self.calls().splitlines() if l.startswith("kwriteconfig6 ") and "AccentColor" in l]
        self.assertTrue(accent)
        gtk = os.path.join(self.config, "gtk-4.0", "gtk.css")
        if os.path.exists(gtk):
            with open(gtk, encoding="utf-8") as f:
                self.assertNotRegex(f.read(), r"[^\x20-\x7e\n]")

    def test_numeric_radius_only(self):
        for p in ("-1", "25", "1;touch pwned", "1\n2", "9999999999999999999999", "0x10", "1e1", " 5"):
            code, out, err = self.run_layout("radius", p)
            self.assertNotEqual(code, 0, repr(p))
        self.assertFalse(os.path.exists(os.path.join(self.cfg, "radius")))
        self.assertClean()


if __name__ == "__main__":
    unittest.main()
