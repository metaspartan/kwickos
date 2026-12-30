#!/usr/bin/env python3
import json
import os
import re
import shutil
import subprocess
import tempfile
import unittest

REPO = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))


def read_text(rel):
    with open(os.path.join(REPO, rel), encoding="utf-8") as fh:
        return fh.read()


def parse_kconfig(rel):
    vals = {}
    for line in read_text(rel).splitlines():
        s = line.strip()
        if "=" in s and not s.startswith("#"):
            k, v = s.split("=", 1)
            vals[k] = v
    return vals


class SbcBoardsCatalogTest(unittest.TestCase):
    def test_boards_json_schema_and_coverage(self):
        data = json.loads(read_text("sbc/boards.json"))
        self.assertEqual(data.get("version"), 1)
        boards = data.get("boards", [])
        self.assertIsInstance(boards, list)
        self.assertGreaterEqual(len(boards), 20)
        by_id = {}
        valid_methods = {"extlinux-uboot", "uefi-edk2", "rpi-firmware"}
        valid_gpus = {"panthor", "panfrost", "lima", "v3d", "vc4", "powervr"}
        for b in boards:
            for key in ("id", "name", "vendor", "soc", "compatible", "dtb", "console", "boot_method", "gpu_driver", "uboot_offset_kb"):
                self.assertIn(key, b, f"missing {key} in {b}")
            self.assertNotIn(b["id"], by_id)
            by_id[b["id"]] = b
            self.assertIsInstance(b["compatible"], list)
            self.assertGreaterEqual(len(b["compatible"]), 1)
            self.assertIn(b["boot_method"], valid_methods)
            self.assertIn(b["gpu_driver"], valid_gpus)
            self.assertIsInstance(b["uboot_offset_kb"], int)
            self.assertGreaterEqual(b["uboot_offset_kb"], 0)
            self.assertTrue(b["dtb"].endswith(".dtb"))
        required = [
            "radxa-rock-5b", "radxa-rock-5b-plus", "radxa-rock-5a", "radxa-rock-5c", "radxa-rock-5-itx",
            "radxa-rock-4a", "radxa-rock-4b", "radxa-rock-4c-plus", "radxa-rock-4se",
            "radxa-rock-3a", "radxa-rock-3c", "radxa-zero-3w",
            "radxa-zero", "radxa-zero-2-pro",
            "radxa-cubie-a5e", "radxa-orion-o6",
            "orangepi-5", "orangepi-rv", "orangepi-rv2", "visionfive-2", "bananapi-f3",
            "rpi-3", "rpi-zero-2-w", "rpi-4", "rpi-cm4", "rpi-5", "rpi-cm5",
        ]
        for bid in required:
            self.assertIn(bid, by_id, f"missing board {bid}")
        for rk_id in ("radxa-rock-5b", "radxa-rock-5a", "radxa-rock-5c", "radxa-rock-4b", "radxa-rock-3a", "radxa-zero-3w", "orangepi-5"):
            self.assertEqual(by_id[rk_id]["uboot_offset_kb"], 32)
            self.assertEqual(by_id[rk_id].get("uboot_itb_offset_kb"), 8192)
        self.assertEqual(by_id["radxa-rock-5b"]["gpu_driver"], "panthor")
        self.assertEqual(by_id["radxa-rock-3a"]["gpu_driver"], "panfrost")
        self.assertEqual(by_id["rpi-5"]["gpu_driver"], "v3d")
        self.assertEqual(by_id["rpi-3"]["gpu_driver"], "vc4")
        self.assertEqual(by_id["orangepi-rv"]["soc"], "jh7110")
        self.assertEqual(by_id["orangepi-rv"]["dtb"], "starfive/jh7110-orangepi-rv.dtb")
        self.assertEqual(by_id["orangepi-rv"]["console"], "ttyS0,115200")
        self.assertEqual(by_id["orangepi-rv"]["gpu_driver"], "powervr")


