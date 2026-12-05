import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from rustbin import needs_rust_bin, rust_bin

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs")
REPO = os.path.abspath(os.path.join(ROOT, "..", ".."))
BIN = "usr/bin/kwick-force-quit"
SCRIPT = rust_bin(BIN)
DATA = os.path.abspath(os.path.join(ROOT, "usr", "share", "kwick", "force-quit"))
CRATE = os.path.join(REPO, "src", "rust", "kwick-force-quit")
POSIX = os.name == "posix" and os.path.isdir("/proc/self") and shutil.which("sh") is not None


def start_of(pid):
    with open("/proc/%d/stat" % pid) as f:
        stat = f.read()
    return stat[stat.rindex(")") + 2:].split()[19]


class Files(unittest.TestCase):
    def test_window_files_exist(self):
        self.assertTrue(os.path.isfile(os.path.join(DATA, "ForceQuit.qml")))
        apps = os.path.join(ROOT, "usr", "share", "applications")
        for name, want in (("kwick-force-quit.desktop", "Exec=kwick-force-quit\n"), ("kwick-force-quit-hotkey.desktop", "Exec=kwick-force-quit --hotkey\n")):
            with open(os.path.join(apps, name), encoding="utf-8") as f:
                text = f.read()
            self.assertIn(want, text)
            self.assertIn("Name=Force Exit Applications\n", text)
            self.assertNotIn("Force Quit", text)
        with open(os.path.join(apps, "kwick-force-quit.desktop"), encoding="utf-8") as f:
            fq = f.read()
        self.assertIn("force exit", fq)
        self.assertIn("force quit", fq)
        for name in ("kwick-homebrew.desktop", "kwick-gaming.desktop", "kwick-force-quit.desktop", "kwick-force-quit-hotkey.desktop"):
            with open(os.path.join(apps, name), encoding="utf-8") as f:
                self.assertRegex(f.read(), r"(?m)^NoDisplay=true$", name)
        with open(os.path.join(DATA, "ForceQuit.qml"), encoding="utf-8") as f:
            qml = f.read()
        self.assertIn("Force Exit Applications", qml)
        self.assertIn('"Force Exit"', qml)
        self.assertNotIn("Force Quit", qml)

    def test_crate_replaces_the_script(self):
        with open(os.path.join(CRATE, "install-path"), encoding="utf-8") as f:
            self.assertEqual(f.read(), "usr/bin/kwick-force-quit\n")
        self.assertFalse(os.path.exists(os.path.join(ROOT, "usr", "bin", "kwick-force-quit")))

    def test_window_uses_the_commands_the_backend_has(self):
        with open(os.path.join(DATA, "ForceQuit.qml"), encoding="utf-8") as f:
            qml = f.read()
        for cmd in ('" list --json"', '" relaunch desktop "', '" relaunch files "', '" quit "'):
            self.assertIn(cmd, qml)
        with open(os.path.join(CRATE, "src", "main.rs"), encoding="utf-8") as f:
            src = f.read()
        for cmd in ('"list"', '"relaunch"', '"quit"', '"--hotkey"', '"config"', '"files"', '"desktop"'):
            self.assertIn(cmd, src)


