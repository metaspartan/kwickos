import importlib.machinery
import importlib.util
import json
import os
import shutil
import sys
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs")
SCRIPT = os.path.abspath(os.path.join(ROOT, "usr", "bin", "kwick-sound"))
SETTINGS = os.path.abspath(os.path.join(ROOT, "usr", "share", "kwick", "settings"))
SESSION = os.path.abspath(os.path.join(ROOT, "usr", "lib", "kwick", "pipewire-session"))

_loader = importlib.machinery.SourceFileLoader("kwick_sound", SCRIPT)
_spec = importlib.util.spec_from_loader("kwick_sound", _loader)
ks = importlib.util.module_from_spec(_spec)
_loader.exec_module(ks)


def node(nid, props, volumes=(1.0, 1.0), positions=("FL", "FR"), mute=False, fmt=None, state="suspended"):
    params = {"Props": [{"volume": 1.0, "mute": mute, "channelVolumes": list(volumes), "channelMap": list(positions)}]}
    if fmt:
        params["Format"] = [fmt]
    p = dict(props)
    p.setdefault("object.serial", nid + 1000)
    return {"id": nid, "type": "PipeWire:Interface:Node", "version": 3, "info": {"state": state, "props": p, "params": params}}


def device(did, props, profiles, profile, routes, enum_routes):
    return {"id": did, "type": "PipeWire:Interface:Device", "version": 3,
            "info": {"props": props, "params": {"EnumProfile": profiles, "Profile": [profile], "Route": routes, "EnumRoute": enum_routes}}}


def link(out_id, in_id):
    return {"id": 9000 + out_id * 10 + in_id % 10, "type": "PipeWire:Interface:Link", "version": 3,
            "info": {"output-node-id": out_id, "input-node-id": in_id, "state": "active"}}


def metadata(mid, name, entries):
    return {"id": mid, "type": "PipeWire:Interface:Metadata", "version": 3, "props": {"metadata.name": name},
            "metadata": [{"subject": s, "key": k, "type": t, "value": v} for s, k, t, v in entries]}


ANALOG = [
    {"index": 0, "name": "off", "description": "Off", "available": "yes", "priority": 0},
    {"index": 1, "name": "output:analog-stereo+input:analog-stereo", "description": "Analog Stereo Duplex", "available": "yes", "priority": 6565},
    {"index": 2, "name": "output:hdmi-stereo", "description": "Digital Stereo (HDMI) Output", "available": "yes", "priority": 5900},
    {"index": 3, "name": "output:hdmi-surround", "description": "Digital Surround 5.1 (HDMI) Output", "available": "no", "priority": 800},
]


