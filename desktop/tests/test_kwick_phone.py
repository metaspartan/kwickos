import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
ROOT = os.path.join(HERE, "..", "rootfs")
CLI = os.path.join(ROOT, "usr", "bin", "kwick-cellular")
LAUNCHER = os.path.join(ROOT, "usr", "bin", "kwick-phone")
DESKTOP = os.path.join(ROOT, "usr", "share", "applications", "kwick-phone.desktop")
ICON = os.path.join(ROOT, "usr", "share", "icons", "hicolor", "scalable", "apps", "kwick-phone.svg")
PHONE_QML = os.path.join(ROOT, "usr", "share", "kwick", "phone")
MSG_LAUNCHER = os.path.join(ROOT, "usr", "bin", "kwick-messages")
MSG_DESKTOP = os.path.join(ROOT, "usr", "share", "applications", "kwick-messages.desktop")
MSG_ICON = os.path.join(ROOT, "usr", "share", "icons", "hicolor", "scalable", "apps", "kwick-messages.svg")
MSG_QML = os.path.join(ROOT, "usr", "share", "kwick", "messages")
APPINDEX_H = os.path.join(REPO, "src", "kwick-spotlight", "apps", "appindex.h")
APPINDEX_CPP = os.path.join(REPO, "src", "kwick-spotlight", "apps", "appindex.cpp")


