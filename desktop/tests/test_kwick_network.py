import hashlib
import importlib.machinery
import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs")
SCRIPT = os.path.abspath(os.path.join(ROOT, "usr", "bin", "kwick-network"))
FIX = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixtures", "network")
SETTINGS = os.path.join(ROOT, "usr", "share", "kwick", "settings")

_loader = importlib.machinery.SourceFileLoader("kwick_network", SCRIPT)
_spec = importlib.util.spec_from_loader("kwick_network", _loader)
kn = importlib.util.module_from_spec(_spec)
_loader.exec_module(kn)
POSIX = os.name == "posix"


def fixture(name):
    with open(os.path.join(FIX, name), encoding="utf-8") as f:
        return f.read()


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

ACTIVE_LIST = """Home\\: 5G:223d4af3-66d9-4755-922d-3b73793183d9:802-11-wireless:wlp2s0:yes:yes:10:1796200000
Hotspot:84a92a90-6369-48a8-b37c-9c7c804748c2:802-11-wireless::no:yes:0:0
Office:7ddff7ab-a3be-4047-ab4d-89a7644097ae:802-11-wireless::no:yes:0:1796100000
Work VPN:5f5f5f5f-0000-4000-8000-000000000009:vpn::no:no:0:0
"""


def wifi_state():
    gen = kn.parse_general("running:connected:full:enabled:enabled:enabled\n")
    devices = kn.parse_devices(WIFI_STATUS, WIFI_SHOW)
    cons = kn.parse_connections(ACTIVE_LIST)
    profiles = kn.parse_profiles(fixture("profiles.txt"))
    return kn.assemble(gen, devices, cons, profiles, kn.parse_aps(WIFI_LIST))