class KernelConfigTest(unittest.TestCase):
    def test_debian_arm64_sbc_drivers(self):
        cfg = parse_kconfig("config/kernel/debian-arm64.config")
        required = [
            "CONFIG_ARCH_ROCKCHIP",
            "CONFIG_DRM_ROCKCHIP",
            "CONFIG_ROCKCHIP_DW_HDMI",
            "CONFIG_ROCKCHIP_DW_HDMI_QP",
            "CONFIG_ROCKCHIP_DW_MIPI_DSI",
            "CONFIG_ROCKCHIP_DW_MIPI_DSI2",
            "CONFIG_ROCKCHIP_VOP",
            "CONFIG_ROCKCHIP_VOP2",
            "CONFIG_DRM_PANTHOR",
            "CONFIG_DRM_PANFROST",
            "CONFIG_PCIE_ROCKCHIP_DW_HOST",
            "CONFIG_PHY_ROCKCHIP_SNPS_PCIE3",
            "CONFIG_PHY_ROCKCHIP_NANENG_COMBO_PHY",
            "CONFIG_PHY_ROCKCHIP_USBDP",
            "CONFIG_MMC_DW_ROCKCHIP",
            "CONFIG_MMC_SDHCI_OF_DWCMSHC",
            "CONFIG_DWMAC_ROCKCHIP",
            "CONFIG_STMMAC_ETH",
            "CONFIG_ROCKCHIP_THERMAL",
            "CONFIG_MFD_RK8XX_I2C",
            "CONFIG_MFD_RK8XX_SPI",
            "CONFIG_REGULATOR_RK808",
            "CONFIG_RTC_DRV_RK808",
            "CONFIG_ARCH_MESON",
            "CONFIG_DRM_MESON",
            "CONFIG_ARCH_SUNXI",
            "CONFIG_DRM_SUN4I",
            "CONFIG_DRM_LIMA",
            "CONFIG_ARCH_BCM",
            "CONFIG_ARCH_BCM2835",
            "CONFIG_DRM_VC4",
            "CONFIG_DRM_V3D",
            "CONFIG_PCIE_BRCMSTB",
            "CONFIG_MMC_SDHCI_BRCMSTB",
            "CONFIG_SND_SOC_ROCKCHIP",
        ]
        for sym in required:
            self.assertIn(cfg.get(sym), ("y", "m"), f"{sym} missing in debian-arm64.config")

    def test_rpi_config_drivers(self):
        cfg = parse_kconfig("config/kernel/rpi.config")
        for sym in (
            "CONFIG_ARM64_4K_PAGES",
            "CONFIG_MMC_SDHCI_BRCMSTB",
            "CONFIG_MMC_SDHCI_IPROC",
            "CONFIG_MMC_BCM2835",
            "CONFIG_PCIE_BRCMSTB",
            "CONFIG_BLK_DEV_NVME",
            "CONFIG_MFD_RP1",
            "CONFIG_DRM_VC4",
            "CONFIG_DRM_V3D",
            "CONFIG_BCMGENET",
            "CONFIG_MACB",
            "CONFIG_BTRFS_FS",
            "CONFIG_DM_CRYPT",
            "CONFIG_USB_DWC2",
            "CONFIG_USB_NET_SMSC95XX",
            "CONFIG_USB_LAN78XX",
            "CONFIG_BRCMFMAC",
        ):
            self.assertIn(cfg.get(sym), ("y", "m"), f"{sym} missing in rpi.config")

    def test_generic_riscv64_jh7110_boot_drivers(self):
        cfg = parse_kconfig("config/kernel/generic-riscv64.config")
        for sym in (
            "CONFIG_ARCH_STARFIVE",
            "CONFIG_STARFIVE_STARLINK_CACHE",
            "CONFIG_CLK_STARFIVE_JH7110_PLL",
            "CONFIG_CLK_STARFIVE_JH7110_SYS",
            "CONFIG_CLK_STARFIVE_JH7110_AON",
            "CONFIG_CLK_STARFIVE_JH7110_STG",
            "CONFIG_PINCTRL_STARFIVE_JH7110_SYS",
            "CONFIG_PINCTRL_STARFIVE_JH7110_AON",
            "CONFIG_RESET_STARFIVE_JH7110",
            "CONFIG_SERIAL_8250_DW",
            "CONFIG_I2C_DESIGNWARE_CORE",
            "CONFIG_I2C_DESIGNWARE_PLATFORM",
            "CONFIG_MFD_AXP20X_I2C",
            "CONFIG_REGULATOR_AXP20X",
            "CONFIG_MMC_DW",
            "CONFIG_MMC_DW_PLTFM",
            "CONFIG_MMC_DW_STARFIVE",
            "CONFIG_STMMAC_ETH",
            "CONFIG_DWMAC_STARFIVE",
            "CONFIG_MOTORCOMM_PHY",
            "CONFIG_PCIE_STARFIVE_HOST",
            "CONFIG_PHY_STARFIVE_JH7110_PCIE",
            "CONFIG_PHY_STARFIVE_JH7110_USB",
            "CONFIG_USB_CDNS3_STARFIVE",
        ):
            self.assertEqual(cfg.get(sym), "y", f"{sym} must be built-in (=y) in generic-riscv64.config")


