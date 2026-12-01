import importlib.machinery
import importlib.util
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs")
SCRIPT = os.path.abspath(os.path.join(ROOT, "usr", "bin", "kwick-force-quit"))
DATA = os.path.abspath(os.path.join(ROOT, "usr", "share", "kwick", "force-quit"))
POSIX = os.name == "posix" and os.path.isdir("/proc/self") and shutil.which("sh") is not None


def load():
    loader = importlib.machinery.SourceFileLoader("kwickforcequit", SCRIPT)
    spec = importlib.util.spec_from_loader("kwickforcequit", loader)
    mod = importlib.util.module_from_spec(spec)
    loader.exec_module(mod)
    return mod


def start_of(pid):
    with open("/proc/%d/stat" % pid) as f:
        stat = f.read()
    return stat[stat.rindex(")") + 2:].split()[19]


class Pure(unittest.TestCase):
    def setUp(self):
        self.fq = load()

    def test_chord_text_follows_the_layout(self):
        self.assertEqual(self.fq.chord_text("Meta+Alt+Esc", "macos"), "Command-Option-Escape")
        self.assertEqual(self.fq.chord_text("Ctrl+Alt+Esc", "macos"), "Control-Option-Escape")
        self.assertEqual(self.fq.chord_text("Meta+Alt+Esc", "windows"), "Windows+Alt+Esc")
        self.assertEqual(self.fq.chord_text("Meta+Shift+Q", "linux"), "Super+Shift+Q")
        self.assertEqual(self.fq.chord_text("", "macos"), "")

    def test_exec_name(self):
        self.assertEqual(self.fq.exec_name("dolphin %u"), "dolphin")
        self.assertEqual(self.fq.exec_name("env FOO=1 /usr/bin/firefox-esr %u"), "firefox-esr")
        self.assertEqual(self.fq.exec_name("/usr/bin/flatpak run --branch=stable --arch=x86_64 --command=obsidian md.obsidian.Obsidian"), "obsidian")
        self.assertEqual(self.fq.exec_name("/usr/bin/flatpak run --branch=stable org.gnome.Calculator"), "org.gnome.Calculator")
        self.assertEqual(self.fq.exec_name(""), "")

    def test_not_responding_suffix(self):
        self.assertTrue(self.fq.NOT_RESPONDING.search("Untitled — Kate (Not Responding)"))
        self.assertEqual(self.fq.NOT_RESPONDING.sub("", "Untitled — Kate (Not Responding)"), "Untitled — Kate")
        self.assertFalse(self.fq.NOT_RESPONDING.search("Not Responding notes.txt — Kate"))

    def test_desktop_label(self):
        self.assertEqual(self.fq.desktop_label("macos"), "Desktop & Dock")
        self.assertEqual(self.fq.desktop_label("windows"), "Desktop & Taskbar")
        self.assertEqual(self.fq.desktop_label("linux"), "Desktop & Panel")

    def test_relaunched_apps_do_not_inherit_the_window_environment(self):
        window = {"PATH": "/usr/bin", "QT_QUICK_CONTROLS_STYLE": "Basic", "KWICK_FORCE_QUIT_STYLE": "", "KWICK_APP_ID": "kwick-force-quit",
                  "KWICK_APP_NAME": "Force Quit Applications", "KWICK_APP_ICON": "kwick-force-quit", "KWICK_APP_QML": "/x/ForceQuit.qml"}
        self.assertEqual(self.fq.child_env(window), {"PATH": "/usr/bin"})
        window["KWICK_FORCE_QUIT_STYLE"] = "org.kde.desktop"
        self.assertEqual(self.fq.child_env(window), {"PATH": "/usr/bin", "QT_QUICK_CONTROLS_STYLE": "org.kde.desktop"})
        other = {"PATH": "/usr/bin", "QT_QUICK_CONTROLS_STYLE": "Fusion", "KWICK_APP_ID": "kwick-settings"}
        self.assertEqual(self.fq.child_env(other), other)

    def test_window_files_exist(self):
        self.assertTrue(os.path.isfile(os.path.join(DATA, "ForceQuit.qml")))
        apps = os.path.join(ROOT, "usr", "share", "applications")
        for name, want in (("kwick-force-quit.desktop", "Exec=kwick-force-quit\n"), ("kwick-force-quit-hotkey.desktop", "Exec=kwick-force-quit --hotkey\n")):
            with open(os.path.join(apps, name), encoding="utf-8") as f:
                self.assertIn(want, f.read())


