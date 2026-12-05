import os
import re
import stat
import subprocess
import tempfile
import unittest

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))

AUDITED_INSTALLERS = (
    "desktop/gaming/rootfs/usr/lib/kwick/gaming/lib.sh",
    "desktop/pen/rootfs/usr/lib/kwick/pen/lib.sh",
    "desktop/agents/rootfs/usr/lib/kwick/agents/kwick-agents-priv",
    "desktop/rootfs/usr/lib/kwick/desktop-shells",
    "desktop/rootfs/usr/lib/kwick/store/kwick-store-pkg",
    "desktop/rootfs/usr/bin/kwick-fonts",
    "desktop/rootfs/usr/bin/kwick-desktop",
    "apple/rootfs/usr/lib/kwick/gpu-apple",
    "nvidia/rootfs/usr/lib/kwick/gpu-nvidia",
    "rootfs/usr/sbin/kwick-gpu",
    "rootfs/usr/sbin/kwick-kernel",
    "rootfs/usr/sbin/kwick-snapshot",
    "rootfs/usr/sbin/kwick-update",
    "rootfs/usr/sbin/kwick-install",
)

AUDITED_DEB_CALLERS = (
    "desktop/gaming/rootfs/usr/lib/kwick/gaming/streaming.sh",
    "desktop/pen/rootfs/usr/lib/kwick/pen/tools.sh",
)

FORBIDDEN_SYSTEMD_PKGS = (
    "systemd-zram-generator",
    "systemd-sysv",
    "systemd-resolved",
    "systemd-timesyncd",
    "systemd-oomd",
    "systemd-homed",
    "systemd-userdbd",
    "systemd-coredump",
)


def read(rel):
    with open(os.path.join(ROOT, rel), encoding="utf-8") as f:
        return f.read()


