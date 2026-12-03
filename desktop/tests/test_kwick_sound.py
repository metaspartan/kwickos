import json
import os
import platform
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest

sys.dont_write_bytecode = True

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
ROOT = os.path.join(REPO, "desktop", "rootfs")
SETTINGS = os.path.join(ROOT, "usr", "share", "kwick", "settings")
SESSION = os.path.join(ROOT, "usr", "lib", "kwick", "pipewire-session")
FIXTURE = os.path.join(HERE, "fixtures", "sound", "pw-dump.json")
TRIPLES = {"x86_64": "x86_64-unknown-linux-gnu", "amd64": "x86_64-unknown-linux-gnu", "aarch64": "aarch64-unknown-linux-gnu",
           "arm64": "aarch64-unknown-linux-gnu", "riscv64": "riscv64gc-unknown-linux-gnu"}


def find_bin():
    env = os.environ.get("KWICK_SOUND_BIN")
    if env:
        return env if os.access(env, os.X_OK) else None
    if os.name != "posix":
        return None
    crate = os.path.join(REPO, "src", "rust", "kwick-sound", "target")
    cands = [os.path.join(crate, "release", "kwick-sound")]
    triple = TRIPLES.get(platform.machine().lower())
    if triple:
        cands.append(os.path.join(crate, triple, "release", "kwick-sound"))
    for c in cands:
        if os.path.isfile(c) and os.access(c, os.X_OK):
            return c
    return None


BIN = find_bin()
NEEDS_BIN = unittest.skipUnless(BIN, "kwick-sound is not built (cargo build --release in src/rust/kwick-sound, or set KWICK_SOUND_BIN)")
TOOLS = ("wpctl", "pw-cli", "pw-metadata", "pw-play", "kwriteconfig6", "kreadconfig6", "gsettings", "pipewire", "wireplumber", "pipewire-pulse")
SOUNDS = ("ocean/stereo/bell.oga", "ocean/stereo/bell-window-system.oga", "ocean/stereo/completion-success.oga", "gnome/default/alerts/click.ogg",
          "freedesktop/stereo/audio-channel-front-left.oga", "freedesktop/stereo/audio-channel-front-right.oga", "freedesktop/stereo/audio-channel-mono.oga",
          "ocean/stereo/desktop-login.oga")
FAKE_RECORD = r"""#!/bin/sh
echo "pw-record $*" >> "$KS_LOG"
for last; do :; done
if [ "$last" = "-" ]; then
  exec python3 -c 'import os, struct, time
chunk = struct.pack("<h", int(os.environ.get("KS_AMP", "3277"))) * 800
while True:
    os.write(1, chunk)
    time.sleep(0.05)'
fi
: > "$last"
exec sleep 30
"""


def load_fixture():
    with open(FIXTURE, encoding="utf-8") as f:
        return json.load(f)


def by_id(objs, oid):
    return next(o for o in objs if o.get("id") == oid)


