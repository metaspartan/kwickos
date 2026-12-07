import hashlib
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
ROOT = os.path.join(HERE, "..", "rootfs")
FIX = os.path.join(HERE, "fixtures", "network")
SETTINGS = os.path.join(ROOT, "usr", "share", "kwick", "settings")
CRATE = os.path.join(REPO, "src", "rust", "kwick-network")
TRIPLES = {"x86_64": "x86_64-unknown-linux-gnu", "amd64": "x86_64-unknown-linux-gnu", "aarch64": "aarch64-unknown-linux-gnu",
           "arm64": "aarch64-unknown-linux-gnu", "riscv64": "riscv64gc-unknown-linux-gnu"}


def find_binary():
    env = os.environ.get("KWICK_NETWORK_BIN")
    if env:
        return env if os.access(env, os.X_OK) else None
    if os.name != "posix":
        return None
    cands = [os.path.join(CRATE, "target", "release", "kwick-network")]
    triple = TRIPLES.get(platform.machine().lower())
    if triple:
        cands.append(os.path.join(CRATE, "target", triple, "release", "kwick-network"))
    for c in cands:
        if os.path.isfile(c) and os.access(c, os.X_OK):
            return c
    return None


BIN = find_binary()
NEEDS_BIN = unittest.skipUnless(BIN and shutil.which("sh"), "kwick-network is not built (cargo build --release in src/rust/kwick-network)")

WIFI_STATUS = """wlp2s0:wifi:connected:Home\\: 5G:223d4af3-66d9-4755-922d-3b73793183d9
enp3s0:ethernet:unavailable::
enx3a:ethernet:connected:iPhone USB:aa11aa11-0000-4000-8000-000000000001
p2p-dev-wlp2s0:wifi-p2p:disconnected::
lo:loopback:connected (externally):lo:b72f6235-a96f-44ca-baeb-38d589960e3e
docker0:bridge:connected (externally):docker0:cc
"""

WIFI_SHOW = """GENERAL.DEVICE:wlp2s0
GENERAL.TYPE:wifi
GENERAL.VENDOR:Intel Corporation
GENERAL.PRODUCT:Wi-Fi 6E AX211 160MHz
GENERAL.DRIVER:iwlwifi
GENERAL.HWADDR:3E:64:FB:21:89:7D
GENERAL.MTU:1500
GENERAL.STATE:100 (connected)
GENERAL.CONNECTION:Home: 5G
GENERAL.CON-UUID:223d4af3-66d9-4755-922d-3b73793183d9
GENERAL.METERED:yes
CAPABILITIES.SPEED:unknown
IP4.ADDRESS[1]:192.168.1.20/24
IP4.GATEWAY:192.168.1.1
IP4.ROUTE[1]:dst = 0.0.0.0/0, nh = 192.168.1.1, mt = 600
IP4.DNS[1]:192.168.1.1
IP4.DNS[2]:1.1.1.1
IP6.ADDRESS[1]:2001:db8::20/64
IP6.ADDRESS[2]:fe80::3c64:fbff:fe21:897d/64
IP6.GATEWAY:fe80::1

GENERAL.DEVICE:enp3s0
GENERAL.TYPE:ethernet
GENERAL.DRIVER:r8169
GENERAL.HWADDR:00:E0:4C:68:00:01
GENERAL.MTU:1500
GENERAL.STATE:20 (unavailable)
CAPABILITIES.SPEED:unknown

GENERAL.DEVICE:enx3a
GENERAL.TYPE:ethernet
GENERAL.DRIVER:ipheth
GENERAL.HWADDR:3A:00:00:00:00:01
GENERAL.STATE:100 (connected)
CAPABILITIES.SPEED:unknown
IP4.ADDRESS[1]:172.20.10.2/28
IP4.GATEWAY:172.20.10.1
"""

WIFI_LIST = """*:Home\\: 5G:AA\\:BB\\:CC\\:DD\\:EE\\:01:Infra:36:5180 MHz:866 Mbit/s:78:WPA2 WPA3:wlp2s0
 :Home\\: 5G:AA\\:BB\\:CC\\:DD\\:EE\\:02:Infra:6:2437 MHz:130 Mbit/s:91:WPA2 WPA3:wlp2s0
 :Office:AA\\:BB\\:CC\\:DD\\:EE\\:10:Infra:44:5220 MHz:540 Mbit/s:64:WPA2 802.1X:wlp2s0
 :Cafe Guest:AA\\:BB\\:CC\\:DD\\:EE\\:20:Infra:1:2412 MHz:54 Mbit/s:55::wlp2s0
 :Neighbor 6E:AA\\:BB\\:CC\\:DD\\:EE\\:30:Infra:37:6135 MHz:1200 Mbit/s:30:WPA3:wlp2s0
 ::AA\\:BB\\:CC\\:DD\\:EE\\:40:Infra:11:2462 MHz:54 Mbit/s:70:WPA2:wlp2s0
 :Old Router:AA\\:BB\\:CC\\:DD\\:EE\\:50:Infra:11:2462 MHz:54 Mbit/s:20:WEP:wlp2s0
"""

SECURITY_LIST = """ :A:AA\\:00\\:00\\:00\\:00\\:01:Infra:1:2412 MHz:54 Mbit/s:10:WPA3:wlp2s0
 :B:AA\\:00\\:00\\:00\\:00\\:02:Infra:1:2412 MHz:54 Mbit/s:10:WPA1 WPA2:wlp2s0
 :C:AA\\:00\\:00\\:00\\:00\\:03:Infra:1:2412 MHz:54 Mbit/s:10:WPA3 802.1X:wlp2s0
 :D:AA\\:00\\:00\\:00\\:00\\:04:Infra:1:2412 MHz:54 Mbit/s:10:OWE:wlp2s0
 :E:AA\\:00\\:00\\:00\\:00\\:05:Infra:1:2412 MHz:54 Mbit/s:10:--:wlp2s0
"""