def read_text(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


FAKE_MMCLI_PHONE = r"""import json
import os
import sys

log_path = os.environ["KP_LOG"]
with open(log_path, "a", encoding="utf-8") as lf:
    lf.write("mmcli " + " ".join(sys.argv[1:]) + "\n")

args = sys.argv[1:]
mode = os.environ.get("KP_MODE", "5g")

if mode == "none":
    if "-L" in args:
        print(json.dumps({"modem-list": []}))
        sys.exit(0)
    sys.exit(1)

if "-L" in args:
    print(json.dumps({"modem-list": ["/org/freedesktop/ModemManager1/Modem/0"]}))
    sys.exit(0)

if "--voice-list-calls" in args:
    print(json.dumps({"modem.voice.call": ["/org/freedesktop/ModemManager1/Call/7"]}))
    sys.exit(0)

if "-o" in args and ("--accept" in args or "--hangup" in args or "--start" in args or any(a.startswith("--send-dtmf=") for a in args)):
    print("ok")
    sys.exit(0)

if "-o" in args:
    print(json.dumps({
        "call": {
            "dbus-path": "/org/freedesktop/ModemManager1/Call/7",
            "properties": {"number": "+14155550199", "direction": "incoming", "state": "ringing-in"},
        }
    }))
    sys.exit(0)

if any(a.startswith("--voice-create-call=") for a in args):
    print("Successfully created new call: /org/freedesktop/ModemManager1/Call/8")
    sys.exit(0)

if "--voice-hangup-all" in args:
    print("ok")
    sys.exit(0)

if "--messaging-list-sms" in args:
    print(json.dumps({"modem.messaging.sms": ["/org/freedesktop/ModemManager1/SMS/5"]}))
    sys.exit(0)

if "-s" in args and "--send" in args:
    print("successfully sent the SMS")
    sys.exit(0)

if "-s" in args:
    print(json.dumps({
        "sms": {
            "dbus-path": "/org/freedesktop/ModemManager1/SMS/5",
            "content": {"number": "+14155550199", "text": "See you at 5!"},
            "properties": {"state": "received", "timestamp": "2026-12-04T18:00:00Z"},
        }
    }))
    sys.exit(0)

if any(a.startswith("--messaging-create-sms=") for a in args):
    print("Successfully created new SMS: /org/freedesktop/ModemManager1/SMS/6")
    sys.exit(0)

sys.exit(0)
"""


class PhoneCliTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="kwick-phone-test-")
        self.addCleanup(shutil.rmtree, self.tmp)
        self.log = os.path.join(self.tmp, "mmcli.log")
        self.phone_dir = os.path.join(self.tmp, "phone_store")
        self.mm_bin = self.make_stub("mmcli", FAKE_MMCLI_PHONE)
        self.env = dict(
            os.environ,
            KWICK_MMCLI=self.mm_bin,
            KWICK_PHONE_DIR=self.phone_dir,
            KP_LOG=self.log,
        )
        self.env.pop("KWICK_CELLULAR_FIXTURE", None)

    def make_stub(self, name, py_body):
        py_path = os.path.join(self.tmp, name + "_stub.py")
        with open(py_path, "w", encoding="utf-8") as f:
            f.write(py_body)
        if os.name == "nt":
            return py_path
        wrapper = os.path.join(self.tmp, name)
        with open(wrapper, "w", encoding="utf-8") as f:
            f.write("#!/bin/sh\nexec '%s' '%s' \"$@\"\n" % (sys.executable, py_path))
        os.chmod(wrapper, stat.S_IRWXU | stat.S_IRGRP | stat.S_IXGRP | stat.S_IROTH | stat.S_IXOTH)
        return wrapper

    def run_cli(self, *args, **extra):
        e = dict(self.env, **extra)
        return subprocess.run([sys.executable, CLI] + list(args), capture_output=True, text=True, env=e, timeout=15)

    def log_text(self):
        return read_text(self.log) if os.path.exists(self.log) else ""

    def test_contacts_crud_and_contact_enrichment(self):
        r = self.run_cli("contacts")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout)["contacts"], [])

        r = self.run_cli("contact-save", "Maya Lin", "+14155550199")
        self.assertEqual(r.returncode, 0, r.stderr)
        saved = json.loads(r.stdout)["contact"]
        self.assertEqual(saved["name"], "Maya Lin")
        self.assertEqual(saved["formatted"], "+1 (415) 555-0199")
        cid = saved["id"]

        r = self.run_cli("contact-save", "Maya Chen", "+14155550199", cid)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout)["contact"]["name"], "Maya Chen")

        r = self.run_cli("calls")
        self.assertEqual(r.returncode, 0, r.stderr)
        calls = json.loads(r.stdout)["calls"]
        self.assertEqual(len(calls), 1)
        self.assertEqual(calls[0]["id"], "7")
        self.assertEqual(calls[0]["name"], "Maya Chen")
        self.assertEqual(calls[0]["state"], "ringing-in")

        r = self.run_cli("contact-delete", cid)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(self.run_cli("contacts").stdout)["contacts"], [])

    def test_voice_controls_and_recents_lifecycle(self):
        self.run_cli("contact-save", "Alex Rivera", "+14155550142")

        r = self.run_cli("call", "dial", "+14155550142")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("--voice-create-call=number=+14155550142", self.log_text())
        self.assertIn("mmcli -m 0 -o 8 --start", self.log_text())

        r = self.run_cli("call", "+14155550100")
        self.assertEqual(r.returncode, 0, r.stderr)

        r = self.run_cli("answer", "7")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("mmcli -m 0 -o 7 --accept", self.log_text())

        r = self.run_cli("dtmf", "7", "123#")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("mmcli -m 0 -o 7 --send-dtmf=123#", self.log_text())
        self.assertEqual(self.run_cli("dtmf", "7", "INVALID").returncode, 2)

        r = self.run_cli("hangup", "7")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("mmcli -m 0 -o 7 --hangup", self.log_text())

        r = self.run_cli("hangup")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("mmcli -m 0 --voice-hangup-all", self.log_text())

        rec = json.loads(self.run_cli("recents").stdout)["recents"]
        self.assertEqual(len(rec), 2)
        names = {x["number"]: x["name"] for x in rec}
        self.assertEqual(names["+14155550142"], "Alex Rivera")

        first_id = rec[0]["id"]
        self.assertEqual(self.run_cli("recents-delete", first_id).returncode, 0)
        self.assertEqual(len(json.loads(self.run_cli("recents").stdout)["recents"]), 1)

        self.assertEqual(self.run_cli("recents-clear").returncode, 0)
        self.assertEqual(json.loads(self.run_cli("recents").stdout)["recents"], [])

    def test_messages_merge_send_and_read(self):
        self.run_cli("contact-save", "Maya Lin", "+14155550199")

        r = self.run_cli("sms", "+14155550199", "On my way now!")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("--messaging-create-sms=text='On my way now!',number='+14155550199'", self.log_text())
        self.assertIn("mmcli -m 0 -s 6 --send", self.log_text())

        r = self.run_cli("messages")
        self.assertEqual(r.returncode, 0, r.stderr)
        threads = json.loads(r.stdout)["threads"]
        self.assertEqual(len(threads), 1)
        th = threads[0]
        self.assertEqual(th["name"], "Maya Lin")
        self.assertEqual(len(th["messages"]), 2)
        self.assertEqual(th["unread"], 1)
        self.assertEqual(th["lastText"], "On my way now!")

        r_offline = self.run_cli("calls", KP_MODE="none")
        self.assertEqual(r_offline.returncode, 0, r_offline.stderr)
        self.assertEqual(json.loads(r_offline.stdout)["calls"], [])

    def test_fixture_mode_full_phone_workflow(self):
        fx_path = os.path.join(self.tmp, "phone_fixture.json")
        fixture = {
            "status": {
                "available": True,
                "enabled": True,
                "modems": [
                    {
                        "id": "0",
                        "carrier": "T-Mobile",
                        "signal": 88,
                        "bars": 4,
                        "tech": "5G",
                        "state": "connected",
                        "phone_number": "+1 (415) 555-0101",
                        "sim": {"present": True, "locked": False, "lock_reason": "", "iccid": "", "operator_name": "T-Mobile", "imsi": ""},
                        "data_enabled": True,
                        "roaming_allowed": True,
                        "apn": "fast.t-mobile.com",
                        "preferred_mode": "5g",
                        "sms_supported": True,
                        "voice_supported": True,
                        "sms_count": 2,
                        "active_calls": [],
                    }
                ],
            },
            "contacts": [
                {"id": "c-1", "name": "Elena Vance", "number": "+14155550188"},
            ],
            "recents": [
                {"id": "r-1", "number": "+14155550188", "direction": "missed", "state": "missed", "timestamp": "2026-12-04T19:00:00Z", "duration": 0},
            ],
            "messages": [
                {"id": "m-1", "number": "+14155550188", "text": "Coffee later?", "direction": "incoming", "state": "received", "timestamp": "2026-12-04T19:05:00Z", "read": False},
            ],
            "calls": [],
        }
        with open(fx_path, "w", encoding="utf-8") as f:
            json.dump(fixture, f)

        r = self.run_cli("messages", KWICK_CELLULAR_FIXTURE=fx_path)
        self.assertEqual(r.returncode, 0, r.stderr)
        threads = json.loads(r.stdout)["threads"]
        self.assertEqual(len(threads), 1)
        self.assertEqual(threads[0]["name"], "Elena Vance")
        self.assertEqual(threads[0]["unread"], 1)

        r = self.run_cli("messages-read", "+14155550188", KWICK_CELLULAR_FIXTURE=fx_path)
        self.assertEqual(r.returncode, 0, r.stderr)
        threads = json.loads(self.run_cli("messages", KWICK_CELLULAR_FIXTURE=fx_path).stdout)["threads"]
        self.assertEqual(threads[0]["unread"], 0)

        r = self.run_cli("sms", "send", "+14155550188", "Sounds great!", KWICK_CELLULAR_FIXTURE=fx_path)
        self.assertEqual(r.returncode, 0, r.stderr)
        threads = json.loads(self.run_cli("messages", KWICK_CELLULAR_FIXTURE=fx_path).stdout)["threads"]
        self.assertEqual(len(threads[0]["messages"]), 2)
        self.assertEqual(threads[0]["lastText"], "Sounds great!")
        self.assertEqual(self.log_text(), "")


