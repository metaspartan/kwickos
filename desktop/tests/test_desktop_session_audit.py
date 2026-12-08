import configparser
import os
import re
import shutil
import stat
import subprocess
import tempfile
import unittest

REPO = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
ROOT = os.path.join(REPO, "desktop", "rootfs")


def read_text(rel):
    with open(os.path.join(REPO, rel), encoding="utf-8") as f:
        return f.read()


class LiveIsoAndSecretsAuditTest(unittest.TestCase):
    def test_live_iso_kwallet_pam_and_autostart_masks(self):
        df = read_text("desktop/Dockerfile")
        self.assertIn("install -m 644 /usr/share/kwick/kwalletrc /etc/xdg/kwalletrc", df)
        self.assertNotIn("printf '[Wallet]\\nEnabled=false\\nFirst Use=false\\n' > /etc/xdg/kwalletrc", df)

        pkgs = read_text("desktop/packages.list")
        self.assertNotIn("libpam-kwallet5", pkgs)

        dbus_svc = os.path.join(ROOT, "usr", "share", "dbus-1", "services", "org.kwickos.kwallet-secrets.service")
        self.assertFalse(os.path.exists(dbus_svc))

        for name in ("pam_kwallet_init.desktop", "org.gnome.Evolution-alarm-notify.desktop"):
            p = os.path.join(ROOT, "etc", "xdg", "kwick-kde", "autostart", name)
            self.assertTrue(os.path.isfile(p), name)
            with open(p, encoding="utf-8") as f:
                body = f.read()
            self.assertIn("[Desktop Entry]", body)
            self.assertIn("Hidden=true", body)

    def test_kwick_browser_passive_lookup_avoids_unlock_and_activation(self):
        src = read_text("src/rust/kwick-browser/src/passwords.rs")
        self.assertNotIn("--unlock", src)
        self.assertIn("org.freedesktop.secrets", src)
        self.assertIn("NameHasOwner", src)
        self.assertIn("secrets_active", src)

    def test_plasma_layouts_hide_stock_nm_and_bluetooth_tray_items(self):
        for layout in ("macos", "linux", "windows"):
            base = read_text(f"desktop/rootfs/usr/share/kwick/plasma/{layout}.js")
            lnf = read_text(f"desktop/rootfs/usr/share/plasma/look-and-feel/org.kwickos.{layout}/contents/layouts/org.kde.plasma.desktop-layout.js")
            self.assertEqual(base, lnf, layout)
            self.assertIn("org.kde.plasma.networkmanagement", base, layout)
            self.assertIn("org.kde.plasma.bluetooth", base, layout)
            self.assertIn("hiddenItems", base, layout)
            self.assertIn("extraItems", base, layout)

    def test_kdeglobals_preview_max_size_is_reasonable(self):
        cfg = configparser.ConfigParser(interpolation=None)
        cfg.optionxform = str
        cfg.read(os.path.join(ROOT, "etc", "xdg", "kdeglobals"), encoding="utf-8")
        max_sz = int(cfg.get("PreviewSettings", "MaximumSize"))
        self.assertGreater(max_sz, 0)
        self.assertLessEqual(max_sz, 104857600)

    def test_installer_live_pins_to_kwickos_dock(self):
        text = read_text("desktop/rootfs/usr/lib/kwick/installer-live")
        self.assertIn('w.type !== "org.kwickos.dock"', text)

    def test_procedural_wallpaper_config_respects_static_fallback(self):
        text = read_text("desktop/rootfs/usr/share/plasma/wallpapers/org.kwickos.procedural/contents/ui/config.qml")
        self.assertIn("/kwick/performance", text)
        self.assertIn("staticFallback: root.software || root.efficient", text)
        self.assertIn("!root.staticFallback && root.cfg_Animate", text)

    def test_spotlight_and_apps_defer_view_creation_when_efficient(self):
        apps = read_text("src/kwick-spotlight/apps/appsview.cpp")
        self.assertIn("m_efficient || lowRam", apps)
        spot = read_text("src/kwick-spotlight/spotlight.cpp")
        self.assertIn("!m_lowRam && !m_efficient", spot)


