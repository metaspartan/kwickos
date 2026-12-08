#!/usr/bin/env python3
import argparse
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time


def find_vboxmanage():
    p = shutil.which("VBoxManage")
    if p:
        return p
    for cand in (
        r"C:\Program Files\Oracle\VirtualBox\VBoxManage.exe",
        "/usr/bin/VBoxManage",
        "/usr/local/bin/VBoxManage",
        "/Applications/VirtualBox.app/Contents/MacOS/VBoxManage",
    ):
        if os.path.isfile(cand):
            return cand
    raise RuntimeError("VBoxManage not found")


def vbox(exe, *args, check=True):
    r = subprocess.run([exe, *args], capture_output=True, text=True)
    if check and r.returncode != 0:
        raise RuntimeError(f"VBoxManage {' '.join(args)} failed: {r.stderr.strip()}")
    return r


def cleanup_vm(exe, vm, vdi):
    vbox(exe, "controlvm", vm, "poweroff", check=False)
    time.sleep(2)
    vbox(exe, "unregistervm", vm, "--delete", check=False)
    time.sleep(1)
    if vdi and os.path.exists(vdi):
        try:
            os.remove(vdi)
        except OSError:
            pass


def setup_vm(exe, vm, out_dir, vdi, iso, port, memory, cpus):
    os.makedirs(out_dir, exist_ok=True)
    cleanup_vm(exe, vm, vdi)
    vbox(exe, "createvm", "--name", vm, "--ostype", "Debian_64", "--register", "--basefolder", out_dir)
    vbox(
        exe, "modifyvm", vm,
        "--memory", str(memory),
        "--cpus", str(cpus),
        "--vram", "128",
        "--graphicscontroller", "vmsvga",
        "--firmware", "efi",
        "--nic1", "nat",
        "--nictype1", "virtio",
        "--audio-enabled", "off",
        "--uart1", "0x3F8", "4",
        "--uartmode1", "tcpserver", str(port),
        "--boot1", "dvd",
        "--boot2", "disk",
        "--boot3", "none",
        "--boot4", "none",
    )
    vbox(exe, "createmedium", "disk", "--filename", vdi, "--size", "20480", "--format", "VDI")
    vbox(exe, "storagectl", vm, "--name", "SATA", "--add", "sata", "--controller", "IntelAhci", "--portcount", "2", "--bootable", "on")
    vbox(exe, "storageattach", vm, "--storagectl", "SATA", "--port", "0", "--device", "0", "--type", "hdd", "--medium", vdi)
    vbox(exe, "storageattach", vm, "--storagectl", "SATA", "--port", "1", "--device", "0", "--type", "dvddrive", "--medium", iso)


class SerialConn:
    def __init__(self, port):
        self.sock = None
        for _ in range(40):
            try:
                s = socket.create_connection(("127.0.0.1", port), timeout=2)
                s.settimeout(0.5)
                self.sock = s
                return
            except OSError:
                time.sleep(0.5)
        raise RuntimeError(f"could not connect to VirtualBox serial port {port}")

    def read_until(self, needles, timeout=240, log_file=None):
        buf = bytearray()
        deadline = time.time() + timeout
        f = open(log_file, "ab") if log_file else None
        try:
            while time.time() < deadline:
                try:
                    chunk = self.sock.recv(4096)
                    if not chunk:
                        time.sleep(0.2)
                        continue
                    buf.extend(chunk)
                    if f:
                        f.write(chunk)
                        f.flush()
                    text = buf.decode("utf-8", "replace")
                    for n in needles:
                        if n in text:
                            return n, text
                except socket.timeout:
                    continue
            return None, buf.decode("utf-8", "replace")
        finally:
            if f:
                f.close()

    def send(self, s):
        self.sock.sendall(s.encode("utf-8"))

    def drain(self, sec=1.0):
        buf = bytearray()
        end = time.time() + sec
        while time.time() < end:
            try:
                c = self.sock.recv(4096)
                if c:
                    buf.extend(c)
            except socket.timeout:
                pass
        return buf.decode("utf-8", "replace")

    def login(self, user, password="", become_root=False):
        for _ in range(5):
            self.send("\n")
            hit, _ = self.read_until(["login:", "$ ", "# ", "% "], timeout=10)
            if hit in ("$ ", "# ", "% "):
                break
            if hit == "login:":
                self.send(f"{user}\n")
                hit2, _ = self.read_until(["Password:", "$ ", "# ", "% "], timeout=15)
                if hit2 == "Password:":
                    self.send(f"{password}\n")
                    self.read_until(["$ ", "# ", "% "], timeout=15)
                break
        if become_root:
            self.send("sudo -i\n")
            self.read_until(["# "], timeout=15)
        self.drain(0.5)

    def run_cmd(self, cmd, marker="E2E_DONE", timeout=60):
        self.drain(0.3)
        half = len(marker) // 2
        split_m = f'"{marker[:half]}""{marker[half:]}"'
        self.send(f"{cmd}\necho {split_m}:$?\n")
        hit, out = self.read_until([f"{marker}:"], timeout=timeout)
        time.sleep(0.5)
        out += self.drain(0.5)
        return hit is not None, out

    def close(self):
        if self.sock:
            try:
                self.sock.close()
            except OSError:
                pass


