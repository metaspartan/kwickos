import hashlib
import os
import re
import shutil
import stat
import subprocess
import tempfile
import unittest

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
KWICK_INSTALL = os.path.join(ROOT, "rootfs", "usr", "sbin", "kwick-install")
KWICK_TUI = os.path.join(ROOT, "rootfs", "usr", "sbin", "kwick-installer-tui")
OUTPUT_SCALE = os.path.join(ROOT, "desktop", "rootfs", "usr", "lib", "kwick", "output-scale")
KWICK_TOUCH = os.path.join(ROOT, "desktop", "rootfs", "usr", "bin", "kwick-touch")
KWICK_RPI_BOOT = os.path.join(ROOT, "rpi", "rootfs", "usr", "sbin", "kwick-rpi-boot")
MKUPDATEPKG = os.path.join(ROOT, "scripts", "mkupdatepkg.sh")
MKDESKTOPPKG = os.path.join(ROOT, "scripts", "mkdesktoppkg.sh")
MKDESKTOP_ISO = os.path.join(ROOT, "scripts", "mkdesktop-iso.sh")
INST_QML = os.path.join(ROOT, "desktop", "rootfs", "usr", "share", "kwick", "installer", "Inst.qml")
PDISK_QML = os.path.join(ROOT, "desktop", "rootfs", "usr", "share", "kwick", "installer", "PDisk.qml")
PACCOUNT_QML = os.path.join(ROOT, "desktop", "rootfs", "usr", "share", "kwick", "installer", "PAccount.qml")
PARTS_SH = os.path.join(ROOT, "desktop", "rootfs", "usr", "share", "kwick", "installer", "helpers", "parts.sh")


def read_text(path):
    with open(path, encoding="utf-8") as f:
        return f.read().replace("\r\n", "\n")


def kwick_install_lib():
    src = read_text(KWICK_INSTALL)
    marker = "\nCMD=${1:-}\n"
    idx = src.index(marker)
    return src[:idx] + "\n"


def extract_heredoc(path, start_marker, end_token):
    text = read_text(path)
    idx = text.index(start_marker)
    rest = text[idx + len(start_marker):]
    end = rest.index("\n" + end_token + "\n")
    return rest[:end] + "\n"


def run_sh(script, env=None):
    merged = os.environ.copy()
    if env:
        merged.update(env)
    return subprocess.run(["sh", "-c", script], capture_output=True, text=True, env=merged)


class InstallerUpgradeAuditTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="kwick-audit-")
        self.lib_path = os.path.join(self.tmp, "ki-lib.sh")
        with open(self.lib_path, "w", encoding="utf-8") as f:
            f.write(kwick_install_lib())

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_cfg_live_wifi_filters_and_sanitizes(self):
        nm_src = os.path.join(self.tmp, "live-nm")
        target = os.path.join(self.tmp, "target")
        os.makedirs(nm_src)
        os.makedirs(os.path.join(target, "etc", "NetworkManager"))

        files = {
            "HomeNet.nmconnection": (
                "[connection]\nid=HomeNet\ntype=wifi\npermissions=user:kwick:;\n\n"
                "[wifi]\nmode=infrastructure\nssid=HomeNet\n\n"
                "[wifi-security]\nkey-mgmt=wpa-psk\npsk=secret123\n"
            ),
            "Cafe Wi-Fi 5G.nmconnection": (
                "[connection]\nid=Cafe Wi-Fi 5G\ntype=wifi\n\n"
                "[wifi]\nmode=infrastructure\nssid=Cafe Wi-Fi 5G\n\n"
                "[wifi-security]\nkey-mgmt=wpa-psk\npsk=latte\n"
            ),
            "WorkVPN.nmconnection": (
                "[connection]\nid=WorkVPN\ntype=vpn\n\n[vpn]\nservice-type=org.freedesktop.NetworkManager.openvpn\n"
            ),
            "Wired.nmconnection": (
                "[connection]\nid=Wired\ntype=802-3-ethernet\n"
            ),
            "MyHotspot.nmconnection": (
                "[connection]\nid=MyHotspot\ntype=wifi\n\n[wifi]\nmode=ap\nssid=MyHotspot\n"
            ),
            "AgentOnly.nmconnection": (
                "[connection]\nid=AgentOnly\ntype=wifi\n\n[wifi]\nmode=infrastructure\n\n"
                "[wifi-security]\nkey-mgmt=wpa-psk\npsk-flags=1\n"
            ),
        }
        for name, content in files.items():
            with open(os.path.join(nm_src, name), "w", encoding="utf-8") as f:
                f.write(content)

        r = run_sh(
            f'. "{self.lib_path}"\nT="{target}"\nKWICK_LIVE_NM_DIR="{nm_src}"\ncfg_live_wifi\n'
        )
        self.assertEqual(r.returncode, 0, r.stderr)

        dst_dir = os.path.join(target, "etc", "NetworkManager", "system-connections")
        copied = sorted(os.listdir(dst_dir))
        self.assertEqual(copied, ["Cafe Wi-Fi 5G.nmconnection", "HomeNet.nmconnection"])

        home_dst = os.path.join(dst_dir, "HomeNet.nmconnection")
        home_text = read_text(home_dst)
        self.assertNotIn("permissions=user:kwick:;", home_text)
        self.assertIn("psk=secret123", home_text)
        self.assertEqual(stat.S_IMODE(os.stat(home_dst).st_mode), 0o600)

        cafe_dst = os.path.join(dst_dir, "Cafe Wi-Fi 5G.nmconnection")
        self.assertIn("ssid=Cafe Wi-Fi 5G", read_text(cafe_dst))
        self.assertEqual(stat.S_IMODE(os.stat(cafe_dst).st_mode), 0o600)

    def test_cfg_swap_and_validation(self):
        target = os.path.join(self.tmp, "swap-target")
        wants = os.path.join(target, "etc", "systemd", "system", "multi-user.target.wants")
        os.makedirs(wants)
        zram_link = os.path.join(wants, "kwick-zram.service")
        swap_link = os.path.join(wants, "kwick-swap.service")

        r = run_sh(f'. "{self.lib_path}"\nT="{target}"\nSWAP=zram\ncfg_swap\n')
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertTrue(os.path.islink(zram_link))

        r = run_sh(f'. "{self.lib_path}"\nT="{target}"\nSWAP=none\ncfg_swap\n')
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertFalse(os.path.lexists(zram_link))

        os.symlink("/usr/lib/systemd/system/kwick-zram.service", zram_link)
        stub_bin = os.path.join(self.tmp, "stub-bin")
        os.makedirs(stub_bin)
        for tool in ("dd", "mkswap"):
            p = os.path.join(stub_bin, tool)
            with open(p, "w", encoding="utf-8") as f:
                f.write("#!/bin/sh\nfor a in \"$@\"; do case $a in of=*) : > \"${a#of=}\" ;; esac; done\nexit 0\n")
            os.chmod(p, 0o755)

        r = run_sh(
            f'PATH="{stub_bin}:$PATH"\n. "{self.lib_path}"\n'
            f'T="{target}"\nLOGF="{self.tmp}/swap.log"\nFS=ext4\nSWAP=file:2G\ncfg_swap\n'
        )
        self.assertEqual(r.returncode, 0, r.stderr + r.stdout)
        self.assertFalse(os.path.lexists(zram_link))
        self.assertTrue(os.path.islink(swap_link))
        self.assertTrue(os.path.isfile(os.path.join(target, "swapfile")))

        for bad_swap in ("file:0G", "file:abc", "file:-2G", "file:2Gfoo"):
            r = run_sh(
                f'. "{self.lib_path}"\n'
                f'MODE=erase\nFS=ext4\nHNAME=kwick\nUSERN=alex\nSWAP="{bad_swap}"\n'
                f'EDITION=desktop\nTZONE=UTC\nLOCALE=en_US.UTF-8\nKEYMAP=us\nvalidate_common\n'
            )
            self.assertNotEqual(r.returncode, 0, f"expected {bad_swap} to fail: {r.stdout}")

        r = run_sh(
            f'. "{self.lib_path}"\n'
            f'MODE=erase\nFS=zfs\nHNAME=kwick\nUSERN=alex\nSWAP=file:2G\n'
            f'EDITION=desktop\nTZONE=UTC\nLOCALE=en_US.UTF-8\nKEYMAP=us\nvalidate_common\n'
        )
        self.assertNotEqual(r.returncode, 0, f"expected zfs+file swap to fail: {r.stdout}")
        self.assertIn("ZFS", r.stdout)

        r = run_sh(
            f'. "{self.lib_path}"\n'
            f'MODE=erase\nFS=ext4\nHNAME=kwick\nUSERN=alex\nSWAP=file:2G\n'
            f'EDITION=desktop\nTZONE=UTC\nLOCALE=en_US.UTF-8\nKEYMAP=us\nvalidate_common\n'
        )
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_make_initrd_has_grep_and_luks_fallback(self):
        if not shutil.which("busybox") or not shutil.which("cpio"):
            self.skipTest("busybox/cpio required")
        work = os.path.join(self.tmp, "initrd-work")
        out_img = os.path.join(self.tmp, "initrd.img")
        extract = os.path.join(self.tmp, "initrd-extract")
        os.makedirs(work)
        os.makedirs(extract)

        r = run_sh(
            f'. "{self.lib_path}"\n'
            f'W="{work}"\nLOGF="{self.tmp}/initrd.log"\nFS=ext4\nENCRYPT=0\n'
            f'make_initrd "{out_img}" 0.0.0-test\n'
        )
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertTrue(os.path.isfile(out_img))

        r2 = run_sh(f'cd "{extract}" && gzip -dc "{out_img}" | cpio -idm 2>/dev/null')
        self.assertEqual(r2.returncode, 0, r2.stderr)
        self.assertTrue(os.path.islink(os.path.join(extract, "bin", "grep")))
        init_text = read_text(os.path.join(extract, "init"))
        self.assertIn('[ "$(cryptsetup luksUUID "$d" 2>/dev/null)" = "$LUKS" ]', init_text)
        self.assertNotIn("cryptsetup luksUUID \"$d\" 2>/dev/null | grep", init_text)
        self.assertIn("echo /dev/console", init_text)
        self.assertIn('for c in $cs; do\n\t\t\t\tstty echo <"$c" 2>/dev/null\n\t\t\tdone', init_text)

    def test_disk_busy_boundary_matching(self):
        mounts = os.path.join(self.tmp, "mounts")
        swaps = os.path.join(self.tmp, "swaps")
        with open(mounts, "w", encoding="utf-8") as f:
            f.write(
                "/dev/sdaa1 /mnt/a ext4 rw 0 0\n"
                "/dev/sda10 /mnt/b ext4 rw 0 0\n"
                "/dev/nvme0n10p1 /mnt/c ext4 rw 0 0\n"
                "/dev/nvme0n10 /mnt/d ext4 rw 0 0\n"
                "/dev/vdb2 /mnt/e ext4 rw 0 0\n"
            )
        with open(swaps, "w", encoding="utf-8") as f:
            f.write("Filename\tType\tSize\tUsed\tPriority\n")

        cases = [
            ("disk_busy sda", True),
            ("disk_busy sdaa", True),
            ("part_busy sda1", False),
            ("part_busy sda10", True),
            ("disk_busy sda1 part", False),
            ("disk_busy sda1", False),
            ("disk_busy nvme0n1", False),
            ("disk_busy nvme0n10", True),
            ("disk_busy vdb", True),
            ("disk_busy vda", False),
        ]
        for call, expected_busy in cases:
            r = run_sh(
                f'. "{self.lib_path}"\n'
                f'KWICK_PROC_MOUNTS="{mounts}"\nKWICK_PROC_SWAPS="{swaps}"\n{call}\n'
            )
            self.assertEqual(r.returncode == 0, expected_busy, f"{call} got rc={r.returncode}")

        with open(mounts, "w", encoding="utf-8") as f:
            f.write("/dev/sdaa1 /mnt/a ext4 rw 0 0\n")
        r = run_sh(
            f'. "{self.lib_path}"\n'
            f'KWICK_PROC_MOUNTS="{mounts}"\nKWICK_PROC_SWAPS="{swaps}"\ndisk_busy sda\n'
        )
        self.assertNotEqual(r.returncode, 0)

    def test_simulated_desktop_upgrade_preserves_customizations(self):
        upd_post = extract_heredoc(MKUPDATEPKG, "deb_script \"$P\" postinst <<'EOT'\n", "EOT")
        desk_post = extract_heredoc(MKDESKTOPPKG, "deb_script \"$P\" postinst <<'EOF'\n", "EOF")

        mkupd_src = read_text(MKUPDATEPKG)
        self.assertIn("kwick-install", mkupd_src)
        self.assertIn("kwick-zram", mkupd_src)
        self.assertIn("zram-setup", mkupd_src)

        mkiso_src = read_text(MKDESKTOP_ISO)
        self.assertIn("/etc/dpkg/dpkg.cfg.d/excludes", mkiso_src)
        self.assertIn("/etc/kpkg.conf", mkiso_src)
        self.assertIn("base-etc-seen", mkiso_src)

        sim = os.path.join(self.tmp, "simroot")
        for d in (
            "etc/dpkg/dpkg.cfg.d",
            "etc/xdg",
            "etc/sudoers.d",
            "etc/kwick",
            "etc/kinit",
            "etc/sddm.conf.d",
            "etc/systemd/system/multi-user.target.wants",
            "usr/share/kwick/base-etc/etc/dpkg/dpkg.cfg.d",
            "usr/share/kwick/base-etc/etc",
            "usr/lib/kwick",
            "usr/lib/systemd/system",
            "var/lib/kwick/update",
            "var/lib/dpkg/info",
        ):
            os.makedirs(os.path.join(sim, d), exist_ok=True)

        with open(os.path.join(sim, "etc", "kwick-edition"), "w", encoding="utf-8") as f:
            f.write("KwickOS Desktop 0.7.18\n")
        with open(os.path.join(sim, "etc", "kwick-release"), "w", encoding="utf-8") as f:
            f.write("KwickOS 0.7.20\n")
        with open(os.path.join(sim, "etc", "kpkg.conf"), "w", encoding="utf-8") as f:
            f.write("[kpkg]\ncolor = auto\n")
        with open(os.path.join(sim, "etc", "kwick", "install.conf"), "w", encoding="utf-8") as f:
            f.write("FS=btrfs\nSWAP=none\n")
        with open(os.path.join(sim, "etc", "sudoers.d", "kwick-steam"), "w", encoding="utf-8") as f:
            f.write("alex ALL=(root) NOPASSWD: /usr/sbin/kwick-gpu steam\n")
        with open(os.path.join(sim, "etc", "xdg", "kwalletrc"), "w", encoding="utf-8") as f:
            f.write("[Wallet]\nEnabled=false\nFirst Use=false\n")
        with open(os.path.join(sim, "usr", "share", "kwick", "kwalletrc"), "w", encoding="utf-8") as f:
            f.write("[Wallet]\nEnabled=true\nFirst Use=false\nPrompt on Open=false\n")

        with open(os.path.join(sim, "usr", "share", "kwick", "base-etc", "etc", "dpkg", "dpkg.cfg.d", "excludes"), "w", encoding="utf-8") as f:
            f.write("path-exclude=/usr/share/doc/*\n")
        with open(os.path.join(sim, "usr", "share", "kwick", "base-etc", "etc", "kpkg.conf"), "w", encoding="utf-8") as f:
            f.write("[kpkg]\nlean-builds = true\n")
        kpkg_cur_md5 = hashlib.md5(b"[kpkg]\ncolor = auto\n").hexdigest()
        with open(os.path.join(sim, "usr", "share", "kwick", "base-etc.md5"), "w", encoding="utf-8") as f:
            f.write(f"{kpkg_cur_md5} /etc/kpkg.conf\n")

        with open(os.path.join(sim, "usr", "lib", "systemd", "system", "kwick-zram.service"), "w", encoding="utf-8") as f:
            f.write("[Unit]\nDescription=zram\n")

        du_stub = os.path.join(sim, "usr", "lib", "kwick", "desktop-units")
        with open(du_stub, "w", encoding="utf-8") as f:
            f.write(
                "#!/bin/sh\n"
                f'ln -sf /usr/lib/systemd/system/kwick-zram.service "{sim}/etc/systemd/system/multi-user.target.wants/kwick-zram.service"\n'
            )
        os.chmod(du_stub, 0o755)
        with open(os.path.join(sim, "usr", "lib", "kwick", "plasma-overlay"), "w", encoding="utf-8") as f:
            f.write("#!/bin/sh\nexit 0\n")
        os.chmod(os.path.join(sim, "usr", "lib", "kwick", "plasma-overlay"), 0o755)

        def rewrite_root(script_text):
            out = script_text
            for pfx in (
                "/etc/",
                "/usr/share/kwick/",
                "/usr/lib/kwick/",
                "/var/lib/kwick/",
                "/var/lib/dpkg/",
                "/var/lib/AccountsService/",
            ):
                out = out.replace(pfx, sim + pfx)
            return out

        upd_block = upd_post.split("mkdir -p /etc/systemd/system/multi-user.target.wants")[0]
        upd_script = os.path.join(self.tmp, "run-upd.sh")
        with open(upd_script, "w", encoding="utf-8") as f:
            f.write(rewrite_root(upd_block))
        r1 = run_sh(f'sh "{upd_script}" configure 0.7.18')
        self.assertEqual(r1.returncode, 0, r1.stdout + r1.stderr)
        self.assertFalse(os.path.exists(os.path.join(sim, "etc", "dpkg", "dpkg.cfg.d", "excludes")))
        self.assertNotIn("lean-builds", read_text(os.path.join(sim, "etc", "kpkg.conf")))

        desk_cut = desk_post.split("if [ -f /usr/share/kwick/faces/kwickos.png ]")[0]
        desk_tail_start = desk_post.index("if [ -d /etc/sudoers.d ]")
        desk_tail_end = desk_post.index("if awk -F:")
        desk_script_body = desk_cut + "\n" + desk_post[desk_tail_start:desk_tail_end]
        desk_script_body = desk_script_body.replace("touch -r /usr /etc/.updated /var/.updated", "true")
        desk_script_body = desk_script_body.replace("command -v kwick-shell", "false")
        desk_script = os.path.join(self.tmp, "run-desk.sh")
        with open(desk_script, "w", encoding="utf-8") as f:
            f.write(rewrite_root(desk_script_body))

        r2 = run_sh(f'sh "{desk_script}" configure 0.7.18')
        self.assertEqual(r2.returncode, 0, r2.stdout + r2.stderr)

        self.assertEqual(
            read_text(os.path.join(sim, "etc", "sudoers.d", "kwick-steam")),
            "alex ALL=(root) NOPASSWD: /usr/sbin/kwick-gpu steam\n",
        )
        self.assertFalse(
            os.path.lexists(os.path.join(sim, "etc", "systemd", "system", "multi-user.target.wants", "kwick-zram.service"))
        )
        self.assertEqual(
            read_text(os.path.join(sim, "etc", "xdg", "kwalletrc")),
            "[Wallet]\nEnabled=true\nFirst Use=false\nPrompt on Open=false\n",
        )

        with open(os.path.join(sim, "etc", "xdg", "kwalletrc"), "w", encoding="utf-8") as f:
            f.write("[Wallet]\nEnabled=false\nCustomKey=keep\n")
        r3 = run_sh(f'sh "{desk_script}" configure 0.7.19')
        self.assertEqual(r3.returncode, 0, r3.stdout + r3.stderr)
        self.assertIn("CustomKey=keep", read_text(os.path.join(sim, "etc", "xdg", "kwalletrc")))

    def test_output_scale_does_not_mark_seen_on_empty_kscreen(self):
        drm = os.path.join(self.tmp, "drm")
        conn = os.path.join(drm, "card0-eDP-1")
        os.makedirs(conn)
        with open(os.path.join(conn, "status"), "w", encoding="utf-8") as f:
            f.write("connected\n")
        with open(os.path.join(conn, "edid"), "wb") as f:
            f.write(b"\x00\xff\xff\xff\xff\xff\xff\x00" + b"\x00" * 120)

        state = os.path.join(self.tmp, "state")
        stub_bin = os.path.join(self.tmp, "ks-bin")
        os.makedirs(stub_bin)
        ks = os.path.join(stub_bin, "kscreen-doctor")
        with open(ks, "w", encoding="utf-8") as f:
            f.write("#!/bin/sh\nexit 0\n")
        os.chmod(ks, 0o755)

        env = {
            "PATH": f"{stub_bin}:{os.environ.get('PATH', '')}",
            "XDG_STATE_HOME": state,
            "KWICK_DRM_DIR": drm,
        }
        r = run_sh(f'sh "{OUTPUT_SCALE}"', env=env)
        self.assertEqual(r.returncode, 0, r.stderr)
        seen_file = os.path.join(state, "kwick", "output-scale")
        self.assertEqual(read_text(seen_file).strip(), "")

        with open(ks, "w", encoding="utf-8") as f:
            f.write(
                "#!/bin/sh\n"
                'if [ "$1" = "-o" ]; then\n'
                "  printf 'Output: 1 eDP-1\\n\\tGeometry: 0,0 1920x1080\\n\\tScale: 1\\n'\n"
                "  exit 0\n"
                "fi\n"
                "exit 0\n"
            )
        os.chmod(ks, 0o755)
        r2 = run_sh(f'sh "{OUTPUT_SCALE}"', env=env)
        self.assertEqual(r2.returncode, 0, r2.stderr)
        self.assertIn("eDP-1:", read_text(seen_file))

    def test_installer_qml_and_parts_contracts(self):
        paccount = read_text(PACCOUNT_QML)
        self.assertNotIn("Jane Appleseed", paccount)
        self.assertIn("Alex Rivera", paccount)

        pdisk = read_text(PDISK_QML)
        self.assertIn("Math.max(0, Inst.disks.length * 172 - 12)", pdisk)
        self.assertRegex(pdisk, r'alongside.*Inst\.encrypt\s*=\s*false')

        inst = read_text(INST_QML)
        self.assertNotIn("/^[a-z0-9]([a-z0-9-]*[a-z0-9])?$/i", inst)
        self.assertIn("/^[a-z0-9]([a-z0-9-]*[a-z0-9])?$/", inst)
        m = re.search(r"minDiskBytes:\s*([0-9eE.+]+)", inst)
        self.assertIsNotNone(m)
        self.assertGreaterEqual(float(m.group(1)), 11e9)
        self.assertIn("onModeChanged: if (!inst.backendMissing && inst.disksLoaded) loadBoot()", inst)
        err_start = inst.index("} else if (code !== 0) {")
        err_branch = inst[err_start:err_start + 400]
        self.assertIn("inst.planBlocking = true", err_branch)

        parts = read_text(PARTS_SH)
        self.assertNotIn('/sys/class/block/"$d"*', parts)
        self.assertIn('/sys/block/"$d"/', parts)

    def test_kwick_rpi_boot_removes_stale_initramfs(self):
        boot = os.path.join(self.tmp, "boot")
        kdir = os.path.join(self.tmp, "kernels")
        fw = os.path.join(self.tmp, "fw")
        share = os.path.join(self.tmp, "share")
        os.makedirs(boot)
        os.makedirs(fw)
        os.makedirs(share)
        os.makedirs(os.path.join(kdir, "7.0.1-kwick-rpi"))
        os.makedirs(os.path.join(kdir, "7.0.2-kwick-rpi"))

        with open(os.path.join(kdir, "7.0.1-kwick-rpi", "vmlinuz"), "wb") as f:
            f.write(b"kernel-1")
        with open(os.path.join(kdir, "7.0.1-kwick-rpi", "initrd.img"), "wb") as f:
            f.write(b"initrd-1")
        with open(os.path.join(kdir, "7.0.2-kwick-rpi", "vmlinuz"), "wb") as f:
            f.write(b"kernel-2")

        env = {
            "KWICK_NOMOUNT": "1",
            "KWICK_RPI_BOOT": boot,
            "KWICK_RPI_FW": fw,
            "KWICK_RPI_SHARE": share,
            "KWICK_KDIR": kdir,
        }
        r1 = run_sh(f'sh "{KWICK_RPI_BOOT}" install 7.0.1-kwick-rpi', env=env)
        self.assertEqual(r1.returncode, 0, r1.stdout + r1.stderr)
        self.assertTrue(os.path.isfile(os.path.join(boot, "initramfs8")))
        self.assertTrue(os.path.isfile(os.path.join(boot, "initramfs_2712")))

        r2 = run_sh(f'sh "{KWICK_RPI_BOOT}" install 7.0.2-kwick-rpi', env=env)
        self.assertEqual(r2.returncode, 0, r2.stdout + r2.stderr)
        self.assertFalse(os.path.exists(os.path.join(boot, "initramfs8")))
        self.assertFalse(os.path.exists(os.path.join(boot, "initramfs_2712")))

    def test_kwick_touch_kde_rotation_and_hyprland_scale(self):
        cfg = os.path.join(self.tmp, "cfg")
        os.makedirs(cfg)
        touch_text = read_text(KWICK_TOUCH)
        self.assertNotIn("preferred,auto,1,transform", touch_text)

        fn_start = touch_text.index("kde_rotation() {")
        fn_end = touch_text.index("\napply_kde() {", fn_start)
        fn_body = touch_text[fn_start:fn_end]

        r_missing = run_sh(f'cfg="{cfg}"\nrotation=locked\n{fn_body}\nkde_rotation\n')
        self.assertNotEqual(r_missing.returncode, 0)

        out_cfg = os.path.join(cfg, "kwinoutputconfig.json")
        with open(out_cfg, "w", encoding="utf-8") as f:
            f.write('[{"autoRotation": "Always"}, {"autoRotation": "InTabletMode"}]\n')
        r_lock = run_sh(f'cfg="{cfg}"\nrotation=locked\n{fn_body}\nkde_rotation\n')
        self.assertEqual(r_lock.returncode, 0, r_lock.stderr)
        res = read_text(out_cfg)
        self.assertNotIn("Always", res)
        self.assertNotIn("InTabletMode", res)
        self.assertEqual(res.count('"autoRotation": "Never"'), 2)

    def test_cfg_users_updates_existing_kwick_user(self):
        target = os.path.join(self.tmp, "user-target")
        os.makedirs(os.path.join(target, "etc"))
        os.makedirs(os.path.join(target, "usr", "bin"))
        os.makedirs(os.path.join(target, "root"))
        bash_bin = os.path.join(target, "usr", "bin", "bash")
        with open(bash_bin, "w", encoding="utf-8") as f:
            f.write("#!/bin/sh\n")
        os.chmod(bash_bin, 0o755)
        with open(os.path.join(target, "etc", "passwd"), "w", encoding="utf-8") as f:
            f.write("root:x:0:0:root:/root:/bin/sh\nkwick:x:1000:1000:KwickOS Live:/home/kwick:/bin/zsh\n")
        with open(os.path.join(target, "etc", "group"), "w", encoding="utf-8") as f:
            f.write("root:x:0:\nkwick:x:1000:\nsudo:x:27:\n")
        with open(os.path.join(target, "etc", "shadow"), "w", encoding="utf-8") as f:
            f.write("root:!:19000:0:99999:7:::\nkwick:!:19000:0:99999:7:::\n")
        with open(os.path.join(target, "etc", "gshadow"), "w", encoding="utf-8") as f:
            f.write("root:*::\nkwick:!::\nsudo:*::\n")
        pw_file = os.path.join(self.tmp, "pw")
        with open(pw_file, "w", encoding="utf-8") as f:
            f.write("secret\n")

        r = run_sh(
            f'. "{self.lib_path}"\n'
            f'set_password() {{ return 0; }}\n'
            f'T="{target}"\nUSERN=kwick\nFULLNAME="Alex Rivera"\nSHELL_CHOICE=bash\n'
            f'EDITION=desktop\nPASSWORD_FILE="{pw_file}"\nLOGF="{self.tmp}/u.log"\ncfg_users\n'
        )
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        passwd = read_text(os.path.join(target, "etc", "passwd"))
        self.assertIn("kwick:x:1000:1000:Alex Rivera:/home/kwick:/bin/bash", passwd)


if __name__ == "__main__":
    unittest.main()
