import os
import re
import shutil
import subprocess
import tempfile
import unittest

ROOT = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs"))
SCRIPT = os.path.join(ROOT, "usr", "bin", "kwick-touch")
DOCK = os.path.join(ROOT, "usr", "bin", "kwick-dock")
KWICK = os.path.join(ROOT, "usr", "share", "kwick")
PLASMOIDS = os.path.join(ROOT, "usr", "share", "plasma", "plasmoids")
STYLE = os.path.abspath(os.path.join(ROOT, "..", "..", "src", "kwick-macstyle", "kwickmacstyle.cpp"))
TOUCH_IMPORT = 'import "file:///usr/share/kwick/qml/touch"'


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read()

QDBUS = r"""#!/bin/sh
printf 'qdbus6 %s\n' "$*" >> "$KWICK_TEST_LOG"
case "$*" in
  *TabletModeManager\ tabletMode*) echo "${KWICK_TEST_TABLET:-false}" ;;
  *InputDeviceManager.devicesSysNames*) printf 'event5\nevent9\n' ;;
  */InputDevice/event5*Get*InputDevice\ touchpad) echo true ;;
  */InputDevice/event9*Get*InputDevice\ touchpad) echo false ;;
  *Get*InputDevice\ tapToClick) echo "${KWICK_TEST_TAP:-false}" ;;
esac
exit 0
"""

KREAD = r"""#!/bin/sh
printf 'kreadconfig6 %s\n' "$*" >> "$KWICK_TEST_LOG"
case "$*" in
  *--key\ theme*) echo "${KWICK_TEST_THEME:-}" ;;
  *--key\ ButtonSize*) echo "${KWICK_TEST_BUTTONS:-}" ;;
  *--key\ BorderlessMaximizedWindows*) echo "${KWICK_TEST_BORDERLESS:-}" ;;
esac
exit 0
"""