class NativeQmlAuditTest(unittest.TestCase):
    def test_mobile_frame_gating_and_restore(self):
        desktop_apps = (
            "desktop/rootfs/usr/share/kwick/editor/Main.qml",
            "desktop/rootfs/usr/share/kwick/settings/Main.qml",
            "desktop/rootfs/usr/share/kwick/settings/UpdateApp.qml",
            "desktop/rootfs/usr/share/kwick/store/Main.qml",
            "desktop/rootfs/usr/share/kwick/notes/Main.qml",
            "desktop/rootfs/usr/share/kwick/math/Main.qml",
            "desktop/rootfs/usr/share/kwick/machine-monitor/Main.qml",
        )
        for rel in desktop_apps:
            src = read_text(rel)
            self.assertIn("readonly property bool mobileFrame: Touch.tablet", src, rel)
            self.assertNotIn("Touch.tablet || availW <= 680", src, rel)
            self.assertIn("showNormal()", src, rel)

        for rel in (
            "desktop/rootfs/usr/share/kwick/phone/Main.qml",
            "desktop/rootfs/usr/share/kwick/messages/Main.qml",
        ):
            src = read_text(rel)
            self.assertIn("Screen.desktopAvailableHeight > Screen.desktopAvailableWidth", src, rel)
            self.assertIn("showNormal()", src, rel)
            self.assertIn("Qt.FramelessWindowHint", src, rel)

    def test_messages_and_phone_fixes(self):
        msg = read_text("desktop/rootfs/usr/share/kwick/messages/Main.qml")
        idx = msg.index("id: msgTxt")
        block = msg[idx:idx + 350]
        self.assertNotIn("anchors.fill: parent", block)
        self.assertIn("function safeDecode(", msg)
        self.assertNotIn("const num = decodeURIComponent(", msg)
        send_idx = msg.index("function sendMessage(")
        send_block = msg[send_idx:send_idx + 450]
        self.assertLess(send_block.index("if (code === 0)"), send_block.index('draftMessageText = ""'))

        phone = read_text("desktop/rootfs/usr/share/kwick/phone/Main.qml")
        self.assertIn("function safeDecode(", phone)
        self.assertIn("wpctl", phone)
        self.assertIn("@DEFAULT_AUDIO_SOURCE@", phone)
        self.assertIn("onMuteToggled:", phone)

        overlay = read_text("desktop/rootfs/usr/share/kwick/phone/ActiveCallOverlay.qml")
        self.assertIn("signal muteToggled(bool muted)", overlay)
        self.assertIn("signal speakerToggled(bool enabled)", overlay)
        self.assertIn("signal holdToggled(bool held)", overlay)

    def test_spotlight_and_plasmoids_guards(self):
        spot = read_text("desktop/rootfs/usr/share/kwick/spotlight/Spotlight.qml")
        self.assertIn("activeMode", spot)
        self.assertNotIn("root.modes.find(m => m.name === spotlight.mode).icon", spot)
        self.assertNotIn("root.modes.find(m => m.name === spotlight.mode).label", spot)

        dock = read_text("desktop/rootfs/usr/share/plasma/plasmoids/org.kwickos.dock/contents/ui/main.qml")
        self.assertIn("if (root.menuTask) root.activate(root.menuTask)", dock)
        self.assertIn("if (root.menuTask) tasksModel.requestClose(", dock)
        self.assertIn("id: perfDir", dock)
        self.assertIn("running: !root.efficient && pace > 0", dock)

        start = read_text("desktop/rootfs/usr/share/plasma/plasmoids/org.kwickos.start/contents/ui/StartPanel.qml")
        self.assertIn("width: Math.min(area.width, cols * 96 + pad * 2)", start)
        self.assertIn("Math.max(3, Math.min(6,", start)

        appname = read_text("desktop/rootfs/usr/share/plasma/plasmoids/org.kwickos.appname/contents/ui/main.qml")
        self.assertIn("if (root.activeIndex && root.activeIndex.valid) tasksModel.requestToggleMinimized(root.activeIndex)", appname)
        self.assertIn("if (root.activeIndex && root.activeIndex.valid) tasksModel.requestClose(root.activeIndex)", appname)