def fixture():
    pci = device(40, {"device.name": "alsa_card.pci-0000_00_1f.3", "device.description": "Built-in Audio", "device.bus": "pci", "device.api": "alsa"},
                 ANALOG, {"index": 1, "name": "output:analog-stereo+input:analog-stereo"},
                 [{"index": 3, "direction": "Output", "device": 4, "name": "analog-output-speaker", "description": "Speakers", "available": "yes",
                   "props": {"mute": False, "channelVolumes": [0.343, 0.125], "channelMap": ["FL", "FR"]}},
                  {"index": 0, "direction": "Input", "device": 5, "name": "analog-input-internal-mic", "description": "Internal Microphone", "available": "yes",
                   "props": {"mute": False, "channelVolumes": [1.0, 1.0], "channelMap": ["FL", "FR"]}}],
                 [{"index": 3, "direction": "Output", "name": "analog-output-speaker", "description": "Speakers", "available": "yes", "devices": [4], "profiles": [1]},
                  {"index": 4, "direction": "Output", "name": "analog-output-headphones", "description": "Headphones", "available": "no", "devices": [4], "profiles": [1]},
                  {"index": 5, "direction": "Output", "name": "hdmi-output-0", "description": "HDMI / DisplayPort", "available": "yes", "devices": [7], "profiles": [2]},
                  {"index": 0, "direction": "Input", "name": "analog-input-internal-mic", "description": "Internal Microphone", "available": "yes", "devices": [5], "profiles": [1]},
                  {"index": 1, "direction": "Input", "name": "analog-input-mic", "description": "Microphone", "available": "no", "devices": [5], "profiles": [1]}])
    bt = device(41, {"device.name": "bluez_card.AA_BB", "device.description": "AirPods Pro", "device.bus": "bluetooth", "device.api": "bluez5",
                     "api.bluez5.address": "AA:BB:CC:DD:EE:FF", "device.form-factor": "headphone"},
                [{"index": 0, "name": "off", "description": "Off", "available": "yes"},
                 {"index": 1, "name": "a2dp-sink-aac", "description": "High Fidelity Playback (A2DP Sink, codec AAC)", "available": "yes"},
                 {"index": 2, "name": "a2dp-sink-sbc", "description": "High Fidelity Playback (A2DP Sink, codec SBC)", "available": "yes"},
                 {"index": 3, "name": "headset-head-unit-msbc", "description": "Headset Head Unit (HSP/HFP, codec mSBC)", "available": "yes"}],
                {"index": 1, "name": "a2dp-sink-aac"}, [], [])
    objs = [
        {"id": 0, "type": "PipeWire:Interface:Core", "info": {"props": {}}},
        pci, bt,
        node(50, {"node.name": "alsa_output.pci-0000_00_1f.3.analog-stereo", "node.description": "Built-in Audio Analog Stereo", "media.class": "Audio/Sink",
                  "device.id": 40, "card.profile.device": 4, "device.bus": "pci", "api.alsa.card": 0, "device.profile.name": "analog-stereo"},
             volumes=(0.343, 0.125), fmt={"format": "S32LE", "rate": 48000, "channels": 2, "position": ["FL", "FR"]}),
        node(51, {"node.name": "bluez_output.AA_BB.1", "node.description": "AirPods Pro", "media.class": "Audio/Sink", "device.id": 41,
                  "api.bluez5.codec": "aac", "device.bus": "bluetooth", "api.bluez5.address": "AA:BB:CC:DD:EE:FF"},
             volumes=(0.512, 0.512), fmt={"format": "S16LE", "rate": 44100, "channels": 2, "position": ["FL", "FR"]}),
        node(52, {"node.name": "alsa_output.usb-Sony_TV.hdmi-surround", "node.description": "LG HDR 4K", "media.class": "Audio/Sink",
                  "device.profile.name": "hdmi-surround", "device.bus": "usb", "audio.position": "FL,FR,FC,LFE,RL,RR"},
             volumes=(1, 1, 1, 1, 1, 1), positions=("FL", "FR", "FC", "LFE", "RL", "RR"), mute=True),
        node(53, {"node.name": "alsa_input.pci-0000_00_1f.3.analog-stereo", "node.description": "Built-in Audio Analog Stereo", "media.class": "Audio/Source",
                  "device.id": 40, "card.profile.device": 5, "device.bus": "pci", "api.alsa.card": 0}),
        node(54, {"node.name": "alsa_input.usb-Blue_Yeti.mono", "node.description": "Yeti Stereo Microphone", "media.class": "Audio/Source", "device.bus": "usb"},
             volumes=(0.125,), positions=("MONO",)),
        node(55, {"node.name": "alsa_output.pci-0000_00_1f.3.analog-stereo.monitor", "node.description": "Monitor of Built-in", "media.class": "Audio/Source"}),
        node(56, {"node.name": "kwick_noise_source", "node.description": "Noise Suppression", "media.class": "Audio/Source", "node.link-group": "echo-cancel-1"}),
        node(65, {"node.name": "effect_input.eq", "node.description": "Equalizer", "media.class": "Audio/Sink", "node.link-group": "filter-chain-9"}),
        node(66, {"node.name": "effect_output.eq", "media.class": "Stream/Output/Audio", "node.link-group": "filter-chain-9"}),
        node(67, {"node.name": "auto_null", "node.description": "Dummy Output", "media.class": "Audio/Sink"}),
        node(68, {"node.name": "input.loopback.sink.role.multimedia", "media.class": "Audio/Sink", "node.link-group": "loopback-1", "policy.role-based.target": True}),
        node(57, {"node.name": "kwick_noise_capture", "media.class": "Stream/Input/Audio", "node.link-group": "echo-cancel-1"}),
        node(58, {"node.name": "kwick_mono_sink", "node.description": "Mono Audio", "media.class": "Audio/Sink", "node.link-group": "filter-chain-2"}),
        node(59, {"node.name": "kwick_mono_playback", "media.class": "Stream/Output/Audio", "node.link-group": "filter-chain-2"}),
        node(60, {"node.name": "Firefox", "media.class": "Stream/Output/Audio", "application.name": "Firefox", "application.icon-name": "firefox",
                  "application.process.binary": "firefox-esr", "media.name": "Lofi Beats - YouTube", "media.role": "Movie", "client.id": 90},
             volumes=(0.125, 0.125), state="running"),
        node(61, {"node.name": "spotify", "media.class": "Stream/Output/Audio", "application.process.binary": "spotify", "media.name": "Spotify", "client.id": 91},
             mute=True),
        node(62, {"node.name": "kwick_meter", "media.class": "Stream/Input/Audio", "application.name": "kwick-sound"}),
        node(63, {"node.name": "zoom", "media.class": "Stream/Input/Audio", "application.name": "Zoom Meetings", "application.process.binary": "zoom",
                  "media.role": "Communication"}, volumes=(1.0,), positions=("MONO",)),
        node(64, {"node.name": "peak", "media.class": "Stream/Input/Audio", "application.name": "pavucontrol", "stream.monitor": True}),
        {"id": 91, "type": "PipeWire:Interface:Client", "info": {"props": {"application.name": "Spotify", "application.icon-name": "spotify-client"}}},
        link(60, 58), link(59, 50), link(61, 51), link(56, 63), link(53, 57),
        metadata(70, "default", [(0, "default.audio.sink", "Spa:String:JSON", {"name": "alsa_output.pci-0000_00_1f.3.analog-stereo"}),
                                 (0, "default.audio.source", "Spa:String:JSON", {"name": "alsa_input.usb-Blue_Yeti.mono"}),
                                 (61, "target.object", "Spa:String", "bluez_output.AA_BB.1")]),
        metadata(71, "settings", [(0, "clock.rate", "", 48000), (0, "clock.force-rate", "", 0), (0, "clock.allowed-rates", "", "[ 44100 48000 ]")]),
        metadata(72, "route-settings", [(0, "restore.stream.Output/Audio.media.role:Notification", "Spa:String:JSON",
                                         json.dumps({"volume": 0.125, "mute": False, "channels": ["FL", "FR"], "volumes": [0.125, 0.125]}))]),
    ]
    return objs


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="kwick-sound-test-")
        self.saved = {k: getattr(ks, k) for k in ("CONF", "DEVICES", "FILTERS", "WP_DIR", "WP_DEVICES", "WP_DUCKING", "DATA_HOME", "SOUNDS",
                                                  "RUNTIME", "WAIT_PID", "METER_PID", "FILTERS_PID", "LEVEL", "CONFIG", "SPA")}
        ks.CONFIG = os.path.join(self.tmp, "config")
        ks.CONF = os.path.join(ks.CONFIG, "kwick", "sound")
        ks.DEVICES = os.path.join(ks.CONFIG, "kwick", "sound-devices.json")
        ks.FILTERS = os.path.join(ks.CONFIG, "kwick", "sound-filters.conf")
        ks.WP_DIR = os.path.join(ks.CONFIG, "wireplumber", "wireplumber.conf.d")
        ks.WP_DEVICES = os.path.join(ks.WP_DIR, "60-kwick-devices.conf")
        ks.WP_DUCKING = os.path.join(ks.WP_DIR, "60-kwick-ducking.conf")
        ks.DATA_HOME = os.path.join(self.tmp, "data")
        ks.RUNTIME = os.path.join(self.tmp, "run")
        ks.WAIT_PID = os.path.join(ks.RUNTIME, "wait.pid")
        ks.METER_PID = os.path.join(ks.RUNTIME, "meter.pid")
        ks.FILTERS_PID = os.path.join(ks.RUNTIME, "filters.pid")
        ks.LEVEL = os.path.join(ks.RUNTIME, "level")
        ks.SOUNDS = os.path.join(self.tmp, "sounds")
        ks.SPA = os.path.join(self.tmp, "spa")
        for rel in ("ocean/stereo/bell.oga", "ocean/stereo/bell-window-system.oga", "ocean/stereo/completion-success.oga", "gnome/default/alerts/click.ogg",
                    "freedesktop/stereo/audio-channel-front-left.oga", "freedesktop/stereo/audio-channel-front-right.oga", "freedesktop/stereo/audio-channel-mono.oga"):
            p = os.path.join(ks.SOUNDS, rel)
            os.makedirs(os.path.dirname(p), exist_ok=True)
            with open(p, "wb") as f:
                f.write(b"OggS")

    def tearDown(self):
        for k, v in self.saved.items():
            setattr(ks, k, v)
        shutil.rmtree(self.tmp, ignore_errors=True)

    def state(self, objs=None):
        return ks.build_state(fixture() if objs is None else objs)


