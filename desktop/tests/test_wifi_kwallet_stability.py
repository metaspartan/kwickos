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
        self.assertTrue("install -m 600 -o 0 -g 0" in inst or ("chmod 600" in inst and "chown 0:0" in inst))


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
        self.assertEqual(kwin.get("org.kde.kdecoration2", "library"), "org.kwickos.deco")
        self.assertEqual(kwin.get("org.kde.kdecoration2", "theme"), "KwickCupertino")
        baloo = configparser.ConfigParser(interpolation=None)
        baloo.optionxform = str
        baloo.read(os.path.join(self.cfg, "baloofilerc"), encoding="utf-8")
        self.assertEqual(baloo.get("Basic Settings", "Indexing-Enabled"), "false")


class AuditFixesBehavioralAndContractTest(unittest.TestCase):
    def test_plasmoids_and_settings_audit_fixes(self):
        net_src = read_text("desktop/rootfs/usr/share/plasma/plasmoids/org.kwickos.controlcenter/contents/ui/NetworkSource.qml")
        self.assertIn("PlasmaNM.AvailableDevices", net_src)
        self.assertIn("avail.wirelessDeviceAvailable", net_src)

        bt_src = read_text("desktop/rootfs/usr/share/plasma/plasmoids/org.kwickos.controlcenter/contents/ui/BluetoothSource.qml")
        self.assertNotIn("manager.bluetoothBlocked = !value", bt_src)
        self.assertIn("if (value)", bt_src)
        self.assertIn("manager.bluetoothBlocked = false", bt_src)
        self.assertIn("function onAdapterAdded()", bt_src)
        self.assertIn("function onAdapterRemoved()", bt_src)

        cc_main = read_text("desktop/rootfs/usr/share/plasma/plasmoids/org.kwickos.controlcenter/contents/ui/main.qml")
        for fid in ("wifiScroll", "btScroll", "nearbyScroll", "cellScroll"):
            self.assertIn("id: " + fid, cc_main)

        qs_main = read_text("desktop/rootfs/usr/share/plasma/plasmoids/org.kwickos.quicksettings/contents/ui/main.qml")
        self.assertIn("bt.setOn(!on)", qs_main)

        for rel in (
            "desktop/rootfs/usr/share/plasma/plasmoids/org.kwickos.controlcenter/contents/ui/WifiPage.qml",
            "desktop/rootfs/usr/share/plasma/plasmoids/org.kwickos.quicksettings/contents/ui/WifiPage.qml",
        ):
            src = read_text(rel)
            self.assertIn("if (!busy)", src, rel)
            self.assertIn("if (page.busy)", src, rel)
            self.assertIn('netExec.connectSource(cmd + " #" + netExec.seq)', src, rel)
            self.assertIn("/^[0-9A-Fa-f]{64}$/.test(pw)", src, rel)
            self.assertNotIn('return "sae"', src, rel)
            self.assertIn("needsSecret", src, rel)
            self.assertIn("contentY = 0", src, rel)

        qs_wifi = read_text("desktop/rootfs/usr/share/plasma/plasmoids/org.kwickos.quicksettings/contents/ui/WifiPage.qml")
        self.assertIn("if (qs && qs.net)", qs_wifi)

        pnet = read_text("desktop/rootfs/usr/share/kwick/settings/PageNetwork.qml")
        self.assertIn("function baseIpv4()", pnet)
        self.assertIn("function baseIpv6()", pnet)
        self.assertIn("property bool dirty: false", pnet)
        self.assertIn("if (proxyEdit.dirty)", pnet)
        self.assertIn(r'out.replace(/\r?\n$/, "")', pnet)
        self.assertIn("/^[0-9A-Fa-f]{64}$/.test(pwField.text)", pnet)
        self.assertIn("details.prof.ipv6.ignore_auto_dns || details.prof.ipv6.dns.length > 0", pnet)

        pbt = read_text("desktop/rootfs/usr/share/kwick/settings/PageBluetooth.qml")
        self.assertIn("property bool forgetting: false", pbt)
        self.assertIn("details.forgetting = true", pbt)
        self.assertIn('if (forgetting || !dev) return', pbt)
        self.assertIn(r'pairPanel.prompt.type === "passkey" ? /^\d{1,6}$/.test(text)', pbt)

        for layout in ("macos", "linux", "windows"):
            wb = read_text("desktop/rootfs/usr/share/kwick/tiling/%s/waybar.jsonc" % layout)
            self.assertNotIn("foot nmtui", wb, layout)
            self.assertIn('"on-click": "kwick-settings network"', wb, layout)
            self.assertIn('"bluetooth"', wb, layout)
            self.assertIn('"on-click": "kwick-settings battery"', wb, layout)

    @unittest.skipUnless(os.name == "posix" and shutil.which("sh"), "needs posix shell")
    def test_system_sleep_kwick_wifi_sdio_brcmfmac_hook(self):
        hook = os.path.join(ROOT, "usr", "lib", "elogind", "system-sleep", "kwick-wifi")
        self.assertTrue(os.path.isfile(hook))
        tmp = tempfile.mkdtemp(prefix="kwick-wifi-sleep-")
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        bin_dir = os.path.join(tmp, "bin")
        os.makedirs(bin_dir)
        log = os.path.join(tmp, "calls.log")
        modprobe = os.path.join(bin_dir, "modprobe")
        with open(modprobe, "w", encoding="utf-8") as f:
            f.write('#!/bin/sh\necho "modprobe $*" >> "%s"\n' % log)
        os.chmod(modprobe, 0o755)
        regdom = os.path.join(bin_dir, "wifi-regdom")
        with open(regdom, "w", encoding="utf-8") as f:
            f.write('#!/bin/sh\necho "regdom" >> "%s"\n' % log)
        os.chmod(regdom, 0o755)
        sys_dir = os.path.join(tmp, "sys")
        run_dir = os.path.join(tmp, "run")
        brcm_dir = os.path.join(sys_dir, "bus", "sdio", "drivers", "brcmfmac")
        os.makedirs(os.path.join(brcm_dir, "mmc1:0001:1"))
        env = dict(
            os.environ,
            PATH=bin_dir + ":" + os.environ.get("PATH", ""),
            KWICK_SYS=sys_dir,
            KWICK_WIFI_SLEEP_RUN=run_dir,
            KWICK_WIFI_REGDOM=regdom,
        )
        r_pre = subprocess.run(["sh", hook, "pre", "suspend"], env=env, capture_output=True, text=True, timeout=15)
        self.assertEqual(r_pre.returncode, 0, r_pre.stderr)
        marker = os.path.join(run_dir, "kwick-wifi-brcm-sdio")
        self.assertTrue(os.path.isfile(marker))
        r_post = subprocess.run(["sh", hook, "post", "suspend"], env=env, capture_output=True, text=True, timeout=15)
        self.assertEqual(r_post.returncode, 0, r_post.stderr)
        self.assertFalse(os.path.exists(marker))
        with open(log, encoding="utf-8") as f:
            lines = f.read().splitlines()
        self.assertEqual(lines, ["modprobe -r brcmfmac_wcc brcmfmac", "modprobe brcmfmac", "regdom"])

        shutil.rmtree(os.path.join(brcm_dir, "mmc1:0001:1"))
        with open(os.path.join(brcm_dir, "uevent"), "w", encoding="utf-8") as f:
            f.write("")
        os.unlink(log)
        subprocess.run(["sh", hook, "pre", "suspend"], env=env, check=True, timeout=15)
        self.assertFalse(os.path.exists(marker))
        subprocess.run(["sh", hook, "post", "suspend"], env=env, check=True, timeout=15)
        with open(log, encoding="utf-8") as f:
            self.assertEqual(f.read().splitlines(), ["regdom"])

    @unittest.skipUnless(os.name == "posix" and shutil.which("sh"), "needs posix shell")
    def test_kwick_bluetooth_forwards_power_connect_disconnect_toggle_to_bluez(self):
        script = os.path.join(ROOT, "usr", "bin", "kwick-bluetooth")
        tmp = tempfile.mkdtemp(prefix="kwick-bt-wrap-")
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        log = os.path.join(tmp, "bt.log")
        state_file = os.path.join(tmp, "state.json")
        with open(state_file, "w", encoding="utf-8") as f:
            f.write('{"powered": true, "devices": [{"address": "AA:BB:CC:DD:EE:FF", "connected": true}]}')
        stub = os.path.join(tmp, "bluez-stub")
        with open(stub, "w", encoding="utf-8") as f:
            f.write('#!/bin/sh\necho "bluez $*" >> "%s"\nif [ "$1" = state ]; then cat "%s"; fi\n' % (log, state_file))
        os.chmod(stub, 0o755)
        env = dict(os.environ, KWICK_BLUEZ=stub)
        for args in (("power", "on"), ("power", "off"), ("power", "toggle"), ("connect", "AA:BB:CC:DD:EE:FF"), ("disconnect", "AA:BB:CC:DD:EE:FF"), ("toggle", "AA:BB:CC:DD:EE:FF")):
            r = subprocess.run(["sh", script] + list(args), env=env, capture_output=True, text=True, timeout=15)
            self.assertEqual(r.returncode, 0, r.stderr)
        with open(log, encoding="utf-8") as f:
            logged = f.read().splitlines()
        self.assertIn("bluez power on", logged)
        self.assertIn("bluez power off", logged)
        self.assertIn("bluez connect AA:BB:CC:DD:EE:FF", logged)
        self.assertIn("bluez disconnect AA:BB:CC:DD:EE:FF", logged)

    @unittest.skipUnless(os.name == "posix" and shutil.which("sh"), "needs posix shell")
    def test_kwick_cellular_escaped_colons_and_data_on_creates_profile(self):
        cli = os.path.join(ROOT, "usr", "bin", "kwick-cellular")
        tmp = tempfile.mkdtemp(prefix="kwick-cell-fix-")
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        log = os.path.join(tmp, "nm.log")
        nm = os.path.join(tmp, "nmcli")
        with open(nm, "w", encoding="utf-8") as f:
            f.write(
                '#!/bin/sh\n'
                'echo "$*" >> "%s"\n'
                'case "$*" in\n'
                '  *"UUID,TYPE,NAME,ACTIVE"*) [ -n "$HAS_COLON_CONN" ] && printf \'11111111-2222-3333-4444-555555555555:gsm:My\\:LTE\\:Plan:yes\\n\' ;;\n'
                'esac\n' % log
            )
        os.chmod(nm, 0o755)
        env = dict(os.environ, KWICK_NMCLI=nm)
        r = subprocess.run(["python3", cli, "data", "on"], env=env, capture_output=True, text=True, timeout=15)
        self.assertEqual(r.returncode, 0, r.stderr)
        with open(log, encoding="utf-8") as f:
            calls = f.read()
        self.assertIn("connection add type gsm con-name Cellular", calls)
        self.assertIn("connection up Cellular", calls)

        os.unlink(log)
        env2 = dict(env, HAS_COLON_CONN="1")
        r2 = subprocess.run(["python3", cli, "data", "off"], env=env2, capture_output=True, text=True, timeout=15)
        self.assertEqual(r2.returncode, 0, r2.stderr)
        with open(log, encoding="utf-8") as f:
            self.assertIn("connection down uuid 11111111-2222-3333-4444-555555555555", f.read())

    @unittest.skipUnless(os.name == "posix" and shutil.which("sh"), "needs posix shell")
    def test_kwick_vpn_queries_nmcli_filename(self):
        vpn = os.path.join(REPO, "rootfs", "usr", "bin", "kwick-vpn")
        tmp = tempfile.mkdtemp(prefix="kwick-vpn-fn-")
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        nm_file = os.path.join(tmp, "custom-profile-name.nmconnection")
        with open(nm_file, "w", encoding="utf-8") as f:
            f.write("[connection]\nid=office\ntype=wireguard\n\n[wireguard-peer.abc]\nendpoint=1.2.3.4:51820\n")
        bin_dir = os.path.join(tmp, "bin")
        os.makedirs(bin_dir)
        nm = os.path.join(bin_dir, "nmcli")
        with open(nm, "w", encoding="utf-8") as f:
            f.write(
                '#!/bin/sh\n'
                'case "$*" in\n'
                '  "-t -f RUNNING general status") echo running ;;\n'
                '  "-t -f NAME connection show") echo office ;;\n'
                '  "-t -f FILENAME connection show id office") echo "FILENAME:%s" ;;\n'
                'esac\n' % nm_file
            )
        os.chmod(nm, 0o755)
        env = dict(os.environ, PATH=bin_dir + ":" + os.environ.get("PATH", ""))
        psk = "CCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCC="
        r = subprocess.run(["sh", vpn, "pq-psk", "office", psk], env=env, capture_output=True, text=True, timeout=15)
        self.assertEqual(r.returncode, 0, r.stderr)
        with open(nm_file, encoding="utf-8") as f:
            self.assertIn("preshared-key=" + psk, f.read())


if __name__ == "__main__":
    unittest.main()
