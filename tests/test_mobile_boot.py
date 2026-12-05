import hashlib
import json
import os
import re
import shutil
import stat
import struct
import subprocess
import sys
import tempfile
import unittest

REPO = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
MOBILE_DIR = os.path.join(REPO, "mobile")
DEVICES_JSON = os.path.join(MOBILE_DIR, "devices.json")
BUILD_BOOTIMG = os.path.join(MOBILE_DIR, "build-bootimg.py")
PHONE_FLASH = os.path.join(REPO, "rootfs", "usr", "bin", "kwick-phone-flash")
MKMOBILE = os.path.join(REPO, "scripts", "mkmobileimage.sh")
GROWROOT = os.path.join(MOBILE_DIR, "rootfs", "usr", "lib", "kwick", "mobile-growroot")
USB_GADGET = os.path.join(MOBILE_DIR, "rootfs", "usr", "lib", "kwick", "mobile-usb-gadget")
TOUCH_CFG = os.path.join(MOBILE_DIR, "rootfs", "etc", "skel", ".config", "kwick", "touch")
KWINRC_CFG = os.path.join(MOBILE_DIR, "rootfs", "etc", "skel", ".config", "kwinrc")
MOBILE_MARKER = os.path.join(MOBILE_DIR, "rootfs", "etc", "kwick", "mobile-mode")
NM_USB_CFG = os.path.join(MOBILE_DIR, "rootfs", "etc", "NetworkManager", "conf.d", "60-kwick-mobile-usb.conf")


def run_cmd(cmd, env=None):
    merged_env = os.environ.copy()
    if env:
        merged_env.update(env)
    return subprocess.run(cmd, capture_output=True, text=True, env=merged_env)


class MobileDeviceCatalogTests(unittest.TestCase):
    def test_devices_json_schema_and_entries(self):
        with open(DEVICES_JSON, "r", encoding="utf-8") as f:
            catalog = json.load(f)
        self.assertIn("devices", catalog)
        devices = catalog["devices"]
        self.assertGreaterEqual(len(devices), 14)

        required_fields = [
            "id",
            "name",
            "vendor",
            "soc",
            "dtb",
            "flash_method",
            "header_version",
            "pagesize",
            "base",
            "kernel_offset",
            "ramdisk_offset",
            "second_offset",
            "tags_offset",
            "dtb_offset",
            "cmdline",
            "gpu",
            "modem",
            "slots",
            "rootfs_partition",
            "notes",
        ]
        by_id = {}
        for dev in devices:
            for key in required_fields:
                self.assertIn(key, dev, "missing %s in %s" % (key, dev.get("id")))
            self.assertNotIn(dev["id"], by_id, "duplicate device id %s" % dev["id"])
            by_id[dev["id"]] = dev
            self.assertIn(dev["slots"], ("a/b", "single"))
            self.assertIn(dev["rootfs_partition"], ("userdata", "system", "sd"))
            self.assertIn(dev["header_version"], (0, 1, 2, 3, 4))
            self.assertIn(dev["pagesize"], (2048, 4096))
            for addr_key in ("base", "kernel_offset", "ramdisk_offset", "second_offset", "tags_offset", "dtb_offset"):
                self.assertRegex(dev[addr_key], r"^0x[0-9a-fA-F]+$")

        expected_ids = [
            "oneplus-enchilada",
            "oneplus-fajita",
            "xiaomi-beryllium",
            "google-sargo",
            "shift-axolotl",
            "fairphone-fp4",
            "xiaomi-nabu",
            "oneplus-hotdogb",
            "generic-msm8953",
            "pine64-pinephone",
            "pine64-pinephonepro",
            "purism-librem5",
            "generic-qcom-uefi",
            "generic-android-fastboot",
        ]
        for dev_id in expected_ids:
            self.assertIn(dev_id, by_id)

        ench = by_id["oneplus-enchilada"]
        self.assertEqual(ench["dtb"], "qcom/sdm845-oneplus-enchilada.dtb")
        self.assertEqual(ench["header_version"], 2)
        self.assertEqual(ench["pagesize"], 4096)
        self.assertEqual(ench["flash_method"], "fastboot")


class BootImgBuilderTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="kwick-bootimg-test-")
        self.kernel_path = os.path.join(self.tmp, "Image.gz")
        self.ramdisk_path = os.path.join(self.tmp, "initramfs.cpio.gz")
        self.dtb_path = os.path.join(self.tmp, "board.dtb")
        self.sig_path = os.path.join(self.tmp, "sig.bin")
        self.kernel_bytes = b"\x1f\x8bKERNEL_PAYLOAD_DATA" * 300
        self.ramdisk_bytes = b"\x1f\x8bRAMDISK_PAYLOAD_DATA" * 180
        self.dtb_bytes = b"\xd0\x0d\xfe\xedDTB_PAYLOAD_DATA" * 90
        self.sig_bytes = b"BOOT_SIG_V4_DATA" * 32
        with open(self.kernel_path, "wb") as f:
            f.write(self.kernel_bytes)
        with open(self.ramdisk_path, "wb") as f:
            f.write(self.ramdisk_bytes)
        with open(self.dtb_path, "wb") as f:
            f.write(self.dtb_bytes)
        with open(self.sig_path, "wb") as f:
            f.write(self.sig_bytes)

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_pack_and_inspect_v2_with_dtb(self):
        out_img = os.path.join(self.tmp, "boot-v2.img")
        res = run_cmd([
            sys.executable,
            BUILD_BOOTIMG,
            "--kernel", self.kernel_path,
            "--initrd", self.ramdisk_path,
            "--dtb", self.dtb_path,
            "--header-version", "2",
            "--pagesize", "4096",
            "--base", "0x00000000",
            "--kernel-offset", "0x00008000",
            "--ramdisk-offset", "0x01000000",
            "--second-offset", "0x00f00000",
            "--tags-offset", "0x00000100",
            "--dtb-offset", "0x01f00000",
            "--cmdline", "root=LABEL=kwick-root rw quiet",
            "-o", out_img,
        ])
        self.assertEqual(res.returncode, 0, res.stderr)

        with open(out_img, "rb") as f:
            raw = f.read()

        self.assertEqual(len(raw) % 4096, 0)
        hdr = struct.unpack_from("<8s10I16s512s32s1024sIQIIQ", raw, 0)
        magic = hdr[0]
        ksize, kaddr, rsize, raddr, ssize, saddr, taddr, psize, hv, osver = hdr[1:11]
        cmdline_main = hdr[12].split(b"\x00", 1)[0].decode("utf-8")
        stored_id = hdr[13]
        rec_size, rec_off, hdr_size, dtb_size, dtb_addr = hdr[15:20]

        self.assertEqual(magic, b"ANDROID!")
        self.assertEqual(hv, 2)
        self.assertEqual(psize, 4096)
        self.assertEqual(hdr_size, 1660)
        self.assertEqual(ksize, len(self.kernel_bytes))
        self.assertEqual(kaddr, 0x00008000)
        self.assertEqual(rsize, len(self.ramdisk_bytes))
        self.assertEqual(raddr, 0x01000000)
        self.assertEqual(ssize, 0)
        self.assertEqual(taddr, 0x00000100)
        self.assertEqual(rec_size, 0)
        self.assertEqual(dtb_size, len(self.dtb_bytes))
        self.assertEqual(dtb_addr, 0x01F00000)
        self.assertEqual(cmdline_main, "root=LABEL=kwick-root rw quiet")

        sha = hashlib.sha1()
        for blob in (self.kernel_bytes, self.ramdisk_bytes, b"", b"", self.dtb_bytes):
            sha.update(blob)
            sha.update(struct.pack("<I", len(blob)))
        self.assertEqual(stored_id[:20], sha.digest())

        insp = run_cmd([sys.executable, BUILD_BOOTIMG, "--inspect", out_img, "--json"])
        self.assertEqual(insp.returncode, 0, insp.stderr)
        info = json.loads(insp.stdout)
        self.assertEqual(info["magic"], "ANDROID!")
        self.assertEqual(info["header_version"], 2)
        self.assertEqual(info["dtb_size"], len(self.dtb_bytes))
        self.assertTrue(info["sha1_valid"])
        self.assertTrue(info["page_aligned"])

        corrupt = bytearray(raw)
        corrupt[4096] ^= 0xFF
        corrupt_path = os.path.join(self.tmp, "corrupt.img")
        with open(corrupt_path, "wb") as f:
            f.write(corrupt)
        bad_insp = run_cmd([sys.executable, BUILD_BOOTIMG, "--inspect", corrupt_path])
        self.assertNotEqual(bad_insp.returncode, 0)
        self.assertIn("MISMATCH", bad_insp.stdout)

    def test_pack_v0_and_v2_append_dtb(self):
        out_v0 = os.path.join(self.tmp, "boot-v0.img")
        res0 = run_cmd([
            sys.executable,
            BUILD_BOOTIMG,
            "--kernel", self.kernel_path,
            "--initrd", self.ramdisk_path,
            "--dtb", self.dtb_path,
            "--append-dtb",
            "--header-version", "0",
            "--pagesize", "2048",
            "--base", "0x80000000",
            "-o", out_v0,
        ])
        self.assertEqual(res0.returncode, 0, res0.stderr)
        with open(out_v0, "rb") as f:
            raw0 = f.read()
        self.assertEqual(len(raw0) % 2048, 0)
        magic, ksize, kaddr = struct.unpack_from("<8sII", raw0, 0)
        self.assertEqual(magic, b"ANDROID!")
        self.assertEqual(ksize, len(self.kernel_bytes) + len(self.dtb_bytes))
        self.assertEqual(kaddr, 0x80008000)
        self.assertEqual(raw0[2048 : 2048 + ksize], self.kernel_bytes + self.dtb_bytes)

        out_v2_app = os.path.join(self.tmp, "boot-v2-append.img")
        res2 = run_cmd([
            sys.executable,
            BUILD_BOOTIMG,
            "--kernel", self.kernel_path,
            "--initrd", self.ramdisk_path,
            "--dtb", self.dtb_path,
            "--append-dtb",
            "--header-version", "2",
            "--pagesize", "4096",
            "-o", out_v2_app,
        ])
        self.assertEqual(res2.returncode, 0, res2.stderr)
        insp = run_cmd([sys.executable, BUILD_BOOTIMG, "--inspect", out_v2_app, "--json"])
        self.assertEqual(insp.returncode, 0, insp.stderr)
        info = json.loads(insp.stdout)
        self.assertEqual(info["kernel_size"], len(self.kernel_bytes) + len(self.dtb_bytes))
        self.assertEqual(info["dtb_size"], 0)
        self.assertTrue(info["sha1_valid"])

    def test_pack_and_inspect_v4(self):
        out_v4 = os.path.join(self.tmp, "boot-v4.img")
        res = run_cmd([
            sys.executable,
            BUILD_BOOTIMG,
            "--kernel", self.kernel_path,
            "--initrd", self.ramdisk_path,
            "--signature", self.sig_path,
            "--header-version", "4",
            "--pagesize", "4096",
            "--os-version", "14.0.0",
            "--os-patch-level", "2026-06",
            "--cmdline", "root=LABEL=kwick-root rw console=ttyMSM0",
            "-o", out_v4,
        ])
        self.assertEqual(res.returncode, 0, res.stderr)

        with open(out_v4, "rb") as f:
            raw = f.read()
        self.assertEqual(len(raw) % 4096, 0)
        magic, ksize, rsize, osver, hdr_size, _, hv, cmd_raw, sig_size = struct.unpack_from(
            "<8s4I16sI1536sI", raw, 0
        )
        self.assertEqual(magic, b"ANDROID!")
        self.assertEqual(hv, 4)
        self.assertEqual(hdr_size, 1584)
        self.assertEqual(ksize, len(self.kernel_bytes))
        self.assertEqual(rsize, len(self.ramdisk_bytes))
        self.assertEqual(sig_size, len(self.sig_bytes))
        self.assertGreater(osver, 0)
        self.assertEqual(cmd_raw.split(b"\x00", 1)[0].decode("utf-8"), "root=LABEL=kwick-root rw console=ttyMSM0")

        insp = run_cmd([sys.executable, BUILD_BOOTIMG, "--inspect", out_v4, "--json"])
        self.assertEqual(insp.returncode, 0, insp.stderr)
        info = json.loads(insp.stdout)
        self.assertEqual(info["header_version"], 4)
        self.assertEqual(info["signature_size"], len(self.sig_bytes))
        self.assertEqual(info["os_version"]["version"], "14.0.0")
        self.assertEqual(info["os_version"]["patch_level"], "2026-06")
        self.assertTrue(info["page_aligned"])