def assert_contains(text, needle, label):
    if needle not in text:
        raise AssertionError(f"{label}: expected {needle!r} in output")


def assert_not_contains(text, needle, label):
    if needle in text:
        raise AssertionError(f"{label}: unexpected {needle!r} in output")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--iso", required=True)
    ap.add_argument("--vm", default="KwickOS-e2e-test")
    ap.add_argument("--out", default="")
    ap.add_argument("--port", type=int, default=23232)
    ap.add_argument("--memory", type=int, default=4096)
    ap.add_argument("--cpus", type=int, default=1 if os.name == "nt" else 2)
    ap.add_argument("--live-only", action="store_true")
    ap.add_argument("--keep-vm", action="store_true")
    args = ap.parse_args()

    exe = find_vboxmanage()
    out_dir = args.out or tempfile.mkdtemp(prefix="kwick-vbox-e2e-")
    vdi = os.path.join(out_dir, "disk.vdi")
    ser = None
    try:
        setup_vm(exe, args.vm, out_dir, vdi, os.path.abspath(args.iso), args.port, args.memory, args.cpus)
        vbox(exe, "startvm", args.vm, "--type", "headless")
        ser = SerialConn(args.port)
        hit, _ = ser.read_until(["KWICK-DESKTOP-UP", "KWICK-DESKTOP-TIMEOUT"], timeout=240, log_file=os.path.join(out_dir, "live-serial.log"))
        if hit != "KWICK-DESKTOP-UP":
            raise AssertionError(f"live boot failed: {hit}")
        time.sleep(25)
        vbox(exe, "controlvm", args.vm, "screenshotpng", os.path.join(out_dir, "live-desktop.png"))
        ser.login("kwick", "", become_root=True)

        ok, live_out = ser.run_cmd(
            "cat /etc/kwick-edition; echo '---SWAPS---'; cat /proc/swaps; "
            "echo '---KWALLET---'; cat /etc/xdg/kwalletrc; "
            "echo '---NM---'; nmcli general status; "
            "echo '---PROCS---'; ps -eo comm; "
            "mkdir -p /etc/NetworkManager/system-connections && "
            "printf '[connection]\\nid=E2EWiFi\\ntype=wifi\\npermissions=user:kwick:;\\n[wifi]\\nssid=E2EWiFi\\nmode=infrastructure\\n[wifi-security]\\nkey-mgmt=wpa-psk\\npsk=E2ESecret123\\npsk-flags=0\\n' > /etc/NetworkManager/system-connections/E2EWiFi.nmconnection && "
            "printf '[connection]\\nid=CustomAP\\ntype=wifi\\n[wifi]\\nssid=CustomAP\\nmode=ap\\n' > /etc/NetworkManager/system-connections/CustomAP.nmconnection && "
            "chmod 600 /etc/NetworkManager/system-connections/E2EWiFi.nmconnection /etc/NetworkManager/system-connections/CustomAP.nmconnection",
            marker="LIVE_CHK",
            timeout=45,
        )
        assert_contains(live_out, "LIVE_CHK:0", "live diagnostics")
        assert_contains(live_out, "Enabled=false", "live kwalletrc")
        assert_contains(live_out, "apiEnabled=false", "live kwalletrc secrets")
        assert_contains(live_out, "/dev/zram0", "live zram0")
        assert_contains(live_out, "connected", "live NetworkManager")
        assert_not_contains(live_out, "kwalletd6", "live kwalletd6")
        assert_not_contains(live_out, "baloo_file", "live baloo_file")
        print("LIVE ISO E2E: PASS", flush=True)

        if args.live_only:
            return

        ok_i, inst_out = ser.run_cmd(
            "printf 'testpass' > /tmp/pw && kwick-install run --disk /dev/sda --fs ext4 --user tester --password-file /tmp/pw --hostname kwick-vbox --autologin yes --swap zram --yes",
            marker="INST_DONE",
            timeout=600,
        )
        if not ok_i or "INST_DONE:0" not in inst_out:
            raise AssertionError("kwick-install failed:\n" + "\n".join(inst_out.splitlines()[-40:]))

        ser.send("sync; poweroff\n")
        time.sleep(5)
        ser.close()
        ser = None
        vbox(exe, "controlvm", args.vm, "poweroff", check=False)
        time.sleep(3)
        vbox(exe, "storageattach", args.vm, "--storagectl", "SATA", "--port", "1", "--device", "0", "--type", "dvddrive", "--medium", "emptydrive")
        vbox(exe, "modifyvm", args.vm, "--boot1", "disk", "--boot2", "none")
        vbox(exe, "startvm", args.vm, "--type", "headless")
        ser = SerialConn(args.port)
        hit2, _ = ser.read_until(["KWICK-DESKTOP-UP", "KWICK-DESKTOP-TIMEOUT"], timeout=240, log_file=os.path.join(out_dir, "installed-serial.log"))
        if hit2 != "KWICK-DESKTOP-UP":
            raise AssertionError(f"installed boot failed: {hit2}")
        time.sleep(45)
        vbox(exe, "controlvm", args.vm, "screenshotpng", os.path.join(out_dir, "installed-desktop.png"))
        ser.login("tester", "testpass", become_root=False)

        ok2, post = ser.run_cmd(
            "echo '---RELEASE---'; cat /etc/kwick-release /etc/kwick-edition; "
            "echo '---MEM---'; free -m; "
            "echo '---KWALLET---'; cat /etc/xdg/kwalletrc; "
            "test ! -e /usr/share/dbus-1/services/org.kwickos.kwallet-secrets.service && echo NO_KWALLET_DBUS_SVC; "
            "test -x /usr/lib/elogind/system-sleep/kwick-wifi && echo WIFI_SLEEP_HOOK_OK; "
            "echo '---PLASMANM---'; cat /etc/xdg/plasma-nm; "
            "echo '---WIFI---'; cat /etc/NetworkManager/conf.d/20-kwick-wifi.conf; "
            "echo '---MODPROBE---'; cat /usr/lib/modprobe.d/kwick-wifi.conf; "
            "echo '---INTERFACES---'; cat /etc/network/interfaces; "
            "echo '---CARRYOVER---'; echo testpass | sudo -S sh -c 'stat -c \"%a %u:%g %n\" /etc/NetworkManager/system-connections/E2EWiFi.nmconnection; grep -c permissions= /etc/NetworkManager/system-connections/E2EWiFi.nmconnection || true; test ! -e /etc/NetworkManager/system-connections/CustomAP.nmconnection && echo NO_CUSTOM_AP'; "
            "echo '---NET---'; kwick-network status --json; "
            "echo '---SWAP---'; cat /proc/swaps; echo page-cluster=$(cat /proc/sys/vm/page-cluster); "
            "echo '---KDED---'; cat /etc/xdg/kded5rc; "
            "echo '---PROCS---'; ps -eo comm; "
            "echo '---DECO---'; echo library=$(kreadconfig6 --file kwinrc --group org.kde.kdecoration2 --key library); echo theme=$(kreadconfig6 --file kwinrc --group org.kde.kdecoration2 --key theme); echo ButtonsOnLeft=$(kreadconfig6 --file kwinrc --group org.kde.kdecoration2 --key ButtonsOnLeft); "
            "echo '---KWIN---'; cat /home/tester/.config/kwinrc",
            marker="POST_CHK",
            timeout=60,
        )
        assert_contains(post, "POST_CHK:0", "installed diagnostics")
        assert_contains(post, "Enabled=false", "installed kwalletrc")
        assert_contains(post, "apiEnabled=false", "installed kwalletrc secrets")
        assert_contains(post, "NO_KWALLET_DBUS_SVC", "installed no kwallet dbus svc")
        assert_contains(post, "WIFI_SLEEP_HOOK_OK", "installed wifi sleep hook")
        assert_contains(post, "SystemConnectionsByDefault=true", "installed plasma-nm")
        assert_contains(post, "wifi.powersave=2", "installed wifi powersave off")
        assert_contains(post, "wifi.scan-rand-mac-address=no", "installed wifi scan rand mac off")
        assert_contains(post, "roamoff=1", "installed brcmfmac roamoff")
        assert_contains(post, "uapsd_disable=1", "installed iwlwifi uapsd_disable")
        assert_contains(post, "600 0:0 /etc/NetworkManager/system-connections/E2EWiFi.nmconnection", "installed live wifi carryover")
        assert_contains(post, "NO_CUSTOM_AP", "installed skips mode=ap hotspot")
        assert_not_contains(post, "auto eth0", "installed /etc/network/interfaces clean")
        assert_contains(post, '"running": true', "installed kwick-network")
        assert_contains(post, "/dev/zram0", "installed zram swap")
        assert_contains(post, "page-cluster=0", "installed zram page-cluster=0")
        assert_contains(post, "autoload=false", "installed kded baloo disabled")
        assert_contains(post, "kwin_wayland", "installed kwin_wayland")
        assert_contains(post, "plasmashell", "installed plasmashell")
        assert_not_contains(post, "kwalletd6", "installed kwalletd6")
        assert_not_contains(post, "baloo_file", "installed baloo_file")
        assert_not_contains(post, "localsearch-3", "installed localsearch-3")
        assert_not_contains(post, "evolution-alarm", "installed no evolution-alarm")
        assert_contains(post, "blurEnabled=false", "installed efficient kwinrc")
        assert_not_contains(post, "squashEnabled=true", "installed efficient squash")
        assert_contains(post, "kwin4_effect_shapecornersEnabled=false", "installed efficient shapecorners")
        assert_contains(post, "library=org.kwickos.deco", "installed native cupertino decoration")
        assert_contains(post, "theme=KwickCupertino", "installed cupertino theme")
        assert_contains(post, "ButtonsOnLeft=XIA", "installed cupertino traffic lights left")
        print("INSTALLED OS E2E: PASS", flush=True)
    finally:
        if ser:
            ser.close()
        if not args.keep_vm:
            cleanup_vm(exe, args.vm, vdi)


if __name__ == "__main__":
    main()
