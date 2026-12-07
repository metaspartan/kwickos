import configparser
import hashlib
import os
import shutil
import subprocess
import tempfile
import unittest

REPO = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
ROOT = os.path.join(REPO, "desktop", "rootfs")


def read_text(rel):
    with open(os.path.join(REPO, rel), encoding="utf-8") as f:
        return f.read()


class WifiAndKWalletContractTest(unittest.TestCase):
    def test_kwalletrc_disabled_by_default_for_fresh_installs(self):
        cfg = configparser.ConfigParser(interpolation=None)
        cfg.optionxform = str
        cfg.read(os.path.join(ROOT, "usr", "share", "kwick", "kwalletrc"), encoding="utf-8")
        self.assertEqual(cfg.get("Wallet", "Enabled"), "false")
        self.assertEqual(cfg.get("Wallet", "First Use"), "false")
        self.assertEqual(cfg.get("org.freedesktop.secrets", "apiEnabled"), "false")

    def test_plasma_nm_defaults_to_system_connections(self):
        cfg = configparser.ConfigParser(interpolation=None)
        cfg.optionxform = str
        cfg.read(os.path.join(ROOT, "etc", "xdg", "plasma-nm"), encoding="utf-8")
        self.assertEqual(cfg.get("General", "SystemConnectionsByDefault"), "true")

    def test_mkdesktoppkg_upgrades_legacy_enabled_kwalletrc_only(self):
        text = read_text("scripts/mkdesktoppkg.sh")
        self.assertIn("bb2b4fc53bc35ec6469e60ea0f6ef82c", text)
        self.assertIn("/usr/share/kwick/kwalletrc", text)
        legacy = (
            "[Wallet]\nEnabled=true\nFirst Use=false\nDefault Wallet=kdewallet\n"
            "Local Wallet=kdewallet\nUse One Wallet=true\nClose When Idle=false\n"
            "Close on Screensaver=false\nPrompt on Open=false\nLaunch Manager=false\n\n"
            "[org.freedesktop.secrets]\napiEnabled=true\n"
        ).encode("utf-8")
        self.assertEqual(hashlib.md5(legacy).hexdigest(), "bb2b4fc53bc35ec6469e60ea0f6ef82c")

    def test_quicksettings_and_controlcenter_avoid_kwallet_wifi_path(self):
        qs_wifi = read_text("desktop/rootfs/usr/share/plasma/plasmoids/org.kwickos.quicksettings/contents/ui/WifiPage.qml")
        cc_wifi = read_text("desktop/rootfs/usr/share/plasma/plasmoids/org.kwickos.controlcenter/contents/ui/WifiPage.qml")
        cc_main = read_text("desktop/rootfs/usr/share/plasma/plasmoids/org.kwickos.controlcenter/contents/ui/main.qml")
        for label, src in (("quicksettings WifiPage", qs_wifi), ("controlcenter WifiPage", cc_wifi)):
            self.assertNotIn("addAndActivateConnection", src, label)
            self.assertNotIn("kcm_networkmanagement", src, label)
            self.assertIn("kwick-network join --ssid", src, label)
            self.assertIn("--secret-file", src, label)
            self.assertIn("kwick-network up", src, label)
            self.assertIn("handler.requestScan()", src, label)
        self.assertIn("kwick-settings network", qs_wifi)
        self.assertNotIn("kcm_networkmanagement", cc_main)
        self.assertIn('onDetails: root.page = "wifi"', cc_main)
        self.assertIn("WifiPage {", cc_main)

    def test_wifi_nm_config_prevents_powersave_and_scan_mac_drops(self):
        cfg = configparser.ConfigParser(interpolation=None)
        cfg.optionxform = str
        cfg.read(os.path.join(ROOT, "etc", "NetworkManager", "conf.d", "20-kwick-wifi.conf"), encoding="utf-8")
        self.assertEqual(cfg.get("ifupdown", "managed"), "true")
        self.assertEqual(cfg.get("device-kwick-wifi", "wifi.backend"), "wpa_supplicant")
        self.assertEqual(cfg.get("device-kwick-wifi", "wifi.scan-rand-mac-address"), "no")
        self.assertEqual(cfg.get("connection-kwick-powersave-off", "wifi.powersave"), "2")
        self.assertFalse(cfg.has_option("connection-kwick-powersave-off", "match-device"))

    def test_wifi_modprobe_disables_flaky_powersave_roaming_and_aspm(self):
        text = read_text("desktop/rootfs/usr/lib/modprobe.d/kwick-wifi.conf")
        for required in (
            "options brcmfmac roamoff=1 feature_disable=0x82000",
            "options iwlwifi power_save=0 uapsd_disable=1",
            "options iwlmvm power_scheme=1",
            "options rtw88_core disable_lps_deep=y",
            "options rtw88_pci disable_aspm=y",
            "options rtw89_core disable_ps_mode=y",
            "options rtw89_pci disable_aspm_l1=y disable_aspm_l1ss=y",
            "options mt7921e disable_aspm=y",
            "options mt7925e disable_aspm=y",
        ):
            self.assertIn(required, text)

    def test_desktop_dockerfile_cleans_etc_network_interfaces(self):
        text = read_text("desktop/Dockerfile")
        self.assertIn("/etc/network/interfaces", text)
        self.assertIn("iface lo inet loopback", text)
        iso = read_text("scripts/mkdesktop-iso.sh")
        self.assertIn('echo "KwickOS Desktop $VER" > "$W/root/etc/kwick-edition"', iso)
        self.assertIn('/etc/network/interfaces', iso)

    def test_low_power_compositor_and_autostart_defaults(self):
        kwinrc = configparser.ConfigParser(interpolation=None)
        kwinrc.optionxform = str
        kwinrc.read(os.path.join(ROOT, "etc", "xdg", "kwinrc"), encoding="utf-8")
        self.assertEqual(kwinrc.get("Round-Corners", "MarkWindowsTranslucent"), "false")
        self.assertEqual(kwinrc.get("Compositing", "LatencyPolicy"), "Low")
        for desktop in ("baloo_file.desktop", "localsearch-3.desktop", "org.kde.discover.notifier.desktop"):
            p = os.path.join(ROOT, "etc", "xdg", "kwick-kde", "autostart", desktop)
            self.assertTrue(os.path.isfile(p), desktop)
            with open(p, encoding="utf-8") as f:
                self.assertIn("Hidden=true", f.read(), desktop)
        wall = read_text("desktop/rootfs/usr/share/plasma/wallpapers/org.kwickos.procedural/contents/ui/main.qml")
        self.assertIn("staticFallback: root.software || root.efficient", wall)
        sinit = read_text("desktop/rootfs/usr/lib/kwick/session-init")
        self.assertLess(sinit.index("kwick-effects login"), sinit.index('kwick-layout "$layout"'))
        kded = read_text("desktop/rootfs/etc/xdg/kded5rc")
        self.assertIn("[Module-baloosearchmodule]\nautoload=false", kded)
        units = read_text("desktop/rootfs/usr/lib/kwick/desktop-units")
        self.assertIn("kwick-zram", units)
        zram = read_text("rootfs/usr/lib/kwick/zram-setup")
        self.assertIn("grep -qs '^/dev/zram0 ' /proc/swaps", zram)
        self.assertIn("/proc/sys/vm/page-cluster", zram)
        inst = read_text("rootfs/usr/sbin/kwick-install")
        self.assertIn("cfg_live_wifi()", inst)
        self.assertIn("cfg_live_wifi\n", inst)
        self.assertIn("install -m 600 -o 0 -g 0", inst)