@NEEDS_BIN
class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="kwick-sound-test-")
        self.bin = os.path.join(self.tmp, "bin")
        os.makedirs(self.bin)
        for t in TOOLS:
            self.tool(t, '#!/bin/sh\necho "%s $*" >> "$KS_LOG"\n' % t)
        self.tool("pw-dump", '#!/bin/sh\necho "pw-dump $*" >> "$KS_LOG"\n[ -f "$KS_DUMP" ] || exit 1\ncat "$KS_DUMP"\ncase "$*" in *-m*) exec sleep 30 ;; esac\n')
        self.tool("pw-record", FAKE_RECORD)
        self.sounds = os.path.join(self.tmp, "sounds")
        for rel in SOUNDS:
            p = os.path.join(self.sounds, rel)
            os.makedirs(os.path.dirname(p), exist_ok=True)
            with open(p, "wb") as f:
                f.write(b"OggS")
        self.config = os.path.join(self.tmp, "config")
        self.data = os.path.join(self.tmp, "data")
        self.runtime = os.path.join(self.tmp, "run")
        os.makedirs(self.runtime)
        self.spa = os.path.join(self.tmp, "spa")
        self.log = os.path.join(self.tmp, "log")
        self.dump_path = os.path.join(self.tmp, "pw-dump.json")
        self.set_dump(load_fixture())
        self.env = dict(os.environ, HOME=os.path.join(self.tmp, "home"), XDG_CONFIG_HOME=self.config, XDG_DATA_HOME=self.data,
                        XDG_RUNTIME_DIR=self.runtime, KWICK_SOUND_SOUNDS=self.sounds, KWICK_SOUND_SPA=self.spa, KS_LOG=self.log,
                        KS_DUMP=self.dump_path, PATH=self.bin + os.pathsep + os.environ.get("PATH", "/usr/bin:/bin"))

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def tool(self, name, text):
        p = os.path.join(self.bin, name)
        with open(p, "w") as f:
            f.write(text)
        os.chmod(p, 0o755)

    def set_dump(self, objs):
        if objs is None:
            if os.path.exists(self.dump_path):
                os.unlink(self.dump_path)
            return
        with open(self.dump_path, "w") as f:
            json.dump(objs, f)

    def ks(self, *args, timeout=30):
        try:
            os.unlink(self.log)
        except OSError:
            pass
        return subprocess.run([BIN] + list(args), capture_output=True, text=True, env=self.env, timeout=timeout)

    def ok(self, *args):
        r = self.ks(*args)
        self.assertEqual(r.returncode, 0, "%s: %s" % (args, r.stderr))
        return r.stdout

    def fails(self, *args, text=None):
        r = self.ks(*args)
        self.assertEqual(r.returncode, 1, "%s should fail: %s" % (args, r.stdout))
        self.assertTrue(r.stderr.startswith("kwick-sound: "), r.stderr)
        if text:
            self.assertIn(text, r.stderr)
        return r.stderr

    def calls(self, tool=None):
        try:
            with open(self.log) as f:
                lines = [l.rstrip("\n").split(" ") for l in f if l.strip()]
        except OSError:
            return []
        return [l for l in lines if tool is None or l[0] == tool]

    def state(self):
        return json.loads(self.ok("status", "--json"))

    def node(self, st, name):
        return next(d for d in st["outputs"] + st["inputs"] if d["label"] == name or d["name"] == name)

    def conf(self):
        try:
            with open(os.path.join(self.config, "kwick", "sound")) as f:
                return dict(l.split("=", 1) for l in f.read().splitlines() if "=" in l)
        except OSError:
            return {}