class VolumeMath(unittest.TestCase):
    def test_cubic_scale_matches_wpctl(self):
        self.assertEqual(ks.to_percent(0.125), 50)
        self.assertEqual(ks.to_percent(1.0), 100)
        self.assertEqual(ks.to_percent(3.375), 150)
        self.assertEqual(ks.to_percent(-1), 0)
        for p in (0, 7, 33, 50, 99, 100, 150):
            self.assertEqual(ks.to_percent(ks.to_linear(p)), p)

    def test_balance_from_channels(self):
        self.assertEqual(ks.balance_of([0.125, 0.125], ["FL", "FR"]), 0)
        self.assertEqual(ks.balance_of([0.343, 0.125], ["FL", "FR"]), -29)
        self.assertEqual(ks.balance_of([0.0, 1.0], ["FL", "FR"]), 100)
        self.assertEqual(ks.balance_of([1.0], ["MONO"]), 0)
        self.assertEqual(ks.balance_of([1, 1, 1, 1, 0.125, 0.125], ["FL", "FR", "FC", "LFE", "RL", "RR"]), 0)

    def test_channel_volumes_keep_balance(self):
        self.assertEqual(ks.channel_volumes(50, 0, ["FL", "FR"]), [0.125, 0.125])
        left, right = ks.channel_volumes(100, 50, ["FL", "FR"])
        self.assertEqual((left, right), (0.125, 1.0))
        vols = ks.channel_volumes(70, -40, ["FL", "FR", "FC", "LFE", "RL", "RR"])
        self.assertEqual(ks.balance_of(vols, ["FL", "FR", "FC", "LFE", "RL", "RR"]), -40)
        self.assertEqual(ks.to_percent(max(vols)), 70)

    def test_peak_level(self):
        self.assertEqual(ks.peak_level([]), 0.0)
        self.assertEqual(ks.peak_level([0, 1, -2]), 0.0)
        self.assertAlmostEqual(ks.peak_level([32767, -100]), 1.0, places=2)
        self.assertAlmostEqual(ks.peak_level([-328]), 0.333, places=2)

    def test_rates(self):
        self.assertEqual(ks.parse_rate("auto"), 0)
        self.assertEqual(ks.parse_rate("48000"), 48000)
        self.assertEqual(ks.parse_rate("44.1kHz"), 44100)
        self.assertEqual(ks.parse_rate("96k"), 96000)
        self.assertEqual(ks.parse_rate("192"), 192000)
        for bad in ("22050", "fast", "-1"):
            with self.assertRaises(ks.Fail):
                ks.parse_rate(bad)


