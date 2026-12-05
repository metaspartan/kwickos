import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
ROOT = os.path.join(HERE, "..", "rootfs")
CLI = os.path.join(ROOT, "usr", "bin", "kwick-cellular")
SETTINGS = os.path.join(ROOT, "usr", "share", "kwick", "settings")
PLASMOIDS = os.path.join(ROOT, "usr", "share", "plasma", "plasmoids")


def read_text(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


FAKE_MMCLI_PY = r"""import json
import os
import sys

log_path = os.environ["KC_LOG"]
with open(log_path, "a", encoding="utf-8") as lf:
    lf.write("mmcli " + " ".join(sys.argv[1:]) + "\n")

args = sys.argv[1:]
mode = os.environ.get("KC_MODE", "5g")

if mode == "none":
    if "-L" in args:
        print(json.dumps({"modem-list": []}))
        sys.exit(0)
    sys.exit(1)

if "-L" in args:
    print(json.dumps({"modem-list": ["/org/freedesktop/ModemManager1/Modem/0"]}))
    sys.exit(0)

if "-i" in args:
    print(json.dumps({
        "sim": {
            "dbus-path": "/org/freedesktop/ModemManager1/SIM/0",
            "properties": {
                "active": "yes",
                "imsi": "310260123456789",
                "iccid": "89012601234567890123",
                "operator-name": "T-Mobile",
                "operator-id": "310260",
            },
        }
    }))
    sys.exit(0)

if "-b" in args:
    print(json.dumps({
        "bearer": {
            "properties": {
                "apn": "fast.t-mobile.com",
                "roaming": "allowed",
            }
        }
    }))
    sys.exit(0)

if "--messaging-list-sms" in args:
    print(json.dumps({"modem.messaging.sms": ["/org/freedesktop/ModemManager1/SMS/0"]}))
    sys.exit(0)

if "-s" in args and "--send" in args:
    print("successfully sent the SMS")
    sys.exit(0)

if "-s" in args:
    print(json.dumps({
        "sms": {
            "dbus-path": "/org/freedesktop/ModemManager1/SMS/0",
            "content": {"number": "+15559876543", "text": "Welcome to 5G"},
            "properties": {"state": "received", "timestamp": "2026-12-04T10:00:00Z"},
        }
    }))
    sys.exit(0)

if any(a.startswith("--messaging-create-sms=") for a in args):
    print("Successfully created new SMS: /org/freedesktop/ModemManager1/SMS/1")
    sys.exit(0)

if "--voice-list-calls" in args:
    print(json.dumps({"modem.voice.call": ["/org/freedesktop/ModemManager1/Call/0"]}))
    sys.exit(0)

if "-o" in args and ("--start" in args or "--hangup" in args):
    print("ok")
    sys.exit(0)

if "-o" in args:
    print(json.dumps({
        "call": {
            "dbus-path": "/org/freedesktop/ModemManager1/Call/0",
            "properties": {"number": "+15551112222", "direction": "outgoing", "state": "active"},
        }
    }))
    sys.exit(0)

if any(a.startswith("--voice-create-call=") for a in args):
    print("Successfully created new call: /org/freedesktop/ModemManager1/Call/2")
    sys.exit(0)

if "--voice-hangup-all" in args:
    print("ok")
    sys.exit(0)

if any(a.startswith("--sim=") for a in args):
    if any(a == "--pin=9999" for a in args):
        sys.stderr.write("error: couldn't send PIN code to the SIM: Incorrect password\n")
        sys.exit(1)
    print("successfully sent PIN code to the SIM")
    sys.exit(0)

if any(a.startswith("--set-allowed-modes=") for a in args):
    print("successfully set current modes in the modem")
    sys.exit(0)

if "-m" in args:
    locked = mode == "locked"
    techs = ["5gnr", "lte"] if mode == "5gnsa" else ["5gnr"]
    print(json.dumps({
        "modem": {
            "dbus-path": "/org/freedesktop/ModemManager1/Modem/0",
            "generic": {
                "manufacturer": "Qualcomm",
                "model": "Snapdragon X62 5G",
                "equipment-identifier": "353456789012345",
                "state": "locked" if locked else "connected",
                "primary-port": "wwan0mbim0",
                "own-numbers": ["+15551234567"],
                "signal-quality": {"value": "84", "recent": "yes"},
                "access-technologies": [] if locked else techs,
                "current-modes": "allowed: 3g, 4g, 5g; preferred: 5g",
                "sim": "/org/freedesktop/ModemManager1/SIM/0",
                "unlock-required": "sim-pin" if locked else "none",
                "bearers": ["/org/freedesktop/ModemManager1/Bearer/0"],
            },
            "3gpp": {
                "imei": "353456789012345",
                "operator-name": "T-Mobile",
                "operator-code": "310260",
                "registration-state": "idle" if locked else "home",
                "eps": {"initial-bearer-settings": {"apn": "fast.t-mobile.com"}},
            },
        }
    }))
    sys.exit(0)

sys.exit(0)
"""

FAKE_NMCLI_PY = r"""import os
import sys

log_path = os.environ["KC_LOG"]
with open(log_path, "a", encoding="utf-8") as lf:
    lf.write("nmcli " + " ".join(sys.argv[1:]) + "\n")

args = sys.argv[1:]
wwan = os.environ.get("KC_WWAN", "enabled")
has_conn = os.environ.get("KC_HAS_CONN", "1") == "1"
home_only = os.environ.get("KC_HOME_ONLY", "no")

if args == ["radio", "wwan"]:
    print(wwan)
    sys.exit(0)

if args[:2] == ["radio", "wwan"] and len(args) == 3:
    sys.exit(0)

if "connection" in args and "show" in args and "UUID,TYPE,NAME,ACTIVE" in args:
    if has_conn:
        print("11111111-2222-3333-4444-555555555555:gsm:Cellular:yes")
    sys.exit(0)

if "connection" in args and "show" in args and "gsm.apn,gsm.home-only" in args:
    print("gsm.apn:fast.t-mobile.com")
    print("gsm.home-only:" + home_only)
    sys.exit(0)

sys.exit(0)
"""

SAMPLE_APN_XML = """<?xml version="1.0"?>
<serviceproviders format="2.0">
  <country code="us">
    <provider>
      <name>T-Mobile</name>
      <gsm>
        <network-id mcc="310" mnc="260"/>
        <apn value="fast.t-mobile.com">
          <name>T-Mobile LTE/5G</name>
        </apn>
      </gsm>
    </provider>
    <provider>
      <name>AT&amp;T</name>
      <gsm>
        <network-id mcc="310" mnc="410"/>
        <apn value="nxtgenphone">
          <name>AT&amp;T Nextgenphone</name>
        </apn>
      </gsm>
    </provider>
  </country>
</serviceproviders>
"""


class CellularCli(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="kwick-cellular-test-")
        self.addCleanup(shutil.rmtree, self.tmp)
        self.log = os.path.join(self.tmp, "calls.log")
        self.mm_bin = self.make_stub("mmcli", FAKE_MMCLI_PY)
        self.nm_bin = self.make_stub("nmcli", FAKE_NMCLI_PY)
        self.apn_xml = os.path.join(self.tmp, "serviceproviders.xml")
        with open(self.apn_xml, "w", encoding="utf-8") as f:
            f.write(SAMPLE_APN_XML)
        self.env = dict(
            os.environ,
            KWICK_MMCLI=self.mm_bin,
            KWICK_NMCLI=self.nm_bin,
            KWICK_APN_XML=self.apn_xml,
            KC_LOG=self.log,
        )
        self.env.pop("KWICK_CELLULAR_FIXTURE", None)

    def make_stub(self, name, py_body):
        py_path = os.path.join(self.tmp, name + "_impl.py")
        with open(py_path, "w", encoding="utf-8") as f:
            f.write(py_body)
        if os.name == "nt":
            return py_path
        wrapper = os.path.join(self.tmp, name)
        with open(wrapper, "w", encoding="utf-8") as f:
            f.write("#!/bin/sh\nexec '%s' '%s' \"$@\"\n" % (sys.executable, py_path))
        os.chmod(wrapper, stat.S_IRWXU | stat.S_IRGRP | stat.S_IXGRP | stat.S_IROTH | stat.S_IXOTH)
        return wrapper

    def run_cli(self, *args, **extra_env):
        e = dict(self.env, **extra_env)
        return subprocess.run([sys.executable, CLI] + list(args), capture_output=True, text=True, env=e, timeout=15)

    def calls(self):
        if not os.path.exists(self.log):
            return ""
        return read_text(self.log)

    def test_status_5g_connected_from_mmcli_and_nmcli(self):
        r = self.run_cli("status")
        self.assertEqual(r.returncode, 0, r.stderr)
        st = json.loads(r.stdout)
        self.assertTrue(st["available"])
        self.assertTrue(st["enabled"])
        self.assertEqual(len(st["modems"]), 1)
        m = st["modems"][0]
        self.assertEqual(m["id"], "0")
        self.assertEqual(m["manufacturer"], "Qualcomm")
        self.assertEqual(m["model"], "Snapdragon X62 5G")
        self.assertEqual(m["imei"], "353456789012345")
        self.assertEqual(m["state"], "connected")
        self.assertEqual(m["primary_port"], "wwan0mbim0")
        self.assertEqual(m["carrier"], "T-Mobile")
        self.assertEqual(m["signal"], 84)
        self.assertEqual(m["bars"], 4)
        self.assertEqual(m["tech"], "5G")
        self.assertEqual(m["phone_number"], "+1 (555) 123-4567")
        self.assertEqual(m["apn"], "fast.t-mobile.com")
        self.assertEqual(m["preferred_mode"], "5g")
        self.assertTrue(m["data_enabled"])
        self.assertTrue(m["roaming_allowed"])
        self.assertTrue(m["sim"]["present"])
        self.assertFalse(m["sim"]["locked"])
        self.assertEqual(m["sim"]["iccid"], "89012601234567890123")
        self.assertEqual(m["sim"]["imsi"], "310260123456789")
        self.assertTrue(m["sms_supported"])
        self.assertTrue(m["voice_supported"])
        self.assertEqual(m["sms_count"], 1)
        self.assertEqual(len(m["active_calls"]), 1)

    def test_status_5g_nsa_and_locked_sim_and_no_modem(self):
        r = self.run_cli("status", KC_MODE="5gnsa")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout)["modems"][0]["tech"], "5G NSA")

        r = self.run_cli("status", KC_MODE="locked", KC_HOME_ONLY="yes")
        self.assertEqual(r.returncode, 0, r.stderr)
        m = json.loads(r.stdout)["modems"][0]
        self.assertEqual(m["state"], "locked")
        self.assertTrue(m["sim"]["locked"])
        self.assertEqual(m["sim"]["lock_reason"], "sim-pin")
        self.assertFalse(m["roaming_allowed"])

        r = self.run_cli("status", KC_MODE="none")
        self.assertEqual(r.returncode, 0, r.stderr)
        st = json.loads(r.stdout)
        self.assertEqual(st, {"available": False, "enabled": False, "modems": []})

    def test_fixture_mode_5g_and_locked_sim(self):
        fx_path = os.path.join(self.tmp, "fixture.json")
        fixture = {
            "status": {
                "available": True,
                "enabled": True,
                "modems": [
                    {
                        "id": "0",
                        "manufacturer": "MediaTek",
                        "model": "T700 5G",
                        "imei": "351111222233334",
                        "state": "locked",
                        "primary_port": "wwan0mbim0",
                        "carrier": "AT&T",
                        "signal": 62,
                        "bars": 3,
                        "tech": "LTE",
                        "phone_number": "+1 (415) 555-0199",
                        "sim": {
                            "present": True,
                            "locked": True,
                            "lock_reason": "sim-pin",
                            "iccid": "89014101234567890123",
                            "operator_name": "AT&T",
                            "imsi": "310410123456789",
                        },
                        "data_enabled": True,
                        "roaming_allowed": False,
                        "apn": "nxtgenphone",
                        "preferred_mode": "4g",
                        "sms_supported": True,
                        "voice_supported": True,
                        "sms_count": 2,
                        "active_calls": [],
                    }
                ],
            },
            "messages": [{"id": "0", "number": "+14155550100", "text": "Hi", "state": "received", "timestamp": ""}],
            "calls": [],
        }
        with open(fx_path, "w", encoding="utf-8") as f:
            json.dump(fixture, f)
        r = self.run_cli("status", KWICK_CELLULAR_FIXTURE=fx_path)
        self.assertEqual(r.returncode, 0, r.stderr)
        st = json.loads(r.stdout)
        self.assertEqual(st["modems"][0]["carrier"], "AT&T")
        self.assertTrue(st["modems"][0]["sim"]["locked"])
        self.assertEqual(st["modems"][0]["bars"], 3)
        self.assertEqual(st["modems"][0]["phone_number"], "+1 (415) 555-0199")
        r2 = self.run_cli("sms", "list", KWICK_CELLULAR_FIXTURE=fx_path)
        self.assertEqual(json.loads(r2.stdout)["messages"][0]["text"], "Hi")
        r3 = self.run_cli("data", "off", KWICK_CELLULAR_FIXTURE=fx_path)
        self.assertEqual(json.loads(r3.stdout), {"ok": True, "data_enabled": False})
        self.assertEqual(self.calls(), "")

    def test_data_roaming_apn_pin_mode_sms_call_actions(self):
        r = self.run_cli("data", "off")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("nmcli connection down uuid 11111111-2222-3333-4444-555555555555", self.calls())
        self.assertIn("nmcli radio wwan off", self.calls())

        r = self.run_cli("data", "on")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("nmcli radio wwan on", self.calls())
        self.assertIn("nmcli connection up uuid 11111111-2222-3333-4444-555555555555", self.calls())

        r = self.run_cli("roaming", "off")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("gsm.home-only yes", self.calls())

        r = self.run_cli("roaming", "on")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("gsm.home-only no", self.calls())

        r = self.run_cli("apn", "broadband", "alice", "secret")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("gsm.apn broadband gsm.username alice gsm.password secret", self.calls())

        r = self.run_cli("apn", "nxtgenphone", KC_HAS_CONN="0")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("nmcli connection add type gsm con-name Cellular", self.calls())

        r = self.run_cli("pin", "unlock", "1234")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("mmcli --sim=0 --pin=1234", self.calls())

        self.assertEqual(self.run_cli("pin", "unlock", "12").returncode, 2)
        self.assertEqual(self.run_cli("pin", "unlock", "9999").returncode, 1)

        for mode, expected in (
            ("auto", "--set-allowed-modes=any"),
            ("5g", "--set-allowed-modes=5g|4g|3g --set-preferred-mode=5g"),
            ("4g", "--set-allowed-modes=4g|3g --set-preferred-mode=4g"),
            ("3g", "--set-allowed-modes=3g --set-preferred-mode=none"),
        ):
            r = self.run_cli("mode", mode)
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertIn(expected, self.calls())
        self.assertEqual(self.run_cli("mode", "6g").returncode, 2)

        r = self.run_cli("sms", "list")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout)["messages"][0]["text"], "Welcome to 5G")

        r = self.run_cli("sms", "send", "+15551234567", "Hello KwickOS")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("--messaging-create-sms=text='Hello KwickOS',number='+15551234567'", self.calls())
        self.assertIn("mmcli -m 0 -s 1 --send", self.calls())

        r = self.run_cli("call", "list")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout)["calls"][0]["number"], "+15551112222")

        r = self.run_cli("call", "dial", "+15551234567")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("--voice-create-call=number=+15551234567", self.calls())
        self.assertIn("mmcli -m 0 -o 2 --start", self.calls())

        r = self.run_cli("call", "hangup", "2")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("mmcli -m 0 -o 2 --hangup", self.calls())

        r = self.run_cli("call", "hangup")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("mmcli -m 0 --voice-hangup-all", self.calls())

    def test_apn_presets_reads_serviceproviders_xml(self):
        r = self.run_cli("apn-presets", "310260")
        self.assertEqual(r.returncode, 0, r.stderr)
        presets = json.loads(r.stdout)["presets"]
        self.assertEqual(len(presets), 1)
        self.assertEqual(presets[0]["provider"], "T-Mobile")
        self.assertEqual(presets[0]["apn"], "fast.t-mobile.com")