class Parse(Base):
    def test_outputs(self):
        st = self.state()
        self.assertTrue(st["available"])
        names = [d["name"] for d in st["outputs"]]
        self.assertEqual(names[0], "alsa_output.pci-0000_00_1f.3.analog-stereo")
        for hidden in ("kwick_mono_sink", "auto_null", "input.loopback.sink.role.multimedia"):
            self.assertNotIn(hidden, names)
        eq = self.node(st, "Equalizer")
        self.assertEqual((eq["type"], eq["kind"]), ("Virtual", "virtual"))
        spk = st["outputs"][0]
        self.assertTrue(spk["default"])
        self.assertEqual(spk["label"], "Speakers")
        self.assertEqual(spk["card"], "Built-in Audio")
        self.assertEqual((spk["kind"], spk["type"], spk["bus"]), ("speakers", "Built-in", "builtin"))
        self.assertEqual(spk["volume"], 70)
        self.assertEqual(spk["balance"], -29)
        self.assertEqual((spk["rate"], spk["bits"], spk["format"], spk["layout"]), (48000, 32, "S32LE", "Stereo"))
        self.assertEqual([p["index"] for p in spk["profiles"]], [0, 1, 2])
        self.assertEqual(spk["profile"], 1)
        self.assertEqual([(p["index"], p["label"], p["available"]) for p in spk["ports"]], [(3, "Speakers", "yes"), (4, "Headphones", "no")])
        self.assertEqual(spk["port"], 3)
        self.assertEqual(st["default_output"], spk["name"])

    def test_field_order_matches_the_settings_page(self):
        st = self.state()
        self.assertEqual(list(st), ["available", "outputs", "inputs", "apps", "recording", "rate", "default_output", "default_input", "settings",
                                    "hidden", "alerts", "noise_available", "hash"])
        self.assertEqual(list(st["outputs"][0])[:6], ["id", "name", "label", "original", "renamed", "card"])
        self.assertEqual(list(st["settings"]), ["alert", "alert_volume", "ui_sounds", "feedback", "startup", "boost", "mono", "noise", "ducking",
                                                "upmix", "rate", "max_volume"])

    def test_bluetooth_and_hdmi(self):
        st = self.state()
        bt = self.node(st, "AirPods Pro")
        self.assertEqual((bt["kind"], bt["type"], bt["codec"], bt["rate"], bt["bits"]), ("headphones", "Bluetooth", "AAC", 44100, 16))
        self.assertEqual([p["name"] for p in bt["profiles"]], ["off", "a2dp-sink-aac", "a2dp-sink-sbc", "headset-head-unit-msbc"])
        self.assertEqual(bt["volume"], 80)
        tv = self.node(st, "LG HDR 4K")
        self.assertEqual((tv["kind"], tv["type"], tv["mute"], tv["channels"], tv["layout"]), ("display", "HDMI", True, 6, "5.1 Surround"))

    def test_inputs_skip_monitors_and_filters(self):
        st = self.state()
        self.assertEqual([d["name"] for d in st["inputs"]], ["alsa_input.usb-Blue_Yeti.mono", "alsa_input.pci-0000_00_1f.3.analog-stereo"])
        yeti, mic = st["inputs"]
        self.assertTrue(yeti["default"])
        self.assertEqual((yeti["kind"], yeti["type"], yeti["volume"], yeti["layout"]), ("usb-mic", "USB", 50, "Mono"))
        self.assertEqual((mic["label"], mic["kind"]), ("Internal Microphone", "internal-mic"))
        self.assertEqual([p["label"] for p in mic["ports"]], ["Internal Microphone", "Microphone"])

    def test_apps(self):
        st = self.state()
        apps = {a["app"]: a for a in st["apps"]}
        self.assertEqual(sorted(apps), ["Firefox", "Spotify"])
        ff = apps["Firefox"]
        self.assertEqual((ff["icon"], ff["media"], ff["volume"], ff["target"], ff["device"]), ("firefox", "Lofi Beats - YouTube", 50, "", "alsa_output.pci-0000_00_1f.3.analog-stereo"))
        self.assertFalse(ff["corked"])
        sp = apps["Spotify"]
        self.assertEqual((sp["icon"], sp["media"], sp["mute"], sp["target"], sp["device"]), ("spotify-client", "", True, "bluez_output.AA_BB.1", "bluez_output.AA_BB.1"))
        rec = st["recording"]
        self.assertEqual([r["app"] for r in rec], ["Zoom Meetings"])
        self.assertEqual(rec[0]["device"], "alsa_input.pci-0000_00_1f.3.analog-stereo")

    def test_settings_and_rates(self):
        st = self.state()
        self.assertEqual(st["settings"]["alert_volume"], 50)
        self.assertEqual(st["settings"]["max_volume"], 100)
        self.assertFalse(st["settings"]["mono"])
        self.assertEqual(st["rate"], {"current": 48000, "forced": 0, "allowed": [44100, 48000]})
        self.assertEqual([a["id"] for a in st["alerts"]], ["default", "boop", "click", "glass"])
        self.assertFalse(st["noise_available"])
        os.makedirs(os.path.join(self.spa, "aec"))
        open(os.path.join(self.spa, "aec", "libspa-aec-webrtc.so"), "w").close()
        self.assertTrue(self.state()["noise_available"])

    def test_no_pipewire(self):
        self.set_dump(None)
        r = self.ks("status", "--json")
        self.assertEqual(r.returncode, 1)
        st = json.loads(r.stdout)
        self.assertFalse(st["available"])
        self.assertTrue(st["hash"])
        self.assertEqual((st["outputs"], st["inputs"], st["apps"], st["default_output"]), ([], [], [], ""))
        r = self.ks("status")
        self.assertEqual((r.returncode, r.stdout), (1, "PipeWire is not running.\n"))
        self.fails("volume", "51", "10", text="PipeWire is not running")

    def test_empty_graph(self):
        self.set_dump([])
        st = self.state()
        self.assertTrue(st["available"])
        self.assertEqual(st["outputs"], [])
        self.assertEqual(self.ok("get", "volume"), "\n")
        self.assertEqual(self.ok("get", "volume", "--json"), "null\n")
        self.assertEqual(self.ok("get", "output"), "\n")
        self.fails("set", "volume", "10", text="there is no output device")

    def test_renamed_devices(self):
        os.makedirs(os.path.join(self.config, "kwick"))
        with open(os.path.join(self.config, "kwick", "sound-devices.json"), "w") as f:
            json.dump({"names": {"alsa_output.usb-Sony_TV.hdmi-surround": "Living Room TV"}, "hidden": []}, f)
        tv = self.node(self.state(), "Living Room TV")
        self.assertEqual((tv["label"], tv["original"], tv["renamed"]), ("Living Room TV", "LG HDR 4K", True))

    def test_find_device_by_id_name_or_unique_label(self):
        self.ok("volume", "51", "40")
        self.assertEqual(self.calls("wpctl"), [["wpctl", "set-volume", "51", "0.4000"]])
        self.ok("volume", "yeti", "40")
        self.assertEqual(self.calls("wpctl"), [["wpctl", "set-volume", "54", "0.4000"]])
        self.ok("mute", "alsa_output.usb-Sony_TV.hdmi-surround", "on")
        self.assertEqual(self.calls("wpctl"), [["wpctl", "set-mute", "52", "1"]])
        self.fails("volume", "built-in", "10", text="no device matches 'built-in'")
        self.fails("balance", "yeti", "10", text="no output device matches 'yeti'")

    def test_hash_is_stable_and_sensitive(self):
        a = self.state()["hash"]
        self.assertEqual(a, self.state()["hash"])
        objs = load_fixture()
        by_id(objs, 51)["info"]["params"]["Props"][0]["mute"] = True
        self.set_dump(objs)
        self.assertNotEqual(a, self.state()["hash"])
        objs = load_fixture()
        by_id(objs, 50)["info"]["state"] = "running"
        self.set_dump(objs)
        self.assertEqual(a, self.state()["hash"])

    def test_status_text(self):
        t = self.ok("status")
        self.assertIn("* 50", t)
        self.assertIn("Speakers", t)
        self.assertIn("Spotify", t)
        self.assertIn("Zoom Meetings", t)
        self.assertEqual(self.ok(), t)

    def test_devices_and_alerts(self):
        lines = self.ok("devices").splitlines()
        self.assertEqual(lines[0], "output\talsa_output.pci-0000_00_1f.3.analog-stereo\tSpeakers\tdefault")
        self.assertIn("input\talsa_input.usb-Blue_Yeti.mono\tYeti Stereo Microphone\tdefault", lines)
        d = json.loads(self.ok("devices", "--json"))
        self.assertEqual(list(d), ["outputs", "inputs"])
        self.assertEqual(self.ok("alerts").splitlines()[:2], ["default\tDefault", "boop\tSoft Bell"])

    def test_json_uses_python_layout(self):
        out = self.ok("status", "--json")
        self.assertTrue(out.startswith('{"available": true, "outputs": [{"id": 50, "name": '))
        self.assertTrue(out.endswith('"}\n'))


