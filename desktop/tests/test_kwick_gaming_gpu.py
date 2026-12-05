import os
import unittest

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))


def read(rel):
    with open(os.path.join(ROOT, rel), encoding="utf-8") as f:
        return f.read()


class GamingGpuSafetyTests(unittest.TestCase):
    def test_tweaks_never_installs_systemd_zram_generator(self):
        src = read("desktop/gaming/rootfs/usr/lib/kwick/gaming/tweaks.sh")
        self.assertNotIn("systemd-zram-generator", src)
        self.assertIn("/usr/lib/kwick/zram-setup", src)
        self.assertIn("earlyoom", src)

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

    def test_gaming_and_gpu_have_desktop_removal_guards(self):
        for rel in (
            "desktop/gaming/rootfs/usr/lib/kwick/gaming/lib.sh",
            "rootfs/usr/sbin/kwick-gpu",
        ):
            src = read(rel)
            self.assertIn("apt_safe_check", src)
            self.assertIn("elogind", src)
            self.assertIn("plasma-desktop", src)
            self.assertIn("sddm", src)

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
        for rel in (
            "desktop/gaming/rootfs/usr/lib/kwick/gaming/tweaks.sh",
            "desktop/gaming/rootfs/usr/lib/kwick/gaming/lib.sh",
            "rootfs/usr/sbin/kwick-gpu",
            "desktop/rootfs/usr/share/kwick/settings/PageGpu.qml",
            "desktop/rootfs/usr/share/kwick/settings/PageGaming.qml",
            "desktop/tests/test_kwick_gaming_gpu.py",
        ):
            for line in read(rel).splitlines():
                s = line.strip()
                if rel.endswith(".qml"):
                    self.assertFalse(s.startswith("//") or s.startswith("/*"), f"comment in {rel}: {s}")
                else:
                    self.assertFalse(s.startswith("#") and not s.startswith("#!"), f"comment in {rel}: {s}")


if __name__ == "__main__":
    unittest.main()