ACTIVE_LIST = """Home\\: 5G:223d4af3-66d9-4755-922d-3b73793183d9:802-11-wireless:wlp2s0:yes:yes:10:1796200000
Hotspot:84a92a90-6369-48a8-b37c-9c7c804748c2:802-11-wireless::no:yes:0:0
Office:7ddff7ab-a3be-4047-ab4d-89a7644097ae:802-11-wireless::no:yes:0:1796100000
Work VPN:5f5f5f5f-0000-4000-8000-000000000009:vpn::no:no:0:0
VPN\\: Lab:5f5f5f5f-0000-4000-8000-00000000000a:wireguard::yes:no:0:0
"""

FAKE_NMCLI = r"""#!/bin/sh
echo "$*" >> "$KN_LOG"
case "$*" in
  "-t -f RUNNING,STATE,CONNECTIVITY,NETWORKING,WIFI-HW,WIFI general status") cat "$KN_DATA/general" ;;
  "-t -f DEVICE,TYPE,STATE,CONNECTION,CON-UUID device status") cat "$KN_DATA/status" ;;
  "-t -f GENERAL,CAPABILITIES,IP4,IP6 device show") cat "$KN_DATA/show" ;;
  "-t -f DEVICE,TYPE,STATE device status") printf 'wlp2s0:wifi:connected\n' ;;
  "-t -f NAME,UUID,TYPE,DEVICE,ACTIVE,AUTOCONNECT,AUTOCONNECT-PRIORITY,TIMESTAMP connection show --active") cat "$KN_DATA/active" ;;
  "-t -f NAME,UUID,TYPE,DEVICE,ACTIVE,AUTOCONNECT,AUTOCONNECT-PRIORITY,TIMESTAMP connection show"*) cat "$KN_DATA/cons" ;;
  "-t -f connection,"*) cat "$KN_FIX/profiles.txt" ;;
  "-t -f IN-USE,"*) cat "$KN_DATA/list" ;;
  *"connection up uuid "*)
    [ -n "$KN_FAIL_UP" ] && { echo "Error: Connection activation failed: Secrets were required, but not provided." >&2; exit 4; }
    echo "Connection successfully activated" ;;
  "-s -t -f "*) printf '802-11-wireless-security.psk:abcd-efgh-jkmn\n802-11-wireless-security.key-mgmt:wpa-psk\n802-11-wireless.ssid:Carsen Hotspot\n802-11-wireless.hidden:no\n' ;;
  monitor) echo "wlp2s0: connected"; sleep 5 ;;
  *) : ;;
esac
"""


def fixture(name):
    with open(os.path.join(FIX, name), encoding="utf-8") as f:
        return f.read()


