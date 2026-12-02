import json
import os
import re
import shutil
import subprocess
import tempfile
import unittest

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs")
LIB = os.path.join(ROOT, "usr", "lib", "kwick")
TILING = os.path.join(ROOT, "usr", "share", "kwick", "tiling")


def jsonc(path):
    with open(path) as f:
        text = f.read()
    text = re.sub(r"^\s*//.*$", "", text, flags=re.M)
    text = re.sub(r",(\s*[}\]])", r"\1", text)
    return json.loads(text)


@unittest.skipUnless(os.name == "posix" and shutil.which("sh"), "needs a posix shell")
class BarRefresh(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="kwick-bar-test-")
        self.addCleanup(shutil.rmtree, self.tmp)
        self.bin = os.path.join(self.tmp, "bin")
        os.makedirs(self.bin)
        self.log = os.path.join(self.tmp, "pkill.log")

    def stub(self, name, body):
        p = os.path.join(self.bin, name)
        with open(p, "w") as f:
            f.write("#!/bin/sh\n" + body)
        os.chmod(p, 0o755)

    def test_sway_dock_watch_refreshes_on_new_and_close_only(self):
        events = [
            '{ "change": "new", "container": { "app_id": "foot" } }',
            '{ "change": "title", "container": { "name": "vim" } }',
            '{"change":"close","container":{}}',
            '{ "change": "focus", "container": {} }',
            '{ "change": "close", "container": { } }',
        ]
        self.stub("swaymsg", "cat <<'EOF'\n" + "\n".join(events) + "\nEOF\n")
        self.stub("pkill", 'echo "$*" >> "$KWICK_TEST_LOG"\n')
        env = dict(os.environ, PATH=self.bin + ":" + os.environ["PATH"], SWAYSOCK=os.path.join(self.tmp, "sock"), KWICK_TEST_LOG=self.log)
        env.pop("HYPRLAND_INSTANCE_SIGNATURE", None)
        subprocess.run(["sh", os.path.join(LIB, "dock-watch")], env=env, check=True, timeout=10)
        with open(self.log) as f:
            self.assertEqual(f.read().splitlines(), ["-RTMIN+9 -x waybar"] * 3)

    def test_dock_watch_without_compositor_exits(self):
        env = dict(os.environ, PATH=self.bin + ":" + os.environ["PATH"])
        env.pop("HYPRLAND_INSTANCE_SIGNATURE", None)
        env.pop("SWAYSOCK", None)
        self.assertEqual(subprocess.run(["sh", os.path.join(LIB, "dock-watch")], env=env, timeout=10).returncode, 0)

    def test_dock_items_refresh_on_watcher_signal(self):
        for layout, name in (("macos", "dock.jsonc"), ("windows", "waybar.jsonc")):
            cfg = jsonc(os.path.join(TILING, layout, name))
            items = {k: v for k, v in cfg.items() if isinstance(v, dict) and "dock-state" in v.get("exec", "")}
            self.assertTrue(items, layout)
            for k, v in items.items():
                self.assertEqual(v.get("signal"), 9, (layout, k))

    def test_bar_clock_formats(self):
        def date(fmt):
            return subprocess.run(["date", fmt], capture_output=True, text=True, check=True).stdout.rstrip("\n")

        for _ in range(3):
            before = date("+%M")
            mac = json.loads(subprocess.run(["sh", os.path.join(LIB, "bar-clock"), "mac"], capture_output=True, text=True, check=True).stdout)
            win = json.loads(subprocess.run(["sh", os.path.join(LIB, "bar-clock")], capture_output=True, text=True, check=True).stdout)
            want_mac = date("+%a %b %-d  %-I:%M %p")
            want_win = date("+%-I:%M %p") + "\n" + date("+%-m/%-d/%Y")
            tip = date("+%A, %B %-d, %Y")
            if date("+%M") == before:
                break
        self.assertEqual(mac, {"text": want_mac, "tooltip": tip})
        self.assertEqual(win, {"text": want_win, "tooltip": tip})


if __name__ == "__main__":
    unittest.main()