@unittest.skipUnless(os.name == "posix" and shutil.which("sh") and shutil.which("kwriteconfig6"), "needs posix shell and kwriteconfig6")
class BehavioralSessionAuditTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="kwick-audit-")
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)
        self.home = os.path.join(self.tmp, "home")
        self.cfg = os.path.join(self.home, ".config")
        self.data = os.path.join(self.home, ".local", "share")
        self.state = os.path.join(self.home, ".local", "state")
        self.bin = os.path.join(self.tmp, "bin")
        os.makedirs(self.cfg, exist_ok=True)
        os.makedirs(self.data, exist_ok=True)
        os.makedirs(self.state, exist_ok=True)
        os.makedirs(self.bin, exist_ok=True)
        for name in (
            "qdbus6",
            "dbus-send",
            "gsettings",
            "plasma-apply-colorscheme",
            "plasma-apply-desktoptheme",
            "balooctl6",
            "kwick-keys",
            "kwick-dock",
            "kwick-touch",
        ):
            p = os.path.join(self.bin, name)
            with open(p, "w", encoding="utf-8") as f:
                f.write("#!/bin/sh\nexit 0\n")
            os.chmod(p, 0o755)
        self.env = dict(os.environ)
        self.env.update({
            "HOME": self.home,
            "XDG_CONFIG_HOME": self.cfg,
            "XDG_DATA_HOME": self.data,
            "XDG_STATE_HOME": self.state,
            "XDG_CURRENT_DESKTOP": "KDE",
            "PATH": self.bin + ":" + os.path.join(ROOT, "usr", "bin") + ":" + os.environ.get("PATH", ""),
        })

    def test_kwick_editor_decodes_file_uris_under_dash_and_awk(self):
        editor = os.path.join(ROOT, "usr", "bin", "kwick-editor")
        stub_app = os.path.join(self.bin, "fake-editor-app")
        with open(stub_app, "w", encoding="utf-8") as f:
            f.write("#!/bin/sh\nprintf '%s\\n' \"$@\"\n")
        os.chmod(stub_app, 0o755)

        env = dict(self.env, KWICK_SETTINGS_APP=stub_app)
        sh_bin = shutil.which("dash") or "/bin/sh"
        r = subprocess.run(
            [sh_bin, editor, "file:///tmp/my%20file%20%281%29.txt", "file:///tmp/a%5Cb%20c.txt"],
            env=env,
            capture_output=True,
            text=True,
            timeout=15,
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("open:/tmp/my file (1).txt\t/tmp/a\\b c.txt", r.stdout)

        nopy_bin = os.path.join(self.tmp, "nopy")
        os.makedirs(nopy_bin, exist_ok=True)
        for cmd in ("awk", "realpath"):
            src = shutil.which(cmd)
            if src:
                os.symlink(src, os.path.join(nopy_bin, cmd))
        env_nopy = dict(env, PATH=nopy_bin)
        r2 = subprocess.run(
            [sh_bin, editor, "file:///tmp/my%20file%20%281%29.txt", "file:///tmp/a%5Cb%20c.txt"],
            env=env_nopy,
            capture_output=True,
            text=True,
            timeout=15,
        )
        self.assertEqual(r2.returncode, 0, r2.stderr)
        self.assertIn("open:/tmp/my file (1).txt\t/tmp/a\\b c.txt", r2.stdout)

    def test_session_init_one_shot_upgrade_migration(self):
        with open(os.path.join(self.cfg, "kwalletrc"), "w", encoding="utf-8") as f:
            f.write("[Wallet]\nEnabled=true\n\n[org.freedesktop.secrets]\napiEnabled=true\n")
        with open(os.path.join(self.cfg, "kwinrc"), "w", encoding="utf-8") as f:
            f.write("[Round-Corners]\nMarkWindowsTranslucent=true\n\n[Plugins]\nsquashEnabled=true\n")
        os.makedirs(os.path.join(self.cfg, "kwick"), exist_ok=True)
        with open(os.path.join(self.cfg, "kwick", "kde.applied"), "w", encoding="utf-8") as f:
            f.write("macos dark orange\n")
        with open(os.path.join(self.cfg, "kwick", "accent"), "w", encoding="utf-8") as f:
            f.write("orange\n")

        stub_fx = os.path.join(self.bin, "kwick-effects")
        with open(stub_fx, "w", encoding="utf-8") as f:
            f.write("#!/bin/sh\nexit 0\n")
        os.chmod(stub_fx, 0o755)
        stub_lay = os.path.join(self.bin, "kwick-layout")
        with open(stub_lay, "w", encoding="utf-8") as f:
            f.write("#!/bin/sh\necho orange\n")
        os.chmod(stub_lay, 0o755)

        sinit = os.path.join(ROOT, "usr", "lib", "kwick", "session-init")
        r = subprocess.run(["sh", sinit, "kde"], env=self.env, capture_output=True, text=True, timeout=20)
        self.assertEqual(r.returncode, 0, r.stderr)

        stamp = os.path.join(self.state, "kwick", "migrated-0721")
        self.assertTrue(os.path.exists(stamp))

        kw = configparser.ConfigParser(interpolation=None)
        kw.optionxform = str
        kw.read(os.path.join(self.cfg, "kwalletrc"), encoding="utf-8")
        self.assertEqual(kw.get("Wallet", "Enabled"), "false")
        self.assertEqual(kw.get("org.freedesktop.secrets", "apiEnabled"), "false")

        kwin = configparser.ConfigParser(interpolation=None)
        kwin.optionxform = str
        kwin.read(os.path.join(self.cfg, "kwinrc"), encoding="utf-8")
        self.assertEqual(kwin.get("Round-Corners", "MarkWindowsTranslucent"), "false")
        self.assertEqual(kwin.get("Plugins", "squashEnabled"), "false")

        with open(os.path.join(self.cfg, "kwalletrc"), "w", encoding="utf-8") as f:
            f.write("[Wallet]\nEnabled=true\n")
        r2 = subprocess.run(["sh", sinit, "kde"], env=self.env, capture_output=True, text=True, timeout=20)
        self.assertEqual(r2.returncode, 0, r2.stderr)
        kw2 = configparser.ConfigParser(interpolation=None)
        kw2.optionxform = str
        kw2.read(os.path.join(self.cfg, "kwalletrc"), encoding="utf-8")
        self.assertEqual(kw2.get("Wallet", "Enabled"), "true")

        os.remove(stamp)
        os.makedirs(os.path.join(self.data, "kwalletd"), exist_ok=True)
        with open(os.path.join(self.data, "kwalletd", "kdewallet.kwl"), "wb") as f:
            f.write(b"wallet")
        r3 = subprocess.run(["sh", sinit, "kde"], env=self.env, capture_output=True, text=True, timeout=20)
        self.assertEqual(r3.returncode, 0, r3.stderr)
        kw3 = configparser.ConfigParser(interpolation=None)
        kw3.optionxform = str
        kw3.read(os.path.join(self.cfg, "kwalletrc"), encoding="utf-8")
        self.assertEqual(kw3.get("Wallet", "Enabled"), "true")

    def test_effects_login_preserves_renderer_efficient_and_layout_keeps_big_icons(self):
        fake_hw = os.path.join(self.bin, "fake-hwtier")
        gpu_file = os.path.join(self.tmp, "gpu.txt")
        with open(gpu_file, "w", encoding="utf-8") as f:
            f.write("virtio_gpu 1af4:1050\n")
        with open(fake_hw, "w", encoding="utf-8") as f:
            f.write(
                "#!/bin/sh\n"
                "gpu=$(cat '" + gpu_file + "')\n"
                "printf '[General]\\ntier=standard\\nreasons=\\ncpu=Test\\nthreads=4\\ncpu_mhz=3000\\nram_mb=8192\\ngpu=%s\\nrender=unknown\\n' \"$gpu\"\n"
            )
        os.chmod(fake_hw, 0o755)

        kwick_cfg = os.path.join(self.cfg, "kwick")
        os.makedirs(kwick_cfg, exist_ok=True)
        with open(os.path.join(kwick_cfg, "hwtier"), "w", encoding="utf-8") as f:
            f.write(
                "[General]\n"
                "tier=efficient\n"
                "reasons=renderer\n"
                "cpu=Test\n"
                "threads=4\n"
                "cpu_mhz=3000\n"
                "ram_mb=8192\n"
                "gpu=virtio_gpu 1af4:1050\n"
                "render=software\n"
                "renderer=llvmpipe\n"
            )

        env = dict(self.env, KWICK_HWTIER_BIN=fake_hw)
        fx = os.path.join(ROOT, "usr", "bin", "kwick-effects")
        r = subprocess.run(["sh", fx, "login"], env=env, capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr)

        with open(os.path.join(kwick_cfg, "hwtier"), encoding="utf-8") as f:
            hw_after = f.read()
        self.assertIn("tier=efficient", hw_after)
        self.assertIn("render=software", hw_after)
        self.assertIn("renderer", hw_after)

        with open(os.path.join(kwick_cfg, "performance"), encoding="utf-8") as f:
            perf_after = f.read()
        self.assertIn("efficient=true", perf_after)

        klaunch = configparser.ConfigParser(interpolation=None)
        klaunch.optionxform = str
        klaunch.read(os.path.join(self.cfg, "klaunchrc"), encoding="utf-8")
        self.assertEqual(klaunch.get("BusyCursorSettings", "Bouncing"), "false")

        for key in ("startupfeedbackEnabled", "morphingpopupsEnabled"):
            val = subprocess.check_output(
                ["kreadconfig6", "--file", "kwinrc", "--group", "Plugins", "--key", key, "--default", "true"],
                env=env,
                text=True,
            ).strip()
            self.assertEqual(val, "false", key)

        lay = os.path.join(ROOT, "usr", "bin", "kwick-layout")
        for target, want_theme in (("macos", "KwickCupertino"), ("windows", "KwickRedmond")):
            r_lay = subprocess.run(["sh", lay, target], env=env, capture_output=True, text=True, timeout=30)
            self.assertEqual(r_lay.returncode, 0, r_lay.stderr)
            tb = subprocess.check_output(
                ["kreadconfig6", "--file", "kwinrc", "--group", "TabBox", "--key", "LayoutName", "--default", ""],
                env=env,
                text=True,
            ).strip()
            self.assertEqual(tb, "big_icons", target)
            deco_lib = subprocess.check_output(
                ["kreadconfig6", "--file", "kwinrc", "--group", "org.kde.kdecoration2", "--key", "library", "--default", ""],
                env=env,
                text=True,
            ).strip()
            deco_theme = subprocess.check_output(
                ["kreadconfig6", "--file", "kwinrc", "--group", "org.kde.kdecoration2", "--key", "theme", "--default", ""],
                env=env,
                text=True,
            ).strip()
            self.assertEqual(deco_lib, "org.kwickos.deco", target)
            self.assertEqual(deco_theme, want_theme, target)

        with open(gpu_file, "w", encoding="utf-8") as f:
            f.write("amdgpu 1002:744c\n")
        r_new = subprocess.run(["sh", fx, "login"], env=env, capture_output=True, text=True, timeout=30)
        self.assertEqual(r_new.returncode, 0, r_new.stderr)
        with open(os.path.join(kwick_cfg, "hwtier"), encoding="utf-8") as f:
            self.assertIn("tier=standard", f.read())

    def test_native_cupertino_deco_defaults_migration_and_wallpaper_perf(self):
        kwin_default = read_text("desktop/rootfs/etc/xdg/kwinrc")
        self.assertIn("library=org.kwickos.deco", kwin_default)
        self.assertIn("theme=KwickCupertino", kwin_default)
        self.assertIn("ButtonsOnLeft=XIA", kwin_default)

        kded = read_text("desktop/rootfs/etc/xdg/kded5rc")
        self.assertIn("[Module-geotimezoned]", kded)
        self.assertIn("[Module-donationmessage]", kded)

        self.assertTrue(os.path.isfile(os.path.join(REPO, "src", "kwin-deco", "kwickdeco.cpp")))
        self.assertTrue(os.path.isfile(os.path.join(REPO, "scripts", "mkdecopkg.sh")))
        self.assertIn("kwin_plugin deco mkdecopkg.sh", read_text("scripts/mkdesktoppkg.sh"))
        self.assertIn("mkdecopkg.sh", read_text("desktop/Dockerfile"))
        self.assertIn("kwindecosrc=src/kwin-deco", read_text(".github/workflows/desktop.yml"))
        self.assertIn("mkdecopkg.sh", read_text(".github/workflows/release.yml"))

        scene = read_text("desktop/rootfs/usr/share/plasma/wallpapers/org.kwickos.procedural/contents/ui/Scene.qml")
        self.assertIn("Loader {", scene)
        self.assertIn("active: !scene.staticFallback && !!scene.entry", scene)
        self.assertIn("GradientStop", scene)

        wmain = read_text("desktop/rootfs/usr/share/plasma/wallpapers/org.kwickos.procedural/contents/ui/main.qml")
        self.assertIn("FolderListModel", wmain)
        self.assertIn("!root.efficient && !root.software", wmain)

        kwick_cfg = os.path.join(self.cfg, "kwick")
        os.makedirs(kwick_cfg, exist_ok=True)
        with open(os.path.join(kwick_cfg, "layout"), "w", encoding="utf-8") as f:
            f.write("macos\n")
        with open(os.path.join(kwick_cfg, "appearance"), "w", encoding="utf-8") as f:
            f.write("dark\n")
        with open(os.path.join(kwick_cfg, "kde.applied"), "w", encoding="utf-8") as f:
            f.write("macos dark orange\n")
        with open(os.path.join(self.cfg, "kwinrc"), "w", encoding="utf-8") as f:
            f.write("[org.kde.kdecoration2]\nlibrary=org.kde.breeze\ntheme=Breeze\n")
        sinit = os.path.join(ROOT, "usr", "lib", "kwick", "session-init")
        r = subprocess.run(["sh", sinit, "kde"], env=self.env, capture_output=True, text=True, timeout=20)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertTrue(os.path.exists(os.path.join(self.state, "kwick", "migrated-0722")))
        kwin = configparser.ConfigParser(interpolation=None)
        kwin.optionxform = str
        kwin.read(os.path.join(self.cfg, "kwinrc"), encoding="utf-8")
        self.assertEqual(kwin.get("org.kde.kdecoration2", "library"), "org.kwickos.deco")
        self.assertEqual(kwin.get("org.kde.kdecoration2", "theme"), "KwickCupertino")


if __name__ == "__main__":
    unittest.main()
