import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs")
SCRIPT = os.path.abspath(os.path.join(ROOT, "usr", "bin", "kwick-hotcorners"))
KWIN_SCRIPT = os.path.abspath(os.path.join(ROOT, "usr", "share", "kwin", "scripts", "kwick_hotcorners"))

KWRITE = r'''#!%s
import os, sys
args = sys.argv[1:]
with open(os.environ["KWICK_TEST_LOG"], "a") as f:
    f.write("kwriteconfig6 " + " ".join(args) + "\n")
opts, rest, i = {}, [], 0
while i < len(args):
    a = args[i]
    if a in ("--file", "--group", "--key", "--type"):
        opts[a] = args[i + 1]
        i += 2
    elif a in ("--notify", "--delete"):
        opts[a] = True
        i += 1
    else:
        rest.append(a)
        i += 1
path = os.path.join(os.environ["XDG_CONFIG_HOME"], opts["--file"])
groups, order = {}, []
cur = None
if os.path.exists(path):
    for line in open(path):
        line = line.rstrip("\n")
        if line.startswith("["):
            cur = line[1:-1]
            if cur not in groups:
                groups[cur] = []
                order.append(cur)
        elif "=" in line and cur is not None:
            k, v = line.split("=", 1)
            groups[cur].append([k, v])
g, k = opts["--group"], opts["--key"]
if g not in groups:
    groups[g] = []
    order.append(g)
entries = [e for e in groups[g] if e[0] != k]
if not opts.get("--delete"):
    entries.append([k, rest[0] if rest else ""])
groups[g] = entries
os.makedirs(os.path.dirname(path), exist_ok=True)
with open(path, "w") as f:
    for name in order:
        if groups[name]:
            f.write("[%%s]\n" %% name)
            for e in groups[name]:
                f.write("%%s=%%s\n" %% tuple(e))
            f.write("\n")
'''

GSETTINGS = '''#!/bin/sh
printf 'gsettings %s\\n' "$*" >> "$KWICK_TEST_LOG"
st="$KWICK_TEST_GSTATE"
case $1 in
  get) cat "$st" 2>/dev/null || echo false ;;
  set) printf '%s\\n' "$4" > "$st" ;;
esac
'''

LOGSTUB = '#!/bin/sh\nprintf "%%s %%s\\n" "%s" "$*" >> "$KWICK_TEST_LOG"\nexit 0\n'