class Parse(Base):
    def test_outputs(self):
        st = self.state()
        self.assertTrue(st["available"])
        names = [d["name"] for d in st["outputs"]]
        self.assertEqual(names[0], "alsa_output.pci-0000_00_1f.3.analog-stereo")
        self.assertNotIn("kwick_mono_sink", names)
        self.assertNotIn("auto_null", names)
        self.assertNotIn("input.loopback.sink.role.multimedia", names)
        eq = ks.find_node(st, "Equalizer", "output")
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

    def test_bluetooth_and_hdmi(self):
        st = self.state()
        bt = ks.find_node(st, "AirPods Pro", "output")
        self.assertEqual((bt["kind"], bt["type"], bt["codec"], bt["rate"], bt["bits"]), ("headphones", "Bluetooth", "AAC", 44100, 16))
        self.assertEqual([p["name"] for p in bt["profiles"]], ["off", "a2dp-sink-aac", "a2dp-sink-sbc", "headset-head-unit-msbc"])
        self.assertEqual(bt["volume"], 80)
        tv = ks.find_node(st, "lg hdr 4k", "output")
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
        os.makedirs(os.path.join(ks.SPA, "aec"))
        open(os.path.join(ks.SPA, "aec", "libspa-aec-webrtc.so"), "w").close()
        self.assertTrue(self.state()["noise_available"])

    def test_no_pipewire(self):
        st = ks.build_state(None)
        self.assertFalse(st["available"])
        self.assertEqual((st["outputs"], st["inputs"], st["apps"], st["default_output"]), ([], [], [], ""))

    def test_empty_graph(self):
        st = ks.build_state([])
        self.assertTrue(st["available"])
        self.assertEqual(st["outputs"], [])
        self.assertIsNone(ks.find_node(st, "default", "output"))
        self.assertIsNone(ks.get_value(st, "volume"))
        self.assertEqual(ks.get_value(st, "output"), "")
        with self.assertRaises(ks.Fail):
            ks.need_node(st, "default", "output")

    def test_renamed_devices(self):
        ks.write_devices({"names": {"alsa_output.usb-Sony_TV.hdmi-surround": "Living Room TV"}, "hidden": []})
        st = ks.build_state(fixture())
        tv = ks.find_node(st, "Living Room TV")
        self.assertEqual((tv["label"], tv["original"], tv["renamed"]), ("Living Room TV", "LG HDR 4K", True))

    def test_find_node(self):
        st = self.state()
        self.assertEqual(ks.find_node(st, "51")["name"], "bluez_output.AA_BB.1")
        self.assertEqual(ks.find_node(st, "default", "input")["name"], "alsa_input.usb-Blue_Yeti.mono")
        self.assertEqual(ks.find_node(st, "yeti")["name"], "alsa_input.usb-Blue_Yeti.mono")
        self.assertIsNone(ks.find_node(st, "built-in"))
        self.assertIsNone(ks.find_node(st, "51", "input"))

    def test_hash_is_stable_and_sensitive(self):
        a = ks.digest(self.state())
        self.assertEqual(a, ks.digest(self.state()))
        objs = fixture()
        objs[4]["info"]["params"]["Props"][0]["mute"] = True
        self.assertNotEqual(a, ks.digest(ks.build_state(objs)))
        objs = fixture()
        objs[3]["info"]["state"] = "running"
        self.assertEqual(a, ks.digest(ks.build_state(objs)))

    def test_status_text(self):
        t = ks.status_text(self.state())
        self.assertIn("* 50", t)
        self.assertIn("Speakers", t)
        self.assertIn("Spotify", t)
        self.assertIn("Zoom Meetings", t)
        self.assertEqual(ks.status_text(ks.build_state(None)), "PipeWire is not running.\n")