class PhoneIntegrationTests(unittest.TestCase):
    def test_desktop_entries_have_tablet_only_gating_and_separate_handlers(self):
        phone_text = read_text(DESKTOP)
        for needle in (
            "Name=Phone",
            "GenericName=Voice Calls",
            "Icon=kwick-phone",
            "Exec=kwick-phone %u",
            "Categories=Network;Telephony;Utility;",
            "MimeType=x-scheme-handler/tel;",
            "X-Kwick-TabletOnly=true",
            "StartupWMClass=kwick-phone",
            "Terminal=false",
        ):
            self.assertIn(needle, phone_text)
        self.assertNotIn("x-scheme-handler/sms;", phone_text)

        msg_text = read_text(MSG_DESKTOP)
        for needle in (
            "Name=Messages",
            "GenericName=SMS Messaging",
            "Comment=Send and receive SMS text messages",
            "Icon=kwick-messages",
            "Exec=kwick-messages %u",
            "Categories=Network;InstantMessaging;Telephony;",
            "MimeType=x-scheme-handler/sms;",
            "X-Kwick-TabletOnly=true",
            "StartupWMClass=kwick-messages",
            "Terminal=false",
        ):
            self.assertIn(needle, msg_text)

    def test_launchers_and_svg_icons(self):
        sh = read_text(LAUNCHER)
        self.assertTrue(sh.startswith("#!/bin/sh\n"))
        for needle in (
            "KWICK_APP_ID=kwick-phone",
            "KWICK_APP_NAME=Phone",
            "KWICK_APP_ICON=kwick-phone",
            "KWICK_APP_SINGLE=1",
            "KWICK_APP_QML=",
            "QT_QUICK_CONTROLS_STYLE=Basic",
            "tel:*",
            "exec kwick-messages",
        ):
            self.assertIn(needle, sh)

        msg_sh = read_text(MSG_LAUNCHER)
        self.assertTrue(msg_sh.startswith("#!/bin/sh\n"))
        for needle in (
            "KWICK_APP_ID=kwick-messages",
            "KWICK_APP_NAME=Messages",
            "KWICK_APP_ICON=kwick-messages",
            "KWICK_APP_SINGLE=1",
            "KWICK_APP_QML=",
            "QT_QUICK_CONTROLS_STYLE=Basic",
            "--to)",
            "sms:*",
        ):
            self.assertIn(needle, msg_sh)

        svg = read_text(ICON)
        self.assertNotIn("<!--", svg)
        self.assertIn("#2AD162", svg)
        self.assertIn("#18A84B", svg)
        root = ET.fromstring(svg)
        self.assertEqual(root.attrib.get("viewBox"), "0 0 128 128")

        msg_svg = read_text(MSG_ICON)
        self.assertNotIn("<!--", msg_svg)
        self.assertIn("#32D74B", msg_svg)
        self.assertIn("#1DB954", msg_svg)
        msg_root = ET.fromstring(msg_svg)
        self.assertEqual(msg_root.attrib.get("viewBox"), "0 0 128 128")

    def test_appindex_tablet_only_gating(self):
        hdr = read_text(APPINDEX_H)
        cpp = read_text(APPINDEX_CPP)
        self.assertIn("bool tabletOnly = false;", hdr)
        self.assertIn("bool tabletModeEnabled();", hdr)
        for needle in (
            "X-Kwick-TabletOnly",
            "/kwick/touch",
            "tabletnow=",
            "e.tabletOnly && !tablet",
            "tablet:",
        ):
            self.assertIn(needle, cpp)

    def test_phone_qml_structure_and_idle_discipline(self):
        look = read_text(os.path.join(PHONE_QML, "Look.qml"))
        self.assertIn("onConfigChanged", look)
        self.assertIn("Qt.rgba(accent.r, accent.g, accent.b", look)
        self.assertNotIn("Timer", look)

        overlay = read_text(os.path.join(PHONE_QML, "ActiveCallOverlay.qml"))
        self.assertIn('running: overlay.active && overlay.callState === "active" && !overlay.onHold', overlay)

        main_qml = read_text(os.path.join(PHONE_QML, "Main.qml"))
        for needle in (
            "No SIM / Modem",
            "ActiveCallOverlay",
            "Keypad",
            "Recents",
            "Contacts",
            "kwick-messages",
            "Qt.FramelessWindowHint",
            "id: addContactFab",
            "verticalAlignment: Text.AlignVCenter",
        ):
            self.assertIn(needle, main_qml)
        self.assertNotIn('{ id: "messages"', main_qml)
        self.assertNotIn("statusPillRow", main_qml)

    def test_messages_qml_structure_and_idle_discipline(self):
        look = read_text(os.path.join(MSG_QML, "Look.qml"))
        self.assertIn("onConfigChanged", look)
        self.assertIn("Qt.rgba(accent.r, accent.g, accent.b", look)
        self.assertNotIn("accentBlue", look)
        self.assertNotIn("Timer", look)

        qmldir = read_text(os.path.join(MSG_QML, "qmldir"))
        self.assertIn("singleton Look 1.0 Look.qml", qmldir)

        main_qml = read_text(os.path.join(MSG_QML, "Main.qml"))
        for needle in (
            'title: "Messages"',
            "width > 680",
            "SwipeBack",
            "New Message",
            "Text Message (SMS)",
            "Search messages",
            "kwick-phone",
            "Qt.FramelessWindowHint",
            "id: composeFab",
            "Touch.keyboardInset",
            "verticalAlignment: Text.AlignVCenter",
        ):
            self.assertIn(needle, main_qml)
        self.assertNotIn("accentBlue", main_qml)
        self.assertNotIn("statusPillRow", main_qml)
        self.assertNotIn("repeat: true", main_qml)

    def test_zero_comments_in_all_owned_files(self):
        qml_and_cpp = (
            os.path.join(PHONE_QML, "Look.qml"),
            os.path.join(PHONE_QML, "Glyph.qml"),
            os.path.join(PHONE_QML, "CellularBridge.qml"),
            os.path.join(PHONE_QML, "ActiveCallOverlay.qml"),
            os.path.join(PHONE_QML, "Main.qml"),
            os.path.join(MSG_QML, "Look.qml"),
            os.path.join(MSG_QML, "Glyph.qml"),
            os.path.join(MSG_QML, "CellularBridge.qml"),
            os.path.join(MSG_QML, "Main.qml"),
            APPINDEX_H,
            APPINDEX_CPP,
        )
        for path in qml_and_cpp:
            t = read_text(path)
            self.assertNotRegex(t, r"(?m)^\s*//", path)
            self.assertNotIn("/*", t, path)

        hash_files = (CLI, LAUNCHER, DESKTOP, MSG_LAUNCHER, MSG_DESKTOP, os.path.abspath(__file__))
        for path in hash_files:
            lines = read_text(path).splitlines()
            for idx, line in enumerate(lines, 1):
                if idx == 1 and line.startswith("#!"):
                    continue
                self.assertNotRegex(line, r"^\s*#", "%s:%d" % (path, idx))


if __name__ == "__main__":
    unittest.main()