class Parsing(unittest.TestCase):
    def test_terse_split_keeps_escaped_colons(self):
        self.assertEqual(kn.split_terse("Home\\: 5G:AA\\:BB:a\\\\b:"), ["Home: 5G", "AA:BB", "a\\b", ""])

    def test_general_from_a_real_nmcli(self):
        g = kn.parse_general(fixture("general.txt"))
        self.assertEqual(g, {"running": True, "state": "disconnected", "connectivity": "unknown", "networking": True, "wifi_hw": False, "wifi": True})
        self.assertEqual(kn.parse_general(""), {"running": False})

    def test_devices_from_a_real_nmcli_skip_loopback(self):
        d = kn.parse_devices(fixture("device-status.txt"), fixture("device-show.txt"))
        self.assertEqual([x["device"] for x in d], ["eth0"])
        e = d[0]
        self.assertEqual((e["kind"], e["label"], e["state"], e["hwaddr"], e["mtu"]), ("ethernet", "Ethernet", "unmanaged", "16:BD:94:AD:88:35", 1500))
        self.assertEqual(e["driver"], "veth")

    def test_connection_list_unescapes_names(self):
        c = kn.parse_connections(fixture("connection-list.txt"))
        names = {x["name"]: x for x in c}
        self.assertIn("Home: 5G", names)
        self.assertEqual(names["Home: 5G"]["type"], "wifi")
        self.assertEqual(names["Home: 5G"]["priority"], 10)
        self.assertEqual(names["lo"]["type"], "loopback")

    def test_profiles_from_a_real_nmcli(self):
        p = {v["name"]: v for v in kn.parse_profiles(fixture("profiles.txt")).values()}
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
        self.assertEqual(p["Hotspot"]["mode"], "ap")
        self.assertEqual(p["Hotspot"]["band"], "bg")

    def test_access_points(self):
        aps = kn.parse_aps(WIFI_LIST)
        self.assertEqual(aps[0]["bssid"], "AA:BB:CC:DD:EE:01")
        self.assertTrue(aps[0]["inuse"])
        self.assertEqual(aps[0]["band"], "5 GHz")
        self.assertEqual(aps[1]["band"], "2.4 GHz")
        self.assertEqual(aps[4]["band"], "6 GHz")

    def test_security_labels(self):
        cases = {
            "WPA2 WPA3": ("WPA2/WPA3 Personal", "psk", True),
            "WPA3": ("WPA3 Personal", "sae", True),
            "WPA2": ("WPA2 Personal", "psk", True),
            "WPA1 WPA2": ("WPA2 Personal", "psk", True),
            "WPA2 802.1X": ("WPA2 Enterprise", "eap", True),
            "WPA3 802.1X": ("WPA3 Enterprise", "eap", True),
            "WEP": ("WEP", "wep", True),
            "OWE": ("Enhanced Open", "owe", False),
            "": ("None", "open", False),
            "--": ("None", "open", False),
        }
        for sec, (label, kind, secure) in cases.items():
            s = kn.security_info(sec)
            self.assertEqual((s["label"], s["kind"], s["secure"]), (label, kind, secure), sec)

    def test_wifi_state(self):
        st = wifi_state()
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
        self.assertEqual([v["name"] for v in st["vpn"]], ["Work VPN"])
        kinds = [d["kind"] for d in st["devices"]]
        self.assertEqual(kinds, ["wifi", "tether", "ethernet"])
        wifi = st["devices"][0]
        self.assertEqual((wifi["address"], wifi["mask"], wifi["gateway"], wifi["dns"]), ("192.168.1.20", "255.255.255.0", "192.168.1.1", ["192.168.1.1", "1.1.1.1"]))
        self.assertEqual(wifi["vendor"], "Intel Corporation")
        tether = st["devices"][1]
        self.assertEqual(tether["label"], "iPhone USB")
        self.assertEqual(st["devices"][2]["state"], "unavailable")

    def test_networks_merge_bands_and_prefer_the_strongest(self):
        aps = kn.parse_aps(WIFI_LIST.replace("*:", " :"))
        nets = kn.group_networks(aps, {})
        home = next(n for n in nets if n["ssid"] == "Home: 5G")
        self.assertEqual(home["bands"], ["2.4 GHz", "5 GHz"])
        self.assertEqual(home["signal"], 91)
        self.assertFalse(home["active"])
        self.assertEqual([n["ssid"] for n in nets][:2], ["Home: 5G", "Office"])

    def test_netmask(self):
        self.assertEqual(kn.prefix_mask("24"), "255.255.255.0")
        self.assertEqual(kn.prefix_mask("20"), "255.255.240.0")
        self.assertEqual(kn.prefix_mask("0"), "0.0.0.0")
        self.assertEqual(kn.prefix_mask("40"), "")

    def test_kinds(self):
        self.assertEqual(kn.kind_of({"type": "ethernet", "driver": "thunderbolt-net"}), "thunderbolt")
        self.assertEqual(kn.kind_of({"type": "ethernet", "driver": "rndis_host"}), "tether")
        self.assertEqual(kn.kind_of({"type": "ethernet", "driver": "r8152"}), "usb")
        self.assertEqual(kn.kind_of({"type": "gsm"}), "mobile")
        self.assertEqual(kn.kind_of({"type": "bt"}), "bluetooth")