class Monitor(unittest.TestCase):
    def test_split_arrays(self):
        a = json.dumps([{"id": 1}], indent=2).encode() + b"\n"
        b = json.dumps([{"id": 2, "info": None}], indent=2).encode() + b"\n"
        out, rest = ks.split_arrays(a + b[:5])
        self.assertEqual([json.loads(x) for x in out], [[{"id": 1}]])
        out, rest = ks.split_arrays(rest + b[5:])
        self.assertEqual([json.loads(x) for x in out], [[{"id": 2, "info": None}]])
        self.assertEqual(rest, b"")
        out, rest = ks.split_arrays(b"[]\n")
        self.assertEqual(out, [b"[]"])

    def test_metadata_deltas_build_graph(self):
        g = ks.Graph([metadata(5, "default", [(0, "default.audio.sink", "Spa:String:JSON", '{"name": "x"}')])])
        self.assertEqual(g.default_name("sink"), "x")
        self.assertEqual(g.default_name("source"), "")


class Commands(Base):
    def setUp(self):
        super().setUp()
        self.calls = []
        self.p1 = mock.patch.object(ks, "run", side_effect=self.fake_run)
        self.p2 = mock.patch.object(ks, "have", side_effect=lambda n: n in ("wpctl", "pw-cli", "pw-metadata"))
        self.p1.start()
        self.p2.start()

    def tearDown(self):
        self.p1.stop()
        self.p2.stop()
        super().tearDown()

    def fake_run(self, args, timeout=20, text=True):
        self.calls.append(list(args))
        return 0, "", ""

    def test_volume_balanced_uses_wpctl(self):
        st = self.state()
        self.assertEqual(ks.set_volume(st, "AirPods Pro", "40%", "output", fixture()), 40)
        self.assertEqual(self.calls, [["wpctl", "set-volume", "51", "0.4000"]])

    def test_volume_clamps_without_boost(self):
        st = self.state()
        self.assertEqual(ks.set_volume(st, "51", 140, "output", fixture()), 100)
        ks.write_conf(dict(ks.read_conf(), boost="on"))
        self.assertEqual(ks.set_volume(st, "51", 140, "output", fixture()), 140)
        with self.assertRaises(ks.Fail):
            ks.set_volume(st, "51", "loud", "output", fixture())

    def test_unbalanced_volume_goes_through_route(self):
        st = self.state()
        ks.set_volume(st, "default", 50, "output", fixture())
        self.assertEqual(self.calls[0][:4], ["pw-cli", "set-param", "40", "Route"])
        self.assertIn("index: 3, device: 4", self.calls[0][4])
        self.assertIn("save: true", self.calls[0][4])
        vols = [float(x) for x in self.calls[0][4].split("[")[1].split("]")[0].split(",")]
        self.assertEqual(ks.balance_of(vols, ["FL", "FR"]), -29)
        self.assertEqual(ks.to_percent(max(vols)), 50)

    def test_balance_without_route_uses_node_props(self):
        st = self.state()
        ks.set_balance(st, "LG HDR 4K", 100, fixture())
        self.assertEqual(self.calls[0][:4], ["pw-cli", "set-param", "52", "Props"])
        with self.assertRaises(ks.Fail):
            ks.set_balance(st, "yeti", 10, fixture())

    def test_default_mute_profile_port(self):
        st = self.state()
        ks.set_default(st, "AirPods Pro", "output")
        ks.set_mute(st, "default", "toggle", "output")
        ks.set_profile(st, "AirPods Pro", "a2dp-sink-sbc")
        ks.set_port(st, "default", "Headphones")
        self.assertEqual(self.calls[0], ["wpctl", "set-default", "51"])
        self.assertEqual(self.calls[1], ["wpctl", "set-mute", "50", "1"])
        self.assertEqual(self.calls[2], ["wpctl", "set-profile", "41", "2"])
        self.assertEqual(self.calls[3], ["pw-cli", "set-param", "40", "Route", "{ index: 4, device: 4, save: true }"])
        with self.assertRaises(ks.Fail):
            ks.set_profile(st, "AirPods Pro", "ldac")
        with self.assertRaises(ks.Fail):
            ks.set_port(st, "yeti", "x")
        with self.assertRaises(ks.Fail):
            ks.set_default(st, "nothing like this", "output")

    def test_app_streams(self):
        st = self.state()
        self.assertEqual(ks.stream_volume(st, 60, 30), 30)
        ks.stream_mute(st, 61, "toggle")
        ks.move_stream(st, 60, "AirPods Pro")
        ks.move_stream(st, 61, "default")
        ks.move_stream(st, 63, "yeti")
        self.assertEqual(self.calls[0], ["wpctl", "set-volume", "60", "0.3000"])
        self.assertEqual(self.calls[1], ["wpctl", "set-mute", "61", "0"])
        self.assertEqual(self.calls[2], ["pw-metadata", "60", "target.object", "bluez_output.AA_BB.1", "Spa:String"])
        self.assertEqual(self.calls[3], ["pw-metadata", "-d", "61", "target.object"])
        self.assertEqual(self.calls[5], ["pw-metadata", "63", "target.object", "alsa_input.usb-Blue_Yeti.mono", "Spa:String"])
        with self.assertRaises(ks.Fail):
            ks.move_stream(st, 60, "yeti")
        with self.assertRaises(ks.Fail):
            ks.stream_volume(st, 999, 10)

    def test_alert_sound_theme(self):
        self.assertEqual(ks.set_setting("alert", "glass"), "glass")
        stereo = os.path.join(ks.DATA_HOME, "sounds", "kwick-alert", "stereo")
        self.assertEqual(sorted(os.listdir(stereo)), ["bell-terminal.oga", "bell-window-system.oga", "bell.oga"])
        self.assertEqual(os.path.realpath(os.path.join(stereo, "bell.oga")), os.path.realpath(os.path.join(ks.SOUNDS, "ocean/stereo/completion-success.oga")))
        with open(os.path.join(ks.DATA_HOME, "sounds", "kwick-alert", "index.theme")) as f:
            self.assertIn("Inherits=ocean,freedesktop", f.read())
        self.assertEqual(ks.read_conf()["alert"], "glass")
        ks.set_setting("alert", "default")
        self.assertFalse(os.path.exists(os.path.join(ks.DATA_HOME, "sounds", "kwick-alert")))
        with self.assertRaises(ks.Fail):
            ks.set_setting("alert", "../../etc/passwd")

    def test_alert_volume_route_settings(self):
        self.assertEqual(ks.set_setting("alert-volume", "50%"), 50)
        call = self.calls[-1]
        self.assertEqual(call[:5], ["pw-metadata", "-n", "route-settings", "0", "restore.stream.Output/Audio.media.role:Notification"])
        self.assertEqual(json.loads(call[5])["volumes"], [0.125, 0.125])
        self.assertEqual(call[6], "Spa:String:JSON")

    def test_rate_and_bools(self):
        self.assertEqual(ks.set_setting("rate", "96000"), 96000)
        self.assertEqual(self.calls[-1], ["pw-metadata", "-n", "settings", "0", "clock.force-rate", "96000"])
        self.assertEqual(ks.set_setting("startup", "on"), "on")
        self.assertEqual(ks.read_conf()["startup"], "on")
        with self.assertRaises(ks.Fail):
            ks.set_setting("startup", "maybe")
        with self.assertRaises(ks.Fail):
            ks.set_setting("noise", "on")
        with self.assertRaises(ks.Fail):
            ks.set_setting("volume_limit", "on")

    def test_mono_and_noise_filters(self):
        os.makedirs(os.path.join(ks.SPA, "aec"))
        open(os.path.join(ks.SPA, "aec", "libspa-aec-webrtc.so"), "w").close()
        with mock.patch.object(ks, "spawn", return_value=mock.Mock(pid=4242)) as sp, mock.patch.object(ks, "have", return_value=True):
            ks.set_setting("mono", "on")
            with open(ks.FILTERS) as f:
                text = f.read()
            self.assertIn("kwick_mono_sink", text)
            self.assertIn("filter.smart = true", text)
            self.assertNotIn("echo-cancel", text)
            sp.assert_called_with(["pipewire", "-c", ks.FILTERS])
            ks.set_setting("noise", "on")
            with open(ks.FILTERS) as f:
                text = f.read()
            self.assertIn("libspa-aec-webrtc", text)
            self.assertIn("webrtc.noise_suppression = true", text)
            ks.set_setting("mono", "off")
            ks.set_setting("noise", "off")
            self.assertFalse(os.path.exists(ks.FILTERS))

    def test_ducking_config(self):
        with mock.patch.object(ks, "restart_wireplumber") as rw:
            ks.set_setting("ducking", "on")
            with open(ks.WP_DUCKING) as f:
                text = f.read()
            self.assertIn('policy.role-based.action.lower-priority = "duck"', text)
            self.assertEqual(text.count('media.role = "Loopback"'), 2)
            self.assertIn('node.stream.default-media-role = "Multimedia"', text)
            ks.set_setting("ducking", "off")
            self.assertFalse(os.path.exists(ks.WP_DUCKING))
            self.assertEqual(rw.call_count, 2)

    def test_rename_and_hide_write_wireplumber_rules(self):
        st = self.state()
        with mock.patch.object(ks, "restart_wireplumber") as rw:
            self.assertEqual(ks.rename(st, "AirPods Pro", 'Carsen\'s "Pods"'), 'Carsen\'s "Pods"')
            with open(ks.WP_DEVICES) as f:
                text = f.read()
            self.assertIn('{ node.name = "bluez_output.AA_BB.1" }', text)
            self.assertIn('node.description = "Carsen\'s \\"Pods\\""', text)
            self.assertIn("monitor.bluez.rules", text)
            ks.hide(st, "LG HDR 4K")
            with open(ks.WP_DEVICES) as f:
                self.assertIn("node.disabled = true", f.read())
            self.assertEqual(ks.read_devices()["hidden"][0]["label"], "LG HDR 4K")
            self.assertEqual(ks.build_state(fixture())["hidden"][0]["name"], "alsa_output.usb-Sony_TV.hdmi-surround")
            ks.unhide("alsa_output.usb-Sony_TV.hdmi-surround")
            ks.rename(st, "AirPods Pro", "")
            self.assertFalse(os.path.exists(ks.WP_DEVICES))
            self.assertEqual(rw.call_count, 4)
            with self.assertRaises(ks.Fail):
                ks.rename(st, "AirPods Pro", "two\nlines")
            with self.assertRaises(ks.Fail):
                ks.unhide("never-hidden")

    def test_test_sound_plays_each_channel(self):
        st = self.state()
        ks.test_output(st, "AirPods Pro")
        maps = [c[c.index("--channel-map") + 1] for c in self.calls if c[0] == "pw-play"]
        self.assertEqual(maps, [])
        with mock.patch.object(ks, "have", return_value=True):
            ks.test_output(st, "AirPods Pro")
        plays = [c for c in self.calls if c[0] == "pw-play"]
        self.assertEqual([c[c.index("--channel-map") + 1] for c in plays], ["FL", "FR"])
        self.assertTrue(all(c[c.index("--target") + 1] == "bluez_output.AA_BB.1" for c in plays))

    def test_config_roundtrip(self):
        c = ks.read_conf()
        self.assertEqual((c["alert"], c["alert_volume"], c["ui_sounds"], c["mono"]), ("default", 100, "on", "off"))
        os.makedirs(os.path.dirname(ks.CONF), exist_ok=True)
        with open(ks.CONF, "w") as f:
            f.write("mono=true\nalert_volume=250\nbogus=1\n# x=y\nalert=ping\n")
        c = ks.read_conf()
        self.assertEqual((c["mono"], c["alert_volume"], c["alert"]), ("on", 100, "ping"))
        self.assertNotIn("bogus", c)

    def test_cli(self):
        out = []
        with mock.patch.object(ks, "dump", return_value=fixture()), mock.patch("builtins.print", side_effect=lambda *a, **k: out.append(" ".join(str(x) for x in a))):
            self.assertEqual(ks.main(["get", "output"]), 0)
            self.assertEqual(ks.main(["get", "balance", "--json"]), 0)
            self.assertEqual(ks.main(["set", "volume", "55"]), 0)
            self.assertEqual(ks.main(["set", "startup", "on"]), 0)
            self.assertEqual(ks.main(["set", "output", "airpods"]), 0)
            with self.assertRaises(ks.Fail):
                ks.main(["set", "volume"])
            with self.assertRaises(ks.Fail):
                ks.main(["frobnicate"])
        self.assertEqual(out[:5], ["Speakers", "-29", "55", "on", "AirPods Pro"])
        self.assertEqual(ks.read_conf()["startup"], "on")
        self.assertIn(["wpctl", "set-default", "51"], self.calls)

    def test_status_without_pipewire(self):
        out = []
        with mock.patch.object(ks, "dump", return_value=None), mock.patch("sys.stdout.write", side_effect=out.append):
            self.assertEqual(ks.main(["status", "--json"]), 1)
        st = json.loads(out[0])
        self.assertFalse(st["available"])
        self.assertTrue(st["hash"])

    def test_wait_prints_when_hash_differs(self):
        st = dict(self.state(), hash="abc")
        out = []
        with mock.patch.object(ks, "current_state", return_value=st), mock.patch("builtins.print", side_effect=lambda s: out.append(s)):
            ks.wait("old", 5)
        self.assertEqual(json.loads(out[0])["hash"], "abc")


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


if __name__ == "__main__":
    unittest.main()