class Commands(Base):
    def test_volume_balanced_uses_wpctl(self):
        self.assertEqual(self.ok("volume", "AirPods Pro", "40%"), "40\n")
        self.assertEqual(self.calls("wpctl"), [["wpctl", "set-volume", "51", "0.4000"]])

    def test_volume_clamps_without_boost(self):
        self.assertEqual(self.ok("volume", "51", "140"), "100\n")
        self.ok("set", "boost", "on")
        self.assertEqual(self.ok("volume", "51", "140"), "140\n")
        self.fails("volume", "51", "loud", text="volume must be a number from 0 to 150")

    def test_unbalanced_volume_goes_through_route(self):
        self.ok("set", "volume", "50")
        call = self.calls("pw-cli")[0]
        body = " ".join(call[4:])
        self.assertEqual(call[:4], ["pw-cli", "set-param", "40", "Route"])
        self.assertIn("index: 3, device: 4", body)
        self.assertIn("save: true", body)
        self.assertIn("channelVolumes: [ 0.125000, 0.044739 ]", body)

    def test_balance_without_route_uses_node_props(self):
        self.assertEqual(self.ok("balance", "LG HDR 4K", "100"), "100\n")
        self.assertEqual(self.calls("pw-cli")[0][:4], ["pw-cli", "set-param", "52", "Props"])
        self.assertEqual(" ".join(self.calls("pw-cli")[0][4:]), "{ channelVolumes: [ 0.000000, 1.000000, 1.000000, 1.000000, 0.000000, 1.000000 ] }")
        self.fails("balance", "yeti", "10")
        self.fails("set", "balance", "x", text="balance must be a number from -100 (left) to 100 (right)")

    def test_default_mute_profile_port(self):
        self.assertEqual(self.ok("default", "AirPods Pro"), "AirPods Pro\n")
        self.assertEqual(self.calls(), [["pw-dump", "-N"], ["wpctl", "set-default", "51"]])
        self.assertEqual(self.ok("mute", "default", "toggle"), "on\n")
        self.assertEqual(self.calls("wpctl"), [["wpctl", "set-mute", "50", "1"]])
        self.assertEqual(self.ok("profile", "AirPods Pro", "a2dp-sink-sbc"), "2\n")
        self.assertEqual(self.calls("wpctl"), [["wpctl", "set-profile", "41", "2"]])
        self.assertEqual(self.ok("port", "default", "Headphones"), "4\n")
        with open(self.log) as f:
            self.assertIn("pw-cli set-param 40 Route { index: 4, device: 4, save: true }\n", f.read())
        self.fails("profile", "AirPods Pro", "ldac", text="no profile 'ldac'")
        self.fails("port", "yeti", "x", text="Yeti Stereo Microphone has no ports to choose from")
        self.fails("default", "nothing like this", text="no device matches 'nothing like this'")
        self.fails("set", "output", "nothing like this", text="no output device matches")

    def test_app_streams(self):
        self.assertEqual(self.ok("app-volume", "60", "30"), "30\n")
        self.assertEqual(self.calls("wpctl"), [["wpctl", "set-volume", "60", "0.3000"]])
        self.assertEqual(self.ok("app-mute", "61", "toggle"), "off\n")
        self.assertEqual(self.calls("wpctl"), [["wpctl", "set-mute", "61", "0"]])
        self.ok("app-move", "60", "AirPods Pro")
        self.assertEqual(self.calls("pw-metadata"), [["pw-metadata", "60", "target.object", "bluez_output.AA_BB.1", "Spa:String"]])
        self.ok("app-move", "61", "default")
        self.assertEqual(self.calls("pw-metadata"), [["pw-metadata", "-d", "61", "target.object"], ["pw-metadata", "-d", "61", "target.node"]])
        self.ok("app-move", "63", "yeti")
        self.assertEqual(self.calls("pw-metadata"), [["pw-metadata", "63", "target.object", "alsa_input.usb-Blue_Yeti.mono", "Spa:String"]])
        self.fails("app-move", "60", "yeti")
        self.fails("app-volume", "999", "10", text="no app stream 999")

    def test_alert_sound_theme(self):
        self.assertEqual(self.ok("set", "alert", "glass"), "glass\n")
        stereo = os.path.join(self.data, "sounds", "kwick-alert", "stereo")
        self.assertEqual(sorted(os.listdir(stereo)), ["bell-terminal.oga", "bell-window-system.oga", "bell.oga"])
        self.assertEqual(os.path.realpath(os.path.join(stereo, "bell.oga")), os.path.realpath(os.path.join(self.sounds, "ocean/stereo/completion-success.oga")))
        with open(os.path.join(self.data, "sounds", "kwick-alert", "index.theme")) as f:
            self.assertIn("Inherits=ocean,freedesktop", f.read())
        self.assertEqual(self.conf()["alert"], "glass")
        self.assertIn(["kwriteconfig6", "--file", "kdeglobals", "--group", "Sounds", "--key", "Theme", "--type", "string", "kwick-alert"], self.calls())
        self.ok("set", "alert", "default")
        self.assertFalse(os.path.exists(os.path.join(self.data, "sounds", "kwick-alert")))
        self.fails("set", "alert", "../../etc/passwd", text="alert sound must be one of: default, boop, click, glass")

    def test_alert_volume_route_settings(self):
        self.assertEqual(self.ok("set", "alert-volume", "50%"), "50\n")
        with open(self.log) as f:
            line = [l for l in f.read().splitlines() if l.startswith("pw-metadata")][-1]
        self.assertEqual(line, 'pw-metadata -n route-settings 0 restore.stream.Output/Audio.media.role:Notification '
                               '{"volume": 0.125, "mute": false, "channels": ["FL", "FR"], "volumes": [0.125, 0.125]} Spa:String:JSON')
        self.assertEqual(self.conf()["alert_volume"], "50")

    def test_rate_and_bools(self):
        self.assertEqual(self.ok("set", "rate", "96000"), "96000\n")
        self.assertEqual(self.calls("pw-metadata")[-1], ["pw-metadata", "-n", "settings", "0", "clock.force-rate", "96000"])
        self.assertEqual(self.ok("set", "rate", "44.1kHz"), "44100\n")
        self.fails("set", "rate", "22050", text="rate must be auto or one of 44100, 48000, 88200, 96000, 176400, 192000")
        self.assertEqual(self.ok("set", "startup", "on"), "on\n")
        self.assertEqual(self.conf()["startup"], "on")
        self.assertEqual(self.ok("get", "startup"), "on\n")
        self.assertEqual(self.ok("get", "startup", "--json"), "true\n")
        self.fails("set", "startup", "maybe", text="expected on or off, got 'maybe'")
        self.fails("set", "noise", "on", text="libspa-aec-webrtc")
        self.fails("set", "volume_limit", "on", text="unknown setting 'volume_limit'")

    def test_mono_and_noise_filters(self):
        filters = os.path.join(self.config, "kwick", "sound-filters.conf")
        os.makedirs(os.path.join(self.spa, "aec"))
        open(os.path.join(self.spa, "aec", "libspa-aec-webrtc.so"), "w").close()
        self.ok("set", "mono", "on")
        with open(filters) as f:
            text = f.read()
        self.assertIn("kwick_mono_sink", text)
        self.assertIn("filter.smart = true", text)
        self.assertNotIn("echo-cancel", text)
        time.sleep(0.2)
        self.assertIn(["pipewire", "-c", filters], self.calls("pipewire"))
        self.ok("set", "noise", "on")
        with open(filters) as f:
            text = f.read()
        self.assertIn("libspa-aec-webrtc", text)
        self.assertIn("webrtc.noise_suppression = true", text)
        self.ok("set", "mono", "off")
        self.ok("set", "noise", "off")
        self.assertFalse(os.path.exists(filters))

    def test_ducking_config(self):
        ducking = os.path.join(self.config, "wireplumber", "wireplumber.conf.d", "60-kwick-ducking.conf")
        self.ok("set", "ducking", "on")
        with open(ducking) as f:
            text = f.read()
        self.assertIn('policy.role-based.action.lower-priority = "duck"', text)
        self.assertEqual(text.count('media.role = "Loopback"'), 2)
        self.assertIn('node.stream.default-media-role = "Multimedia"', text)
        self.ok("set", "ducking", "off")
        self.assertFalse(os.path.exists(ducking))

    def test_rename_and_hide_write_wireplumber_rules(self):
        rules = os.path.join(self.config, "wireplumber", "wireplumber.conf.d", "60-kwick-devices.conf")
        self.assertEqual(self.ok("rename", "AirPods Pro", 'Carsen\'s "Pods"'), 'Carsen\'s "Pods"\n')
        with open(rules) as f:
            text = f.read()
        self.assertIn('{ node.name = "bluez_output.AA_BB.1" }', text)
        self.assertIn('node.description = "Carsen\'s \\"Pods\\""', text)
        self.assertIn("monitor.bluez.rules", text)
        self.assertEqual(self.ok("hide", "LG HDR 4K"), "LG HDR 4K\n")
        with open(rules) as f:
            self.assertIn("node.disabled = true", f.read())
        with open(os.path.join(self.config, "kwick", "sound-devices.json")) as f:
            raw = f.read()
        self.assertTrue(raw.startswith('{\n "hidden": [\n  {\n   "direction": "output",'))
        self.assertEqual(json.loads(raw)["hidden"][0]["label"], "LG HDR 4K")
        self.assertEqual(self.state()["hidden"][0]["name"], "alsa_output.usb-Sony_TV.hdmi-surround")
        self.ok("unhide", "alsa_output.usb-Sony_TV.hdmi-surround")
        self.assertEqual(self.ok("rename", 'Carsen\'s "Pods"', ""), "AirPods Pro\n")
        self.assertFalse(os.path.exists(rules))
        self.fails("rename", "AirPods Pro", "two\nlines", text="names are up to 64 characters on one line")
        self.fails("unhide", "never-hidden", text="never-hidden is not hidden")

    def test_test_sound_plays_each_channel(self):
        self.ok("test", "AirPods Pro")
        plays = self.calls("pw-play")
        self.assertEqual([c[c.index("--channel-map") + 1] for c in plays], ["FL", "FR"])
        self.assertTrue(all(c[c.index("--target") + 1] == "bluez_output.AA_BB.1" for c in plays))
        self.assertTrue(all(c[c.index("--media-role") + 1] == "Test" for c in plays))
        os.unlink(os.path.join(self.bin, "pw-play"))
        self.ok("test", "AirPods Pro")
        self.assertEqual(self.calls("pw-play"), [])

    def test_play_alert_uses_alert_volume(self):
        self.ok("set", "alert", "click")
        self.ok("play-alert")
        call = self.calls("pw-play")[0]
        self.assertEqual(call[call.index("--volume") + 1], "1.0000")
        self.assertTrue(call[-1].endswith("gnome/default/alerts/click.ogg"))

    def test_config_roundtrip(self):
        self.assertEqual(self.ok("get", "ui-sounds"), "on\n")
        os.makedirs(os.path.join(self.config, "kwick"), exist_ok=True)
        with open(os.path.join(self.config, "kwick", "sound"), "w") as f:
            f.write("mono=true\nalert_volume=250\nbogus=1\n# x=y\nalert=ping\n")
        st = self.state()
        self.assertEqual((st["settings"]["mono"], st["settings"]["alert"]), (True, "ping"))
        self.set_dump([])
        self.assertEqual(self.state()["settings"]["alert_volume"], 100)
        self.ok("set", "startup", "on")
        self.assertEqual(self.conf(), {"alert": "ping", "alert_volume": "100", "ui_sounds": "on", "feedback": "on", "startup": "on", "boost": "off",
                                       "mono": "on", "noise": "off", "ducking": "off", "upmix": "off", "rate": "0", "theme": ""})

    def test_cli(self):
        self.assertEqual(self.ok("get", "output"), "Speakers\n")
        self.assertEqual(self.ok("get", "balance", "--json"), "-29\n")
        self.assertEqual(self.ok("set", "startup", "on"), "on\n")
        self.assertEqual(self.ok("set", "output", "airpods"), "AirPods Pro\n")
        self.assertIn(["wpctl", "set-default", "51"], self.calls())
        r = self.ks("set", "volume")
        self.assertEqual(r.returncode, 1)
        self.assertTrue(r.stderr.startswith("kwick-sound: missing value\nusage: kwick-sound"))
        self.fails("frobnicate", text="unknown command 'frobnicate'")
        self.fails("get", "bogus", text="unknown setting 'bogus'")
        self.assertIn("kwick-sound wait [HASH]", self.ok("--help"))

    def test_record_and_playback(self):
        self.fails("playback", text="record something first")
        path = self.ok("record", "yeti", "1").strip()
        self.assertEqual(path, os.path.join(self.runtime, "kwick-sound-test.wav"))
        rec = self.calls("pw-record")[0]
        self.assertEqual(rec[1:7], ["--target", "alsa_input.usb-Blue_Yeti.mono", "--rate", "48000", "--channels", "1"])
        self.ok("playback")
        play = self.calls("pw-play")[0]
        self.assertEqual((play[play.index("--target") + 1], play[-1]), ("alsa_output.pci-0000_00_1f.3.analog-stereo", path))
        self.assertFalse(os.path.exists(path))


