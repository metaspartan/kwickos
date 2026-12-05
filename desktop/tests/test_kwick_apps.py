import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

import rustbin

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "rootfs"))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
SCRIPT = os.path.join(ROOT, "usr", "bin", "kwick-apps")
DOCK = os.path.join(ROOT, "usr", "bin", "kwick-dock")
KEYS = rustbin.find("kwick-keys")
SRC = os.path.join(REPO, "src", "kwick-spotlight")
QML = os.path.join(ROOT, "usr", "share", "kwick", "apps", "Apps.qml")

STUB = """#!/bin/sh
printf '%%s' "$(basename "$0")" >> "$KWICK_TEST_LOG"
for a in "$@"; do printf ' [%%s]' "$a" >> "$KWICK_TEST_LOG"; done
printf '\\n' >> "$KWICK_TEST_LOG"
%s
"""


def read(*parts):
    with open(os.path.join(*parts), encoding="utf-8") as f:
        return f.read()


class Sandbox(unittest.TestCase):
    def setUp(self):
        self.home = tempfile.mkdtemp(prefix="kwick-apps-test-")
        self.bin = os.path.join(self.home, "bin")
        self.config = os.path.join(self.home, "config")
        self.data = os.path.join(self.home, "data")
        self.sysdata = os.path.join(self.home, "share")
        for d in (self.bin, os.path.join(self.config, "kwick"), os.path.join(self.data, "applications"), os.path.join(self.sysdata, "applications")):
            os.makedirs(d)
        self.log = os.path.join(self.home, "log")
        open(self.log, "w").close()
        self.env = {"HOME": self.home, "XDG_CONFIG_HOME": self.config, "XDG_DATA_HOME": self.data, "XDG_DATA_DIRS": self.sysdata,
                    "XDG_STATE_HOME": os.path.join(self.home, "state"), "KWICK_TEST_LOG": self.log,
                    "PATH": self.bin + ":/usr/bin:/bin", "LC_ALL": "C.UTF-8"}

    def tearDown(self):
        shutil.rmtree(self.home, ignore_errors=True)

    def stub(self, name, body=""):
        path = os.path.join(self.bin, name)
        with open(path, "w") as f:
            f.write(STUB % body)
        os.chmod(path, 0o755)

    def run_apps(self, *args):
        p = subprocess.run(["sh", SCRIPT] + list(args), env=self.env, capture_output=True, text=True, timeout=30)
        return p.returncode, p.stdout, p.stderr

    def calls(self):
        with open(self.log) as f:
            return [l for l in f.read().splitlines() if l]

    def app(self, base, name, body=""):
        path = os.path.join(base, name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as f:
            f.write("[Desktop Entry]\nType=Application\nName=%s\nExec=true\n%s" % (name, body))
        return path


class Toggle(Sandbox):
    def test_toggle_show_hide_call_the_running_view(self):
        self.stub("gdbus")
        for args, method in (((), "Toggle"), (("toggle",), "Toggle"), (("show",), "Show"), (("hide",), "Hide"), (("--show",), "Show")):
            open(self.log, "w").close()
            rc, _, err = self.run_apps(*args)
            self.assertEqual(rc, 0, err)
            self.assertEqual(self.calls(), ["gdbus [call] [--session] [--timeout] [5] [--dest] [org.kwickos.Apps] [--object-path] [/Apps] [--method] [org.kwickos.Apps.%s]" % method])

    def test_starts_the_view_when_dbus_fails(self):
        self.stub("gdbus", "exit 1")
        self.stub("kwick-apps-view")
        rc, _, err = self.run_apps("show")
        self.assertEqual(rc, 0, err)
        self.assertEqual(self.calls()[-1], "kwick-apps-view [--show]")

    def test_falls_back_to_the_plasma_launcher(self):
        self.stub("qdbus6")
        rc, _, err = self.run_apps()
        self.assertEqual(rc, 0, err)
        self.assertEqual(self.calls(), ["qdbus6 [org.kde.plasmashell] [/PlasmaShell] [org.kde.PlasmaShell.activateLauncherMenu]"])

    def test_rejects_unknown_commands(self):
        for args in (("bogus",), ("pin",), ("uninstall",), ("pin", "a", "b")):
            self.assertEqual(self.run_apps(*args)[0], 2, args)
        self.assertEqual(self.run_apps("--help")[0], 0)


class Style(Sandbox):
    def layout(self, name):
        with open(os.path.join(self.config, "kwick", "layout"), "w") as f:
            f.write(name + "\n")

    def test_default_follows_layout(self):
        self.assertEqual(self.run_apps("style")[1], "window\n")
        self.layout("linux")
        self.assertEqual(self.run_apps("style")[1], "fullscreen\n")
        self.layout("macos")
        self.assertEqual(self.run_apps("style")[1], "window\n")

    def test_set_and_reset(self):
        path = os.path.join(self.config, "kwick", "apps-style")
        self.assertEqual(self.run_apps("style", "fullscreen")[0], 0)
        self.assertEqual(read(path), "fullscreen\n")
        self.assertEqual(self.run_apps("style")[1], "fullscreen\n")
        self.assertEqual(self.run_apps("style", "window")[0], 0)
        self.assertEqual(read(path), "window\n")
        self.assertEqual(self.run_apps("style", "default")[0], 0)
        self.assertFalse(os.path.exists(path))
        with open(path, "w") as f:
            f.write("bogus\n")
        self.assertEqual(self.run_apps("style")[1], "window\n")

    def test_rejects_bad_styles(self):
        for args in (("style", "drawer"), ("style", "$(touch pwned)"), ("style", "window", "x")):
            self.assertNotEqual(self.run_apps(*args)[0], 0, args)
        self.assertFalse(os.path.exists(os.path.join(self.config, "kwick", "apps-style")))
        self.assertEqual(self.calls(), [])

    def test_view_reads_the_same_file(self):
        view = read(SRC, "apps", "appsview.cpp")
        self.assertIn('readKwick(QStringLiteral("apps-style"))', view)
        self.assertIn('QStringLiteral("window") : QStringLiteral("fullscreen")', view)
        self.assertIn('dir + QStringLiteral("/apps-style")', view)
        self.assertIn("LayerShellQt::Window::LayerTop", view)
        self.assertIn("KeyboardInteractivityOnDemand", view)
        self.assertIn("KWindowEffects::enableBlurBehind(m_view, true", view)

    def test_settings_page(self):
        sys_qml = read(ROOT, "usr", "share", "kwick", "settings", "Sys.qml")
        self.assertIn('run("kwick-apps style " + v', sys_qml)
        self.assertIn('sys.layout === "macos" ? "Apps"', sys_qml)
        dock = read(ROOT, "usr", "share", "kwick", "settings", "PageDock.qml")
        self.assertIn("Sys.setAppsStyle(id)", dock)
        self.assertIn('{ id: "fullscreen", label: "Full Screen" }', dock)


class Pin(Sandbox):
    def setUp(self):
        super().setUp()
        self.stub("qdbus6")
        self.stub("kwick-dock", 'case $1 in list) printf "position=bottom\\npinned=org.kde.dolphin.desktop\\npinned=firefox-esr.desktop\\n" ;; esac')
        with open(os.path.join(self.config, "kwick", "layout"), "w") as f:
            f.write("macos\n")

    def script(self):
        with open(self.log) as f:
            text = f.read()
        at = text.find("qdbus6 [org.kde.plasmashell] [/PlasmaShell] [org.kde.PlasmaShell.evaluateScript]")
        return text[at:] if at >= 0 else ""

    def test_pin_updates_dock_conf_and_live_dock(self):
        rc, _, err = self.run_apps("pin", "org.gimp.GIMP.desktop")
        self.assertEqual(rc, 0, err)
        self.assertIn("kwick-dock [sync] [org.kde.dolphin.desktop,firefox-esr.desktop,org.gimp.GIMP.desktop]", self.calls())
        js = self.script()
        self.assertIn('var id = "applications:org.gimp.GIMP.desktop";', js)
        self.assertIn("var on = true;", js)
        self.assertIn("org.kwickos.dock", js)
        self.assertIn("org.kde.plasma.icontasks", js)

    def test_unpin_removes(self):
        rc, _, err = self.run_apps("unpin", "firefox-esr")
        self.assertEqual(rc, 0, err)
        self.assertIn("kwick-dock [sync] [org.kde.dolphin.desktop]", self.calls())
        self.assertIn("var on = false;", self.script())

    def test_pin_twice_does_not_resync(self):
        self.run_apps("pin", "firefox-esr.desktop")
        self.assertFalse(any(c.startswith("kwick-dock [sync]") for c in self.calls()))

    def test_linux_layout_skips_dock_conf(self):
        with open(os.path.join(self.config, "kwick", "layout"), "w") as f:
            f.write("linux\n")
        self.assertEqual(self.run_apps("pin", "org.gimp.GIMP.desktop")[0], 0)
        self.assertFalse(any(c.startswith("kwick-dock") for c in self.calls()))
        self.assertIn("var on = true;", self.script())

    def test_rejects_ids_that_could_inject_script(self):
        for bad in ('a";panels().forEach(x=>x.remove());"', "a b.desktop", "x/.desktop", ".desktop", "$(touch pwned)"):
            rc, _, _ = self.run_apps("pin", bad)
            self.assertNotEqual(rc, 0, bad)
        self.assertEqual(self.calls(), [])
        self.assertFalse(os.path.exists(os.path.join(self.home, "pwned")))


class Uninstall(Sandbox):
    def setUp(self):
        super().setUp()
        self.stub("kwick-store")

    def test_flatpak_goes_to_its_store_page(self):
        path = self.app(os.path.join(self.data, "flatpak", "exports", "share", "applications"), "org.gimp.GIMP.desktop")
        rc, _, err = self.run_apps("uninstall", path)
        self.assertEqual(rc, 0, err)
        self.assertEqual(self.calls(), ["kwick-store [app] [flathub:org.gimp.GIMP]"])

    def test_flatpak_found_by_id(self):
        self.app(os.path.join(self.data, "flatpak", "exports", "share", "applications"), "org.gimp.GIMP.desktop")
        self.assertEqual(self.run_apps("uninstall", "org.gimp.GIMP")[0], 0)
        self.assertEqual(self.calls(), ["kwick-store [app] [flathub:org.gimp.GIMP]"])

    def test_debian_package_goes_to_its_store_page(self):
        path = self.app(os.path.join(self.sysdata, "applications"), "org.kde.kate.desktop")
        self.stub("dpkg-query", 'printf "kate: %s\\n" "$2"')
        rc, _, err = self.run_apps("uninstall", "org.kde.kate.desktop")
        self.assertEqual(rc, 0, err)
        self.assertEqual(self.calls(), ["dpkg-query [-S] [%s]" % path, "kwick-store [app] [apt:kate]"])

    def test_nix_and_unowned_apps_open_installed(self):
        nix = self.app(os.path.join(self.home, ".nix-profile", "share", "applications"), "hello.desktop")
        self.stub("dpkg-query", "exit 1")
        self.assertEqual(self.run_apps("uninstall", nix)[0], 0)
        self.assertEqual(self.calls(), ["kwick-store [installed]"])
        open(self.log, "w").close()
        mine = self.app(os.path.join(self.data, "applications"), "mine.desktop")
        self.assertEqual(self.run_apps("uninstall", mine)[0], 0)
        self.assertEqual(self.calls()[-1], "kwick-store [installed]")

    def test_unknown_app_fails(self):
        rc, _, err = self.run_apps("uninstall", "nope.desktop")
        self.assertNotEqual(rc, 0)
        self.assertIn("no app", err)
        self.assertEqual(self.calls(), [])


class DockMigration(Sandbox):
    def dock(self, *args):
        env = dict(self.env, KWICK_APPS_DESKTOP=os.path.join(ROOT, "usr", "share", "applications", "kwick-apps.desktop"))
        p = subprocess.run(["sh", DOCK] + list(args), env=env, capture_output=True, text=True, timeout=30)
        return p.returncode, p.stdout

    def pinned(self):
        return [l[7:] for l in self.dock("list")[1].splitlines() if l.startswith("pinned=")]

    def test_new_dock_has_apps_next_to_files(self):
        self.assertEqual(self.pinned()[:2], ["org.kde.dolphin.desktop", "kwick-apps.desktop"])

    def test_existing_dock_gets_apps_once(self):
        conf = os.path.join(self.config, "kwick", "dock.conf")
        with open(conf, "w") as f:
            f.write("position=bottom\npinned=org.kde.dolphin.desktop,firefox-esr.desktop\n")
        self.assertEqual(self.pinned(), ["org.kde.dolphin.desktop", "kwick-apps.desktop", "firefox-esr.desktop"])
        self.assertEqual(self.dock("sync", "org.kde.dolphin.desktop,firefox-esr.desktop")[0], 0)
        self.assertEqual(self.pinned(), ["org.kde.dolphin.desktop", "firefox-esr.desktop"])

    def test_existing_dock_without_files(self):
        conf = os.path.join(self.config, "kwick", "dock.conf")
        with open(conf, "w") as f:
            f.write("pinned=firefox-esr.desktop\n")
        self.assertEqual(self.pinned(), ["kwick-apps.desktop", "firefox-esr.desktop"])
        with open(conf, "w") as f:
            f.write("pinned=\n")
        self.assertEqual(self.pinned(), ["kwick-apps.desktop"])


class Wiring(unittest.TestCase):
    def keys(self, layout):
        env = dict(os.environ, HOME=tempfile.mkdtemp(prefix="kwick-apps-keys-"), XDG_DATA_DIRS=os.path.join(ROOT, "usr", "share"),
                   KWICK_KEYS_DATA=os.path.join(ROOT, "usr", "share", "kwick", "keys"), PATH=os.path.dirname(sys.executable))
        env["XDG_CONFIG_HOME"] = os.path.join(env["HOME"], "config")
        env["XDG_DATA_HOME"] = os.path.join(env["HOME"], "data")
        p = subprocess.run([KEYS, "list", "--json", "--no-conflicts", "--session", "kde", "--layout", layout],
                           env=env, capture_output=True, text=True, timeout=60)
        self.assertEqual(p.returncode, 0, p.stderr)
        return {a["id"]: a for a in json.loads(p.stdout)["actions"]}

    @unittest.skipUnless(KEYS, rustbin.missing("kwick-keys"))
    def test_shortcuts(self):
        self.assertEqual(self.keys("macos")["apps"]["chords"], ["F4"])
        self.assertEqual(self.keys("linux")["apps"]["chords"], ["Meta+A"])
        self.assertNotIn("apps", self.keys("windows"))
        raw = [a for a in json.loads(read(ROOT, "usr", "share", "kwick", "keys", "defaults.json"))["actions"] if a["id"] == "apps"][0]
        self.assertEqual(raw["kde"], {"component": "kwick-apps", "action": "toggle", "friendly": "Apps"})
        view = read(SRC, "apps", "appsview.cpp")
        self.assertIn("KGlobalAccel::self()->setShortcut(m_action", view)
        self.assertIn('setObjectName(QStringLiteral("toggle"))', view)
        self.assertIn("QKeySequence(Qt::Key_F4)", view)
        self.assertIn("QKeySequence(Qt::META | Qt::Key_A)", view)
        self.assertEqual(raw["keys"], {"macos": ["F4"], "linux": ["Meta+A"]})
        self.assertIn('"/kwick/keys.json"', view)
        self.assertIn("KF6::GlobalAccel", read(SRC, "CMakeLists.txt"))
        self.assertEqual(raw["command"], "kwick-apps")

    def test_dock_icon_uses_dbus(self):
        dock = read(ROOT, "usr", "share", "plasma", "plasmoids", "org.kwickos.dock", "contents", "ui", "main.qml")
        self.assertIn('endsWith("kwick-apps.desktop")', dock)
        self.assertIn("gdbus call --session --dest org.kwickos.Apps --object-path /Apps --method org.kwickos.Apps.Toggle || kwick-apps", dock)
        script = read(SCRIPT)
        self.assertLess(script.index('toggle|--toggle) view Toggle'), script.index("uninstall)\n"))

    def test_desktop_entries(self):
        d = read(ROOT, "usr", "share", "applications", "kwick-apps.desktop")
        self.assertIn("\nExec=kwick-apps\n", d)
        self.assertIn("\nIcon=kwick-apps\n", d)
        self.assertIn("\nStartupNotify=false\n", d)
        self.assertTrue(os.path.isfile(os.path.join(ROOT, "usr", "share", "icons", "hicolor", "scalable", "apps", "kwick-apps.svg")))
        svc = read(ROOT, "usr", "share", "dbus-1", "services", "org.kwickos.Apps.service")
        self.assertIn("Name=org.kwickos.Apps\n", svc)
        self.assertIn("Exec=/usr/bin/kwick-apps-view --daemon\n", svc)
        auto = read(ROOT, "etc", "xdg", "autostart", "kwick-apps.desktop")
        self.assertIn("Exec=kwick-apps-view --daemon\n", auto)
        self.assertIn("OnlyShowIn=KDE;\n", auto)

    def test_layouts(self):
        mac = read(ROOT, "usr", "share", "kwick", "plasma", "macos.js")
        pinned = re.search(r'pinned: "([^"]+)"', mac).group(1).split(",")
        self.assertEqual(pinned[:2], ["org.kde.dolphin.desktop", "kwick-apps.desktop"])
        self.assertIn('default_pinned="%s"' % ",".join(pinned), read(DOCK))
        lnf = os.path.join(ROOT, "usr", "share", "plasma", "look-and-feel")
        self.assertIn('pinned: "%s"' % ",".join(pinned), read(lnf, "org.kwickos.macos", "contents", "layouts", "org.kde.plasma.desktop-layout.js"))
        self.assertEqual(read(ROOT, "usr", "share", "kwick", "plasma", "linux.js"), read(lnf, "org.kwickos.linux", "contents", "layouts", "org.kde.plasma.desktop-layout.js"))
        linux = read(ROOT, "usr", "share", "kwick", "plasma", "linux.js")
        self.assertIn('"org.kde.plasma.icon"', linux)
        self.assertIn("file:///usr/share/applications/kwick-apps.desktop", linux)
        self.assertNotIn("kwick-apps", read(ROOT, "usr", "share", "kwick", "plasma", "windows.js"))

    def test_view_speaks_the_same_dbus_interface(self):
        h = read(SRC, "apps", "appsview.h")
        self.assertIn('Q_CLASSINFO("D-Bus Interface", "org.kwickos.Apps")', h)
        for m in ("Toggle", "Show", "Hide"):
            self.assertIn("Q_SCRIPTABLE void %s();" % m, h)
        main = read(SRC, "apps", "main.cpp")
        self.assertIn('QStringLiteral("org.kwickos.Apps")', main)
        self.assertIn('QStringLiteral("/Apps")', main)
        cm = read(SRC, "CMakeLists.txt")
        self.assertIn("add_executable(kwick-apps-view apps/main.cpp apps/appsview.cpp apps/appindex.cpp)", cm)
        self.assertIn("install(TARGETS kwick-apps-view", cm)
        self.assertIn('"/usr/share/kwick/apps/Apps.qml"', read(SRC, "apps", "appsview.cpp"))

    def test_index_covers_flatpak_and_nix(self):
        idx = read(SRC, "apps", "appindex.cpp")
        for d in ("/.nix-profile/share/applications", "/nix/profile/share/applications", "/nix/var/nix/profiles/default/share/applications",
                  "/flatpak/exports/share/applications", "/var/lib/flatpak/exports/share/applications"):
            self.assertIn(d, idx)
        self.assertIn("KApplicationTrader::query", idx)
        self.assertIn("KSycoca::databaseChanged", read(SRC, "apps", "appsview.cpp"))
        for g in ("All", "Creativity", "Productivity", "Utilities", "Games", "Development", "Internet", "System"):
            self.assertIn('QStringLiteral("%s")' % g, idx)

    def test_xdg_override_masking_and_debounce(self):
        idx = read(SRC, "apps", "appindex.cpp")
        self.assertIn("#include <KDesktopFile>", idx)
        self.assertIn('df.hasGroup(QStringLiteral("Desktop Entry"))', idx)
        self.assertIn('df.desktopGroup().readEntry("Hidden", false)', idx)
        self.assertLess(idx.rindex("seen.insert(id);"), idx.index("if (!isVisibleDesktop(df, s))"))
        self.assertIn("AppIndex::sourceDirs(", idx)
        view = read(SRC, "apps", "appsview.cpp")
        self.assertIn("m_configTimer.setInterval(50);", view)
        self.assertIn("if (stamp == m_lookStamp)", view)
        spot = read(SRC, "spotlight.cpp")
        self.assertIn("m_fileTimer.setInterval(50);", spot)
        self.assertIn("if (stamp == m_filesStamp)", spot)

    def test_view_behaviour(self):
        q = read(QML)
        for needle in ("apps.reduceMotion", "Qt.Key_Escape", "Qt.Key_Return", "Qt.Key_PageDown", "Qt.Key_Tab", "onPressAndHold",
                       "SnapOneItem", "onWheel", "TapHandler", "apps.finishHide()", "Keep in Dock", "Show in Files", "Uninstall",
                       "apps.setPinned", "apps.reveal", "apps.uninstall", "apps.wallpaper", "Touch.hit", 'apps.style === "window"',
                       "apps.setPanel(", "clip: root.windowed", "enabled: !root.windowed",
                       "apps.homeMode", "id: dotsPill", "id: scrubBadge", "maxSlots"):
            self.assertIn(needle, q)
        self.assertNotIn("id: homeTray", q)
        a11y = read(SRC, "apps", "appsview.cpp")
        self.assertIn('QStringLiteral("a11y")', a11y)
        self.assertIn('"AnimationDurationFactor"', a11y)
        self.assertIn("LayerShellQt::Window::LayerBottom", a11y)
        self.assertIn("tabletModeChanged", a11y)
        self.assertIn("void AppsView::Home()", a11y)

    def test_homescreen_folders_and_layout(self):
        h = read(SRC, "apps", "appsview.h")
        cpp = read(SRC, "apps", "appsview.cpp")
        q = read(QML)
        for decl in (
            "struct HomeItem",
            "Q_PROPERTY(QVariantList folders READ folders NOTIFY foldersChanged)",
            "Q_PROPERTY(bool homeLayoutActive READ homeLayoutActive NOTIFY itemsChanged)",
            "Q_INVOKABLE void moveItem(const QString &id, int delta);",
            "Q_INVOKABLE void moveItemTo(const QString &id, int toIndex);",
            "Q_INVOKABLE QString createFolder(const QString &name, const QString &firstAppId);",
            "Q_INVOKABLE QString createFolderWith(const QString &name, const QString &firstAppId, const QString &secondAppId);",
            "Q_INVOKABLE void addToFolder(const QString &appId, const QString &folderId);",
            "Q_INVOKABLE void removeFromFolder(const QString &appId, const QString &folderId);",
            "Q_INVOKABLE void moveInFolder(const QString &folderId, const QString &appId, int delta);",
            "Q_INVOKABLE void renameFolder(const QString &folderId, const QString &name);",
            "Q_INVOKABLE void dissolveFolder(const QString &folderId);",
        ):
            self.assertIn(decl, h)
        for impl in (
            '"/kwick/homescreen.json"',
            'dir + QStringLiteral("/homescreen.json")',
            "void AppsView::loadHomeLayout()",
            "void AppsView::saveHomeLayout()",
            "void AppsView::reconcileHomeLayout()",
            "void AppsView::moveItem(",
            "void AppsView::moveItemTo(",
            "QString AppsView::createFolder(",
            "QString AppsView::createFolderWith(",
            "void AppsView::addToFolder(",
            "void AppsView::removeFromFolder(",
            "void AppsView::moveInFolder(",
            "void AppsView::renameFolder(",
            "void AppsView::dissolveFolder(",
            "QSaveFile file(path);",
            "m_entryIndex.constFind(id)",
            'QStringLiteral("previewIcons")',
        ):
            self.assertIn(impl, cpp)
        for ui in (
            "id: heroHeader",
            "id: heroClockTimer",
            "interval: 30000",
            "id: folderTile",
            "id: folderOverlay",
            "id: folderTitleInput",
            "id: folderPicker",
            "id: alphaRail",
            "id: alphaBubble",
            "pages >= 5",
            "property bool editMode: false",
            "id: donePill",
            "id: dragGhost",
            "id: mergeRing",
            "id: insertBar",
            "id: wiggleAnim",
            "Edit Home Screen",
            "focus: !root.home",
            "stage.forceActiveFocus()",
            "function stageKey(",
            "Move Left",
            "Move Right",
            "New Folder",
            "Add to Folder",
            "Remove from Folder",
            "Rename Folder",
            "Ungroup Folder",
            "apps.moveItem(",
            "apps.moveItemTo(",
            "apps.createFolder(",
            "apps.createFolderWith(",
            "apps.addToFolder(",
            "apps.removeFromFolder(",
            "apps.moveInFolder(",
            "apps.renameFolder(",
            "apps.dissolveFolder(",
            "jumpToAlpha(",
            "pageStart(",
            "pageForItem(",
        ):
            self.assertIn(ui, q)

    def test_mobile_status_bar_appname(self):
        appname = read(ROOT, "usr", "share", "plasma", "plasmoids", "org.kwickos.appname", "contents", "ui", "main.qml")
        for needle in (
            "Screen.width > 0 && Screen.width < 600",
            "Touch.tablet && (phoneScreen || !hasWindow)",
            "PlasmaCore.Types.HiddenStatus",
            "visible: !root.hiddenInMobile",
        ):
            self.assertIn(needle, appname)

    def test_script_is_posix_sh(self):
        self.assertTrue(read(SCRIPT).startswith("#!/bin/sh\n"))
        if shutil.which("dash"):
            self.assertEqual(subprocess.run(["dash", "-n", SCRIPT]).returncode, 0)

    def test_no_comments_in_new_sources(self):
        for path in (os.path.join(SRC, "apps", n) for n in ("appindex.cpp", "appindex.h", "appsview.cpp", "appsview.h", "main.cpp")):
            text = read(path)
            self.assertNotRegex(text, r"(?m)^\s*//", path)
            self.assertNotIn("/*", text, path)
        self.assertNotRegex(read(QML), r"(?m)^\s*//")
        appname = read(ROOT, "usr", "share", "plasma", "plasmoids", "org.kwickos.appname", "contents", "ui", "main.qml")
        self.assertNotRegex(appname, r"(?m)^\s*//")
        self.assertNotIn("/*", appname)
        self.assertNotRegex(read(SCRIPT), r"(?m)^\s*#(?!!/bin/sh)")


if __name__ == "__main__":
    unittest.main()