class Base(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()
        self.log = os.path.join(self.d, "log")
        self.data = os.path.join(self.d, "data")
        os.makedirs(self.data)
        nm = os.path.join(self.d, "nmcli")
        with open(nm, "w") as f:
            f.write(FAKE_NMCLI)
        os.chmod(nm, 0o755)
        self.wifi_data()
        self.env = dict(os.environ, KWICK_NMCLI=nm, KN_LOG=self.log, KN_FIX=FIX, KN_DATA=self.data, XDG_CONFIG_HOME=self.d,
                        KWICK_SYS=os.path.join(self.d, "sys"), KWICK_RUN=os.path.join(self.d, "run"), KWICK_ETC=os.path.join(self.d, "etc"),
                        DBUS_SYSTEM_BUS_ADDRESS="unix:path=" + os.path.join(self.d, "nobus"))
        self.env.pop("KWICK_NETWORK_FIXTURE", None)

    def tearDown(self):
        shutil.rmtree(self.d)

    def data_files(self, **files):
        for k, v in files.items():
            with open(os.path.join(self.data, k), "w", encoding="utf-8") as f:
                f.write(v)

    def wifi_data(self):
        self.data_files(general="running:connected:full:enabled:enabled:enabled\n", status=WIFI_STATUS, show=WIFI_SHOW, cons=ACTIVE_LIST,
                        active=ACTIVE_LIST, list=WIFI_LIST)

    def real_data(self):
        self.data_files(general=fixture("general.txt"), status=fixture("device-status.txt"), show=fixture("device-show.txt"),
                        cons=fixture("connection-list.txt"), active="", list="")

    def run_kn(self, *args, env=None):
        e = dict(self.env)
        e.update(env or {})
        return subprocess.run([BIN] + list(args), capture_output=True, text=True, env=e, timeout=30)

    def state(self, **env):
        r = self.run_kn("state", env=env)
        self.assertEqual(r.returncode, 0, r.stderr)
        return json.loads(r.stdout)

    def calls(self):
        try:
            with open(self.log) as f:
                return f.read()
        except OSError:
            return ""

    def secret(self, value, raw=None):
        p = os.path.join(self.d, "secret")
        with open(p, "w", encoding="utf-8") as f:
            f.write(raw if raw is not None else "[General]\nnonce=1\nsecret=%s\n" % value.encode("utf-8").hex())
        return p

    def rows_digest(self, rows):
        return hashlib.sha256("\n".join(rows).encode()).hexdigest()[:16]


@NEEDS_BIN
class Parsing(Base):
    def test_general_from_a_real_nmcli(self):
        self.real_data()
        st = self.state()
        self.assertEqual(st["general"], {"running": True, "state": "disconnected", "connectivity": "unknown", "networking": True, "wifi_hw": False, "wifi": True})
        self.data_files(general="")
        st = self.state()
        self.assertEqual(st["general"], {"running": False})
        self.assertFalse(st["nm"])
        self.assertTrue(st["installed"])
        self.assertEqual(st["wifi"]["networks"], [])
        st = self.state(KWICK_NMCLI=os.path.join(self.d, "missing"))
        self.assertFalse(st["installed"])

    def test_devices_from_a_real_nmcli_skip_loopback(self):
        self.real_data()
        d = self.state()["devices"]
        self.assertEqual([x["device"] for x in d], ["eth0"])
        e = d[0]
        self.assertEqual((e["kind"], e["label"], e["state"], e["hwaddr"], e["mtu"]), ("ethernet", "Ethernet", "unmanaged", "16:BD:94:AD:88:35", 1500))
        self.assertEqual(e["driver"], "veth")

    def test_connections_unescape_names(self):
        st = self.state()
        self.assertEqual([(v["name"], v["type"], v["active"]) for v in st["vpn"]], [("Work VPN", "vpn", False), ("VPN: Lab", "wireguard", True)])
        self.assertTrue(st["wifi"]["known"][0]["active"])
        self.assertFalse(st["wifi"]["known"][1]["active"])

    def test_profiles_from_a_real_nmcli(self):
        st = self.state()
        p = {k["name"]: k for k in st["wifi"]["known"]}
        home = p["Home: 5G"]
        self.assertEqual((home["ssid"], home["priority"], home["metered"], home["mac"], home["security"], home["security_kind"]), ("Home: 5G", 10, "yes", "stable", "WPA2 Personal", "psk"))
        office = p["Office"]
        self.assertEqual(office["security_kind"], "eap")
        self.assertEqual(office["eap"], ["peap"])
        self.assertEqual(office["identity"], "jdoe")
        self.assertEqual(office["ipv4"]["method"], "manual")
        self.assertEqual(office["ipv4"]["addresses"], ["10.0.0.5/24"])
        self.assertEqual(office["ipv4"]["gateway"], "10.0.0.1")
        self.assertEqual(office["ipv4"]["dns"], ["1.1.1.1", "9.9.9.9"])
        self.assertTrue(office["ipv4"]["ignore_auto_dns"])
        self.assertNotIn("Hotspot", p)
        self.assertEqual(st["hotspot"]["uuid"], "84a92a90-6369-48a8-b37c-9c7c804748c2")
        self.assertEqual(st["hotspot"]["band"], "2.4")
        self.assertEqual(st["devices"][0]["profile"]["name"], "Home: 5G")

    def test_access_points(self):
        w = self.state()["wifi"]
        cur = w["current"]
        self.assertEqual(cur["bssid"], "AA:BB:CC:DD:EE:01")
        self.assertEqual(cur["band"], "5 GHz")
        n = {x["ssid"]: x for x in w["networks"]}
        self.assertEqual(n["Neighbor 6E"]["band"], "6 GHz")
        self.assertEqual(n["Cafe Guest"]["band"], "2.4 GHz")
        self.assertEqual(n["Office"]["channel"], 44)

    def test_security_labels(self):
        self.data_files(list=SECURITY_LIST)
        n = {x["ssid"]: x for x in self.state()["wifi"]["networks"]}
        cases = {"A": ("WPA3 Personal", "sae", True), "B": ("WPA2 Personal", "psk", True), "C": ("WPA3 Enterprise", "eap", True),
                 "D": ("Enhanced Open", "owe", False), "E": ("None", "open", False)}
        for ssid, (label, kind, secure) in cases.items():
            self.assertEqual((n[ssid]["security"], n[ssid]["security_kind"], n[ssid]["secure"]), (label, kind, secure), ssid)

    def test_wifi_state(self):
        st = self.state()
        w = st["wifi"]
        self.assertTrue(w["available"])
        self.assertTrue(w["enabled"])
        cur = w["current"]
        self.assertEqual((cur["ssid"], cur["band"], cur["channel"], cur["bssid"], cur["signal"], cur["bars"]), ("Home: 5G", "5 GHz", 36, "AA:BB:CC:DD:EE:01", 78, 3))
        self.assertEqual(cur["security"], "WPA2/WPA3 Personal")
        names = [n["ssid"] for n in w["networks"]]
        self.assertNotIn("Home: 5G", names)
        self.assertNotIn("", names)
        self.assertEqual(names[0], "Office")
        office = w["networks"][0]
        self.assertTrue(office["known"])
        self.assertTrue(office["enterprise"])
        cafe = next(n for n in w["networks"] if n["ssid"] == "Cafe Guest")
        self.assertFalse(cafe["secure"])
        self.assertEqual(cafe["bars"], 2)
        known = [k["ssid"] for k in w["known"]]
        self.assertEqual(known, ["Home: 5G", "Office"])
        self.assertTrue(w["known"][0]["active"])
        self.assertTrue(w["known"][1]["in_range"])
        self.assertEqual(st["hotspot"]["ssid"], "Carsen Hotspot")
        self.assertEqual(st["hotspot"]["band"], "2.4")
        self.assertFalse(st["hotspot"]["active"])
        self.assertTrue(st["hotspot"]["supported"])
        self.assertEqual(st["connectivity"], "full")
        kinds = [d["kind"] for d in st["devices"]]
        self.assertEqual(kinds, ["wifi", "tether", "ethernet"])
        wifi = st["devices"][0]
        self.assertEqual((wifi["address"], wifi["mask"], wifi["gateway"], wifi["dns"]), ("192.168.1.20", "255.255.255.0", "192.168.1.1", ["192.168.1.1", "1.1.1.1"]))
        self.assertEqual(wifi["vendor"], "Intel Corporation")
        tether = st["devices"][1]
        self.assertEqual((tether["label"], tether["mask"]), ("iPhone USB", "255.255.255.240"))
        self.assertEqual(st["devices"][2]["state"], "unavailable")
        self.assertEqual(st["proxy"]["mode"], "none")
        self.assertEqual(sorted(st["firewall"]), ["active", "app", "kind", "name"])
        self.assertEqual(list(st)[:3], ["nm", "installed", "general"])
        self.assertIn("hostname", st)

    def test_status(self):
        r = self.run_kn("status", "--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        s = json.loads(r.stdout)
        self.assertEqual(s, {"running": True, "connectivity": "full", "wifi": {"available": True, "enabled": True, "ssid": "Home: 5G", "signal": 78, "known": ["Home: 5G", "Office"]},
                             "hotspot": False, "wired": False})
        self.assertEqual(self.run_kn("status").stdout, "wifi on\nnetwork Home: 5G\nhotspot off\n")

    def test_networks_merge_bands_and_prefer_the_strongest(self):
        self.data_files(list=WIFI_LIST.replace("*:", " :"), status=WIFI_STATUS.replace("wlp2s0:wifi:connected:Home\\: 5G:223d4af3-66d9-4755-922d-3b73793183d9", "wlp2s0:wifi:disconnected::"))
        nets = self.state()["wifi"]["networks"]
        home = next(n for n in nets if n["ssid"] == "Home: 5G")
        self.assertEqual(home["bands"], ["2.4 GHz", "5 GHz"])
        self.assertEqual(home["signal"], 91)
        self.assertFalse(home["active"])
        self.assertTrue(home["known"])
        self.assertEqual([n["ssid"] for n in nets][:2], ["Home: 5G", "Office"])

    def test_state_reads_sys_and_etc(self):
        stats = os.path.join(self.d, "sys", "class", "net", "wlp2s0", "statistics")
        os.makedirs(stats)
        with open(os.path.join(stats, "rx_bytes"), "w") as f:
            f.write("4096\n")
        os.makedirs(os.path.join(self.d, "etc", "ufw"))
        with open(os.path.join(self.d, "etc", "resolv.conf"), "w") as f:
            f.write("nameserver 127.0.0.53\noptions edns0\n")
        with open(os.path.join(self.d, "etc", "ufw", "ufw.conf"), "w") as f:
            f.write("ENABLED=yes\n")
        os.makedirs(os.path.join(self.d, "run", "systemd", "resolve"))
        open(os.path.join(self.d, "run", "systemd", "resolve", "stub-resolv.conf"), "w").close()
        st = self.state()
        self.assertEqual((st["devices"][0]["rx"], st["devices"][0]["tx"]), (4096, 0))
        self.assertEqual(st["dns"], {"resolved": True, "servers": ["127.0.0.53"]})
        if not shutil.which("firewall-cmd"):
            self.assertEqual((st["firewall"]["kind"], st["firewall"]["active"]), ("ufw", True))


@NEEDS_BIN
class Settings(Base):
    def apply(self, *items):
        return self.run_kn("apply", "u-1", json.dumps([list(i) for i in items]))

    def modify(self):
        return next(l for l in self.calls().splitlines() if l.startswith("connection modify"))

    def test_set_args(self):
        cases = [
            (["autoconnect", "off"], "connection.autoconnect no"),
            (["priority", "-5"], "connection.autoconnect-priority -5"),
            (["metered", "auto"], "connection.metered unknown"),
            (["mac", "random"], "802-11-wireless.cloned-mac-address random"),
            (["mac", "default"], "802-11-wireless.cloned-mac-address "),
            (["ipv4", "manual", "10.0.0.5/24", "10.0.0.1"], "ipv4.method manual ipv4.addresses 10.0.0.5/24 ipv4.gateway 10.0.0.1"),
            (["ipv4", "auto"], "ipv4.method auto ipv4.addresses  ipv4.gateway "),
            (["ipv6", "link-local"], "ipv6.method link-local ipv6.addresses  ipv6.gateway "),
            (["ipv6", "manual", "2001:db8::5/64", "fe80::1"], "ipv6.method manual ipv6.addresses 2001:db8::5/64 ipv6.gateway fe80::1"),
            (["dns", "1.1.1.1,", "2606:4700:4700::1111", "9.9.9.9"], "ipv4.dns 1.1.1.1,9.9.9.9 ipv4.ignore-auto-dns yes ipv6.dns 2606:4700:4700::1111 ipv6.ignore-auto-dns yes"),
            (["dns", "auto"], "ipv4.dns  ipv4.ignore-auto-dns no ipv6.dns  ipv6.ignore-auto-dns no"),
            (["rename", "Home", "Net"], "connection.id Home Net"),
        ]
        for item, want in cases:
            os.unlink(self.log) if os.path.exists(self.log) else None
            r = self.run_kn("set", "u-1", *item)
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertEqual(r.stdout, "ok\n")
            self.assertEqual(self.modify(), "connection modify uuid u-1 " + want, item)
        os.makedirs(os.path.join(self.d, "run", "systemd", "resolve"))
        open(os.path.join(self.d, "run", "systemd", "resolve", "io.systemd.Resolve"), "w").close()
        os.unlink(self.log)
        self.assertEqual(self.run_kn("set", "u-1", "dot", "opportunistic").returncode, 0)
        self.assertEqual(self.modify(), "connection modify uuid u-1 connection.dns-over-tls opportunistic")

    def test_set_args_rejects_bad_values(self):
        for key, vals in [("priority", ["1000"]), ("priority", ["x"]), ("metered", ["maybe"]), ("mac", ["00:11:22:33:44:55"]),
                          ("ipv4", ["manual", "10.0.0.300/24"]), ("ipv4", ["manual", "10.0.0.5"]), ("ipv4", ["manual", "10.0.0.5/24", "router"]),
                          ("ipv4", ["link-local"]), ("ipv6", ["manual", "2001:db8::5"]), ("dns", ["1.1.1.1;rm"]), ("dns", ["example.com"]),
                          ("autoconnect", ["maybe"]), ("rename", ["bad\nname"]), ("nonsense", ["1"])]:
            r = self.run_kn("set", "u-1", key, *vals)
            self.assertEqual(r.returncode, 2, "%s %s" % (key, vals))
            self.assertTrue(r.stderr.startswith("kwick-network: "))
        self.assertNotIn("connection modify", self.calls())

    def join_add(self, *args, env=None):
        r = self.run_kn("join", *args, env=env)
        self.assertEqual(r.returncode, 0, r.stderr)
        return next(l for l in self.calls().splitlines() if l.startswith("connection add"))

    def test_wifi_settings(self):
        add = self.join_add("--ssid", "Home", "--security", "psk", "--secret-file", self.secret("secret123"))
        self.assertIn("802-11-wireless-security.key-mgmt wpa-psk 802-11-wireless-security.psk secret123", add)
        os.unlink(self.log)
        add = self.join_add("--ssid", "H", "--security", "sae", "--secret-file", self.secret("secret123"))
        self.assertIn("802-11-wireless-security.key-mgmt sae", add)
        os.unlink(self.log)
        add = self.join_add("--ssid", "Cafe", "--security", "open")
        self.assertNotIn("802-11-wireless-security", add)
        os.unlink(self.log)
        add = self.join_add("--ssid", "Lab", "--security", "eap", "--hidden", "--eap", "ttls", "--phase2", "pap", "--identity", "me", "--anonymous", "anon",
                            "--ca-cert", "/etc/ca.pem", "--secret-file", self.secret("pw"))
        self.assertIn("802-11-wireless.hidden yes", add)
        self.assertIn("802-1x.eap ttls 802-1x.identity me 802-1x.anonymous-identity anon 802-1x.ca-cert /etc/ca.pem 802-1x.phase2-auth pap 802-1x.password pw", add)
        os.unlink(self.log)
        add = self.join_add("--ssid", "Old", "--security", "wep", "--secret-file", self.secret("abcde"))
        self.assertIn("802-11-wireless-security.wep-key-type 2", add)
        os.unlink(self.log)
        add = self.join_add("--ssid", "Old", "--security", "wep", "--secret-file", self.secret("0123456789"))
        self.assertIn("802-11-wireless-security.wep-key-type 1", add)

    def test_hotspot_settings(self):
        r = self.run_kn("hotspot", "configure", "--ssid", "Share", "--band", "2.4")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(r.stdout, "saved\n")
        log = self.calls()
        self.assertIn("connection delete uuid 84a92a90-6369-48a8-b37c-9c7c804748c2\n", log)
        add = next(l for l in log.splitlines() if l.startswith("connection add"))
        self.assertTrue(add.startswith("connection add type wifi con-name Hotspot ssid Share connection.id Hotspot connection.autoconnect no 802-11-wireless.mode ap 802-11-wireless.band bg ipv4.method shared ipv6.method ignore"), add)
        self.assertIn("802-11-wireless-security.psk abcd-efgh-jkmn 802-11-wireless-security.psk-flags 0 802-11-wireless-security.proto rsn 802-11-wireless-security.pairwise ccmp 802-11-wireless-security.group ccmp", add)
        self.assertNotIn("connection up", log)

    def test_nmcli_fallback_args(self):
        add = self.join_add("--ssid", "Home: 5G", "--security", "psk", "--hidden", "--secret-file", self.secret("secret123"))
        args = add.split(" ")
        self.assertEqual(args[:5], ["connection", "add", "type", "wifi", "con-name"])
        self.assertTrue(add.startswith("connection add type wifi con-name Home: 5G ssid Home: 5G connection.id Home: 5G"))
        self.assertIn("802-11-wireless-security.psk secret123", add)
        self.assertIn("802-11-wireless.hidden yes", add)
        self.assertNotIn("connection.uuid", add)
        self.assertIn("connection delete uuid 223d4af3-66d9-4755-922d-3b73793183d9\n", self.calls())

    def qr_rows(self, text):
        r = self.run_kn("qr", text)
        self.assertEqual(r.returncode, 0, r.stderr)
        return json.loads(r.stdout)

    def test_qr_matches_reference_codes(self):
        cases = {"WIFI:T:WPA;S:Home;P:secret123;;": (3, "43cc90105a5d9db1"), "WIFI:T:nopass;S:Cafe;;": (2, "a2eec3c772d48e5a")}
        for text, (ver, digest) in cases.items():
            q = self.qr_rows(text)
            self.assertEqual((q["version"], q["size"]), (ver, ver * 4 + 17))
            self.assertEqual(self.rows_digest(q["rows"]), digest)

    def test_qr_structure(self):
        q = self.qr_rows("x" * 150)
        self.assertGreaterEqual(q["version"], 7)
        rows = q["rows"]
        size = q["size"]
        self.assertEqual(len(rows), size)
        self.assertTrue(all(len(r) == size for r in rows))
        finder = ["1111111", "1000001", "1011101", "1011101", "1011101", "1000001", "1111111"]
        for y in range(7):
            self.assertEqual(rows[y][:7], finder[y])
            self.assertEqual(rows[y][-7:], finder[y])
            self.assertEqual(rows[size - 7 + y][:7], finder[y])
        self.assertEqual(rows[6][8:size - 8], "".join("1" if i % 2 == 0 else "0" for i in range(8, size - 8)))
        self.assertNotEqual(self.run_kn("qr", "y" * 3000).returncode, 0)

    def test_wifi_qr_payload(self):
        fx = os.path.join(self.d, "fx.json")
        known = [{"uuid": "u1", "ssid": "Home", "security_kind": "psk", "security": "WPA2 Personal"},
                 {"uuid": "u2", "ssid": 'a:b,c"d\\', "security_kind": "sae", "hidden": True, "security": "WPA3 Personal"},
                 {"uuid": "u3", "ssid": "Cafe", "security_kind": "open", "security": "None"}]
        with open(fx, "w") as f:
            json.dump({"state": {"wifi": {"known": known}}, "secrets": {"u1": "pass;word", "u2": "x"}}, f)
        for uuid, payload in (("u1", "WIFI:T:WPA;S:Home;P:pass\\;word;;"), ("u2", 'WIFI:T:SAE;S:a\\:b\\,c\\"d\\\\;P:x;H:true;;'), ("u3", "WIFI:T:nopass;S:Cafe;;")):
            r = self.run_kn("share", uuid, env={"KWICK_NETWORK_FIXTURE": fx})
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertEqual(json.loads(r.stdout)["rows"], self.qr_rows(payload)["rows"], uuid)

    def test_secret_file_is_hex_and_removed(self):
        pw = "pä ss;wörd=1"
        p = self.secret(pw)
        add = self.join_add("--ssid", "Uni", "--security", "eap", "--identity", "me", "--secret-file", p)
        self.assertIn("802-1x.phase2-auth mschapv2 802-1x.password %s 802-1x.password-flags 0 802-11-wireless-security.key-mgmt wpa-eap" % pw, add)
        self.assertFalse(os.path.exists(p))
        p = self.secret("", raw="secret=zz\n")
        r = self.run_kn("join", "--ssid", "Uni", "--security", "psk", "--secret-file", p)
        self.assertEqual(r.returncode, 1)
        self.assertIn("not valid", r.stderr)
        self.assertFalse(os.path.exists(p))

    def test_proxy_round_trip(self):
        with open(os.path.join(self.d, "kioslaverc"), "w") as f:
            f.write("[Other]\nx=1\n\n[Proxy Settings]\nProxyType=0\nKeep=yes\n")
        r = self.run_kn("proxy", "manual", "proxy.lan:3128", "localhost, *.local")
        self.assertEqual((r.returncode, r.stdout), (0, "ok\n"), r.stderr)
        self.assertEqual(json.loads(self.run_kn("proxy").stdout), {"mode": "manual", "pac": "", "host": "proxy.lan", "port": "3128", "bypass": "localhost,*.local"})
        with open(os.path.join(self.d, "kioslaverc")) as f:
            text = f.read()
        self.assertIn("httpProxy=http://proxy.lan 3128", text)
        self.assertIn("Keep=yes", text)
        self.assertIn("[Other]\nx=1", text)
        self.run_kn("proxy", "pac", "https://example.com/p.pac")
        p = json.loads(self.run_kn("proxy").stdout)
        self.assertEqual((p["mode"], p["pac"]), ("pac", "https://example.com/p.pac"))
        self.run_kn("proxy", "none")
        self.assertEqual(json.loads(self.run_kn("proxy").stdout)["mode"], "none")
        for args, code in [(("manual", "proxy.lan"), 1), (("manual", "proxy.lan:99999"), 1), (("pac", "ftp://x"), 1), (("weird",), 2)]:
            self.assertEqual(self.run_kn("proxy", *args).returncode, code, args)

    def test_kde_proxy_values(self):
        for value, host, port in (("http://proxy 8080", "proxy", "8080"), ("http://proxy:3128/", "proxy", "3128"), ("", "", "")):
            with open(os.path.join(self.d, "kioslaverc"), "w") as f:
                f.write("[Proxy Settings]\nProxyType=1\nhttpProxy=%s\n" % value)
            p = json.loads(self.run_kn("proxy").stdout)
            self.assertEqual((p["host"], p["port"]), (host, port), value)

    def test_errors_are_friendly(self):
        r = self.run_kn("up", "u-1", env={"KN_FAIL_UP": "1"})
        self.assertEqual(r.returncode, 1)
        self.assertEqual(r.stderr, "kwick-network: The password is incorrect or the network refused the login.\n")


FAKE_MONITOR_ONLY = r"""#!/bin/sh
echo "$*" >> "$KN_LOG"
case "$*" in
  "-t -f RUNNING,STATE,CONNECTIVITY,NETWORKING,WIFI-HW,WIFI general status") echo "running:connected:full:enabled:enabled:enabled" ;;
  "-t -f DEVICE,TYPE,STATE device status") printf 'wlp2s0:wifi:connected\n' ;;
  "-t -f NAME,UUID,TYPE,DEVICE,ACTIVE,AUTOCONNECT,AUTOCONNECT-PRIORITY,TIMESTAMP connection show"*) cat "$KN_FIX/connection-list.txt" ;;
  "-t -f connection,802-11-wireless connection show"*) cat "$KN_FIX/profiles.txt" ;;
  "-t -f connection,802-11-wireless,802-11-wireless-security connection show"*) cat "$KN_FIX/profiles.txt" ;;
  "-w 45 connection up uuid "*)
    [ -n "$KN_FAIL_UP" ] && { echo "Error: Connection activation failed: Secrets were required, but not provided." >&2; exit 4; }
    echo "Connection successfully activated" ;;
  "-s -t -f "*) printf '802-11-wireless-security.psk:abcd-efgh-jkmn\n802-11-wireless-security.key-mgmt:wpa-psk\n802-11-wireless.ssid:Carsen Hotspot\n802-11-wireless.hidden:no\n' ;;
  monitor) echo "wlp2s0: connected"; sleep 5 ;;
  *) : ;;
esac
"""


@NEEDS_BIN
class Cli(Base):
    def setUp(self):
        super().setUp()
        with open(self.env["KWICK_NMCLI"], "w") as f:
            f.write(FAKE_MONITOR_ONLY)

    def test_wifi_switch(self):
        r = self.run_kn("wifi", "off")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(r.stdout, "off\n")
        self.assertIn("radio wifi off\n", self.calls())
        self.assertEqual(self.run_kn("wifi", "maybe").returncode, 2)

    def test_connect_known_network_by_name(self):
        r = self.run_kn("connect", "Home: 5G")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(r.stdout, "connected\n")
        self.assertIn("-w 45 connection up uuid 223d4af3-66d9-4755-922d-3b73793183d9 ifname wlp2s0\n", self.calls())

    def test_join_falls_back_to_nmcli_and_cleans_up_on_failure(self):
        secret = self.secret("wrong-pass")
        r = self.run_kn("join", "--ssid", "Cafe", "--security", "psk", "--secret-file", secret, env={"KN_FAIL_UP": "1"})
        self.assertEqual(r.returncode, 1)
        self.assertIn("password is incorrect", r.stderr)
        self.assertFalse(os.path.exists(secret))
        log = self.calls()
        self.assertIn("connection add type wifi con-name Cafe ssid Cafe", log)
        self.assertIn("802-11-wireless-security.psk wrong-pass", log)
        uid = log.split("connection up uuid ")[1].split()[0]
        self.assertRegex(uid, r"^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$")
        self.assertIn("connection delete uuid %s\n" % uid, log)

    def test_join_validates_before_touching_networkmanager(self):
        secret = self.secret("", raw="secret=%s\n" % "short".encode().hex())
        r = self.run_kn("join", "--ssid", "Cafe", "--security", "psk", "--secret-file", secret)
        self.assertEqual(r.returncode, 1)
        self.assertIn("8 to 63", r.stderr)
        self.assertNotIn("connection add", self.calls())
        self.assertEqual(self.run_kn("join", "--ssid", "x" * 33, "--security", "open").returncode, 1)
        self.assertEqual(self.run_kn("join", "--ssid", "Lab", "--security", "eap").returncode, 1)
        self.assertEqual(self.run_kn("join", "--ssid", "Lab", "--security", "weird").returncode, 2)
        self.assertEqual(self.run_kn("join", "--bogus").returncode, 2)

    def test_apply_batches_changes(self):
        r = self.run_kn("apply", "u-1", json.dumps([["autoconnect", "off"], ["ipv4", "manual", "10.0.0.5/24", "10.0.0.1"], ["dns", "1.1.1.1"]]))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("connection modify uuid u-1 connection.autoconnect no ipv4.method manual ipv4.addresses 10.0.0.5/24 ipv4.gateway 10.0.0.1 ipv4.dns 1.1.1.1 ipv4.ignore-auto-dns yes ipv6.dns  ipv6.ignore-auto-dns yes\n", self.calls())
        self.assertIn("connection show --active\n", self.calls())
        r = self.run_kn("apply", "u-1", json.dumps([["ipv4", "manual", "nope"]]))
        self.assertEqual(r.returncode, 2)
        self.assertEqual(self.run_kn("apply", "u-1", "[1]").returncode, 2)
        self.assertEqual(self.run_kn("apply", "u-1", "{").returncode, 2)
        self.assertEqual(self.run_kn("apply", "u-1", json.dumps([["dot", "on"]]), env={"KWICK_RUN": self.d}).returncode, 1)

    def test_hotspot_status_includes_a_code(self):
        r = self.run_kn("hotspot", "status")
        self.assertEqual(r.returncode, 0, r.stderr)
        h = json.loads(r.stdout)
        self.assertEqual((h["ssid"], h["password"], h["band"], h["exists"]), ("Carsen Hotspot", "abcd-efgh-jkmn", "2.4", True))
        self.assertEqual(len(h["rows"]), h["size"])
        self.assertEqual(list(h)[:5], ["exists", "active", "ssid", "uuid", "band"])

    def test_hotspot_off_when_already_off(self):
        r = self.run_kn("hotspot", "off")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertNotIn("connection down", self.calls())
        self.assertEqual(self.run_kn("hotspot", "frob").returncode, 2)

    def test_hotspot_on_generates_a_password(self):
        with open(self.env["KWICK_NMCLI"], "w") as f:
            f.write(FAKE_MONITOR_ONLY.replace('cat "$KN_FIX/profiles.txt" ;;', ": ;;"))
        r = self.run_kn("hotspot", "on")
        self.assertEqual((r.returncode, r.stdout), (0, "on\n"), r.stderr)
        log = self.calls()
        self.assertRegex(log, r"802-11-wireless-security\.psk [a-km-z2-9]{4}-[a-km-z2-9]{4}-[a-km-z2-9]{4} ")
        self.assertRegex(log, r"-w 30 connection up uuid \S+ ifname wlp2s0\n")

    def test_password_and_share(self):
        r = self.run_kn("password", "u-1")
        self.assertEqual((r.returncode, r.stdout), (0, "abcd-efgh-jkmn\n"), r.stderr)
        s = json.loads(self.run_kn("share", "u-1").stdout)
        self.assertEqual((s["ssid"], s["password"], s["security"]), ("Carsen Hotspot", "abcd-efgh-jkmn", "WPA2 Personal"))
        self.assertEqual(s["rows"], json.loads(self.run_kn("qr", "WIFI:T:WPA;S:Carsen Hotspot;P:abcd-efgh-jkmn;;").stdout)["rows"])

    def test_watch_returns_on_the_first_event(self):
        r = self.run_kn("watch", "--timeout", "20")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn(r.stdout.strip(), ("wlp2s0: connected", "timeout"))

    def test_proxy_cli(self):
        r = self.run_kn("proxy", "manual", "proxy.lan:8080", "localhost")
        self.assertEqual(r.returncode, 0, r.stderr)
        p = json.loads(self.run_kn("proxy").stdout)
        self.assertEqual((p["mode"], p["host"], p["port"]), ("manual", "proxy.lan", "8080"))

    def test_fixture_mode(self):
        with open(os.path.join(self.d, "nmcli-data"), "w") as f:
            f.write(FAKE_NMCLI)
        os.chmod(os.path.join(self.d, "nmcli-data"), 0o755)
        st = json.loads(self.run_kn("state", env={"KWICK_NMCLI": os.path.join(self.d, "nmcli-data")}).stdout)
        os.unlink(self.log)
        fx = os.path.join(self.d, "fx.json")
        with open(fx, "w") as f:
            json.dump({"state": st, "secrets": {"223d4af3-66d9-4755-922d-3b73793183d9": "secret123"}}, f)
        e = {"KWICK_NETWORK_FIXTURE": fx}
        self.assertEqual(json.loads(self.run_kn("state", env=e).stdout)["wifi"]["current"]["ssid"], "Home: 5G")
        s = json.loads(self.run_kn("status", "--json", env=e).stdout)
        self.assertEqual((s["wifi"]["ssid"], s["wifi"]["enabled"]), ("Home: 5G", True))
        share = json.loads(self.run_kn("share", "223d4af3-66d9-4755-922d-3b73793183d9", env=e).stdout)
        self.assertEqual((share["ssid"], share["password"]), ("Home: 5G", "secret123"))
        self.assertEqual(self.run_kn("password", "nope", env=e).returncode, 1)
        self.assertEqual(self.run_kn("connect", "x", env=e).stdout, "ok\n")
        self.assertEqual(self.calls(), "")

    def test_usage(self):
        self.assertIn("kwick-network", self.run_kn("--help").stdout)
        self.assertEqual(self.run_kn().stdout, self.run_kn("--help").stdout)
        r = self.run_kn("bogus")
        self.assertEqual(r.returncode, 2)
        self.assertIn("usage: kwick-network", r.stderr)


class Page(unittest.TestCase):
    def read(self, name):
        with open(os.path.join(SETTINGS, name), encoding="utf-8") as f:
            return f.read()

    def test_pages_are_wired_into_settings(self):
        main = self.read("Main.qml")
        self.assertIn('page: "PageNetwork.qml"', main)
        self.assertIn('page: "PageBluetooth.qml"', main)
        for name in ("PageNetwork.qml", "PageBluetooth.qml", "Panel.qml", "Field.qml", "Exec.qml", "SignalBars.qml", "QrCode.qml", "Tile.qml"):
            self.assertTrue(os.path.exists(os.path.join(SETTINGS, name)), name)

    @NEEDS_BIN
    def test_network_page_uses_backend_commands_it_offers(self):
        usage = subprocess.run([BIN, "--help"], capture_output=True, text=True, timeout=30).stdout
        text = self.read("PageNetwork.qml")
        used = set(re.findall(r'kwick-network ([a-z]+)', text))
        self.assertTrue(used)
        for cmd in used:
            self.assertIn("  %s" % cmd, usage, cmd)

    def test_glyphs_exist(self):
        for page in ("PageNetwork.qml", "PageBluetooth.qml"):
            text = self.read(page)
            names = set(re.findall(r'glyph: "([a-z]+)"', text))
            for m in re.findall(r'[gG]lyphs: \(\{([^}]*)\}\)', text):
                names |= set(re.findall(r':\s*"([a-z]+)"', m))
            self.assertTrue(names, page)
            for n in names:
                self.assertTrue(os.path.exists(os.path.join(SETTINGS, "icons", "g-%s.svg" % n)), "%s: %s" % (page, n))

    def test_python_original_is_gone(self):
        self.assertFalse(os.path.exists(os.path.join(ROOT, "usr", "bin", "kwick-network")))
        with open(os.path.join(CRATE, "install-path")) as f:
            self.assertEqual(f.read(), "usr/bin/kwick-network\n")


if __name__ == "__main__":
    unittest.main()
