import json
import os
import re
import subprocess
import sys
import tempfile
import unittest

import rustbin

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs")
BIN = rustbin.find("kwick-keys")
DATA = os.path.join(ROOT, "usr", "share", "kwick", "keys")


@unittest.skipUnless(BIN, rustbin.missing("kwick-keys"))
class Sandbox(unittest.TestCase):
    def setUp(self):
        self.home = tempfile.mkdtemp(prefix="kwick-keys-test-")
        self.env = dict(os.environ, HOME=self.home, XDG_CONFIG_HOME=os.path.join(self.home, "config"),
                        XDG_STATE_HOME=os.path.join(self.home, "state"), XDG_DATA_HOME=os.path.join(self.home, "data"),
                        XDG_RUNTIME_DIR=self.home, KWICK_KEYS_DATA=DATA, PATH=os.path.dirname(sys.executable))
        for k in ("HYPRLAND_INSTANCE_SIGNATURE", "SWAYSOCK", "DBUS_SESSION_BUS_ADDRESS"):
            self.env.pop(k, None)

    def keys(self, *args, stdin=None):
        p = subprocess.run([BIN] + list(args) + ["--session", self.session, "--layout", "macos"],
                           input=stdin, capture_output=True, text=True, env=self.env, timeout=60)
        return p.returncode, p.stdout, p.stderr

    def imp(self, data):
        path = os.path.join(self.home, "in.json")
        with open(path, "w", encoding="utf-8") as f:
            f.write(data if isinstance(data, str) else json.dumps(data))
        return self.keys("import", path)

    def conf(self, name):
        with open(os.path.join(self.env["XDG_CONFIG_HOME"], name), encoding="utf-8") as f:
            return f.read()

    def snapshot(self):
        out = {}
        for base, _, files in os.walk(self.home):
            for f in files:
                p = os.path.join(base, f)
                if f != "in.json":
                    with open(p, "rb") as fh:
                        out[p] = fh.read()
        return out