@unittest.skipUnless(os.name == "posix" and shutil.which("sh") and shutil.which("kwriteconfig6"), "needs posix shell and kwriteconfig6")
class EfficientModeBehavioralTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="kwick-eff-")
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)
        self.home = os.path.join(self.tmp, "home")
        self.cfg = os.path.join(self.home, ".config")
        self.bin = os.path.join(self.tmp, "bin")
        os.makedirs(self.cfg, exist_ok=True)
        os.makedirs(self.bin, exist_ok=True)
        for name in ("qdbus6", "dbus-send", "gsettings", "plasma-apply-colorscheme", "plasma-apply-desktoptheme", "balooctl6", "kwick-keys", "kwick-dock"):
            p = os.path.join(self.bin, name)
            with open(p, "w", encoding="utf-8") as f:
                f.write("#!/bin/sh\nexit 0\n")
            os.chmod(p, 0o755)
        self.env = dict(os.environ)
        self.env.update({
            "HOME": self.home,
            "XDG_CONFIG_HOME": self.cfg,
            "XDG_DATA_HOME": os.path.join(self.home, ".local", "share"),
            "XDG_STATE_HOME": os.path.join(self.home, ".local", "state"),
            "XDG_CURRENT_DESKTOP": "KDE",
            "PATH": self.bin + ":" + os.path.join(ROOT, "usr", "bin") + ":" + os.environ.get("PATH", ""),
        })

    def test_efficient_preset_and_layout_keep_heavy_effects_off(self):
        fx = os.path.join(ROOT, "usr", "bin", "kwick-effects")
        lay = os.path.join(ROOT, "usr", "bin", "kwick-layout")
        r = subprocess.run(["sh", fx, "efficient"], env=self.env, capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr)
        r2 = subprocess.run(["sh", lay, "macos"], env=self.env, capture_output=True, text=True, timeout=30)
        self.assertEqual(r2.returncode, 0, r2.stderr)
        kwin = configparser.ConfigParser(interpolation=None)
        kwin.optionxform = str
        kwin.read(os.path.join(self.cfg, "kwinrc"), encoding="utf-8")
        for key in (
            "blurEnabled",
            "contrastEnabled",
            "kwick_liquidglassEnabled",
            "kwin4_effect_shapecornersEnabled",
            "translucencyEnabled",
            "magiclampEnabled",
            "squashEnabled",
            "fadingpopupsEnabled",
            "slidingpopupsEnabled",
            "maximizeEnabled",
            "dimscreenEnabled",
        ):
            val = subprocess.check_output(
                ["kreadconfig6", "--file", "kwinrc", "--group", "Plugins", "--key", key, "--default", "false"],
                env=self.env,
                text=True,
            ).strip()
            self.assertEqual(val, "false", key)
        self.assertEqual(kwin.get("Round-Corners", "MarkWindowsTranslucent"), "false")
        self.assertEqual(kwin.get("Compositing", "LatencyPolicy"), "Low")
        self.assertEqual(kwin.get("org.kde.kdecoration2", "library"), "org.kde.breeze")
        baloo = configparser.ConfigParser(interpolation=None)
        baloo.optionxform = str
        baloo.read(os.path.join(self.cfg, "baloofilerc"), encoding="utf-8")
        self.assertEqual(baloo.get("Basic Settings", "Indexing-Enabled"), "false")


if __name__ == "__main__":
    unittest.main()