class GamingGpuSafetyTests(unittest.TestCase):
    def test_tweaks_never_installs_systemd_zram_generator(self):
        src = read("desktop/gaming/rootfs/usr/lib/kwick/gaming/tweaks.sh")
        self.assertNotIn("systemd-zram-generator", src)
        self.assertIn("/usr/lib/kwick/zram-setup", src)
        self.assertIn("earlyoom", src)

    def test_controllers_does_not_reference_nonexistent_trixie_pkg(self):
        src = read("desktop/gaming/rootfs/usr/lib/kwick/gaming/controllers.sh")
        self.assertNotIn("game-devices-udev", src)
        self.assertIn("steam-devices", src)

    def test_apt_preferences_blocks_systemd_replacement(self):
        for rel in (
            "rootfs/etc/apt/preferences.d/00-kwick-no-systemd",
            "desktop/rootfs/etc/apt/preferences.d/00-kwick-no-systemd",
        ):
            txt = read(rel)
            self.assertIn("systemd", txt)
            self.assertIn("systemd-sysv", txt)
            self.assertIn("systemd-zram-generator", txt)
            self.assertIn("Pin-Priority: -1", txt)
            self.assertNotIn("libsystemd0", txt)
            self.assertNotIn("systemd-boot-efi", txt)

    def test_all_audited_installers_have_desktop_removal_guards(self):
        required_tokens = (
            "apt_safe_check",
            "elogind",
            "libpam-elogind",
            "sddm",
            "plasma-desktop",
            "kwin-wayland",
            "network-manager",
            "systemd-sysv",
        )
        for rel in AUDITED_INSTALLERS:
            src = read(rel)
            for tok in required_tokens:
                self.assertIn(tok, src, f"{rel} missing {tok}")
            self.assertGreaterEqual(src.count("apt_safe_check"), 2, f"{rel} defines but never calls apt_safe_check")

        for rel in AUDITED_DEB_CALLERS:
            src = read(rel)
            self.assertIn("apt_safe_check", src, f"{rel} missing apt_safe_check before local .deb install")

    def test_audited_installers_never_install_forbidden_systemd_packages(self):
        scan_files = list(AUDITED_INSTALLERS) + list(AUDITED_DEB_CALLERS) + [
            "desktop/gaming/rootfs/usr/lib/kwick/gaming/controllers.sh",
            "desktop/gaming/rootfs/usr/lib/kwick/gaming/decky.sh",
            "desktop/gaming/rootfs/usr/lib/kwick/gaming/gamescope-session.sh",
            "desktop/gaming/rootfs/usr/lib/kwick/gaming/handheld.sh",
            "desktop/gaming/rootfs/usr/lib/kwick/gaming/launchers.sh",
            "desktop/gaming/rootfs/usr/lib/kwick/gaming/overlay.sh",
            "desktop/gaming/rootfs/usr/lib/kwick/gaming/proton.sh",
            "desktop/gaming/rootfs/usr/lib/kwick/gaming/rgb.sh",
            "desktop/gaming/rootfs/usr/lib/kwick/gaming/steam.sh",
            "desktop/gaming/rootfs/usr/lib/kwick/gaming/tweaks.sh",
            "desktop/gaming/rootfs/usr/lib/kwick/gaming/waydroid.sh",
            "desktop/pen/rootfs/usr/lib/kwick/pen/modules.sh",
        ]
        install_re = re.compile(r"\b(?:apt-get|apt)\s+install\b.*|\bapt_get\b.*|\bapt:[a-z0-9+.-]+")
        for rel in scan_files:
            for lineno, line in enumerate(read(rel).splitlines(), 1):
                if "apt_safe_check" in line or "grep -E" in line:
                    continue
                if not install_re.search(line):
                    continue
                for pkg in FORBIDDEN_SYSTEMD_PKGS:
                    self.assertNotIn(pkg, line, f"{rel}:{lineno} installs forbidden package {pkg}")

    def test_apt_safe_check_refuses_desktop_removal_and_systemd(self):
        with tempfile.TemporaryDirectory() as tmp:
            fake_bin = os.path.join(tmp, "bin")
            os.makedirs(fake_bin)
            stub = os.path.join(fake_bin, "apt-get")
            with open(stub, "w", encoding="utf-8") as f:
                f.write("#!/bin/sh\ncase \"$*\" in\n  *bad-remv*) echo 'Remv plasma-desktop [6.3]'; echo 'Remv elogind [255]' ;;\n  *bad-sysd*) echo 'Inst systemd (257 Debian)' ;;\n  *) echo 'Inst safe-pkg (1.0 Debian)' ;;\nesac\nexit 0\n")
            os.chmod(stub, stat.S_IRWXU)
            env = dict(os.environ, PATH=fake_bin + ":" + os.environ.get("PATH", ""))
            for rel in (
                "desktop/gaming/rootfs/usr/lib/kwick/gaming/lib.sh",
                "desktop/pen/rootfs/usr/lib/kwick/pen/lib.sh",
            ):
                src = read(rel)
                fn_match = re.search(r"apt_safe_check\(\) \{.*?\n\}", src, re.S)
                self.assertIsNotNone(fn_match, rel)
                harness = "warn() { printf '%s\\n' \"$*\" >&2; }\n" + fn_match.group(0) + "\napt_safe_check \"$1\"\n"
                r_remv = subprocess.run(["sh", "-c", harness, "_", "bad-remv"], env=env, capture_output=True, text=True)
                self.assertNotEqual(r_remv.returncode, 0, rel)
                r_sysd = subprocess.run(["sh", "-c", harness, "_", "bad-sysd"], env=env, capture_output=True, text=True)
                self.assertNotEqual(r_sysd.returncode, 0, rel)
                r_safe = subprocess.run(["sh", "-c", harness, "_", "safe-pkg"], env=env, capture_output=True, text=True)
                self.assertEqual(r_safe.returncode, 0, rel)

    def test_gaming_shortcut_hidden_from_apps_and_start_menu(self):
        desk = read("desktop/rootfs/usr/share/applications/kwick-gaming.desktop")
        self.assertIn("NoDisplay=true", desk)
        self.assertIn("Exec=kwick-settings gaming", desk)
        start = read("desktop/rootfs/usr/share/plasma/plasmoids/org.kwickos.start/contents/config/main.xml")
        self.assertNotIn("kwick-gaming.desktop", start)

    def test_settings_gpu_and_gaming_only_offer_install_when_missing(self):
        gpu_qml = read("desktop/rootfs/usr/share/kwick/settings/PageGpu.qml")
        self.assertIn("kwick-gpu status --json", gpu_qml)
        self.assertIn("driversInstalled", gpu_qml)
        self.assertIn("!page.driversInstalled", gpu_qml)
        gaming_qml = read("desktop/rootfs/usr/share/kwick/settings/PageGaming.qml")
        self.assertIn("allInstalled", gaming_qml)
        self.assertIn("!page.allInstalled", gaming_qml)

    def test_zero_comments_in_modified_files(self):
        files = list(AUDITED_INSTALLERS) + list(AUDITED_DEB_CALLERS) + [
            "desktop/gaming/rootfs/usr/lib/kwick/gaming/tweaks.sh",
            "desktop/gaming/rootfs/usr/lib/kwick/gaming/controllers.sh",
            "desktop/rootfs/usr/share/kwick/settings/PageGpu.qml",
            "desktop/rootfs/usr/share/kwick/settings/PageGaming.qml",
            "desktop/tests/test_kwick_gaming_gpu.py",
        ]
        for rel in files:
            for line in read(rel).splitlines():
                s = line.strip()
                if rel.endswith(".qml"):
                    self.assertFalse(s.startswith("//") or s.startswith("/*"), f"comment in {rel}: {s}")
                else:
                    self.assertFalse(s.startswith("#") and not s.startswith("#!"), f"comment in {rel}: {s}")


if __name__ == "__main__":
    unittest.main()
