import os
import re
import tokenize
import unittest

REPO = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))


def read_text(rel):
    with open(os.path.join(REPO, rel), encoding="utf-8") as f:
        return f.read()


class HeadlessServerEditionTest(unittest.TestCase):
    def test_mkheadless_iso_supports_headless_drivers_and_server(self):
        src = read_text("scripts/mkheadless-iso.sh")
        self.assertIn("headless) NAME=headless ;;", src)
        self.assertIn("drivers) NAME=headless-drivers ;;", src)
        self.assertIn("server) NAME=server ;;", src)
        self.assertIn('fetch-firmware.sh" "$ARCH" "$W/root" drivers', src)
        self.assertIn('mkserver-packages.sh" "$ARCH" "$W/root"', src)
        self.assertIn('echo headless > "$W/root/etc/kwick-edition"', src)

    def test_mkserver_packages_installs_ssh_and_server_tooling(self):
        src = read_text("scripts/mkserver-packages.sh")
        for pkg in (
            "openssh-server",
            "openssh-client",
            "sudo",
            "ca-certificates",
            "curl",
            "bash",
            "libc-bin",
            "iproute2",
            "nftables",
            "ethtool",
            "bind9-dnsutils",
            "iputils-ping",
            "tmux",
            "nano",
            "less",
            "htop",
            "rsync",
            "jq",
            "pciutils",
            "usbutils",
            "util-linux",
            "e2fsprogs",
            "dosfstools",
            "fdisk",
            "wireguard-tools",
            "chrony",
            "tar",
            "zstd",
            "gzip",
            "xz-utils",
            "unzip",
        ):
            self.assertIn(pkg, src, pkg)
        self.assertIn("deb_register", src)
        self.assertIn("deb_check_deps", src)
        self.assertIn("ssh-keygen -A", src)
        self.assertIn("mkdir -p /run/sshd", src)
        self.assertIn("multi-user.target.wants/ssh.service", src)
        self.assertIn("etc/ssh/sshd_config.d/50-kwick-server.conf", src)
        self.assertIn("PermitRootLogin prohibit-password", src)
        self.assertIn("PasswordAuthentication yes", src)
        self.assertIn("PubkeyAuthentication yes", src)
        self.assertIn('echo server > "$ROOT/etc/kwick-edition"', src)
        self.assertIn('echo kwick-server > "$ROOT/etc/hostname"', src)
        self.assertIn("KwickOS Server", src)

    def test_mkimage_builds_minimal_and_server_isos(self):
        src = read_text("scripts/mkimage.sh")
        self.assertIn('echo headless > "$RI/etc/kwick-edition"', src)
        self.assertIn('live_iso "kwickos-$ARCH.iso"', src)
        self.assertIn('KWICK_HEADLESS_SERVER:-1', src)
        self.assertIn('bash "$SRC/scripts/mkserver-packages.sh" "$ARCH" "$RI"', src)
        self.assertIn('live_iso "kwickos-$ARCH-server.iso"', src)
        self.assertNotIn("kwickos-rootfs-$ARCH.tar.gz >", src)

    def test_makefile_targets(self):
        src = read_text("Makefile")
        for target in ("headless-iso", "headless-drivers-iso", "headless-server-iso", "server-iso"):
            self.assertIn(target, src, target)
        self.assertIn("HEADLESS_EDITION=server", src)
        self.assertIn("HEADLESS_EDITION=drivers", src)

    def test_release_workflow_labels_editions_clearly(self):
        src = read_text(".github/workflows/release.yml")
        self.assertIn("Headless (Minimal / Containers):", src)
        self.assertIn("Headless Server (OpenSSH + Server Tools + Hardware Firmware):", src)
        self.assertIn("kwickos-<arch>-server.iso", src)
        self.assertIn("Desktop (KDE Plasma 6):", src)

    def test_docs_and_site_document_headless_and_server(self):
        for rel in ("README.md", "docs/INSTALL.md", "docs/HARDWARE.md", "site/index.html"):
            text = read_text(rel)
            self.assertIn("server.iso", text, rel)
            self.assertIn("Headless Minimal", text, rel)
            self.assertIn("OpenSSH", text, rel)

    def test_zero_comments_in_scripts_and_test(self):
        for rel in ("scripts/mkheadless-iso.sh", "scripts/mkserver-packages.sh", "scripts/mkimage.sh"):
            lines = read_text(rel).splitlines()
            for idx, line in enumerate(lines, 1):
                if idx == 1 and line.startswith("#!"):
                    continue
                self.assertIsNone(
                    re.match(r"^\s*#", line),
                    "%s:%d contains comment: %s" % (rel, idx, line),
                )
        with open(os.path.join(REPO, "desktop/tests/test_headless_server.py"), "rb") as f:
            for tok in tokenize.tokenize(f.readline):
                self.assertNotEqual(tok.type, tokenize.COMMENT, "comment at line %d" % tok.start[0])


if __name__ == "__main__":
    unittest.main()