class MobileRootfsDefaultsTests(unittest.TestCase):
    def test_mobile_mode_seeded_on_by_default(self):
        with open(TOUCH_CFG, "r", encoding="utf-8") as f:
            touch_lines = set(line.strip() for line in f if line.strip())
        for expected in (
            "tablet=on",
            "tabletnow=yes",
            "homescreen=on",
            "osk=on",
            "targets=on",
            "size=standard",
            "rotation=auto",
            "apps=on",
            "swipes=on",
            "edges=on",
        ):
            self.assertIn(expected, touch_lines)

        with open(KWINRC_CFG, "r", encoding="utf-8") as f:
            kwinrc = f.read()
        self.assertIn("[Input]", kwinrc)
        self.assertIn("TabletMode=on", kwinrc)
        self.assertIn("[Windows]", kwinrc)
        self.assertIn("BorderlessMaximizedWindows=true", kwinrc)

        self.assertTrue(os.path.isfile(MOBILE_MARKER))
        with open(NM_USB_CFG, "r", encoding="utf-8") as f:
            nm = f.read()
        self.assertIn("unmanaged-devices=interface-name:usb0", nm)
        self.assertIn("type:wifi,type:gsm,type:cdma", nm)


class PhoneFlashCLITests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="kwick-flash-test-")
        self.kernel_path = os.path.join(self.tmp, "Image.gz")
        self.initrd_path = os.path.join(self.tmp, "initrd.img")
        self.dtb_path = os.path.join(self.tmp, "enchilada.dtb")
        self.rootfs_simg = os.path.join(self.tmp, "kwickos-arm64-mobile.simg")
        self.boot_img = os.path.join(self.tmp, "boot.img")
        self.log_path = os.path.join(self.tmp, "fastboot.log")
        with open(self.kernel_path, "wb") as f:
            f.write(b"KERNEL" * 512)
        with open(self.initrd_path, "wb") as f:
            f.write(b"INITRD" * 256)
        with open(self.dtb_path, "wb") as f:
            f.write(b"\xd0\x0d\xfe\xedDTB" * 128)
        with open(self.rootfs_simg, "wb") as f:
            f.write(b"SPARSE_IMG" * 128)
        self.stub_fastboot = self._create_stub_fastboot()

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def _create_stub_fastboot(self):
        stub_py = os.path.join(self.tmp, "stub_fastboot.py")
        with open(stub_py, "w", encoding="utf-8") as f:
            f.write(
                "#!/usr/bin/env python3\n"
                "import os, sys\n"
                "log = os.environ.get('STUB_LOG')\n"
                "if log:\n"
                "    with open(log, 'a', encoding='utf-8') as lf:\n"
                "        lf.write(' '.join(sys.argv[1:]) + '\\n')\n"
                "args = sys.argv[1:]\n"
                "if args and args[0] == '-s':\n"
                "    args = args[2:]\n"
                "if args == ['devices']:\n"
                "    print(os.environ.get('STUB_DEVICES', 'SN123456\\tfastboot'))\n"
                "    sys.exit(0)\n"
                "if args == ['getvar', 'product']:\n"
                "    print('product: ' + os.environ.get('STUB_PRODUCT', 'enchilada'), file=sys.stderr)\n"
                "    sys.exit(0)\n"
                "if args == ['getvar', 'unlocked']:\n"
                "    print('unlocked: ' + os.environ.get('STUB_UNLOCKED', 'yes'), file=sys.stderr)\n"
                "    sys.exit(0)\n"
                "if args and args[0] in ('boot', 'flash'):\n"
                "    print('OKAY', file=sys.stderr)\n"
                "    sys.exit(0)\n"
                "sys.exit(1)\n"
            )
        if os.name == "nt":
            wrapper = os.path.join(self.tmp, "fastboot.cmd")
            with open(wrapper, "w", encoding="utf-8") as f:
                f.write('@"%s" "%s" %%*\r\n' % (sys.executable, stub_py))
            return wrapper
        os.chmod(stub_py, os.stat(stub_py).st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
        return stub_py

    def _build_boot(self):
        res = run_cmd([
            sys.executable,
            PHONE_FLASH,
            "build-boot",
            "--device", "oneplus-enchilada",
            "--kernel", self.kernel_path,
            "--initrd", self.initrd_path,
            "--dtb", self.dtb_path,
            "--cmdline", "console=ttyMSM0,115200n8",
            "-o", self.boot_img,
        ])
        self.assertEqual(res.returncode, 0, res.stderr)

    def test_list_info_build_inspect_dryrun(self):
        res_list = run_cmd([sys.executable, PHONE_FLASH, "list", "--json"])
        self.assertEqual(res_list.returncode, 0, res_list.stderr)
        listed = json.loads(res_list.stdout)
        self.assertTrue(any(d["id"] == "oneplus-enchilada" for d in listed))

        res_info = run_cmd([sys.executable, PHONE_FLASH, "info", "oneplus-enchilada"])
        self.assertEqual(res_info.returncode, 0, res_info.stderr)
        self.assertIn("SDM845", res_info.stdout)
        self.assertIn("qcom/sdm845-oneplus-enchilada.dtb", res_info.stdout)

        res_bad = run_cmd([sys.executable, PHONE_FLASH, "info", "nonexistent-phone"])
        self.assertNotEqual(res_bad.returncode, 0)

        self._build_boot()
        res_insp = run_cmd([sys.executable, PHONE_FLASH, "inspect", self.boot_img, "--json"])
        self.assertEqual(res_insp.returncode, 0, res_insp.stderr)
        info = json.loads(res_insp.stdout)
        self.assertTrue(info["sha1_valid"])
        self.assertIn("console=ttyMSM0,115200n8", info["cmdline"])

        res_boot_dry = run_cmd([
            sys.executable, PHONE_FLASH, "boot",
            "--device", "oneplus-enchilada",
            "--boot-img", self.boot_img,
            "--dry-run",
        ])
        self.assertEqual(res_boot_dry.returncode, 0, res_boot_dry.stderr)
        self.assertIn("fastboot boot", res_boot_dry.stdout)

        res_flash_dry = run_cmd([
            sys.executable, PHONE_FLASH, "flash",
            "--device", "oneplus-enchilada",
            "--boot-img", self.boot_img,
            "--rootfs-img", self.rootfs_simg,
            "--slot", "a",
            "--dry-run",
        ])
        self.assertEqual(res_flash_dry.returncode, 0, res_flash_dry.stderr)
        self.assertIn("flash boot_a", res_flash_dry.stdout)
        self.assertIn("flash userdata", res_flash_dry.stdout)

        generic_v4 = os.path.join(self.tmp, "generic-v4.img")
        res_gen = run_cmd([
            sys.executable, PHONE_FLASH, "build-boot",
            "--device", "generic-android-fastboot",
            "--kernel", self.kernel_path,
            "--initrd", self.initrd_path,
            "--header-version", "4",
            "--pagesize", "4096",
            "-o", generic_v4,
        ])
        self.assertEqual(res_gen.returncode, 0, res_gen.stderr)
        res_gen_insp = run_cmd([sys.executable, PHONE_FLASH, "inspect", generic_v4, "--json"])
        self.assertEqual(res_gen_insp.returncode, 0, res_gen_insp.stderr)
        self.assertEqual(json.loads(res_gen_insp.stdout)["header_version"], 4)

    def test_stubbed_fastboot_safety_and_sequences(self):
        self._build_boot()
        base_env = {
            "KWICK_FASTBOOT_BIN": self.stub_fastboot,
            "STUB_LOG": self.log_path,
        }

        res_mismatch = run_cmd(
            [
                sys.executable, PHONE_FLASH, "boot",
                "--device", "oneplus-enchilada",
                "--boot-img", self.boot_img,
            ],
            env={**base_env, "STUB_PRODUCT": "sargo"},
        )
        self.assertNotEqual(res_mismatch.returncode, 0)
        self.assertIn("product mismatch", res_mismatch.stderr)

        res_no_yes = run_cmd(
            [
                sys.executable, PHONE_FLASH, "flash",
                "--device", "oneplus-enchilada",
                "--boot-img", self.boot_img,
            ],
            env={**base_env, "STUB_PRODUCT": "enchilada", "STUB_UNLOCKED": "yes"},
        )
        self.assertNotEqual(res_no_yes.returncode, 0)
        self.assertIn("--yes", res_no_yes.stderr)

        res_locked = run_cmd(
            [
                sys.executable, PHONE_FLASH, "flash",
                "--device", "oneplus-enchilada",
                "--boot-img", self.boot_img,
                "--yes",
            ],
            env={**base_env, "STUB_PRODUCT": "enchilada", "STUB_UNLOCKED": "no"},
        )
        self.assertNotEqual(res_locked.returncode, 0)
        self.assertIn("locked", res_locked.stderr)

        if os.path.exists(self.log_path):
            os.remove(self.log_path)
        res_boot_ok = run_cmd(
            [
                sys.executable, PHONE_FLASH, "boot",
                "--device", "oneplus-enchilada",
                "--boot-img", self.boot_img,
            ],
            env={**base_env, "STUB_PRODUCT": "enchilada"},
        )
        self.assertEqual(res_boot_ok.returncode, 0, res_boot_ok.stderr)
        with open(self.log_path, "r", encoding="utf-8") as f:
            boot_log = [line.strip() for line in f if line.strip()]
        self.assertEqual(boot_log, [
            "devices",
            "getvar product",
            "boot %s" % self.boot_img,
        ])

        os.remove(self.log_path)
        res_flash_ok = run_cmd(
            [
                sys.executable, PHONE_FLASH, "flash",
                "--device", "oneplus-enchilada",
                "--boot-img", self.boot_img,
                "--rootfs-img", self.rootfs_simg,
                "--slot", "b",
                "--yes",
            ],
            env={**base_env, "STUB_PRODUCT": "enchilada", "STUB_UNLOCKED": "yes"},
        )
        self.assertEqual(res_flash_ok.returncode, 0, res_flash_ok.stderr)
        with open(self.log_path, "r", encoding="utf-8") as f:
            flash_log = [line.strip() for line in f if line.strip()]
        self.assertEqual(flash_log, [
            "devices",
            "getvar product",
            "getvar unlocked",
            "flash boot_b %s" % self.boot_img,
            "flash userdata %s" % self.rootfs_simg,
        ])


class CodeHygieneTests(unittest.TestCase):
    def test_zero_comments_in_mobile_code(self):
        code_files = [
            BUILD_BOOTIMG,
            PHONE_FLASH,
            MKMOBILE,
            GROWROOT,
            USB_GADGET,
            NM_USB_CFG,
            TOUCH_CFG,
            KWINRC_CFG,
            os.path.abspath(__file__),
        ]
        comment_re = re.compile(r"^\s*#")
        for path in code_files:
            with open(path, "r", encoding="utf-8") as f:
                lines = f.read().splitlines()
            for idx, line in enumerate(lines, 1):
                if idx == 1 and line.startswith("#!"):
                    continue
                self.assertIsNone(
                    comment_re.match(line),
                    "found comment line in %s:%d: %s" % (path, idx, line),
                )

    def test_shell_syntax_when_available(self):
        sh_bin = shutil.which("sh")
        bash_bin = shutil.which("bash")
        if sh_bin and os.name != "nt":
            for script in (GROWROOT, USB_GADGET):
                res = run_cmd([sh_bin, "-n", script])
                self.assertEqual(res.returncode, 0, "%s: %s" % (script, res.stderr))
        if bash_bin and os.name != "nt":
            res = run_cmd([bash_bin, "-n", MKMOBILE])
            self.assertEqual(res.returncode, 0, "%s: %s" % (MKMOBILE, res.stderr))


if __name__ == "__main__":
    unittest.main()