class Settings(unittest.TestCase):
    def setUp(self):
        import io
        self.err = sys.stderr
        sys.stderr = io.StringIO()

    def tearDown(self):
        sys.stderr = self.err

    def test_set_args(self):
        self.assertEqual(kn.set_args("autoconnect", ["off"]), (["connection.autoconnect", "no"], False))
        self.assertEqual(kn.set_args("priority", ["-5"]), (["connection.autoconnect-priority", "-5"], False))
        self.assertEqual(kn.set_args("metered", ["auto"]), (["connection.metered", "unknown"], False))
        self.assertEqual(kn.set_args("mac", ["random"]), (["802-11-wireless.cloned-mac-address", "random"], True))
        self.assertEqual(kn.set_args("mac", ["default"]), (["802-11-wireless.cloned-mac-address", ""], True))
        self.assertEqual(kn.set_args("ipv4", ["manual", "10.0.0.5/24", "10.0.0.1"])[0], ["ipv4.method", "manual", "ipv4.addresses", "10.0.0.5/24", "ipv4.gateway", "10.0.0.1"])
        self.assertEqual(kn.set_args("ipv4", ["auto"])[0], ["ipv4.method", "auto", "ipv4.addresses", "", "ipv4.gateway", ""])
        self.assertEqual(kn.set_args("ipv6", ["link-local"])[0][:2], ["ipv6.method", "link-local"])
        self.assertEqual(kn.set_args("ipv6", ["manual", "2001:db8::5/64", "fe80::1"])[0][3], "2001:db8::5/64")
        self.assertEqual(kn.set_args("dns", ["1.1.1.1,", "2606:4700:4700::1111", "9.9.9.9"])[0], ["ipv4.dns", "1.1.1.1,9.9.9.9", "ipv4.ignore-auto-dns", "yes", "ipv6.dns", "2606:4700:4700::1111", "ipv6.ignore-auto-dns", "yes"])
        self.assertEqual(kn.set_args("dns", ["auto"])[0], ["ipv4.dns", "", "ipv4.ignore-auto-dns", "no", "ipv6.dns", "", "ipv6.ignore-auto-dns", "no"])
        self.assertEqual(kn.set_args("dot", ["opportunistic"])[0], ["connection.dns-over-tls", "opportunistic"])
        self.assertEqual(kn.set_args("rename", ["Home", "Net"])[0], ["connection.id", "Home Net"])

    def test_set_args_rejects_bad_values(self):
        for key, vals in [("priority", ["1000"]), ("priority", ["x"]), ("metered", ["maybe"]), ("mac", ["00:11:22:33:44:55"]),
                          ("ipv4", ["manual", "10.0.0.300/24"]), ("ipv4", ["manual", "10.0.0.5"]), ("ipv4", ["manual", "10.0.0.5/24", "router"]),
                          ("ipv4", ["link-local"]), ("ipv6", ["manual", "2001:db8::5"]), ("dns", ["1.1.1.1;rm"]), ("dns", ["example.com"]),
                          ("autoconnect", ["maybe"]), ("rename", ["bad\nname"]), ("nonsense", ["1"])]:
            with self.assertRaises(SystemExit, msg="%s %s" % (key, vals)):
                kn.set_args(key, vals)

    def test_wifi_settings(self):
        s = kn.wifi_settings("Home", "psk", "secret123", cid="u1")
        self.assertEqual(s["connection"]["uuid"], ("s", "u1"))
        self.assertEqual(s["802-11-wireless"]["ssid"], ("ay", b"Home"))
        self.assertEqual(s["802-11-wireless-security"]["key-mgmt"], ("s", "wpa-psk"))
        self.assertEqual(s["802-11-wireless-security"]["psk"], ("s", "secret123"))
        self.assertEqual(kn.wifi_settings("H", "sae", "secret123")["802-11-wireless-security"]["key-mgmt"], ("s", "sae"))
        self.assertNotIn("802-11-wireless-security", kn.wifi_settings("Cafe", "open"))
        hidden = kn.wifi_settings("Lab", "eap", "pw", hidden=True, eap="ttls", phase2="pap", identity="me", anonymous="anon", ca_cert="/etc/ca.pem")
        self.assertEqual(hidden["802-11-wireless"]["hidden"], ("b", True))
        x = hidden["802-1x"]
        self.assertEqual((x["eap"], x["phase2-auth"], x["identity"], x["password"], x["anonymous-identity"]), (("as", ["ttls"]), ("s", "pap"), ("s", "me"), ("s", "pw"), ("s", "anon")))
        self.assertEqual(x["ca-cert"], ("ay", b"file:///etc/ca.pem\0"))
        ap = kn.wifi_settings("Share", "psk", "secret123", mode="ap", band="bg", con_name="Hotspot")
        self.assertEqual(ap["ipv4"]["method"], ("s", "shared"))
        self.assertEqual(ap["802-11-wireless"]["band"], ("s", "bg"))
        self.assertEqual(ap["connection"]["autoconnect"], ("b", False))
        self.assertEqual(ap["connection"]["id"], ("s", "Hotspot"))
        wep = kn.wifi_settings("Old", "wep", "abcde")
        self.assertEqual(wep["802-11-wireless-security"]["wep-key-type"], ("u", 2))

    def test_nmcli_fallback_args(self):
        args = kn.nmcli_add_args(kn.wifi_settings("Home: 5G", "psk", "secret123", hidden=True, cid="u1"))
        self.assertEqual(args[:8], ["connection", "add", "type", "wifi", "con-name", "Home: 5G", "ssid", "Home: 5G"])
        joined = " ".join(args)
        self.assertIn("802-11-wireless-security.psk secret123", joined)
        self.assertIn("802-11-wireless.hidden yes", joined)
        self.assertNotIn("u1", joined)

    def test_wifi_qr_payload(self):
        self.assertEqual(kn.wifi_payload("Home", "pass;word", "psk"), "WIFI:T:WPA;S:Home;P:pass\\;word;;")
        self.assertEqual(kn.wifi_payload('a:b,c"d\\', "x", "sae", True), 'WIFI:T:SAE;S:a\\:b\\,c\\"d\\\\;P:x;H:true;;')
        self.assertEqual(kn.wifi_payload("Cafe", "", "open"), "WIFI:T:nopass;S:Cafe;;")

    def test_qr_matches_reference_codes(self):
        cases = {
            "WIFI:T:WPA;S:Home;P:secret123;;": (3, 6, "43cc90105a5d9db1"),
            "WIFI:T:nopass;S:Cafe;;": (2, 2, "a2eec3c772d48e5a"),
        }
        for text, (ver, mask, digest) in cases.items():
            q = kn.QR(text)
            self.assertEqual((q.version, q.mask, q.size), (ver, mask, ver * 4 + 17))
            self.assertEqual(hashlib.sha256("\n".join(q.rows()).encode()).hexdigest()[:16], digest)

    def test_qr_structure(self):
        q = kn.QR("x" * 150)
        self.assertGreaterEqual(q.version, 7)
        rows = q.rows()
        self.assertEqual(len(rows), q.size)
        self.assertTrue(all(len(r) == q.size for r in rows))
        finder = ["1111111", "1000001", "1011101", "1011101", "1011101", "1000001", "1111111"]
        for y in range(7):
            self.assertEqual(rows[y][:7], finder[y])
            self.assertEqual(rows[y][-7:], finder[y])
            self.assertEqual(rows[q.size - 7 + y][:7], finder[y])
        self.assertEqual(rows[6][8:q.size - 8], "".join("1" if i % 2 == 0 else "0" for i in range(8, q.size - 8)))
        with self.assertRaises(ValueError):
            kn.QR("y" * 3000)

    def test_secret_file_is_hex_and_removed(self):
        d = tempfile.mkdtemp()
        try:
            p = os.path.join(d, "secret")
            pw = "pä ss;wörd=1"
            with open(p, "w") as f:
                f.write("[General]\nnonce=1\nsecret=%s\n" % pw.encode("utf-8").hex())
            self.assertEqual(kn.read_secret(p), pw)
            self.assertFalse(os.path.exists(p))
        finally:
            shutil.rmtree(d)

    def test_proxy_round_trip(self):
        d = tempfile.mkdtemp()
        old = kn.CONFIG
        kn.CONFIG = d
        try:
            with open(os.path.join(d, "kioslaverc"), "w") as f:
                f.write("[Other]\nx=1\n\n[Proxy Settings]\nProxyType=0\nKeep=yes\n")
            kn.proxy_set("manual", "proxy.lan:3128", "localhost, *.local")
            self.assertEqual(kn.proxy_get(), {"mode": "manual", "pac": "", "host": "proxy.lan", "port": "3128", "bypass": "localhost,*.local"})
            text = open(os.path.join(d, "kioslaverc")).read()
            self.assertIn("httpProxy=http://proxy.lan 3128", text)
            self.assertIn("Keep=yes", text)
            self.assertIn("[Other]\nx=1", text)
            kn.proxy_set("pac", "https://example.com/p.pac")
            self.assertEqual(kn.proxy_get()["mode"], "pac")
            self.assertEqual(kn.proxy_get()["pac"], "https://example.com/p.pac")
            kn.proxy_set("none")
            self.assertEqual(kn.proxy_get()["mode"], "none")
            for mode, arg in [("manual", "proxy.lan"), ("manual", "proxy.lan:99999"), ("pac", "ftp://x"), ("weird", "")]:
                with self.assertRaises(SystemExit):
                    kn.proxy_set(mode, arg)
        finally:
            kn.CONFIG = old
            shutil.rmtree(d)

    def test_kde_proxy_values(self):
        self.assertEqual(kn.parse_kde_proxy("http://proxy 8080"), ("proxy", "8080"))
        self.assertEqual(kn.parse_kde_proxy("http://proxy:3128/"), ("proxy", "3128"))
        self.assertEqual(kn.parse_kde_proxy(""), ("", ""))

    def test_signal_filter(self):
        self.assertFalse(kn.wanted_signal("org.freedesktop.DBus.Properties", "PropertiesChanged", ("org.freedesktop.NetworkManager.AccessPoint", {"Strength": 50}, [])))
        self.assertFalse(kn.wanted_signal("org.freedesktop.DBus.Properties", "PropertiesChanged", ("org.freedesktop.NetworkManager.Device.Statistics", {"RxBytes": 1}, [])))
        self.assertTrue(kn.wanted_signal("org.freedesktop.DBus.Properties", "PropertiesChanged", ("org.freedesktop.NetworkManager.Device", {"State": 100}, [])))
        self.assertTrue(kn.wanted_signal("org.freedesktop.NetworkManager.Device.Wireless", "AccessPointAdded", ("/ap/1",)))

    def test_errors_are_friendly(self):
        self.assertEqual(kn.nm_error("Error: Connection activation failed: Secrets were required, but not provided."), "The password is incorrect or the network refused the login.")
        self.assertEqual(kn.nm_error("Error: No network with SSID 'x' found."), "The network is out of range.")
        self.assertEqual(kn.nm_error("Error: something odd"), "something odd")