@unittest.skipUnless(POSIX, "needs /proc and a posix shell")
class Sandbox(unittest.TestCase):
    def setUp(self):
        self.home = tempfile.mkdtemp(prefix="kwick-force-quit-test-")
        self.bin = os.path.join(self.home, "bin")
        os.makedirs(self.bin)
        self.log = os.path.join(self.home, "calls.log")
        self.run_dir = os.path.join(self.home, "run")
        self.control = os.path.join(self.run_dir, "kwick-agents", "control")
        os.makedirs(self.control)
        self.share = os.path.join(self.home, "share")
        os.makedirs(os.path.join(self.share, "applications"))
        self.env = dict(os.environ, HOME=self.home, XDG_CONFIG_HOME=os.path.join(self.home, "config"), XDG_DATA_HOME=os.path.join(self.home, "data"),
                        XDG_DATA_DIRS=self.share, XDG_RUNTIME_DIR=self.run_dir, KWICK_FORCE_QUIT_DATA=DATA,
                        KWICK_SETTINGS_APP=os.path.join(self.home, "no-app"), WAYLAND_DISPLAY="wayland-test", KWICK_TEST_LOG=self.log,
                        PATH=self.bin + ":" + os.path.dirname(sys.executable) + ":/usr/bin:/bin", KWICK_FORCE_QUIT_WAIT="0.6")
        for k in ("HYPRLAND_INSTANCE_SIGNATURE", "SWAYSOCK", "DISPLAY"):
            self.env.pop(k, None)
        self.env["XDG_CURRENT_DESKTOP"] = "Test"
        self.children = []

    def tearDown(self):
        for p in self.children:
            try:
                p.kill()
                p.wait(timeout=5)
            except (OSError, subprocess.SubprocessError):
                pass
            if p.stdout:
                p.stdout.close()
        shutil.rmtree(self.home, ignore_errors=True)

    def stub(self, name, body='printf "%s %s\\n" "$0" "$*" >> "$KWICK_TEST_LOG"\nexit 0\n'):
        path = os.path.join(self.bin, name)
        with open(path, "w") as f:
            f.write("#!/bin/sh\n" + body)
        os.chmod(path, 0o755)

    def fq(self, *args, timeout=30):
        p = subprocess.run([sys.executable, "-I", SCRIPT] + list(args), capture_output=True, text=True, env=self.env, timeout=timeout)
        return p.returncode, p.stdout, p.stderr

    def calls(self, wait=0.0):
        deadline = time.monotonic() + wait
        while True:
            try:
                with open(self.log) as f:
                    text = f.read()
            except OSError:
                text = ""
            if text or time.monotonic() >= deadline:
                return text
            time.sleep(0.05)

    def spawn(self, argv=("sleep", "60")):
        p = subprocess.Popen(list(argv), stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        self.children.append(p)
        if "ready" in " ".join(argv):
            p.stdout.readline()
        return p

    def test_hotkey_stops_agents_and_does_not_open_the_window(self):
        self.stub("kwick-agents", 'printf "%s\\n" "$*" >> "$KWICK_TEST_LOG"\nrm -f "$XDG_RUNTIME_DIR"/kwick-agents/control/*.json\n')
        self.stub("qml6")
        with open(os.path.join(self.control, "a1b2c3d4.json"), "w") as f:
            f.write('{"id":"a1b2c3d4","agent":"cybara","pid":1}')
        code, out, err = self.fq("--hotkey")
        self.assertEqual(code, 0, err)
        calls = self.calls(1)
        self.assertIn("control stop", calls)
        self.assertNotIn("qml6", calls)
        self.assertFalse(os.path.exists(os.path.join(self.run_dir, "kwick-force-quit.pid")))

    def test_hotkey_removes_markers_without_kwick_agents(self):
        self.stub("qml6")
        marker = os.path.join(self.control, "deadbeef.json")
        with open(marker, "w") as f:
            f.write("{}")
        code, out, err = self.fq("--hotkey")
        self.assertEqual(code, 0, err)
        self.assertFalse(os.path.exists(marker))
        time.sleep(0.3)
        self.assertNotIn("qml6", self.calls())

    def test_hotkey_opens_the_window_when_no_agent_is_in_control(self):
        self.stub("qml6")
        self.stub("kwick-agents")
        with open(os.path.join(self.control, "revoked-0011223344556677"), "w") as f:
            f.write("stopped by the user\n")
        code, out, err = self.fq("--hotkey")
        self.assertEqual(code, 0, err)
        calls = self.calls(5)
        self.assertIn("qml6 " + os.path.join(DATA, "ForceQuit.qml") + " -- {", calls)
        self.assertNotIn("control stop", calls)
        cfg = json.loads(calls.split(" -- ", 1)[1])
        self.assertEqual(cfg["layout"], "macos")
        self.assertEqual(cfg["hotkey"], "Command-Option-Escape")
        self.assertTrue(os.path.exists(os.path.join(self.run_dir, "kwick-force-quit.pid")))

    def test_opening_again_replaces_the_open_window(self):
        self.stub("qml6", 'printf "%s %s\\n" "$0" "$*" >> "$KWICK_TEST_LOG"\nsleep 30\n')
        self.assertEqual(self.fq("open")[0], 0)
        pidfile = os.path.join(self.run_dir, "kwick-force-quit.pid")
        with open(pidfile) as f:
            first = int(f.read())
        self.assertEqual(self.fq("open")[0], 0)
        with open(pidfile) as f:
            second = int(f.read())
        self.assertNotEqual(first, second)
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline and os.path.exists("/proc/%d" % first):
            with open("/proc/%d/stat" % first) as f:
                if f.read().split(") ")[1].startswith("Z"):
                    break
            time.sleep(0.05)
        with open("/proc/%d/stat" % first) if os.path.exists("/proc/%d" % first) else open(os.devnull) as f:
            self.assertIn(f.read().split(") ")[-1][:1], ("Z", ""))
        os.kill(second, signal.SIGTERM)

    def test_window_hint_follows_layout_and_custom_binding(self):
        cfg = os.path.join(self.env["XDG_CONFIG_HOME"], "kwick")
        os.makedirs(cfg)
        with open(os.path.join(cfg, "layout"), "w") as f:
            f.write("windows\n")
        code, out, err = self.fq("config")
        self.assertEqual(json.loads(out)["hotkey"], "")
        with open(os.path.join(cfg, "keys.json"), "w") as f:
            json.dump({"bindings": {"forcequit": ["Ctrl+Alt+Del\nExec=x"]}}, f)
        self.assertEqual(json.loads(self.fq("config")[1])["hotkey"], "")
        with open(os.path.join(cfg, "keys.json"), "w") as f:
            json.dump({"bindings": {"forcequit": ["Meta+Alt+Esc"]}}, f)
        self.assertEqual(json.loads(self.fq("config")[1])["hotkey"], "Windows+Alt+Esc")

    def test_quit_terminates_an_own_process(self):
        p = self.spawn()
        code, out, err = self.fq("quit", "%d:%s" % (p.pid, start_of(p.pid)))
        self.assertEqual(code, 0, err)
        self.assertEqual(p.wait(timeout=5), -signal.SIGTERM)

    def test_quit_falls_back_to_sigkill(self):
        p = self.spawn(("sh", "-c", "trap '' TERM; echo ready; while :; do sleep 0.2; done"))
        t0 = time.monotonic()
        code, out, err = self.fq("quit", "%d:%s" % (p.pid, start_of(p.pid)))
        self.assertEqual(code, 0, err)
        self.assertEqual(p.wait(timeout=5), -signal.SIGKILL)
        self.assertGreaterEqual(time.monotonic() - t0, 0.5)

    def test_quit_wakes_a_stopped_process(self):
        p = self.spawn()
        os.kill(p.pid, signal.SIGSTOP)
        code, out, err = self.fq("quit", "%d:%s" % (p.pid, start_of(p.pid)))
        self.assertEqual(code, 0, err)
        self.assertIn(p.wait(timeout=5), (-signal.SIGTERM, -signal.SIGKILL))

    def test_quit_ignores_a_reused_pid(self):
        p = self.spawn()
        code, out, err = self.fq("quit", "%d:%d" % (p.pid, int(start_of(p.pid)) + 1))
        self.assertEqual(code, 0, err)
        self.assertIsNone(p.poll())

    def test_quit_refuses_what_is_not_ours(self):
        self.assertEqual(self.fq("quit", "1:%s" % start_of(1))[0], 3)
        self.assertEqual(self.fq("quit", "%d:%s" % (os.getpid(), start_of(os.getpid())))[0], 3)
        for bad in ("12", "-9:1", "1;id:2", "$(id):1", "1:2:3", ""):
            code, out, err = self.fq("quit", bad)
            self.assertEqual(code, 2, bad)
            self.assertNotIn("Traceback", err)
        self.assertEqual(self.fq("quit")[0], 2)

    def test_relaunch_checks_what_it_restarts(self):
        p = self.spawn()
        tok = "%d:%s" % (p.pid, start_of(p.pid))
        self.assertEqual(self.fq("relaunch", "desktop", tok)[0], 3)
        self.assertEqual(self.fq("relaunch", "files", tok)[0], 3)
        self.assertEqual(self.fq("relaunch", "browser", tok)[0], 2)
        self.assertIsNone(p.poll())

    def write_app(self, did, name, exe, icon="", extra=""):
        with open(os.path.join(self.share, "applications", did + ".desktop"), "w") as f:
            f.write("[Desktop Entry]\nType=Application\nName=%s\nExec=%s %%U\nIcon=%s\n%s" % (name, exe, icon, extra))

    def test_list_groups_windows_by_app_and_marks_hung_ones(self):
        icons = os.path.join(self.share, "icons", "hicolor", "scalable", "apps")
        os.makedirs(icons)
        with open(os.path.join(icons, "org.kde.dolphin.svg"), "w") as f:
            f.write("<svg/>")
        self.write_app("org.kde.dolphin", "Dolphin", "dolphin", "org.kde.dolphin")
        self.write_app("org.kde.kate", "Kate", "kate", "kate")
        self.write_app("kwick-force-quit", "Force Quit Applications", "kwick-force-quit")
        a, b, c, d = self.spawn(), self.spawn(), self.spawn(), self.spawn()
        os.kill(b.pid, signal.SIGSTOP)
        clients = [{"pid": a.pid, "class": "org.kde.dolphin", "title": "Home", "mapped": True},
                   {"pid": a.pid, "class": "org.kde.dolphin", "title": "Downloads", "mapped": True},
                   {"pid": b.pid, "class": "kate", "title": "notes.txt", "mapped": True},
                   {"pid": c.pid, "class": "kwick-force-quit", "title": "Force Quit Applications", "mapped": True},
                   {"pid": d.pid, "class": "mystery-tool", "title": "x", "mapped": True},
                   {"pid": 1, "class": "init", "title": "x", "mapped": True}]
        self.stub("hyprctl", "cat <<'EOF'\n%s\nEOF\n" % json.dumps(clients))
        self.env["HYPRLAND_INSTANCE_SIGNATURE"] = "test"
        code, out, err = self.fq("list", "--json")
        self.assertEqual(code, 0, err)
        apps = json.loads(out)["apps"]
        self.assertEqual([x["name"] for x in apps], ["Dolphin", "Kate", "Mystery-tool"])
        dol, kate, other = apps
        self.assertEqual(dol["kind"], "files")
        self.assertTrue(dol["relaunch"])
        self.assertEqual(dol["pids"], [a.pid])
        self.assertTrue(dol["icon"].endswith("org.kde.dolphin.svg"))
        self.assertTrue(kate["hung"])
        self.assertFalse(dol["hung"])
        self.assertEqual(kate["procs"], ["%d:%s" % (b.pid, start_of(b.pid))])
        self.assertEqual(other["icon"], "")
        os.kill(b.pid, signal.SIGCONT)

    def test_list_without_a_compositor_scans_processes(self):
        code, out, err = self.fq("list", "--json")
        self.assertEqual(code, 0, err)
        self.assertIsInstance(json.loads(out)["apps"], list)


if __name__ == "__main__":
    unittest.main()