class RpiConfigAndBootTest(unittest.TestCase):
    def test_rpi_boot_files(self):
        cfg = read_text("rpi/boot/config.txt")
        lines = [l.strip() for l in cfg.splitlines()]
        self.assertIn("arm_64bit=1", lines)
        self.assertIn("kernel=kernel8.img", lines)
        self.assertIn("auto_initramfs=1", lines)
        self.assertIn("dtoverlay=vc4-kms-v3d", lines)
        self.assertIn("[pi5]", lines)
        self.assertIn("dtparam=pciex1", lines)
        self.assertIn("[cm4]", lines)
        self.assertIn("otg_mode=1", lines)
        self.assertIn("[cm5]", lines)
        cmd = read_text("rpi/boot/cmdline.txt").strip()
        self.assertIn("console=serial0,115200", cmd)
        self.assertIn("root=LABEL=kwick-root", cmd)
        self.assertIn("rootwait", cmd)

    def test_kwick_rpi_boot_functional(self):
        if shutil.which("sh") is None:
            self.skipTest("sh not available")
        with tempfile.TemporaryDirectory() as td:
            boot = os.path.join(td, "boot")
            fw = os.path.join(td, "fw")
            share = os.path.join(td, "share")
            kdir = os.path.join(td, "kernels")
            os.makedirs(boot)
            os.makedirs(fw)
            os.makedirs(share)
            rel1 = "7.3.5-kwick-rpi"
            rel2 = "7.3.6-kwick-rpi"
            for rel, payload in ((rel1, b"kernel-v1"), (rel2, b"kernel-v2")):
                os.makedirs(os.path.join(kdir, rel, "dtbs", "broadcom"))
                os.makedirs(os.path.join(kdir, rel, "dtbs", "overlays"))
                with open(os.path.join(kdir, rel, "vmlinuz"), "wb") as fh:
                    fh.write(payload)
                with open(os.path.join(kdir, rel, "initrd.img"), "wb") as fh:
                    fh.write(b"initrd-" + payload)
                with open(os.path.join(kdir, rel, "dtbs", "broadcom", "bcm2712-rpi-5-b.dtb"), "wb") as fh:
                    fh.write(b"dtb-" + payload)
                with open(os.path.join(kdir, rel, "dtbs", "overlays", "vc4-kms-v3d-pi5.dtbo"), "wb") as fh:
                    fh.write(b"dtbo")
            for f in ("start4.elf", "fixup4.dat", "bootcode.bin", "LICENCE.broadcom"):
                with open(os.path.join(fw, f), "wb") as fh:
                    fh.write(b"fw")
            shutil.copy(os.path.join(REPO, "rpi/boot/config.txt"), os.path.join(share, "config.txt"))
            shutil.copy(os.path.join(REPO, "rpi/boot/cmdline.txt"), os.path.join(share, "cmdline.txt"))
            env = os.environ.copy()
            env.update({
                "KWICK_NOMOUNT": "1",
                "KWICK_RPI_BOOT": boot,
                "KWICK_RPI_FW": fw,
                "KWICK_RPI_SHARE": share,
                "KWICK_KDIR": kdir,
            })
            script = os.path.join(REPO, "rpi/rootfs/usr/sbin/kwick-rpi-boot")
            subprocess.run(["sh", script, "install", rel1], env=env, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            self.assertTrue(os.path.isfile(os.path.join(boot, "kernel8.img")))
            self.assertTrue(os.path.isfile(os.path.join(boot, "initramfs8")))
            self.assertTrue(os.path.isfile(os.path.join(boot, "initramfs_2712")))
            self.assertTrue(os.path.isfile(os.path.join(boot, "bcm2712-rpi-5-b.dtb")))
            self.assertTrue(os.path.isfile(os.path.join(boot, "overlays", "vc4-kms-v3d-pi5.dtbo")))
            self.assertTrue(os.path.isfile(os.path.join(boot, "bootcode.bin")))
            subprocess.run(["sh", script, "install", rel2], env=env, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            with open(os.path.join(boot, "kernel8.img"), "rb") as fh:
                self.assertEqual(fh.read(), b"kernel-v2")
            with open(os.path.join(boot, "kernel8.prev.img"), "rb") as fh:
                self.assertEqual(fh.read(), b"kernel-v1")
            subprocess.run(["sh", script, "rollback"], env=env, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            with open(os.path.join(boot, "kernel8.img"), "rb") as fh:
                self.assertEqual(fh.read(), b"kernel-v1")
            with open(os.path.join(boot, "initramfs8"), "rb") as fh:
                self.assertEqual(fh.read(), b"initrd-kernel-v1")


class KwickSbcBootFunctionalTest(unittest.TestCase):
    def test_rock5b_autodetect_sync_and_upgrade(self):
        if shutil.which("sh") is None:
            self.skipTest("sh not available")
        with tempfile.TemporaryDirectory() as td:
            root = os.path.join(td, "root")
            boot = os.path.join(root, "boot")
            compat = os.path.join(td, "compatible")
            os.makedirs(os.path.join(root, "usr/share/kwick/sbc"))
            os.makedirs(os.path.join(root, "usr/lib/kwick/kernels/7.3.5-kwick"))
            os.makedirs(os.path.join(root, "usr/lib/linux-image-7.3.5-kwick/rockchip"))
            os.makedirs(os.path.join(root, "etc/kwick"))
            shutil.copy(os.path.join(REPO, "sbc/boards.json"), os.path.join(root, "usr/share/kwick/sbc/boards.json"))
            with open(compat, "wb") as fh:
                fh.write(b"radxa,rock-5b\x00rockchip,rk3588\x00")
            with open(os.path.join(root, "usr/lib/kwick/kernels/7.3.5-kwick/vmlinuz"), "wb") as fh:
                fh.write(b"arm64-kernel-7.3.5")
            with open(os.path.join(root, "usr/lib/linux-image-7.3.5-kwick/rockchip/rk3588-rock-5b.dtb"), "wb") as fh:
                fh.write(b"rk3588-rock-5b-dtb-v1")
            with open(os.path.join(root, "etc/kwick/install.conf"), "w", encoding="utf-8") as fh:
                fh.write("FS=ext4\nROOT_UUID=11112222-3333-4444-5555-666677778888\n")
            env = os.environ.copy()
            env.update({
                "KWICK_SBC_ROOT": root,
                "KWICK_SBC_BOOT": boot,
                "KWICK_SBC_COMPAT": compat,
            })
            script = os.path.join(REPO, "sbc/rootfs/usr/sbin/kwick-sbc-boot")
            det = subprocess.run(["sh", script, "detect"], env=env, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            self.assertIn("radxa-rock-5b", det.stdout)
            self.assertIn("rockchip/rk3588-rock-5b.dtb", det.stdout)
            self.assertIn("ttyS2,1500000", det.stdout)
            self.assertIn("panthor", det.stdout)
            subprocess.run(["sh", script, "sync"], env=env, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            dtb_dst = os.path.join(boot, "dtbs/7.3.5-kwick/rockchip/rk3588-rock-5b.dtb")
            self.assertTrue(os.path.isfile(dtb_dst))
            ext_path = os.path.join(boot, "extlinux/extlinux.conf")
            self.assertTrue(os.path.isfile(ext_path))
            with open(ext_path, encoding="utf-8") as fh:
                ext = fh.read()
            self.assertIn("DEFAULT kwickos", ext)
            self.assertIn("LINUX /vmlinuz-7.3.5-kwick", ext)
            self.assertIn("FDT /dtbs/7.3.5-kwick/rockchip/rk3588-rock-5b.dtb", ext)
            self.assertIn("FDTDIR /dtbs/7.3.5-kwick", ext)
            self.assertIn("APPEND console=ttyS2,1500000 console=tty0 root=UUID=11112222-3333-4444-5555-666677778888", ext)
            subprocess.run(["sh", script, "sync"], env=env, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            with open(ext_path, encoding="utf-8") as fh:
                self.assertEqual(ext, fh.read())
            os.makedirs(os.path.join(root, "usr/lib/kwick/kernels/7.3.6-kwick"))
            os.makedirs(os.path.join(root, "lib/modules/7.3.6-kwick/dtb/rockchip"))
            with open(os.path.join(root, "usr/lib/kwick/kernels/7.3.6-kwick/vmlinuz"), "wb") as fh:
                fh.write(b"arm64-kernel-7.3.6")
            with open(os.path.join(root, "lib/modules/7.3.6-kwick/dtb/rockchip/rk3588-rock-5b.dtb"), "wb") as fh:
                fh.write(b"rk3588-rock-5b-dtb-v2")
            subprocess.run(["sh", script, "install", "7.3.6-kwick"], env=env, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            with open(ext_path, encoding="utf-8") as fh:
                ext2 = fh.read()
            self.assertIn("LINUX /vmlinuz-7.3.6-kwick", ext2)
            self.assertIn("LABEL kwickos-previous", ext2)
            self.assertIn("LINUX /vmlinuz-7.3.5-kwick", ext2)

    def test_amlogic_console_detection(self):
        if shutil.which("sh") is None:
            self.skipTest("sh not available")
        with tempfile.TemporaryDirectory() as td:
            root = os.path.join(td, "root")
            boot = os.path.join(root, "boot")
            compat = os.path.join(td, "compatible")
            os.makedirs(os.path.join(root, "usr/share/kwick/sbc"))
            os.makedirs(os.path.join(root, "usr/lib/kwick/kernels/7.3.5-kwick/dtbs/amlogic"))
            shutil.copy(os.path.join(REPO, "sbc/boards.json"), os.path.join(root, "usr/share/kwick/sbc/boards.json"))
            with open(compat, "wb") as fh:
                fh.write(b"radxa,zero\x00amlogic,g12a\x00")
            with open(os.path.join(root, "usr/lib/kwick/kernels/7.3.5-kwick/vmlinuz"), "wb") as fh:
                fh.write(b"arm64-kernel")
            with open(os.path.join(root, "usr/lib/kwick/kernels/7.3.5-kwick/dtbs/amlogic/meson-g12a-radxa-zero.dtb"), "wb") as fh:
                fh.write(b"dtb")
            env = os.environ.copy()
            env.update({
                "KWICK_SBC_ROOT": root,
                "KWICK_SBC_BOOT": boot,
                "KWICK_SBC_COMPAT": compat,
                "KWICK_SBC_ROOT_SPEC": "PARTUUID=abcd-1234",
            })
            script = os.path.join(REPO, "sbc/rootfs/usr/sbin/kwick-sbc-boot")
            subprocess.run(["sh", script, "sync"], env=env, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            with open(os.path.join(boot, "extlinux/extlinux.conf"), encoding="utf-8") as fh:
                ext = fh.read()
            self.assertIn("console=ttyAML0,115200 console=tty0 root=PARTUUID=abcd-1234", ext)
            self.assertIn("FDT /dtbs/7.3.5-kwick/amlogic/meson-g12a-radxa-zero.dtb", ext)

    def test_orangepi_rv_sync_and_extlinux(self):
        if shutil.which("sh") is None:
            self.skipTest("sh not available")
        with tempfile.TemporaryDirectory() as td:
            root = os.path.join(td, "root")
            boot = os.path.join(root, "boot")
            os.makedirs(os.path.join(root, "usr/share/kwick/sbc"))
            os.makedirs(os.path.join(root, "usr/lib/kwick/kernels/7.3.11-kwick/dtbs/starfive"))
            shutil.copy(os.path.join(REPO, "sbc/boards.json"), os.path.join(root, "usr/share/kwick/sbc/boards.json"))
            with open(os.path.join(root, "usr/lib/kwick/kernels/7.3.11-kwick/vmlinuz"), "wb") as fh:
                fh.write(b"riscv64-kernel")
            with open(os.path.join(root, "usr/lib/kwick/kernels/7.3.11-kwick/dtbs/starfive/jh7110-orangepi-rv.dtb"), "wb") as fh:
                fh.write(b"jh7110-orangepi-rv-dtb")
            env = os.environ.copy()
            env.update({
                "KWICK_SBC_ROOT": root,
                "KWICK_SBC_BOOT": boot,
                "KWICK_SBC_ROOT_SPEC": "LABEL=kwick-root",
            })
            script = os.path.join(REPO, "sbc/rootfs/usr/sbin/kwick-sbc-boot")
            det = subprocess.run(["sh", script, "detect", "--board", "orangepi-rv"], env=env, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            self.assertIn("orangepi-rv", det.stdout)
            self.assertIn("starfive/jh7110-orangepi-rv.dtb", det.stdout)
            self.assertIn("ttyS0,115200", det.stdout)
            subprocess.run(["sh", script, "sync", "--board", "orangepi-rv"], env=env, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            with open(os.path.join(boot, "extlinux/extlinux.conf"), encoding="utf-8") as fh:
                ext = fh.read()
            self.assertIn("LINUX /vmlinuz-7.3.11-kwick", ext)
            self.assertIn("FDT /dtbs/7.3.11-kwick/starfive/jh7110-orangepi-rv.dtb", ext)
            self.assertIn("earlycon=sbi console=ttyS0,115200 console=tty0 root=LABEL=kwick-root", ext)


class ShellSyntaxAndIntegrationTest(unittest.TestCase):
    def test_shell_syntax(self):
        sh_files = [
            "sbc/rootfs/usr/sbin/kwick-sbc-boot",
            "rpi/rootfs/usr/sbin/kwick-rpi-boot",
            "rootfs/usr/sbin/kwick-install",
        ]
        bash_files = [
            "scripts/mksbcimage.sh",
            "scripts/mkrpiimage.sh",
        ]
        if shutil.which("sh") is not None:
            for rel in sh_files:
                r = subprocess.run(["sh", "-n", os.path.join(REPO, rel)], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
                self.assertEqual(r.returncode, 0, f"sh -n failed on {rel}: {r.stderr}")
        if shutil.which("bash") is not None:
            for rel in bash_files:
                r = subprocess.run(["bash", "-n", os.path.join(REPO, rel)], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
                self.assertEqual(r.returncode, 0, f"bash -n failed on {rel}: {r.stderr}")

    def test_kwick_install_sbc_hooks_and_safety(self):
        src = read_text("rootfs/usr/sbin/kwick-install")
        self.assertIn("apt_safe_check()", src)
        self.assertIn("sbc_kind()", src)
        self.assertIn("copy_dtbs()", src)
        self.assertIn("sbc_setup_boot()", src)
        self.assertIn("raspberrypi,*", src)
        self.assertIn("radxa,*", src)
        self.assertIn("rockchip,*", src)
        self.assertIn("amlogic,*", src)
        self.assertIn("allwinner,*", src)
        self.assertIn("kwick-rpi-boot", src)
        self.assertIn("kwick-sbc-boot", src)

    def test_mksbcimage_structure(self):
        src = read_text("scripts/mksbcimage.sh")
        self.assertIn("GAP_MIB=16", src)
        self.assertIn("first-lba: 32768", src)
        self.assertIn("--arch", src)
        self.assertIn("BOOTAA64.EFI", src)
        self.assertIn("BOOTRISCV64.EFI", src)
        self.assertIn("72EC70A6-CF74-40E6-BD49-4BDA08E8F224", src)
        self.assertIn("mkkernelpkg.sh", src)
        self.assertIn("fetch-firmware.sh", src)
        self.assertIn("extlinux/extlinux.conf", src)
        self.assertIn("--uboot-idbloader", src)
        self.assertIn("--uboot-itb", src)
        self.assertIn("--uboot-bin", src)
        self.assertIn("seek=64", src)
        self.assertIn("seek=16384", src)

    def test_docs_exist_and_linked(self):
        sbc_doc = read_text("docs/SBC.md")
        hw_doc = read_text("docs/HARDWARE.md")
        self.assertIn("Radxa ROCK 5B", sbc_doc)
        self.assertIn("kwick-sbc-boot", sbc_doc)
        self.assertIn("scripts/mksbcimage.sh", sbc_doc)
        self.assertIn("SBC.md", hw_doc)

    def test_zero_comments_in_owned_code_files(self):
        owned = [
            "config/kernel/arm64.config",
            "config/kernel/debian-arm64.config",
            "config/kernel/generic-riscv64.config",
            "config/kernel/rpi.config",
            "rpi/boot/config.txt",
            "rpi/boot/cmdline.txt",
            "rpi/rootfs/usr/sbin/kwick-rpi-boot",
            "sbc/rootfs/usr/sbin/kwick-sbc-boot",
            "scripts/mkrpiimage.sh",
            "scripts/mksbcimage.sh",
            "tests/test_sbc_rpi.py",
        ]
        bad_prefix = re.compile(r"^\s*(?:#|//|/[*]|<!--)")
        for rel in owned:
            lines = read_text(rel).splitlines()
            for idx, line in enumerate(lines, 1):
                if idx == 1 and line.startswith("#!"):
                    continue
                self.assertIsNone(bad_prefix.match(line), f"comment line at {rel}:{idx}: {line}")


if __name__ == "__main__":
    unittest.main()