@needs_rust_bin(BIN)
@unittest.skipUnless(POSIX, "needs /proc and a posix shell")
class Sandbox(unittest.TestCase):
    def setUp(self):
        self.home = os.path.realpath(tempfile.mkdtemp(prefix="kwick-force-quit-test-"))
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
                        PATH=self.bin + ":/usr/local/bin:/usr/bin:/bin", KWICK_FORCE_QUIT_WAIT="0.6", DBUS_SESSION_BUS_ADDRESS="unix:path=/nonexistent")
        for k in ("HYPRLAND_INSTANCE_SIGNATURE", "SWAYSOCK", "DISPLAY", "KWICK_APP_ID", "KWICK_FORCE_QUIT_STYLE"):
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
        p = subprocess.run([SCRIPT] + list(args), capture_output=True, text=True, env=self.env, timeout=timeout)
        self.assertNotIn(p.returncode, (-6, 101), p.stderr)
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

    def named(self, name):
        path = os.path.join(self.home, "progs", name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        shutil.copy(shutil.which("sleep"), path)
        p = self.spawn((path, "60"))
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            try:
                if os.readlink("/proc/%d/exe" % p.pid) == path:
                    break
            except OSError:
                pass
            time.sleep(0.02)
        return p

    def test_usage_and_unknown_commands(self):
        code, out, err = self.fq("--help")
        self.assertEqual(code, 0)
        self.assertTrue(out.startswith("usage: kwick-force-quit [open]           the Force Exit Applications window\n"))
        self.assertEqual(len(out.splitlines()), 5)
        code, out2, _ = self.fq("bogus")
        self.assertEqual((code, out2), (2, out))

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
        self.assertEqual(list(cfg), ["layout", "session", "appearance", "colors", "font", "hotkey", "backend"])
        self.assertEqual(cfg["layout"], "macos")
        self.assertEqual(cfg["hotkey"], "Command-Option-Escape")
        self.assertEqual(cfg["backend"], SCRIPT)
        pidfile = os.path.join(self.run_dir, "kwick-force-quit.pid")
        self.assertTrue(os.path.exists(pidfile))
        self.assertEqual(oct(os.stat(pidfile).st_mode & 0o777), "0o600")
        with open(pidfile) as f:
            self.assertRegex(f.read(), r"^\d+\n$")

    def test_window_gets_the_basic_style_and_its_own_session(self):
        self.stub("qml6", 'printf "%s|%s|%s\\n" "$QT_QUICK_CONTROLS_STYLE" "$KWICK_FORCE_QUIT_STYLE" "$(cut -d" " -f6 /proc/$$/stat)" >> "$KWICK_TEST_LOG"\n'
                          'printf "%s\\n" "$$" >> "$KWICK_TEST_LOG"\n')
        self.env["QT_QUICK_CONTROLS_STYLE"] = "org.kde.desktop"
        self.assertEqual(self.fq("open")[0], 0)
        lines = self.calls(5).splitlines()
        deadline = time.monotonic() + 5
        while len(lines) < 2 and time.monotonic() < deadline:
            time.sleep(0.05)
            lines = self.calls().splitlines()
        style, saved, sid = lines[0].split("|")
        self.assertEqual((style, saved), ("Basic", "org.kde.desktop"))
        if sid:
            self.assertEqual(sid, lines[1])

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

    def test_open_without_a_display_prints_the_list(self):
        self.env.pop("WAYLAND_DISPLAY")
        self.stub("qml6")
        code, out, err = self.fq("open")
        self.assertEqual(code, 0, err)
        self.assertEqual(self.calls(), "")

    def test_window_hint_follows_layout_and_custom_binding(self):
        cfg = os.path.join(self.env["XDG_CONFIG_HOME"], "kwick")
        os.makedirs(cfg)
        with open(os.path.join(cfg, "layout"), "w") as f:
            f.write("windows\n")
        code, out, err = self.fq("config")
        self.assertEqual(json.loads(out)["hotkey"], "")
        self.assertTrue(out.startswith('{"layout": "windows", "session": "other", "appearance": "dark", "colors": '), out)
        with open(os.path.join(cfg, "keys.json"), "w") as f:
            json.dump({"bindings": {"forcequit": ["Ctrl+Alt+Del\nExec=x"]}}, f)
        self.assertEqual(json.loads(self.fq("config")[1])["hotkey"], "")
        with open(os.path.join(cfg, "keys.json"), "w") as f:
            json.dump({"bindings": {"forcequit": ["Meta+Alt+Esc"]}}, f)
        self.assertEqual(json.loads(self.fq("config")[1])["hotkey"], "Win+Alt+Esc")
        with open(os.path.join(cfg, "colors.json"), "w") as f:
            f.write('{"dark": {"x": 1.0, "y": "—"}, "light": {"z": 1e20}}')
        self.assertIn('"colors": {"dark": {"x": 1.0, "y": "—"}, "light": {"z": 1e+20}}', self.fq("config")[1])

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
        code, out, err = self.fq("quit", "1:%s" % start_of(1))
        self.assertEqual(code, 3)
        self.assertRegex(err, r"^kwick-force-quit: refusing to quit process 1 \(.*\)\n$")
        self.assertEqual(self.fq("quit", "%d:%s" % (os.getpid(), start_of(os.getpid())))[0], 3)
        for bad in ("12", "-9:1", "1;id:2", "$(id):1", "1:2:3", ""):
            code, out, err = self.fq("quit", bad)
            self.assertEqual(code, 2, bad)
            self.assertEqual(err, "kwick-force-quit: not a process token: %s\n" % bad)
        self.assertEqual(self.fq("quit", "é\x01" + "x" * 50)[2], "kwick-force-quit: not a process token: ??%s\n" % ("x" * 38))
        code, out, err = self.fq("quit")
        self.assertEqual((code, err), (2, "kwick-force-quit: usage: kwick-force-quit quit PID:START...\n"))

    def test_relaunch_checks_what_it_restarts(self):
        p = self.spawn()
        tok = "%d:%s" % (p.pid, start_of(p.pid))
        self.assertEqual(self.fq("relaunch", "desktop", tok)[0:3:2], (3, "kwick-force-quit: relaunch desktop only restarts plasmashell\n"))
        self.assertEqual(self.fq("relaunch", "files", tok)[0:3:2], (3, "kwick-force-quit: relaunch files only restarts the file manager\n"))
        self.assertEqual(self.fq("relaunch", "browser", tok)[0], 2)
        self.assertIsNone(p.poll())

    def test_relaunch_desktop_restarts_plasmashell_with_a_clean_environment(self):
        shell = self.named("plasmashell")
        self.stub("kstart", 'printf "%s|%s|%s|%s\\n" "$*" "${KWICK_APP_ID-unset}" "${QT_QUICK_CONTROLS_STYLE-unset}" "${KWICK_FORCE_QUIT_STYLE-unset}" >> "$KWICK_TEST_LOG"\n')
        self.env.update(KWICK_APP_ID="kwick-force-quit", KWICK_APP_NAME="Force Exit Applications", KWICK_APP_QML="/x/ForceQuit.qml",
                        QT_QUICK_CONTROLS_STYLE="Basic", KWICK_FORCE_QUIT_STYLE="")
        code, out, err = self.fq("relaunch", "desktop", "%d:%s" % (shell.pid, start_of(shell.pid)))
        self.assertEqual(code, 0, err)
        self.assertEqual(shell.wait(timeout=5), -signal.SIGTERM)
        self.assertEqual(self.calls(5), "plasmashell|unset|unset|unset\n")

    def test_relaunch_files_restarts_the_file_manager(self):
        dolphin = self.named("dolphin")
        self.stub("dolphin", 'printf "dolphin %s|%s\\n" "$*" "${QT_QUICK_CONTROLS_STYLE-unset}" >> "$KWICK_TEST_LOG"\n')
        self.env.update(KWICK_FORCE_QUIT_STYLE="org.kde.desktop", QT_QUICK_CONTROLS_STYLE="Basic")
        code, out, err = self.fq("relaunch", "files", "%d:%s" % (dolphin.pid, start_of(dolphin.pid)))
        self.assertEqual(code, 0, err)
        self.assertEqual(self.calls(5), "dolphin |org.kde.desktop\n")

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
        self.write_app("kwick-force-quit", "Force Exit Applications", "kwick-force-quit")
        a, b, c, d = self.spawn(), self.spawn(), self.spawn(), self.spawn()
        os.kill(b.pid, signal.SIGSTOP)
        clients = [{"pid": a.pid, "class": "org.kde.dolphin", "title": "Home", "mapped": True},
                   {"pid": a.pid, "class": "org.kde.dolphin", "title": "Downloads", "mapped": True},
                   {"pid": b.pid, "class": "kate", "title": "notes.txt", "mapped": True},
                   {"pid": c.pid, "class": "kwick-force-quit", "title": "Force Exit Applications", "mapped": True},
                   {"pid": d.pid, "class": "mystery-tool", "title": "x", "mapped": True},
                   {"pid": 1, "class": "init", "title": "x", "mapped": True}]
        self.stub("hyprctl", "cat <<'EOF'\n%s\nEOF\n" % json.dumps(clients))
        self.env["HYPRLAND_INSTANCE_SIGNATURE"] = "test"
        code, out, err = self.fq("list", "--json")
        self.assertEqual(code, 0, err)
        apps = json.loads(out)["apps"]
        self.assertEqual([x["name"] for x in apps], ["Dolphin", "Kate", "Mystery-tool"])
        dol, kate, other = apps
        self.assertEqual(list(dol), ["id", "name", "icon", "procs", "hung", "kind", "relaunch", "pids"])
        self.assertEqual(dol["kind"], "files")
        self.assertTrue(dol["relaunch"])
        self.assertEqual(dol["pids"], [a.pid])
        self.assertTrue(dol["icon"].endswith("org.kde.dolphin.svg"))
        self.assertTrue(kate["hung"])
        self.assertFalse(dol["hung"])
        self.assertEqual(kate["procs"], ["%d:%s" % (b.pid, start_of(b.pid))])
        self.assertEqual(other["icon"], "")
        self.assertTrue(out.startswith('{"apps":[{"id":"org.kde.dolphin","name":"Dolphin","icon":"'))
        code, out, err = self.fq("list")
        self.assertEqual(out.splitlines()[1], "%-12s Kate  (Not Responding)" % kate["procs"][0])
        os.kill(b.pid, signal.SIGCONT)

    def test_list_follows_sway_windows(self):
        self.write_app("org.kde.kate", "Kate", "kate", "kate", "StartupWMClass=KateX\n")
        a, b = self.spawn(), self.spawn()
        tree = {"type": "root", "nodes": [{"type": "workspace", "nodes": [{"type": "con", "pid": a.pid, "app_id": None, "name": "k",
                                                                            "window_properties": {"class": "KateX", "instance": "kate"}}],
                                           "floating_nodes": [{"type": "floating_con", "pid": b.pid, "app_id": "tool-x"}]}]}
        self.stub("swaymsg", "cat <<'EOF'\n%s\nEOF\n" % json.dumps(tree))
        self.env["SWAYSOCK"] = "x"
        apps = json.loads(self.fq("list", "--json")[1])["apps"]
        self.assertEqual([(x["id"], x["name"], x["pids"]) for x in apps], [("org.kde.kate", "Kate", [a.pid]), ("tool-x", "Tool-x", [b.pid])])

    def test_kde_lists_the_desktop_last(self):
        shell = self.named("plasmashell")
        self.env["XDG_CURRENT_DESKTOP"] = "KDE"
        apps = json.loads(self.fq("list", "--json")[1])["apps"]
        self.assertEqual(apps[-1]["id"], "plasmashell")
        self.assertEqual(apps[-1]["name"], "Desktop & Dock")
        self.assertEqual((apps[-1]["kind"], apps[-1]["relaunch"], apps[-1]["pids"]), ("desktop", True, [shell.pid]))
        os.makedirs(os.path.join(self.env["XDG_CONFIG_HOME"], "kwick"))
        with open(os.path.join(self.env["XDG_CONFIG_HOME"], "kwick", "layout"), "w") as f:
            f.write("windows\n")
        self.assertEqual(json.loads(self.fq("list", "--json")[1])["apps"][-1]["name"], "Desktop & Taskbar")

    def test_list_without_a_compositor_scans_processes(self):
        code, out, err = self.fq("list", "--json")
        self.assertEqual(code, 0, err)
        self.assertIsInstance(json.loads(out)["apps"], list)


class Sources(unittest.TestCase):
    def test_no_comments(self):
        d = os.path.join(CRATE, "src")
        for n in os.listdir(d):
            with open(os.path.join(d, n), encoding="utf-8") as f:
                text = f.read()
            self.assertIsNone(re.search(r"^\s*//", text, re.M), n)


if __name__ == "__main__":
    unittest.main()