class Watch(Base):
    def test_wait_prints_when_hash_differs(self):
        st = json.loads(self.ok("wait", "old", "--timeout", "5"))
        self.assertEqual(st["hash"], self.state()["hash"])

    def test_wait_returns_on_change(self):
        h = self.state()["hash"]
        p = subprocess.Popen([BIN, "wait", h, "--timeout", "20"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=self.env)
        time.sleep(1.0)
        self.assertIsNone(p.poll())
        self.assertTrue(os.path.exists(os.path.join(self.runtime, "kwick-sound-wait.pid")))
        os.makedirs(os.path.join(self.config, "kwick"), exist_ok=True)
        with open(os.path.join(self.config, "kwick", "sound"), "w") as f:
            f.write("mono=on\n")
        out, _ = p.communicate(timeout=10)
        st = json.loads(out)
        self.assertNotEqual(st["hash"], h)
        self.assertTrue(st["settings"]["mono"])
        self.assertFalse(os.path.exists(os.path.join(self.runtime, "kwick-sound-wait.pid")))

    def test_wait_times_out_with_the_same_state(self):
        h = self.state()["hash"]
        t = time.time()
        st = json.loads(self.ok("wait", h, "--timeout", "2"))
        self.assertGreaterEqual(time.time() - t, 1.8)
        self.assertEqual(st["hash"], h)

    def test_stop_wait_ends_a_waiter_quietly(self):
        h = self.state()["hash"]
        p = subprocess.Popen([BIN, "wait", h, "--timeout", "60"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=self.env)
        time.sleep(1.0)
        self.ok("stop-wait")
        out, _ = p.communicate(timeout=5)
        self.assertEqual(out, "")
        self.assertEqual(p.returncode, -signal.SIGTERM)


class Meter(Base):
    def level(self):
        try:
            with open(os.path.join(self.runtime, "kwick-sound-level")) as f:
                return f.read()
        except OSError:
            return ""

    def wait_for(self, fn, timeout=5):
        end = time.time() + timeout
        while time.time() < end:
            if fn():
                return True
            time.sleep(0.05)
        return False

    def test_meter_writes_levels_and_stops_on_request(self):
        p = subprocess.Popen([BIN, "meter", "yeti", "30"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=self.env)
        self.assertTrue(self.wait_for(lambda: self.level() == "0.667\n"), self.level())
        rec = self.calls("pw-record")[0]
        self.assertEqual(rec[1:3], ["--target", "alsa_input.usb-Blue_Yeti.mono"])
        self.assertIn("--raw", rec)
        t = time.time()
        self.ok("stop-meter")
        p.communicate(timeout=5)
        self.assertLess(time.time() - t, 2)
        self.assertEqual(self.level(), "0\n")
        self.assertFalse(os.path.exists(os.path.join(self.runtime, "kwick-sound-meter.pid")))

    def test_meter_stops_after_its_time(self):
        self.env["KS_AMP"] = "32767"
        t = time.time()
        self.ok("meter", "yeti", "1")
        self.assertLess(time.time() - t, 4)
        self.assertEqual(self.level(), "0\n")

    def test_a_new_meter_replaces_the_old_one(self):
        a = subprocess.Popen([BIN, "meter", "yeti", "30"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=self.env)
        self.assertTrue(self.wait_for(lambda: self.level() == "0.667\n"))
        b = subprocess.Popen([BIN, "meter", "yeti", "30"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=self.env)
        a.communicate(timeout=5)
        self.assertIsNone(b.poll())
        self.ok("stop-meter")
        b.communicate(timeout=5)

    def test_meter_needs_an_input(self):
        self.fails("meter", "nothing", "5", text="no input device matches 'nothing'")


class Session(unittest.TestCase):
    def test_pipewire_session_applies_sound_settings(self):
        with open(SESSION) as f:
            text = f.read()
        self.assertIn("kwick-sound session", text)

    def test_settings_page_registered(self):
        with open(os.path.join(SETTINGS, "Main.qml")) as f:
            main = f.read()
        line = next(l for l in main.splitlines() if 'name: "Sound"' in l)
        self.assertIn('page: "PageSound.qml"', line)
        self.assertNotIn("kcm:", line)
        for word in ("balance", "mono", "alert", "mixer", "noise"):
            self.assertIn(word, line)
        with open(os.path.join(SETTINGS, "PageSound.qml")) as f:
            page = f.read()
        self.assertIn("kwick-sound wait", page)
        self.assertNotIn("//", page.replace("file:///", "").replace("://", ""))

    def test_rust_crate_layout(self):
        crate = os.path.join(REPO, "src", "rust", "kwick-sound")
        with open(os.path.join(crate, "install-path")) as f:
            self.assertEqual(f.read().strip(), "usr/bin/kwick-sound")
        self.assertFalse(os.path.exists(os.path.join(ROOT, "usr", "bin", "kwick-sound")))


@NEEDS_BIN
class SessionCli(Base):
    def test_session_applies_rate_and_marks_the_login(self):
        os.makedirs(os.path.join(self.config, "kwick"))
        with open(os.path.join(self.config, "kwick", "sound"), "w") as f:
            f.write("rate=96000\nstartup=on\n")
        self.ok("session")
        self.assertIn(["pw-metadata", "-n", "settings", "0", "clock.force-rate", "96000"], self.calls())
        self.assertTrue(any(c[0] == "pw-play" for c in self.calls()))
        self.assertTrue(os.path.exists(os.path.join(self.runtime, "kwick-sound-session")))
        self.ok("session")
        self.assertFalse(any(c[0] == "pw-play" for c in self.calls()))


if __name__ == "__main__":
    unittest.main()