@unittest.skipUnless(os.name == "posix" and shutil.which("sh"), "needs a posix shell")
class TouchCli(unittest.TestCase):
    def setUp(self):
        self.home = tempfile.mkdtemp(prefix="kwick-touch-test-")
        self.bin = os.path.join(self.home, "bin")
        os.makedirs(self.bin)
        self.log = os.path.join(self.home, "calls.log")
        for name in ("kwriteconfig6", "gsettings", "hyprctl", "swaymsg", "pkill", "dbus-send", "kwick-dock"):
            self.stub(name, '#!/bin/sh\nprintf "%%s %%s\\n" "%s" "$*" >> "$KWICK_TEST_LOG"\nexit 0\n' % name)
        self.stub("kwick-layout", "#!/bin/sh\necho macos\n")
        self.stub("qdbus6", QDBUS)
        self.stub("kreadconfig6", KREAD)
        self.config = os.path.join(self.home, "config")
        self.udev = os.path.join(self.home, "udev")
        os.makedirs(self.udev)
        self.env = dict(os.environ, HOME=self.home, XDG_CONFIG_HOME=self.config, XDG_RUNTIME_DIR=self.home, XDG_CURRENT_DESKTOP="KDE",
                        KWICK_TEST_LOG=self.log, KWICK_UDEV_DATA=self.udev, PATH=self.bin + ":/usr/bin:/bin")
        for k in ("SWAYSOCK", "HYPRLAND_INSTANCE_SIGNATURE", "WAYLAND_DISPLAY"):
            self.env.pop(k, None)

    def tearDown(self):
        shutil.rmtree(self.home, ignore_errors=True)

    def stub(self, name, text):
        path = os.path.join(self.bin, name)
        with open(path, "w") as f:
            f.write(text)
        os.chmod(path, 0o755)

    def device(self, kind):
        with open(os.path.join(self.udev, "c13:%d" % (64 + len(os.listdir(self.udev)))), "w") as f:
            f.write("E:ID_INPUT=1\nE:ID_INPUT_%s=1\n" % kind)

    def run_touch(self, *args, **env):
        e = dict(self.env, **env)
        p = subprocess.run(["sh", SCRIPT] + list(args), capture_output=True, env=e, cwd=self.home, timeout=60)
        return p.returncode, p.stdout.decode(), p.stderr.decode()

    def conf(self):
        try:
            with open(os.path.join(self.config, "kwick", "touch")) as f:
                return dict(l.strip().split("=", 1) for l in f if "=" in l)
        except OSError:
            return {}

    def calls(self):
        try:
            with open(self.log) as f:
                return f.read()
        except OSError:
            return ""

    def status(self, **env):
        code, out, err = self.run_touch("status", **env)
        self.assertEqual(code, 0, err)
        return dict(l.split("|", 1) for l in out.splitlines() if l.count("|") == 1)

    def test_status_defaults(self):
        st = self.status()
        self.assertEqual(st["targets"], "auto")
        self.assertEqual(st["size"], "standard")
        self.assertEqual(st["hold"], "on")
        self.assertEqual(st["edges"], "on")
        self.assertEqual(st["tap"], "on")
        self.assertEqual(st["large"], "no")

    def test_settings_are_stored_and_validated(self):
        for key, value in (("targets", "on"), ("size", "large"), ("hold", "off"), ("edges", "off"), ("tap", "off")):
            code, out, err = self.run_touch(key, value)
            self.assertEqual(code, 0, err)
            self.assertEqual(self.conf()[key], value)
        for key, value in (("targets", "yes"), ("size", "huge"), ("hold", "1"), ("edges", ""), ("tap", "$(touch pwned)"), ("targets", "on\nsize=large")):
            before = self.conf()
            code, out, err = self.run_touch(key, value)
            self.assertNotEqual(code, 0, (key, value))
            self.assertEqual(self.conf(), before)
        self.assertFalse(os.path.exists(os.path.join(self.home, "pwned")))
        st = self.status()
        self.assertEqual((st["targets"], st["size"], st["hold"], st["edges"], st["tap"]), ("on", "large", "off", "off", "off"))

    def test_large_follows_targets_and_tablet_mode(self):
        self.assertEqual(self.run_touch("large")[1].strip(), "no")
        self.assertEqual(self.run_touch("large", KWICK_TEST_TABLET="true")[1].strip(), "yes")
        self.run_touch("targets", "on")
        self.assertEqual(self.run_touch("large")[:2], (0, "yes\n"))
        self.run_touch("targets", "off")
        code, out, err = self.run_touch("large", KWICK_TEST_TABLET="true")
        self.assertEqual((code, out), (1, "no\n"))
        self.assertEqual(self.status(KWICK_TEST_TABLET="true")["large"], "no")

    def test_edges_off_clears_touch_edges(self):
        self.run_touch("edges", "off")
        log = self.calls()
        self.assertIn("--group TouchEdges --key Left None", log)
        self.assertIn("--group TouchEdges --key Bottom None", log)
        self.assertRegex(log, r"--group Effect-overview --key TouchBorderActivate\s*$|--group Effect-overview --key TouchBorderActivate \n")
        self.assertIn("--key kwick_touchsearchEnabled false", log)
        open(self.log, "w").close()
        self.run_touch("edges", "on")
        log = self.calls()
        self.assertIn("--group Effect-overview --key TouchBorderActivate 4", log)
        self.assertIn("--key kwick_touchsearchEnabled true", log)

    def test_tap_to_click_on_kde_touchpads(self):
        self.device("TOUCHPAD")
        self.run_touch("tap", "on")
        log = self.calls()
        self.assertIn("/org/kde/KWin/InputDevice/event5 org.freedesktop.DBus.Properties.Set org.kde.KWin.InputDevice tapToClick true", log)
        self.assertNotIn("event9 org.freedesktop.DBus.Properties.Set", log)
        open(self.log, "w").close()
        self.run_touch("tap", "on", KWICK_TEST_TAP="true")
        self.assertNotIn("Properties.Set org.kde.KWin.InputDevice tapToClick", self.calls())
        open(self.log, "w").close()
        self.run_touch("tap", "off", KWICK_TEST_TAP="true")
        self.assertIn("event5 org.freedesktop.DBus.Properties.Set org.kde.KWin.InputDevice tapToClick false", self.calls())

    def test_no_touchpad_no_dbus_device_walk(self):
        self.run_touch("tap", "off")
        self.assertNotIn("devicesSysNames", self.calls())

    def test_gnome_tap_to_click(self):
        self.run_touch("tap", "off", XDG_CURRENT_DESKTOP="GNOME")
        self.assertIn("gsettings set org.gnome.desktop.peripherals.touchpad tap-to-click false", self.calls())

    def test_hyprland_config(self):
        self.run_touch("edges", "off", HYPRLAND_INSTANCE_SIGNATURE="x")
        self.run_touch("tap", "off", HYPRLAND_INSTANCE_SIGNATURE="x")
        with open(os.path.join(self.config, "hypr", "kwick-touch.conf")) as f:
            text = f.read()
        self.assertIn("workspace_swipe_touch = false", text)
        self.assertIn("tap-to-click = false", text)
        self.assertIn("keyword input:touchpad:tap-to-click false", self.calls())
        hypr = read(os.path.join(KWICK, "tiling", "common", "hyprland.conf"))
        self.assertGreater(hypr.index("source = ~/.config/hypr/kwick-touch.conf"), hypr.index("tap-to-click = true"))

    def test_window_buttons_grow_with_touch_targets(self):
        self.run_touch("targets", "on", KWICK_TEST_THEME="__aurorae__svg__KwickGlass")
        self.assertIn("kwriteconfig6 --file auroraerc --group KwickGlass --key ButtonSize 4", self.calls())
        self.assertIn("org.kde.KWin /KWin reconfigure", self.calls())
        open(self.log, "w").close()
        self.run_touch("size", "large", KWICK_TEST_THEME="__aurorae__svg__KwickGlassLight", KWICK_TEST_BUTTONS="4")
        self.assertIn("--file auroraerc --group KwickGlassLight --key ButtonSize 5", self.calls())
        open(self.log, "w").close()
        self.run_touch("targets", "off", KWICK_TEST_THEME="Breeze", KWICK_TEST_BUTTONS="ButtonLarge")
        self.assertIn("kwriteconfig6 --file breezerc --group Windeco --key ButtonSize --delete", self.calls())
        open(self.log, "w").close()
        self.run_touch("targets", "off", KWICK_TEST_THEME="__aurorae__svg__KwickFluent")
        self.assertNotIn("ButtonSize", self.calls().replace("kreadconfig6", ""))

    def test_session_start_skips_window_buttons_without_touchscreen(self):
        self.run_touch("session", KWICK_TEST_THEME="__aurorae__svg__KwickGlass")
        self.assertNotIn("--key theme", self.calls())
        self.assertNotIn("TabletModeManager", self.calls())

    def test_homescreen_setting_hides_and_restores_dock(self):
        saved = os.path.join(self.config, "kwick", "tablet-dock-hiding")
        self.assertEqual(self.status()["homescreen"], "on")
        code, _, _ = self.run_touch("homescreen", "bogus")
        self.assertNotEqual(code, 0)
        code, _, err = self.run_touch("tablet", "on")
        self.assertEqual(code, 0, err)
        log = self.calls()
        self.assertIn("p.remove()", log)
        self.assertNotIn('p.hiding = "autohide"', log)
        self.assertEqual(read(saved).strip(), "removed")
        self.assertEqual(self.conf()["tabletnow"], "yes")
        open(self.log, "w").close()
        code, _, err = self.run_touch("homescreen", "off")
        self.assertEqual(code, 0, err)
        self.assertEqual(self.conf()["homescreen"], "off")
        self.assertIn("kwick-dock apply", self.calls())
        self.assertNotIn('p.hiding = "none"', self.calls())
        self.assertFalse(os.path.exists(saved))
        open(self.log, "w").close()
        self.run_touch("homescreen", "on")
        self.assertIn("p.remove()", self.calls())
        self.assertTrue(os.path.exists(saved))
        open(self.log, "w").close()
        self.run_touch("tablet", "off")
        self.assertEqual(self.conf()["tabletnow"], "no")
        self.assertIn("kwick-dock apply", self.calls())
        self.assertFalse(os.path.exists(saved))
        plasma_dir = os.path.join(KWICK, "plasma")
        for layout, marker in (("windows", "org.kwickos.start"), ("linux", 'dock.location = "left"')):
            self.stub("kwick-layout", "#!/bin/sh\necho %s\n" % layout)
            open(self.log, "w").close()
            self.run_touch("tablet", "on", KWICK_PLASMA_DIR=plasma_dir)
            self.assertIn("p.remove()", self.calls())
            open(self.log, "w").close()
            self.run_touch("tablet", "off", KWICK_PLASMA_DIR=plasma_dir)
            self.assertIn("org.kde.PlasmaShell.evaluateScript", self.calls())
            self.assertIn(marker, self.calls())
            self.assertFalse(os.path.exists(saved))

    def test_dock_apply_honors_tablet_hide_dock(self):
        plasma_dir = os.path.join(KWICK, "plasma")
        def run_dock(*args):
            e = dict(self.env, KWICK_PLASMA_DIR=plasma_dir)
            p = subprocess.run(["sh", DOCK] + list(args), capture_output=True, env=e, cwd=self.home, timeout=60)
            return p.returncode, p.stdout.decode(), p.stderr.decode()
        code, out, err = run_dock("preamble")
        self.assertEqual(code, 0, err)
        self.assertIn("var KWICK_TABLET_HIDE_DOCK = false;", out)
        self.assertIn("hideDock: false", out)
        self.run_touch("tablet", "on")
        code, out, err = run_dock("preamble")
        self.assertEqual(code, 0, err)
        self.assertIn("var KWICK_TABLET_HIDE_DOCK = true;", out)
        self.assertIn("hideDock: true", out)
        open(self.log, "w").close()
        code, _, err = run_dock("apply")
        self.assertEqual(code, 0, err)
        self.assertIn("hideDock: true", self.calls())
        self.run_touch("homescreen", "off")
        code, out, err = run_dock("preamble")
        self.assertEqual(code, 0, err)
        self.assertIn("var KWICK_TABLET_HIDE_DOCK = false;", out)
        self.assertIn("hideDock: false", out)
        self.run_touch("homescreen", "on")
        self.run_touch("tablet", "off")
        code, out, err = run_dock("preamble")
        self.assertEqual(code, 0, err)
        self.assertIn("var KWICK_TABLET_HIDE_DOCK = false;", out)
        self.assertIn("hideDock: false", out)
        macos = read(os.path.join(plasma_dir, "macos.js"))
        self.assertIn("dockCfg.hideDock === true", macos)
        self.assertIn("KWICK_TABLET_HIDE_DOCK", macos)
        self.assertIn("if (!hideDock)", macos)
        self.assertIn("KWICK_TABLET_HIDE_DOCK", read(os.path.join(plasma_dir, "windows.js")))
        self.assertIn("KWICK_TABLET_HIDE_DOCK", read(os.path.join(plasma_dir, "linux.js")))
        dock_qml = read(os.path.join(PLASMOIDS, "org.kwickos.dock", "contents", "ui", "main.qml"))
        self.assertIn("visible: !Touch.tablet", dock_qml)
        self.assertIn("Layout.preferredWidth: Touch.tablet ? 0 :", dock_qml)
        self.assertIn("Layout.preferredHeight: Touch.tablet ? 0 :", dock_qml)

    def test_tablet_gestures_reported(self):
        plugin = os.path.join(self.home, "kwick_tablet.so")
        open(plugin, "w").close()
        code, out, err = self.run_touch("status", KWICK_TABLET_SO=plugin)
        self.assertEqual(code, 0, err)
        for line in (
            "gesture|tablet|Swipe up and curve left or right from the bottom edge|Switch directly to the previous or next app",
            "gesture|tablet|Swipe up with four fingers anywhere|Home or app switcher",
            "gesture|tablet|Swipe left or right with four fingers anywhere|Previous or next app",
            "gesture|tablet|Pinch with four or five fingers anywhere|Home",
            "gesture|tablet|Swipe down on a card in the app switcher|Return to that app",
        ):
            self.assertIn(line, out)

    def test_borderless_maximized_windows_follows_tablet_and_apps(self):
        saved = os.path.join(self.config, "kwick", "tablet-borderless")
        code, _, err = self.run_touch("tablet", "on")
        self.assertEqual(code, 0, err)
        log = self.calls()
        self.assertIn("kwriteconfig6 --notify --file kwinrc --group Windows --key BorderlessMaximizedWindows true", log)
        self.assertIn("org.kde.KWin /KWin reconfigure", log)
        self.assertEqual(read(saved).strip(), "unset")
        open(self.log, "w").close()
        code, _, err = self.run_touch("apps", "off")
        self.assertEqual(code, 0, err)
        log = self.calls()
        self.assertIn("kwriteconfig6 --notify --file kwinrc --group Windows --key BorderlessMaximizedWindows --delete", log)
        self.assertIn("org.kde.KWin /KWin reconfigure", log)
        self.assertFalse(os.path.exists(saved))
        open(self.log, "w").close()
        code, _, err = self.run_touch("apps", "on", KWICK_TEST_BORDERLESS="false")
        self.assertEqual(code, 0, err)
        log = self.calls()
        self.assertIn("kwriteconfig6 --notify --file kwinrc --group Windows --key BorderlessMaximizedWindows true", log)
        self.assertEqual(read(saved).strip(), "false")
        open(self.log, "w").close()
        code, _, err = self.run_touch("tablet", "off", KWICK_TEST_BORDERLESS="true")
        self.assertEqual(code, 0, err)
        log = self.calls()
        self.assertIn("kwriteconfig6 --notify --file kwinrc --group Windows --key BorderlessMaximizedWindows false", log)
        self.assertIn("org.kde.KWin /KWin reconfigure", log)
        self.assertFalse(os.path.exists(saved))
        open(self.log, "w").close()
        code, _, err = self.run_touch("tablet", "on", KWICK_TEST_BORDERLESS="true")
        self.assertEqual(code, 0, err)
        self.assertNotIn("kwriteconfig6 --notify --file kwinrc --group Windows --key BorderlessMaximizedWindows true", self.calls())
        self.assertEqual(read(saved).strip(), "true")
        open(self.log, "w").close()
        code, _, err = self.run_touch("tablet", "off", KWICK_TEST_BORDERLESS="true")
        self.assertEqual(code, 0, err)
        self.assertIn("kwriteconfig6 --notify --file kwinrc --group Windows --key BorderlessMaximizedWindows true", self.calls())
        self.assertFalse(os.path.exists(saved))

    def test_multi_layout_tablet_top_bar_and_edges(self):
        plasma_dir = os.path.join(KWICK, "plasma")
        plugin = os.path.join(self.home, "kwick_tablet.so")
        open(plugin, "w").close()
        win_js = read(os.path.join(plasma_dir, "windows.js"))
        self.assertIn('top.location = "top"', win_js)
        self.assertIn('"org.kwickos.quicksettings"', win_js)
        self.assertIn('"org.kwickos.notificationcenter"', win_js)
        lin_js = read(os.path.join(plasma_dir, "linux.js"))
        self.assertIn('"org.kwickos.quicksettings"', lin_js)
        self.assertIn('"org.kwickos.notificationcenter"', lin_js)
        for layout in ("windows", "linux"):
            self.stub("kwick-layout", "#!/bin/sh\necho %s\n" % layout)
            open(self.log, "w").close()
            code, _, err = self.run_touch("tablet", "on", KWICK_PLASMA_DIR=plasma_dir, KWICK_TABLET_SO=plugin, KWICK_TEST_TABLET="true")
            self.assertEqual(code, 0, err)
            log = self.calls()
            self.assertIn("var KWICK_TABLET_HIDE_DOCK = true;", log)
            self.assertIn("--group TouchEdges --key Left None", log)
            self.assertIn("--group TouchEdges --key Bottom None", log)

    def test_gnome_and_hyprland_tablet_mode_parity(self):
        self.stub("gsettings", '#!/bin/sh\nprintf "gsettings %s\\n" "$*" >> "$KWICK_TEST_LOG"\ncase "$*" in\n  "list-schemas") echo org.gnome.shell.extensions.dash-to-dock ;;\n  "get org.gnome.mutter auto-maximize") echo false ;;\n  "get org.gnome.shell.extensions.dash-to-dock dock-fixed") echo true ;;\n  "get org.gnome.shell.extensions.dash-to-dock autohide") echo false ;;\nesac\nexit 0\n')
        code, _, err = self.run_touch("tablet", "on", XDG_CURRENT_DESKTOP="GNOME")
        self.assertEqual(code, 0, err)
        log = self.calls()
        self.assertIn("gsettings set org.gnome.desktop.a11y.applications screen-keyboard-enabled true", log)
        self.assertIn("gsettings set org.gnome.mutter auto-maximize true", log)
        self.assertIn("gsettings set org.gnome.shell.extensions.dash-to-dock dock-fixed false", log)
        self.assertIn("gsettings set org.gnome.shell.extensions.dash-to-dock autohide true", log)
        open(self.log, "w").close()
        code, _, err = self.run_touch("tablet", "off", XDG_CURRENT_DESKTOP="GNOME")
        self.assertEqual(code, 0, err)
        log = self.calls()
        self.assertIn("gsettings set org.gnome.mutter auto-maximize false", log)
        self.assertIn("gsettings set org.gnome.shell.extensions.dash-to-dock dock-fixed true", log)
        self.assertIn("gsettings set org.gnome.shell.extensions.dash-to-dock autohide false", log)

        open(self.log, "w").close()
        code, _, err = self.run_touch("tablet", "on", HYPRLAND_INSTANCE_SIGNATURE="x")
        self.assertEqual(code, 0, err)
        conf_text = read(os.path.join(self.config, "hypr", "kwick-touch.conf"))
        self.assertIn("gaps_in = 0", conf_text)
        self.assertIn("border_size = 0", conf_text)
        self.assertIn("pkill -f waybar.*dock\\.jsonc", self.calls())
        hypr_shell = read(os.path.join(ROOT, "usr", "lib", "kwick", "hypr-shell"))
        self.assertIn("tablet_hide_dock", hypr_shell)

    def test_shade_dismiss_state_tracking(self):
        self.stub("kwick-keys", '#!/bin/sh\nprintf "kwick-keys %s\\n" "$*" >> "$KWICK_TEST_LOG"\nexit 0\n')
        self.stub("kwick-apps", '#!/bin/sh\nprintf "kwick-apps %s\\n" "$*" >> "$KWICK_TEST_LOG"\nexit 0\n')
        self.run_touch("do", "notifications")
        shade = read(os.path.join(self.config, "kwick", "shade"))
        self.assertIn("active=notifications", shade)
        self.run_touch("do", "quicksettings")
        shade = read(os.path.join(self.config, "kwick", "shade"))
        self.assertIn("active=quicksettings", shade)
        self.run_touch("do", "home")
        shade = read(os.path.join(self.config, "kwick", "shade"))
        self.assertIn("active=none", shade)