@unittest.skipUnless(os.name == "posix" and shutil.which("sh") and shutil.which("awk"), "needs a posix shell and awk")
class HotCorners(unittest.TestCase):
    def setUp(self):
        self.home = tempfile.mkdtemp(prefix="kwick-hotcorners-test-")
        self.bin = os.path.join(self.home, "bin")
        os.makedirs(self.bin)
        self.log = os.path.join(self.home, "calls.log")
        self.stub("kwriteconfig6", KWRITE % sys.executable)
        self.stub("gsettings", GSETTINGS)
        self.stub("qdbus6", LOGSTUB % "qdbus6")
        self.config = os.path.join(self.home, "config")
        self.sysconf = os.path.join(self.home, "xdg")
        os.makedirs(self.config)
        os.makedirs(self.sysconf)
        shutil.copy(os.path.join(ROOT, "etc", "xdg", "kwinrc"), os.path.join(self.sysconf, "kwinrc"))
        self.env = dict(os.environ, HOME=self.home, XDG_CONFIG_HOME=self.config, XDG_CONFIG_DIRS=self.sysconf,
                        XDG_CURRENT_DESKTOP="KDE", KWICK_TEST_LOG=self.log,
                        KWICK_TEST_GSTATE=os.path.join(self.home, "gstate"),
                        PATH=self.bin + ":" + os.environ.get("PATH", ""))
        for k in ("SWAYSOCK", "HYPRLAND_INSTANCE_SIGNATURE"):
            self.env.pop(k, None)

    def tearDown(self):
        shutil.rmtree(self.home, ignore_errors=True)

    def stub(self, name, text):
        p = os.path.join(self.bin, name)
        with open(p, "w") as f:
            f.write(text)
        os.chmod(p, 0o755)

    def run_hc(self, *args):
        p = subprocess.run(["sh", SCRIPT] + list(args), capture_output=True, env=self.env, cwd=self.home, timeout=60)
        return p.returncode, p.stdout.decode(), p.stderr.decode()

    def state(self):
        rc, out, err = self.run_hc("--json")
        self.assertEqual(rc, 0, err)
        return json.loads(out)

    def kwinrc(self):
        groups, cur = {}, None
        path = os.path.join(self.config, "kwinrc")
        if not os.path.exists(path):
            return groups
        with open(path) as f:
            lines = f.read().splitlines()
        for line in lines:
            line = line.strip()
            if line.startswith("["):
                cur = line[1:-1]
                groups.setdefault(cur, {})
            elif "=" in line:
                k, v = line.split("=", 1)
                groups[cur][k] = v
        return groups

    def calls(self):
        try:
            with open(self.log) as f:
                return f.read()
        except FileNotFoundError:
            return ""

    def test_defaults_are_none(self):
        s = self.state()
        self.assertEqual(s["desktop"], "kde")
        self.assertTrue(s["supported"])
        self.assertEqual(s["corners"], {c: "none" for c in ("top-left", "top-right", "bottom-left", "bottom-right")})
        self.assertIn("mission-control", s["values"]["top-left"])
        self.assertEqual(s["labels"]["none"], "-")
        self.assertEqual(s["labels"]["launcher"], "Apps")
        rc, out, _ = self.run_hc()
        self.assertEqual(rc, 0)
        self.assertIn("top-left", out)

    def test_overview_default_without_system_file(self):
        os.remove(os.path.join(self.sysconf, "kwinrc"))
        self.assertEqual(self.state()["corners"]["top-left"], "mission-control")

    def test_set_each_action(self):
        expect = {
            "mission-control": ("Effect-overview", "BorderActivate"),
            "app-windows": ("Effect-windowview", "BorderActivateClass"),
            "all-windows": ("Effect-windowview", "BorderActivateAll"),
            "spotlight": ("Script-kwick_hotcorners", "Search"),
            "launcher": ("Script-kwick_hotcorners", "Apps"),
        }
        for action, (g, k) in expect.items():
            rc, _, err = self.run_hc("set", "bottom-right", action)
            self.assertEqual(rc, 0, err)
            rc_ = self.kwinrc()
            self.assertEqual(rc_[g][k], "3", action)
            self.assertEqual(rc_.get("ElectricBorders", {}).get("BottomRight", "None"), "None")
            self.assertEqual(self.state()["corners"]["bottom-right"], action)
        for action, value in (("desktop", "ShowDesktop"), ("lock", "LockScreen")):
            rc, _, err = self.run_hc("set", "bottom-right", action)
            self.assertEqual(rc, 0, err)
            k = self.kwinrc()
            self.assertEqual(k["ElectricBorders"]["BottomRight"], value)
            self.assertEqual(k["Effect-overview"]["BorderActivate"], "9")
            self.assertEqual(k["Effect-windowview"]["BorderActivateClass"], "9")
            self.assertEqual(k["Script-kwick_hotcorners"]["Search"], "9")
            self.assertEqual(k["Script-kwick_hotcorners"]["Apps"], "9")
            self.assertEqual(self.state()["corners"]["bottom-right"], action)

    def test_one_action_per_corner_and_corners_independent(self):
        self.run_hc("set", "top-left", "mission-control")
        self.run_hc("set", "top-right", "mission-control")
        self.run_hc("set", "bottom-left", "app-windows")
        k = self.kwinrc()
        self.assertEqual(k["Effect-overview"]["BorderActivate"], "7,1")
        self.run_hc("set", "top-left", "app-windows")
        k = self.kwinrc()
        self.assertEqual(k["Effect-overview"]["BorderActivate"], "1")
        self.assertEqual(k["Effect-windowview"]["BorderActivateClass"], "5,7")
        s = self.state()["corners"]
        self.assertEqual(s, {"top-left": "app-windows", "top-right": "mission-control", "bottom-left": "app-windows", "bottom-right": "none"})

    def test_spotlight_enables_script_and_reloads(self):
        self.run_hc("set", "top-right", "spotlight")
        k = self.kwinrc()
        self.assertEqual(k["Plugins"]["kwick_hotcornersEnabled"], "true")
        c = self.calls()
        self.assertIn("qdbus6 org.kde.KWin /KWin reconfigure", c)
        self.assertIn("org.kde.kwin.Effects.reconfigureEffect overview", c)
        self.assertIn("org.kde.kwin.Effects.reconfigureEffect windowview", c)
        self.assertIn("org.kde.kwin.Scripting.unloadScript kwick_hotcorners", c)
        self.assertIn("org.kde.kwin.Scripting.start", c)
        self.run_hc("set", "top-right", "none")
        self.assertEqual(self.kwinrc()["Plugins"]["kwick_hotcornersEnabled"], "false")
        self.assertEqual(self.state()["corners"]["top-right"], "none")

    def test_launcher_opens_apps_through_script(self):
        with open(os.path.join(self.config, "kwinrc"), "w") as f:
            f.write("[ElectricBorders]\nTopLeft=ApplicationLauncher\n")
        self.assertEqual(self.state()["corners"]["top-left"], "launcher")
        self.assertEqual(self.run_hc("set", "top-left", "launcher")[0], 0)
        k = self.kwinrc()
        self.assertEqual(k["ElectricBorders"]["TopLeft"], "None")
        self.assertEqual(k["Script-kwick_hotcorners"]["Apps"], "7")
        self.assertEqual(k["Plugins"]["kwick_hotcornersEnabled"], "true")
        self.assertEqual(self.state()["corners"]["top-left"], "launcher")
        self.assertEqual(self.run_hc("set", "top-left", "none")[0], 0)
        self.assertEqual(self.kwinrc()["Plugins"]["kwick_hotcornersEnabled"], "false")
        self.assertEqual(self.state()["corners"]["top-left"], "none")

    def test_foreign_entries_kept_and_other_reported(self):
        with open(os.path.join(self.config, "kwinrc"), "w") as f:
            f.write("[ElectricBorders]\nTop=KRunner\nTopRight=KRunner\n\n[Effect-windowview]\nBorderActivate=0,5\n")
        s = self.state()["corners"]
        self.assertEqual(s["top-right"], "other")
        self.assertEqual(s["bottom-left"], "other")
        self.run_hc("set", "bottom-left", "lock")
        self.run_hc("set", "top-right", "none")
        k = self.kwinrc()
        self.assertEqual(k["Effect-windowview"]["BorderActivate"], "0")
        self.assertEqual(k["ElectricBorders"]["Top"], "KRunner")
        self.assertEqual(k["ElectricBorders"]["TopRight"], "None")
        self.assertEqual(self.state()["corners"]["bottom-left"], "lock")

    def test_reset(self):
        for c, a in (("top-left", "mission-control"), ("top-right", "desktop"), ("bottom-left", "spotlight"), ("bottom-right", "lock")):
            self.assertEqual(self.run_hc("set", c, a)[0], 0)
        rc, _, err = self.run_hc("reset")
        self.assertEqual(rc, 0, err)
        self.assertEqual(set(self.state()["corners"].values()), {"none"})
        k = self.kwinrc()
        self.assertEqual(k["Effect-overview"]["BorderActivate"], "9")
        for e in ("TopLeft", "TopRight", "BottomLeft", "BottomRight"):
            self.assertEqual(k.get("ElectricBorders", {}).get(e, "None"), "None")

    def test_rejects_bad_input(self):
        for args in (("set", "middle", "lock"), ("set", "top-left", "quick-note"), ("set", "top-left", "$(touch pwned)"),
                     ("set", "top-left"), ("set", "", "none"), ("set", "top-left", ""), ("bogus",)):
            rc, _, _ = self.run_hc(*args)
            self.assertNotEqual(rc, 0, args)
        self.assertFalse(os.path.exists(os.path.join(self.home, "pwned")))
        self.assertFalse(os.path.exists(os.path.join(self.config, "kwinrc")))

    def test_gnome_top_left_only(self):
        self.env["XDG_CURRENT_DESKTOP"] = "GNOME"
        s = self.state()
        self.assertEqual(s["desktop"], "gnome")
        self.assertTrue(s["supported"])
        self.assertEqual(s["values"]["top-left"], ["none", "mission-control"])
        self.assertEqual(s["values"]["top-right"], ["none"])
        self.assertEqual(self.run_hc("set", "top-left", "mission-control")[0], 0)
        self.assertIn("gsettings set org.gnome.desktop.interface enable-hot-corners true", self.calls())
        self.assertEqual(self.state()["corners"]["top-left"], "mission-control")
        self.assertNotEqual(self.run_hc("set", "top-right", "mission-control")[0], 0)
        self.assertNotEqual(self.run_hc("set", "top-left", "desktop")[0], 0)
        self.assertEqual(self.run_hc("set", "top-right", "none")[0], 0)
        self.assertEqual(self.run_hc("reset")[0], 0)
        self.assertEqual(self.state()["corners"]["top-left"], "none")
        self.assertNotIn("kwriteconfig6", self.calls())

    def test_tiling_unsupported(self):
        for k, v in (("SWAYSOCK", "/run/sway.sock"), ("HYPRLAND_INSTANCE_SIGNATURE", "abc")):
            env = dict(self.env)
            self.env[k] = v
            rc, out, _ = self.run_hc("show")
            self.assertEqual(rc, 0)
            self.assertIn("not supported", out)
            s = self.state()
            self.assertFalse(s["supported"])
            self.assertTrue(s["reason"])
            self.assertNotEqual(self.run_hc("set", "top-left", "none")[0], 0)
            self.assertNotEqual(self.run_hc("reset")[0], 0)
            self.env = env
        self.assertEqual(self.calls(), "")

    def test_kwin_script_package(self):
        with open(os.path.join(KWIN_SCRIPT, "metadata.json")) as f:
            m = json.load(f)
        self.assertEqual(m["KPlugin"]["Id"], "kwick_hotcorners")
        self.assertFalse(m["KPlugin"]["EnabledByDefault"])
        with open(os.path.join(KWIN_SCRIPT, "contents", "code", "main.js")) as f:
            js = f.read()
        self.assertIn('readConfig("Search"', js)
        self.assertIn('readConfig("Apps"', js)
        self.assertIn('"org.kwickos.Apps", "/Apps", "org.kwickos.Apps", "Toggle"', js)
        self.assertIn("registerScreenEdge", js)


if __name__ == "__main__":
    unittest.main()