FAKE_NMCLI = r"""#!/bin/sh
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


@unittest.skipUnless(POSIX, "needs a POSIX shell")
class Cli(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()
        self.log = os.path.join(self.d, "log")
        nm = os.path.join(self.d, "nmcli")
        with open(nm, "w") as f:
            f.write(FAKE_NMCLI)
        os.chmod(nm, 0o755)
        self.env = dict(os.environ, KWICK_NMCLI=nm, KN_LOG=self.log, KN_FIX=FIX, XDG_CONFIG_HOME=self.d, PYTHONDONTWRITEBYTECODE="1")
        self.env.pop("KWICK_NETWORK_FIXTURE", None)

    def tearDown(self):
        shutil.rmtree(self.d)

    def run_kn(self, *args, env=None):
        e = dict(self.env)
        e.update(env or {})
        return subprocess.run([sys.executable, "-I", SCRIPT] + list(args), capture_output=True, text=True, env=e, timeout=30)

    def calls(self):
        try:
            with open(self.log) as f:
                return f.read()
        except OSError:
            return ""

    def test_wifi_switch(self):
        r = self.run_kn("wifi", "off")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("radio wifi off\n", self.calls())
        self.assertEqual(self.run_kn("wifi", "maybe").returncode, 2)

    def test_connect_known_network_by_name(self):
        r = self.run_kn("connect", "Home: 5G")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("-w 45 connection up uuid 223d4af3-66d9-4755-922d-3b73793183d9 ifname wlp2s0\n", self.calls())

    def test_join_falls_back_to_nmcli_and_cleans_up_on_failure(self):
        secret = os.path.join(self.d, "s")
        with open(secret, "w") as f:
            f.write("[General]\nsecret=%s\n" % "wrong-pass".encode().hex())
        r = self.run_kn("join", "--ssid", "Cafe", "--security", "psk", "--secret-file", secret, env={"KN_FAIL_UP": "1"})
        self.assertEqual(r.returncode, 1)
        self.assertIn("password is incorrect", r.stderr)
        self.assertFalse(os.path.exists(secret))
        log = self.calls()
        self.assertIn("connection add type wifi con-name Cafe ssid Cafe", log)
        self.assertIn("802-11-wireless-security.psk wrong-pass", log)
        uid = log.split("connection up uuid ")[1].split()[0]
        self.assertIn("connection delete uuid %s\n" % uid, log)

    def test_join_validates_before_touching_networkmanager(self):
        secret = os.path.join(self.d, "s")
        with open(secret, "w") as f:
            f.write("secret=%s\n" % "short".encode().hex())
        r = self.run_kn("join", "--ssid", "Cafe", "--security", "psk", "--secret-file", secret)
        self.assertEqual(r.returncode, 1)
        self.assertIn("8 to 63", r.stderr)
        self.assertNotIn("connection add", self.calls())
        self.assertEqual(self.run_kn("join", "--ssid", "x" * 33, "--security", "open").returncode, 1)
        self.assertEqual(self.run_kn("join", "--ssid", "Lab", "--security", "eap").returncode, 1)

    def test_apply_batches_changes(self):
        r = self.run_kn("apply", "u-1", json.dumps([["autoconnect", "off"], ["ipv4", "manual", "10.0.0.5/24", "10.0.0.1"], ["dns", "1.1.1.1"]]))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("connection modify uuid u-1 connection.autoconnect no ipv4.method manual ipv4.addresses 10.0.0.5/24 ipv4.gateway 10.0.0.1 ipv4.dns 1.1.1.1 ipv4.ignore-auto-dns yes ipv6.dns  ipv6.ignore-auto-dns no\n", self.calls())
        r = self.run_kn("apply", "u-1", json.dumps([["ipv4", "manual", "nope"]]))
        self.assertEqual(r.returncode, 2)
        self.assertEqual(self.run_kn("apply", "u-1", "[1]").returncode, 2)
        self.assertEqual(self.run_kn("apply", "u-1", json.dumps([["dot", "on"]]), env={"KWICK_RUN": self.d}).returncode, 1)

    def test_hotspot_status_includes_a_code(self):
        r = self.run_kn("hotspot", "status")
        self.assertEqual(r.returncode, 0, r.stderr)
        h = json.loads(r.stdout)
        self.assertEqual((h["ssid"], h["password"], h["band"], h["exists"]), ("Carsen Hotspot", "abcd-efgh-jkmn", "2.4", True))
        self.assertEqual(len(h["rows"]), h["size"])

    def test_hotspot_off_when_already_off(self):
        r = self.run_kn("hotspot", "off")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertNotIn("connection down", self.calls())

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
        fx = os.path.join(self.d, "fx.json")
        st = wifi_state()
        st.update({"nm": True})
        with open(fx, "w") as f:
            json.dump({"state": st, "secrets": {"223d4af3-66d9-4755-922d-3b73793183d9": "secret123"}}, f)
        e = {"KWICK_NETWORK_FIXTURE": fx}
        self.assertEqual(json.loads(self.run_kn("state", env=e).stdout)["wifi"]["current"]["ssid"], "Home: 5G")
        s = json.loads(self.run_kn("status", "--json", env=e).stdout)
        self.assertEqual((s["wifi"]["ssid"], s["wifi"]["enabled"]), ("Home: 5G", True))
        share = json.loads(self.run_kn("share", "223d4af3-66d9-4755-922d-3b73793183d9", env=e).stdout)
        self.assertEqual((share["ssid"], share["password"]), ("Home: 5G", "secret123"))
        self.assertEqual(self.calls(), "")

    def test_usage(self):
        self.assertIn("kwick-network", self.run_kn("--help").stdout)
        self.assertEqual(self.run_kn("bogus").returncode, 2)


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

    def test_network_page_uses_backend_commands_it_offers(self):
        text = self.read("PageNetwork.qml")
        used = set(__import__("re").findall(r'kwick-network ([a-z]+)', text))
        for cmd in used:
            self.assertIn("  %s" % cmd, kn.USAGE, cmd)

    def test_glyphs_exist(self):
        import re
        for page in ("PageNetwork.qml", "PageBluetooth.qml"):
            text = self.read(page)
            names = set(re.findall(r'glyph: "([a-z]+)"', text))
            for m in re.findall(r'[gG]lyphs: \(\{([^}]*)\}\)', text):
                names |= set(re.findall(r':\s*"([a-z]+)"', m))
            self.assertTrue(names, page)
            for n in names:
                self.assertTrue(os.path.exists(os.path.join(SETTINGS, "icons", "g-%s.svg" % n)), "%s: %s" % (page, n))


if __name__ == "__main__":
    unittest.main()