class Hyprland(Sandbox):
    session = "hyprland"

    def baseline(self):
        self.assertEqual(self.keys("apply")[0], 0)
        return self.conf("hypr/kwick-keys.conf"), self.conf("sway/kwick-keys.conf")

    def test_import_cannot_inject_lines(self):
        hypr, sway = self.baseline()
        payloads = [
            "Meta+K\nexec = touch /tmp/pwned",
            "Meta+K\r\nbind = SUPER, X, exec, touch /tmp/pwned",
            "Meta+K, exec, touch /tmp/pwned",
            "Meta+K\nsource = /tmp/evil.conf",
            "Meta+K\ninclude /tmp/evil",
            "Meta+K exec = touch /tmp/pwned",
            "Meta+K\x00exec",
            "Meta+K;exec touch /tmp/pwned",
            "Meta+$(touch /tmp/pwned)",
            "Meta+`id`",
        ]
        for p in payloads:
            code, out, err = self.imp({"bindings": {"terminal": [p]}})
            self.assertEqual(code, 2, p)
            self.assertIn("nothing imported", err)
        for aid in ("terminal\nexec = x", "terminal, exec, x", "../../etc/passwd", "x\nsource = /tmp/e"):
            code, out, err = self.imp({"bindings": {aid: ["Meta+K"]}})
            self.assertEqual(code, 2, aid)
        self.assertEqual(self.baseline(), (hypr, sway))

    def test_import_generates_only_known_lines(self):
        self.baseline()
        self.assertEqual(self.imp({"bindings": {"terminal": ["cmd + shift + t", "Ctrl+Alt+T"]}})[0], 0)
        for name, pat in (("hypr/kwick-keys.conf", r"^(bind = [A-Z ]*, [A-Za-z0-9_]+, [a-z]+,.*|submap = [a-z-]+|)$"),
                          ("sway/kwick-keys.conf", r"^(bindsym [A-Za-z0-9+_]+ .*|mode \"kwick-record\" \{|  bindsym [A-Za-z0-9+_]+ mode default|\}|)$")):
            for line in self.conf(name).splitlines():
                self.assertRegex(line, pat)

    def test_import_extra_fields_ignored(self):
        before = self.baseline()
        data = {"bindings": {"terminal": ["Meta+Shift+T"]}, "command": "touch /tmp/pwned",
                "actions": [{"id": "evil", "title": "x", "command": "touch /tmp/pwned", "keys": {"*": ["Meta+Q"]}}],
                "categories": [{"id": "x", "title": "x"}], "source": "/tmp/evil.conf"}
        self.assertEqual(self.imp(data)[0], 0)
        text = self.conf("hypr/kwick-keys.conf") + self.conf("sway/kwick-keys.conf")
        self.assertNotIn("pwned", text)
        self.assertNotIn("evil", text)
        self.assertEqual(self.conf("kwick/keys.json").count("pwned"), 0)
        self.assertEqual(before[0].count("source"), 0)

    def test_import_bad_types_do_not_crash(self):
        for data in ('{"bindings": {"terminal": [1]}}', '{"bindings": {"terminal": "Meta+K"}}', '{"bindings": {"terminal": [["Meta+K"]]}}',
                     '{"bindings": []}', '[]', 'null', '{"bindings": {"terminal": null}}', "{"):
            code, out, err = self.imp(data)
            self.assertEqual(code, 2, data)
            self.assertNotIn("Traceback", err)

    def test_malformed_saved_keymap_does_not_crash(self):
        path = os.path.join(self.env["XDG_CONFIG_HOME"], "kwick", "keys.json")
        os.makedirs(os.path.dirname(path))
        for text in ('[]', '"x"', '{"bindings": []}', '{"bindings": {"terminal": [1, null, {"a": 1}]}}', '{"bindings": {"terminal": 5}}',
                     '{"bindings": {"terminal": ["Meta+K"], "": [], "x": 1}}'):
            with open(path, "w", encoding="utf-8") as f:
                f.write(text)
            code, out, err = self.keys("apply")
            self.assertEqual(code, 0, text + err)
            self.assertNotIn("Traceback", err)

    def test_errors_do_not_echo_control_characters(self):
        for data in ({"bindings": {"terminal": ["Meta+\x1b]0;pwned\x07"]}}, {"bindings": {"x\x1b[2J": ["Meta+K"]}},
                     {"bindings": {"terminal": ["Meta+K‮"]}}):
            code, out, err = self.imp(data)
            self.assertEqual(code, 2)
            self.assertFalse(re.search("[\x00-\x08\x0b-\x1f\x7f  ‮]", out + err), repr(err))

    def test_written_through_symlink_is_replaced_not_followed(self):
        victim = os.path.join(self.home, "victim")
        with open(victim, "w") as f:
            f.write("secret\n")
        cfg = os.path.join(self.env["XDG_CONFIG_HOME"], "hypr")
        os.makedirs(cfg)
        os.symlink(victim, os.path.join(cfg, "kwick-keys.conf"))
        self.assertEqual(self.keys("apply")[0], 0)
        with open(victim) as f:
            self.assertEqual(f.read(), "secret\n")
        self.assertFalse(os.path.islink(os.path.join(cfg, "kwick-keys.conf")))

    @unittest.skipUnless(os.name == "posix", "file modes need posix")
    def test_generated_files_are_private(self):
        self.baseline()
        for name in ("hypr/kwick-keys.conf", "sway/kwick-keys.conf", "kwick/keys.json"):
            self.imp({"bindings": {"terminal": ["Meta+Shift+T"]}})
            mode = os.stat(os.path.join(self.env["XDG_CONFIG_HOME"], name)).st_mode & 0o7777
            self.assertEqual(mode & 0o022, 0, name)

    def test_export_roundtrip_stays_chords_only(self):
        self.assertEqual(self.imp({"bindings": {"terminal": ["Meta+Shift+T"]}})[0], 0)
        out = os.path.join(self.home, "out.json")
        self.assertEqual(self.keys("export", out)[0], 0)
        with open(out, encoding="utf-8") as f:
            data = json.load(f)
        self.assertEqual(sorted(data), ["bindings", "kwick-keys", "version"])
        self.assertEqual(data["bindings"], {"terminal": ["Meta+Shift+T"]})