class CellularIntegration(unittest.TestCase):
    def test_packages_list_has_cellular_packages(self):
        pkgs = set(read_text(os.path.join(REPO, "desktop", "packages.list")).split())
        for pkg in ("modemmanager", "mobile-broadband-provider-info", "libqmi-utils", "libmbim-utils", "usb-modeswitch-data"):
            self.assertIn(pkg, pkgs)

    def test_networkmanager_cellular_conf_and_modemmanager_service(self):
        nm_conf = read_text(os.path.join(ROOT, "etc", "NetworkManager", "conf.d", "25-kwick-cellular.conf"))
        for needle in ("[device-kwick-wwan]", "match-device=type:gsm,type:cdma", "managed=true", "[connection-kwick-wwan]", "connection.metered=1"):
            self.assertIn(needle, nm_conf)
        units = read_text(os.path.join(ROOT, "usr", "lib", "kwick", "desktop-units"))
        self.assertRegex(units, r'BUS="[^"]*\bModemManager\b[^"]*"')

    def test_kernel_generic_config_has_wwan_modules(self):
        cfg = set(read_text(os.path.join(REPO, "config", "kernel", "generic.config")).splitlines())
        required = (
            "CONFIG_USB_SERIAL=m",
            "CONFIG_USB_SERIAL_OPTION=m",
            "CONFIG_USB_SERIAL_QUALCOMM=m",
            "CONFIG_USB_ACM=m",
            "CONFIG_USB_WDM=m",
            "CONFIG_USB_NET_QMI_WWAN=m",
            "CONFIG_USB_NET_CDC_MBIM=m",
            "CONFIG_USB_NET_CDC_NCM=m",
            "CONFIG_USB_NET_HUAWEI_CDC_NCM=m",
            "CONFIG_USB_NET_RNDIS_HOST=m",
            "CONFIG_WWAN=m",
            "CONFIG_MHI_BUS=m",
            "CONFIG_MHI_BUS_PCI_GENERIC=m",
            "CONFIG_MHI_NET=m",
            "CONFIG_MHI_WWAN_CTRL=m",
            "CONFIG_MHI_WWAN_MBIM=m",
            "CONFIG_MTK_T7XX=m",
            "CONFIG_IOSM=m",
            "CONFIG_QRTR=m",
            "CONFIG_QRTR_MHI=m",
            "CONFIG_QRTR_SMD=m",
            "CONFIG_QRTR_TUN=m",
            "CONFIG_RPMSG_WWAN_CTRL=m",
        )
        for sym in required:
            self.assertIn(sym, cfg)

    def test_page_network_qml_wiring_and_idle_discipline(self):
        qml = read_text(os.path.join(SETTINGS, "PageNetwork.qml"))
        for needle in (
            "kwick-cellular status",
            "kwick-cellular data ",
            "kwick-cellular roaming ",
            "kwick-cellular mode ",
            "kwick-cellular apn ",
            "kwick-cellular pin unlock ",
            "kwick-cellular sms send ",
            "SIM Card Locked",
            "Data Roaming",
            "Network Mode",
            "Access Point Name (APN)",
            "Modem Info",
            "running: page.visible && page.cellular.available && Qt.application.state === Qt.ApplicationActive",
        ):
            self.assertIn(needle, qml)

    def test_plasmoids_wire_cellular_indicator_and_quick_tile(self):
        src = read_text(os.path.join(PLASMOIDS, "org.kwickos.quicksettings", "contents", "ui", "CellularSource.qml"))
        for needle in (
            "kwick-cellular status",
            "kwick-cellular data ",
            "kwick-cellular roaming ",
            "kwick-cellular mode ",
            "property bool roaming:",
            "property string mode:",
            "property string number:",
            "property string simState:",
            "property int signalPercent:",
            "property int bars:",
            "function setRoaming(",
            "function setMode(",
            "interval: source.watching && source.available ? 15000 : 0",
        ):
            self.assertIn(needle, src)

        qs_main = read_text(os.path.join(PLASMOIDS, "org.kwickos.quicksettings", "contents", "ui", "main.qml"))
        self.assertIn("CellularSource", qs_main)
        self.assertIn("visible: cellSource.available", qs_main)

        qs_panel = read_text(os.path.join(PLASMOIDS, "org.kwickos.quicksettings", "contents", "ui", "QuickPanel.qml"))
        self.assertIn('"Cellular"', qs_panel)
        self.assertIn("panel.qs.cell.toggle()", qs_panel)
        self.assertIn('onExpand: panel.openPage("cellular")', qs_panel)
        cell_tile_m = re.search(r'QuickTile\s*\{[^}]*panel\.qs\.cell\.toggle\(\)[^}]*\}', qs_panel, re.S)
        self.assertIsNotNone(cell_tile_m)
        self.assertIn("split: true", cell_tile_m.group(0))

        qs_page = read_text(os.path.join(PLASMOIDS, "org.kwickos.quicksettings", "contents", "ui", "CellularPage.qml"))
        for needle in (
            "PageHeader",
            "Mobile Data",
            "Data Roaming",
            "Network Mode",
            '"Auto"',
            '"5G"',
            '"4G"',
            '"3G"',
            "#0A84FF",
            "Open Phone",
            "kwick-phone",
            "Network Settings",
            "kwick-settings network",
            "cell.setEnabled(",
            "cell.setRoaming(",
            "cell.setMode(",
            "cell.signalPercent",
            "cell.bars",
        ):
            self.assertIn(needle, qs_page)

        cc_main = read_text(os.path.join(PLASMOIDS, "org.kwickos.controlcenter", "contents", "ui", "main.qml"))
        self.assertIn("CellularSource.qml", cc_main)
        self.assertIn('title: "Cellular"', cc_main)
        self.assertIn("CellularPage {", cc_main)
        self.assertIn('onDetails: root.page = "cellular"', cc_main)
        self.assertIn('root.run("kwick-phone")', cc_main)
        self.assertIn('root.run("kwick-settings network")', cc_main)

        cc_page = read_text(os.path.join(PLASMOIDS, "org.kwickos.controlcenter", "contents", "ui", "CellularPage.qml"))
        for needle in (
            "Mobile Data",
            "Data Roaming",
            "Network Mode",
            '"Auto"',
            '"5G"',
            '"4G"',
            '"3G"',
            "#0A84FF",
            "Open Phone",
            "Network Settings",
            "cell.setEnabled(",
            "cell.setRoaming(",
            "cell.setMode(",
            "signal openPhone()",
            "signal openSettings()",
        ):
            self.assertIn(needle, cc_page)

    def test_kwick_touch_syncs_phone_launcher_visibility(self):
        touch_script = os.path.join(ROOT, "usr", "bin", "kwick-touch")
        text = read_text(touch_script)
        for needle in (
            "sync_tablet_desktop()",
            "sync_phone_desktop()",
            "kwick-phone.desktop",
            "kwick-messages.desktop",
            "NoDisplay=true",
            "Hidden=true",
            "sync_phone_desktop \"$1\"",
        ):
            self.assertIn(needle, text)

        if os.name != "posix" or not shutil.which("sh"):
            return

        tmp = tempfile.mkdtemp(prefix="kwick-touch-phone-test-")
        self.addCleanup(shutil.rmtree, tmp)
        bin_dir = os.path.join(tmp, "bin")
        os.makedirs(bin_dir)
        for name in ("kwriteconfig6", "kreadconfig6", "qdbus6", "gsettings", "hyprctl", "swaymsg", "pkill", "dbus-send", "kwick-dock"):
            p = os.path.join(bin_dir, name)
            with open(p, "w", encoding="utf-8") as f:
                f.write("#!/bin/sh\nexit 0\n")
            os.chmod(p, 0o755)
        layout_bin = os.path.join(bin_dir, "kwick-layout")
        with open(layout_bin, "w", encoding="utf-8") as f:
            f.write("#!/bin/sh\necho macos\n")
        os.chmod(layout_bin, 0o755)

        cfg = os.path.join(tmp, "config")
        data_home = os.path.join(tmp, "data")
        udev = os.path.join(tmp, "udev")
        os.makedirs(udev)
        sys_phone = os.path.join(tmp, "sys-kwick-phone.desktop")
        sys_msgs = os.path.join(tmp, "sys-kwick-messages.desktop")
        override = os.path.join(data_home, "applications", "kwick-phone.desktop")
        msg_override = os.path.join(data_home, "applications", "kwick-messages.desktop")

        env = dict(
            os.environ,
            HOME=tmp,
            XDG_CONFIG_HOME=cfg,
            XDG_DATA_HOME=data_home,
            XDG_RUNTIME_DIR=tmp,
            XDG_CURRENT_DESKTOP="KDE",
            KWICK_UDEV_DATA=udev,
            KWICK_PHONE_DESKTOP=sys_phone,
            KWICK_MESSAGES_DESKTOP=sys_msgs,
            PATH=bin_dir + ":/usr/bin:/bin",
        )
        for k in ("SWAYSOCK", "HYPRLAND_INSTANCE_SIGNATURE", "WAYLAND_DISPLAY"):
            env.pop(k, None)

        r = subprocess.run(["sh", touch_script, "apply"], capture_output=True, text=True, env=env, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertFalse(os.path.exists(override))
        self.assertFalse(os.path.exists(msg_override))

        with open(sys_phone, "w", encoding="utf-8") as f:
            f.write("[Desktop Entry]\nName=Phone\nExec=kwick-phone\n")
        with open(sys_msgs, "w", encoding="utf-8") as f:
            f.write("[Desktop Entry]\nName=Messages\nExec=kwick-messages\n")

        r = subprocess.run(["sh", touch_script, "apply"], capture_output=True, text=True, env=env, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertTrue(os.path.isfile(override))
        self.assertTrue(os.path.isfile(msg_override))
        self.assertEqual(read_text(override), "[Desktop Entry]\nNoDisplay=true\nHidden=true\n")
        self.assertEqual(read_text(msg_override), "[Desktop Entry]\nNoDisplay=true\nHidden=true\n")

        r = subprocess.run(["sh", touch_script, "tablet", "on"], capture_output=True, text=True, env=env, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertFalse(os.path.exists(override))
        self.assertFalse(os.path.exists(msg_override))

        r = subprocess.run(["sh", touch_script, "tablet", "off"], capture_output=True, text=True, env=env, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertTrue(os.path.isfile(override))
        self.assertTrue(os.path.isfile(msg_override))
        self.assertEqual(read_text(override), "[Desktop Entry]\nNoDisplay=true\nHidden=true\n")
        self.assertEqual(read_text(msg_override), "[Desktop Entry]\nNoDisplay=true\nHidden=true\n")

    def test_zero_comments_in_new_and_modified_files(self):
        qml_files = (
            os.path.join(SETTINGS, "PageNetwork.qml"),
            os.path.join(PLASMOIDS, "org.kwickos.quicksettings", "contents", "ui", "CellularSource.qml"),
            os.path.join(PLASMOIDS, "org.kwickos.quicksettings", "contents", "ui", "CellularPage.qml"),
            os.path.join(PLASMOIDS, "org.kwickos.quicksettings", "contents", "ui", "main.qml"),
            os.path.join(PLASMOIDS, "org.kwickos.quicksettings", "contents", "ui", "QuickPanel.qml"),
            os.path.join(PLASMOIDS, "org.kwickos.controlcenter", "contents", "ui", "CellularPage.qml"),
            os.path.join(PLASMOIDS, "org.kwickos.controlcenter", "contents", "ui", "main.qml"),
        )
        for path in qml_files:
            t = read_text(path)
            self.assertNotRegex(t, r"(?m)^\s*//", path)
            self.assertNotIn("/*", t, path)
        for path in (
            CLI,
            os.path.join(ROOT, "usr", "bin", "kwick-touch"),
            os.path.abspath(__file__),
            os.path.join(ROOT, "etc", "NetworkManager", "conf.d", "25-kwick-cellular.conf"),
        ):
            lines = read_text(path).splitlines()
            for idx, line in enumerate(lines, 1):
                if idx == 1 and line.startswith("#!"):
                    continue
                self.assertNotRegex(line, r"^\s*#", "%s:%d" % (path, idx))


if __name__ == "__main__":
    unittest.main()