class TouchQml(unittest.TestCase):
    def qml_files(self):
        for base in (KWICK, PLASMOIDS):
            for dirpath, _, names in os.walk(base):
                if os.path.basename(dirpath) == "touch" and dirpath.endswith(os.path.join("qml", "touch")):
                    continue
                for n in names:
                    if n.endswith(".qml"):
                        yield os.path.join(dirpath, n)

    def test_module(self):
        d = os.path.join(KWICK, "qml", "touch")
        with open(os.path.join(d, "qmldir")) as f:
            qmldir = f.read()
        self.assertIn("singleton Touch 1.0 Touch.qml", qmldir)
        self.assertIn("Hold 1.0 Hold.qml", qmldir)
        touch = read(os.path.join(d, "Touch.qml"))
        for needle in ("pragma Singleton", "Kirigami.Settings.tabletMode", '"targets"', '"size"', '"hold"', "FolderListModel"):
            self.assertIn(needle, touch)
        hold = read(os.path.join(d, "Hold.qml"))
        self.assertIn("PointerDevice.TouchScreen", hold)
        self.assertNotIn("PointerDevice.Mouse", hold)

    def test_users_import_the_module(self):
        users = 0
        for path in self.qml_files():
            text = read(path)
            if re.search(r"\bTouch\.(active|hit|pick|grow|gap|knob|target|hold|row)\b", text) or re.search(r"^\s*Hold\s*\{", text, re.M):
                users += 1
                self.assertIn(TOUCH_IMPORT, text, path)
        self.assertGreater(users, 40)

    def test_hold_suppresses_the_click(self):
        for path in self.qml_files():
            text = read(path)
            for m in re.finditer(r"Hold\s*\{\s*id:\s*(\w+)", text):
                self.assertIn(m.group(1) + ".fired", text, path)

    def test_settings_page_has_controls(self):
        page = read(os.path.join(KWICK, "settings", "PageTouch.qml"))
        for key in ('page.set("targets"', 'page.set("size"', 'page.set("hold"', 'page.set("edges"', 'page.set("tap"', 'page.set("homescreen"', "Touch.active"):
            self.assertIn(key, page)

    def test_native_apps_support_tablet_and_phone_widths(self):
        touch = read(os.path.join(KWICK, "qml", "touch", "Touch.qml"))
        self.assertIn("homeInset", touch)
        for rel in (
            os.path.join("settings", "Main.qml"),
            os.path.join("store", "Main.qml"),
            os.path.join("notes", "Main.qml"),
            os.path.join("machine-monitor", "Main.qml"),
            os.path.join("math", "Main.qml"),
            os.path.join("force-quit", "ForceQuit.qml"),
            os.path.join("checksums", "Checksums.qml"),
            os.path.join("whats-using", "WhatsUsing.qml"),
        ):
            text = read(os.path.join(KWICK, rel))
            m = re.search(r"minimumWidth:\s*(\d+)", text)
            self.assertIsNotNone(m, rel)
            self.assertLessEqual(int(m.group(1)), 360, rel)
        self.assertIn("property bool phone:", read(os.path.join(KWICK, "settings", "Main.qml")))
        self.assertIn("property bool stacked:", read(os.path.join(KWICK, "settings", "Cell.qml")))
        self.assertIn("id: mobileTabs", read(os.path.join(KWICK, "store", "Main.qml")))
        self.assertIn("property bool editingMobile:", read(os.path.join(KWICK, "notes", "Main.qml")))
        self.assertIn("Math.min(680,", read(os.path.join(KWICK, "spotlight", "Spotlight.qml")))
        tablet_src = os.path.abspath(os.path.join(ROOT, "..", "..", "src", "kwin-tablet"))
        cpp = read(os.path.join(tablet_src, "tableteffect.cpp"))
        self.assertIn("m_samples", cpp)
        self.assertNotIn("least.width()", cpp)
        self.assertIn("m_visible == 0", cpp)
        self.assertIn("LayerShellV1Window", cpp)
        self.assertIn("kwick-apps-view", cpp)
        self.assertIn("homeBarTracking", cpp)
        self.assertIn("m_reduceMotion", cpp)
        main_qml = read(os.path.join(tablet_src, "qml", "main.qml"))
        card_qml = read(os.path.join(tablet_src, "qml", "AppCard.qml"))
        self.assertIn("topSafe", main_qml)
        self.assertIn("depthScale", main_qml)
        self.assertIn("homeHint", main_qml)
        self.assertIn("dismissProgress", card_qml)
        self.assertIn("pullScale", card_qml)
        for name in ("tableteffect.h", "tableteffect.cpp", os.path.join("qml", "main.qml"), os.path.join("qml", "AppCard.qml")):
            t = read(os.path.join(tablet_src, name))
            self.assertNotRegex(t, r"(?m)^\s*//", name)
            self.assertNotIn("/*", t, name)