class Kde(Sandbox):
    session = "kde"

    def test_import_writes_no_desktop_entries_beyond_defaults(self):
        self.assertEqual(self.keys("apply")[0], 0)
        before = sorted(os.listdir(os.path.join(self.env["XDG_DATA_HOME"], "applications"))) if os.path.isdir(os.path.join(self.env["XDG_DATA_HOME"], "applications")) else []
        payloads = {"bindings": {"terminal": ["Meta+Shift+T\nExec=touch /tmp/pwned"], "clipboard": ["Meta+Shift+V"]}}
        self.assertEqual(self.imp(payloads)[0], 2)
        self.assertEqual(self.imp({"bindings": {"clipboard": ["Meta+Shift+V"]}})[0], 0)
        apps = os.path.join(self.env["XDG_DATA_HOME"], "applications")
        after = sorted(os.listdir(apps)) if os.path.isdir(apps) else []
        self.assertEqual(before, after)
        for f in after:
            with open(os.path.join(apps, f), encoding="utf-8") as fh:
                text = fh.read()
            self.assertNotIn("pwned", text)
            for line in text.splitlines():
                if line.startswith("Exec="):
                    self.assertRegex(line, r"^Exec=kwick-keys run [a-z.]+(:[A-Za-z0-9]+)?$")


GSETTINGS = """#!/bin/sh
printf '%s\\n' "$*" >> "$KK_LOG"
if [ "$1" = get ]; then
  if [ "$2 $3" = "org.gnome.settings-daemon.plugins.media-keys screensaver" ]; then echo "['<Super>l']"; else echo "@as []"; fi
fi
exit 0
"""


class Gnome(Sandbox):
    session = "gnome"

    def setUp(self):
        super().setUp()
        stubs = os.path.join(self.home, "stubs")
        os.makedirs(stubs)
        with open(os.path.join(stubs, "gsettings"), "w") as f:
            f.write(GSETTINGS)
        os.chmod(os.path.join(stubs, "gsettings"), 0o755)
        self.log = os.path.join(self.home, "gsettings.log")
        self.env["PATH"] = stubs
        self.env["KK_LOG"] = self.log

    def calls(self):
        try:
            with open(self.log, encoding="utf-8") as f:
                return f.read().splitlines()
        except OSError:
            return []

    def test_lock_written_earlier_is_reset(self):
        state = os.path.join(self.env["XDG_STATE_HOME"], "kwick", "keys-applied.json")
        os.makedirs(os.path.dirname(state))
        key = "gnome:org.gnome.settings-daemon.plugins.media-keys:screensaver"
        with open(state, "w", encoding="utf-8") as f:
            json.dump({"written": {key: ["Meta+L"]}, "stolen": []}, f)
        self.assertEqual(self.keys("apply")[0], 0)
        self.assertIn("reset org.gnome.settings-daemon.plugins.media-keys screensaver", self.calls())
        with open(state, encoding="utf-8") as f:
            self.assertNotIn(key, json.load(f)["written"])

    def test_commands_become_custom_bindings(self):
        self.assertEqual(self.keys("apply")[0], 0)
        calls = self.calls()
        path = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/kwick-keys-keys/"
        rel = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding:" + path
        self.assertIn("set %s command 'kwick-keys run keys'" % rel, calls)
        self.assertIn("set %s binding '<Super>slash'" % rel, calls)
        self.assertTrue(any(c.startswith("set org.gnome.settings-daemon.plugins.media-keys custom-keybindings [") and path in c for c in calls), calls)


if __name__ == "__main__":
    unittest.main()