class TouchStyle(unittest.TestCase):
    def setUp(self):
        with open(STYLE, encoding="utf-8") as f:
            self.src = f.read()

    def test_pointer_metrics_are_kept(self):
        for name, pointer in (("SwitchWidth", 32), ("SwitchHeight", 18), ("CheckSize", 14), ("RadioSize", 16), ("StepperWidth", 13), ("KnobSize", 20)):
            m = re.search(r"int %s\(\)\s*\{\s*return touchPick\((\d+)," % name, self.src)
            self.assertIsNotNone(m, name)
            self.assertEqual(int(m.group(1)), pointer, name)
        self.assertIn("touchOn() ? touchSize(type, option, size, widget) : size", self.src)
        self.assertIn("const qreal thick = touchOn() ? (pressed ? 12.0 : 10.0) : hover ? 8.0 : 6.0;", self.src)

    def test_reads_the_shared_setting(self):
        for needle in ('"/kwick"', '"/touch"', '"targets"', '"size"', '"hold"', "org.kde.KWin.TabletModeManager", "tabletModeChanged", "QFileSystemWatcher"):
            self.assertIn(needle, self.src)

    def test_places_sidebar_rows_grow_only_in_touch_mode(self):
        self.assertIn("class TouchRows : public QAbstractItemDelegate", self.src)
        self.assertIn("if (touchOn() && !rows && view->itemDelegate())", self.src)
        self.assertIn("view->setItemDelegate(inner);", self.src)
        self.assertEqual(self.src.count("updateSidebarRows(widget);"), 2)

    def test_long_press_only_for_touch(self):
        self.assertIn("QInputDevice::DeviceType::TouchScreen", self.src)
        self.assertIn("QContextMenuEvent::Mouse", self.src)
        self.assertNotIn("DeviceType::Mouse", self.src)


if __name__ == "__main__":
    unittest.main()
