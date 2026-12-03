mod conf;
mod graph;
mod pyjson;
mod util;

use conf::{p, py_float, py_int, read_conf, read_devices, write_conf, write_devices, Conf, Devs, BOOLS};
use graph::*;
use pyjson::{get, str_or};
use serde_json::{json, Map, Value};
use std::io::Write;
use util::*;

const PROG: &str = "kwick-sound";
const ALERT_THEME: &str = "kwick-alert";
const RATES: [i64; 7] = [0, 44100, 48000, 88200, 96000, 176400, 192000];
const METER_CHUNK: usize = 1056;

const USAGE: &str = r#"usage: kwick-sound [status] [--json]          devices, volumes, apps and sound settings
       kwick-sound devices [--json]            output and input devices
       kwick-sound get KEY                     output, input, volume, mute, balance, input-volume, input-mute,
                                               alert, alert-volume, ui-sounds, feedback, startup, boost, mono,
                                               noise, ducking, upmix, rate
       kwick-sound set KEY VALUE               output|input DEVICE, volume 0-100 (150 with boost on), mute on|off,
                                               balance -100..100, input-volume, input-mute, alert NAME,
                                               alert-volume 0-100, ui-sounds|feedback|startup|boost|mono|noise|
                                               ducking|upmix on|off, rate auto|44100|48000|96000|192000
       kwick-sound alerts                      alert sounds to choose from
       kwick-sound volume DEVICE PERCENT       volume of one device; mute DEVICE on|off|toggle
       kwick-sound balance DEVICE -100..100    left/right balance of one output
       kwick-sound default DEVICE              make a device the default output or input
       kwick-sound profile DEVICE PROFILE      card profile (HDMI, analog, Bluetooth A2DP or headset codec)
       kwick-sound port DEVICE PORT            output or input port (speakers, headphones, line, ...)
       kwick-sound app-volume STREAM PERCENT   app-mute STREAM on|off|toggle, app-move STREAM DEVICE|default
       kwick-sound rename DEVICE NAME          rename a device ("" restores its own name)
       kwick-sound hide DEVICE | unhide NAME   disable a device or bring it back
       kwick-sound play-alert [NAME] | test DEVICE | feedback [DEVICE]
       kwick-sound record DEVICE [SECONDS] | playback
       kwick-sound meter DEVICE [SECONDS]      write the input level to $XDG_RUNTIME_DIR/kwick-sound-level
       kwick-sound wait [HASH] [--timeout S]   print the state as JSON once it differs from HASH
       kwick-sound restart                     restart PipeWire, WirePlumber and pipewire-pulse
       kwick-sound session                     apply the sound settings at login
DEVICE is an id, a node name, a name as shown, or "default"."#;

const NOISE_MODULE: &str = r#"  { name = libpipewire-module-echo-cancel
    args = {
      library.name = aec/libspa-aec-webrtc
      monitor.mode = true
      aec.args = { webrtc.noise_suppression = true webrtc.gain_control = true webrtc.high_pass_filter = true webrtc.extended_filter = true }
      capture.props = { node.name = "kwick_noise_capture" node.description = "Noise Suppression input" node.passive = true }
      source.props = { node.name = "kwick_noise_source" node.description = "Noise Suppression" filter.smart = true filter.smart.name = "kwick-noise" }
      playback.props = { node.name = "kwick_noise_playback" }
    }
  }"#;

const MONO_MODULE: &str = r#"  { name = libpipewire-module-filter-chain
    args = {
      node.description = "Mono Audio"
      filter.graph = {
        nodes = [ { type = builtin name = mix label = mixer control = { "Gain 1" = 0.5 "Gain 2" = 0.5 } } ]
        inputs = [ "mix:In 1" "mix:In 2" ]
        outputs = [ "mix:Out" ]
      }
      capture.props = { node.name = "kwick_mono_sink" media.class = Audio/Sink audio.position = [ FL FR ] filter.smart = true filter.smart.name = "kwick-mono" }
      playback.props = { node.name = "kwick_mono_playback" node.passive = true audio.position = [ MONO ] }
    }
  }"#;

const FILTERS_HEAD: &str = r#"context.properties = { log.level = 0 }
context.spa-libs = { audio.convert.* = audioconvert/libspa-audioconvert support.* = support/libspa-support }
context.modules = [
  { name = libpipewire-module-rt args = { nice.level = -11 } flags = [ ifexists nofail ] }
  { name = libpipewire-module-protocol-native }
  { name = libpipewire-module-client-node }
  { name = libpipewire-module-adapter }
"#;

const DUCKING: &str = r#"wireplumber.profiles = {
  main = {
    kwick.loopback.sink.role.multimedia = required
    kwick.loopback.sink.role.communication = required
  }
}
wireplumber.settings = {
  node.stream.default-media-role = "Multimedia"
  linking.role-based.duck-level = 0.2
}
wireplumber.components = [
  {
    name = libpipewire-module-loopback, type = pw-module
    arguments = {
      node.name = "loopback.sink.role.multimedia"
      node.description = "Multimedia"
      capture.props = {
        device.intended-roles = [ "Music", "Movie", "Game", "Multimedia", "Production", "Accessibility", "Notification", "Event", "Alert", "Test" ]
        policy.role-based.priority = 10
        policy.role-based.action.same-priority = "mix"
        policy.role-based.action.lower-priority = "mix"
        policy.role-based.target = true
        audio.position = [ FL, FR ]
        media.class = "Audio/Sink"
      }
      playback.props = {
        node.name = "loopback.sink.role.multimedia.playback"
        media.role = "Loopback"
        node.passive = true
      }
    }
    provides = kwick.loopback.sink.role.multimedia
  }
  {
    name = libpipewire-module-loopback, type = pw-module
    arguments = {
      node.name = "loopback.sink.role.communication"
      node.description = "Communication"
      capture.props = {
        device.intended-roles = [ "Communication", "Phone" ]
        policy.role-based.priority = 50
        policy.role-based.action.same-priority = "mix"
        policy.role-based.action.lower-priority = "duck"
        policy.role-based.target = true
        audio.position = [ FL, FR ]
        media.class = "Audio/Sink"
      }
      playback.props = {
        node.name = "loopback.sink.role.communication.playback"
        media.role = "Loopback"
        node.passive = true
      }
    }
    provides = kwick.loopback.sink.role.communication
  }
]
"#;

const UPMIX_DEFAULT: &str = "stream.properties = {\n  channelmix.upmix = true\n  channelmix.upmix-method = psd\n  channelmix.lfe-cutoff = 150\n  channelmix.fc-cutoff = 12000\n  channelmix.rear-delay = 12.0\n}\n";

struct Fail(String);
type R<T> = Result<T, Fail>;

fn fail<T>(msg: impl Into<String>) -> R<T> {
    Err(Fail(msg.into()))
}

fn io<T>(r: std::io::Result<T>) -> R<T> {
    r.map_err(|e| Fail(format!("[Errno {}] {}", e.raw_os_error().unwrap_or(0), e)))
}

fn repr(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::new();
    out.push(q);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == q => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\x{:02x}", c as u32)),
            c if (0x80..0xa0).contains(&(c as u32)) => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push(q);
    out
}

fn emit(s: &str) {
    let mut o = std::io::stdout().lock();
    if o.write_all(s.as_bytes()).and_then(|_| o.flush()).is_err() {
        std::process::exit(0);
    }
}

fn println_out(s: &str) {
    emit(&format!("{}\n", s));
}

fn onoff(b: bool) -> &'static str {
    if b {
        "on"
    } else {
        "off"
    }
}

fn tool_error(err: &str, out: &str, what: &str) -> String {
    let src = if !err.is_empty() { err } else { out };
    let lines: Vec<&str> = src
        .lines()
        .map(|l| l.trim())
        .filter(|l| {
            if l.is_empty() {
                return false;
            }
            let b = l.as_bytes();
            !(b.len() >= 10
                && matches!(b[0], b'E' | b'W' | b'I' | b'D' | b'N')
                && b[1] == b' '
                && b[2].is_ascii_digit()
                && b[3].is_ascii_digit()
                && b[4] == b':'
                && b[5].is_ascii_digit()
                && b[6].is_ascii_digit()
                && b[7] == b':'
                && b[8].is_ascii_digit()
                && b[9].is_ascii_digit())
        })
        .collect();
    match lines.last() {
        Some(l) => l.to_string(),
        None => format!("{} failed", what),
    }
}

struct Locked(Option<std::fs::File>);

impl Locked {
    fn new() -> Locked {
        let d = dirname(&p().conf).to_string();
        if std::fs::create_dir_all(&d).is_err() {
            return Locked(None);
        }
        match std::fs::OpenOptions::new().append(true).create(true).open(format!("{}.lock", p().conf)) {
            Ok(f) => {
                use std::os::unix::io::AsRawFd;
                if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX) } != 0 {
                    return Locked(None);
                }
                Locked(Some(f))
            }
            Err(_) => Locked(None),
        }
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        if let Some(f) = &self.0 {
            use std::os::unix::io::AsRawFd;
            unsafe {
                libc::flock(f.as_raw_fd(), libc::LOCK_UN);
            }
        }
    }
}

fn s_of(d: &Value, k: &str) -> String {
    str_or(get(d, k), "")
}

fn i_of(d: &Value, k: &str) -> i64 {
    as_int(get(d, k)).unwrap_or(0)
}

fn b_of(d: &Value, k: &str) -> bool {
    get(d, k) == &Value::Bool(true)
}

fn list_of<'a>(d: &'a Value, k: &str) -> &'a [Value] {
    match get(d, k) {
        Value::Array(a) => a.as_slice(),
        _ => &[],
    }
}

fn positions(d: &Value) -> Vec<String> {
    list_of(d, "positions").iter().map(py_str).collect()
}

fn find_node(state: &Value, rf: &str, direction: Option<&str>) -> Option<(Value, bool)> {
    let outs = list_of(state, "outputs");
    let ins = list_of(state, "inputs");
    let mut pools: Vec<(&Value, bool)> = Vec::new();
    if direction.is_none() || direction == Some("output") {
        pools.extend(outs.iter().map(|d| (d, true)));
    }
    if direction.is_none() || direction == Some("input") {
        pools.extend(ins.iter().map(|d| (d, false)));
    }
    let rf = rf.trim();
    let dflt = |list: &[Value], out: bool| list.iter().find(|d| b_of(d, "default")).map(|d| (d.clone(), out));
    if matches!(rf, "" | "default" | "@DEFAULT_AUDIO_SINK@" | "@DEFAULT_SINK@") {
        if direction == Some("input") {
            return dflt(ins, false);
        }
        return dflt(outs, true);
    }
    if matches!(rf, "@DEFAULT_AUDIO_SOURCE@" | "@DEFAULT_SOURCE@") {
        return dflt(ins, false);
    }
    for (d, o) in &pools {
        if py_str(get(d, "id")) == rf || s_of(d, "name") == rf {
            return Some(((*d).clone(), *o));
        }
    }
    let low = rf.to_lowercase();
    for (d, o) in &pools {
        if s_of(d, "label").to_lowercase() == low || s_of(d, "original").to_lowercase() == low {
            return Some(((*d).clone(), *o));
        }
    }
    let hits: Vec<&(&Value, bool)> = pools
        .iter()
        .filter(|(d, _)| s_of(d, "label").to_lowercase().contains(&low) || s_of(d, "original").to_lowercase().contains(&low))
        .collect();
    if hits.len() == 1 {
        Some((hits[0].0.clone(), hits[0].1))
    } else {
        None
    }
}

fn need_node(state: &Value, rf: &str, direction: Option<&str>) -> R<(Value, bool)> {
    match find_node(state, rf, direction) {
        Some(d) => Ok(d),
        None => {
            let what = match direction {
                Some("output") => "output device",
                Some("input") => "input device",
                _ => "device",
            };
            if rf != "" && rf != "default" {
                fail(format!("no {} matches {}", what, repr(rf)))
            } else {
                fail(format!("there is no {}", what))
            }
        }
    }
}

fn find_stream(state: &Value, rf: &str) -> Option<(Value, bool)> {
    for s in list_of(state, "apps") {
        if py_str(get(s, "id")) == rf {
            return Some((s.clone(), true));
        }
    }
    for s in list_of(state, "recording") {
        if py_str(get(s, "id")) == rf {
            return Some((s.clone(), false));
        }
    }
    None
}

fn wp(args: &[String]) -> R<()> {
    if !have("wpctl") {
        return fail("wpctl is not installed");
    }
    let mut a = vec!["wpctl".to_string()];
    a.extend_from_slice(args);
    let r = run(&a, 20.0);
    if r.rc != 0 {
        return fail(tool_error(&r.err, &r.out, "wpctl"));
    }
    Ok(())
}

fn pw_cli_set(obj: &str, param_name: &str, body: &str) -> R<()> {
    if !have("pw-cli") {
        return fail("pw-cli is not installed");
    }
    let r = run(&sv(&["pw-cli", "set-param", obj, param_name, body]), 20.0);
    if r.rc != 0 || r.out.to_lowercase().contains("error") {
        return fail(tool_error(&r.err, &r.out, "pw-cli"));
    }
    Ok(())
}

fn set_channels(objs: &Option<Value>, dev: &Value, vols: &[f64]) -> R<()> {
    let list = objs_of(objs);
    let g = Graph::new(list);
    let did = as_int(get(dev, "device"));
    let cpd = as_int(get(dev, "card_device"));
    let info = did.and_then(|d| g.devices.get(&d).copied());
    let mut route: Option<&Value> = None;
    if let (Some(info), Some(cpd)) = (info, cpd) {
        let mc = g.node(i_of(dev, "id")).map(|n| str_or(get(get(n, "props"), "media.class"), "")).unwrap_or_default();
        let want = if mc == "Audio/Sink" { "Output" } else { "Input" };
        for r in param(info, "Route") {
            if r.is_object() && get(r, "direction") == want && num_eq(get(r, "device"), &json!(cpd)) {
                route = Some(r);
                break;
            }
        }
    }
    let props = format!(
        "channelVolumes: [ {} ]",
        vols.iter().map(|v| format!("{:.6}", v)).collect::<Vec<_>>().join(", ")
    );
    match route {
        Some(r) => pw_cli_set(
            &did.unwrap().to_string(),
            "Route",
            &format!("{{ index: {}, device: {}, props: {{ {} }}, save: true }}", i_of(r, "index"), cpd.unwrap(), props),
        ),
        None => pw_cli_set(&py_str(get(dev, "id")), "Props", &format!("{{ {} }}", props)),
    }
}

fn clamp_volume(v: &str, boost: bool) -> R<i64> {
    let top = if boost { 150 } else { 100 };
    let f = match py_float(v.trim_end_matches('%')) {
        Some(f) => f,
        None => return fail(format!("volume must be a number from 0 to {}", top)),
    };
    if f.is_nan() {
        return fail("volume must be a number");
    }
    if f.is_infinite() {
        return Ok(if f > 0.0 { top } else { 0 });
    }
    Ok(py_round_int(f).clamp(0, top))
}

fn set_volume(state: &Value, rf: &str, value: &str, direction: Option<&str>, objs: Option<&Option<Value>>) -> R<i64> {
    let conf = read_conf();
    let (d, _) = need_node(state, rf, direction)?;
    let v = clamp_volume(value, conf.on("boost"))?;
    let pos = positions(&d);
    let bal = i_of(&d, "balance");
    if bal == 0 || pos.len() < 2 {
        wp(&[ "set-volume".into(), py_str(get(&d, "id")), format!("{:.4}", v as f64 / 100.0)])?;
    } else {
        let vols = channel_volumes(v as f64, bal, &pos);
        match objs {
            Some(o) => set_channels(o, &d, &vols)?,
            None => set_channels(&dump(), &d, &vols)?,
        }
    }
    Ok(v)
}

fn set_balance(state: &Value, rf: &str, value: &str, objs: &Option<Value>) -> R<i64> {
    let (d, _) = need_node(state, rf, Some("output"))?;
    let b = match py_float(value) {
        Some(f) if !f.is_nan() => {
            if f.is_infinite() {
                if f > 0.0 {
                    100
                } else {
                    -100
                }
            } else {
                py_round_int(f).clamp(-100, 100)
            }
        }
        _ => return fail("balance must be a number from -100 (left) to 100 (right)"),
    };
    let pos = positions(&d);
    if pos.len() < 2 {
        return fail(format!("{} has a single channel", s_of(&d, "label")));
    }
    set_channels(objs, &d, &channel_volumes(i_of(&d, "volume") as f64, b, &pos))?;
    Ok(b)
}

fn parse_bool(v: &str) -> R<bool> {
    match v.trim().to_lowercase().as_str() {
        "on" | "true" | "1" | "yes" => Ok(true),
        "off" | "false" | "0" | "no" => Ok(false),
        _ => fail(format!("expected on or off, got {}", repr(v))),
    }
}

fn set_mute(state: &Value, rf: &str, value: &str, direction: Option<&str>) -> R<bool> {
    let (d, _) = need_node(state, rf, direction)?;
    let on = if value != "toggle" { parse_bool(value)? } else { !b_of(&d, "mute") };
    wp(&["set-mute".into(), py_str(get(&d, "id")), if on { "1".into() } else { "0".into() }])?;
    Ok(on)
}

fn set_default(state: &Value, rf: &str, direction: Option<&str>) -> R<Value> {
    let (d, _) = need_node(state, rf, direction)?;
    wp(&["set-default".into(), py_str(get(&d, "id"))])?;
    Ok(d)
}

fn pick_index(items: &[Value], rf: &str, what: &str) -> R<Value> {
    for it in items {
        if py_str(get(it, "index")) == rf || get(it, "name") == rf || s_of(it, "label").to_lowercase() == rf.to_lowercase() {
            return Ok(get(it, "index").clone());
        }
    }
    fail(format!("no {} {}", what, repr(rf)))
}

fn set_profile(state: &Value, rf: &str, index: &str) -> R<Value> {
    let (d, _) = need_node(state, rf, None)?;
    if get(&d, "device").is_null() {
        return fail(format!("{} has no profiles", s_of(&d, "label")));
    }
    let idx = pick_index(list_of(&d, "profiles"), index, "profile")?;
    wp(&["set-profile".into(), py_str(get(&d, "device")), py_str(&idx)])?;
    Ok(idx)
}

fn set_port(state: &Value, rf: &str, index: &str) -> R<Value> {
    let (d, _) = need_node(state, rf, None)?;
    if get(&d, "device").is_null() || list_of(&d, "ports").is_empty() {
        return fail(format!("{} has no ports to choose from", s_of(&d, "label")));
    }
    let idx = pick_index(list_of(&d, "ports"), index, "port")?;
    let cpd = as_int(get(&d, "card_device")).unwrap_or(0);
    pw_cli_set(
        &py_str(get(&d, "device")),
        "Route",
        &format!("{{ index: {}, device: {}, save: true }}", as_int(&idx).unwrap_or(0), cpd),
    )?;
    Ok(idx)
}

fn stream_volume(state: &Value, rf: &str, value: &str) -> R<i64> {
    let (s, _) = match find_stream(state, rf) {
        Some(s) => s,
        None => return fail(format!("no app stream {}", rf)),
    };
    let v = clamp_volume(value, true)?;
    wp(&["set-volume".into(), py_str(get(&s, "id")), format!("{:.4}", v as f64 / 100.0)])?;
    Ok(v)
}

fn stream_mute(state: &Value, rf: &str, value: &str) -> R<bool> {
    let (s, _) = match find_stream(state, rf) {
        Some(s) => s,
        None => return fail(format!("no app stream {}", rf)),
    };
    let on = if value != "toggle" { parse_bool(value)? } else { !b_of(&s, "mute") };
    wp(&["set-mute".into(), py_str(get(&s, "id")), if on { "1".into() } else { "0".into() }])?;
    Ok(on)
}

fn move_stream(state: &Value, rf: &str, target: &str) -> R<()> {
    let (s, is_app) = match find_stream(state, rf) {
        Some(s) => s,
        None => return fail(format!("no app stream {}", rf)),
    };
    if !have("pw-metadata") {
        return fail("pw-metadata is not installed");
    }
    let id = py_str(get(&s, "id"));
    let r = if target == "" || target == "default" {
        let r = run(&sv(&["pw-metadata", "-d", &id, "target.object"]), 20.0);
        run(&sv(&["pw-metadata", "-d", &id, "target.node"]), 20.0);
        r
    } else {
        let direction = if is_app { "output" } else { "input" };
        let (d, _) = need_node(state, target, Some(direction))?;
        run(&sv(&["pw-metadata", &id, "target.object", &s_of(&d, "name"), "Spa:String"]), 20.0)
    };
    if r.rc != 0 {
        return fail(tool_error(&r.err, &r.out, "pw-metadata"));
    }
    Ok(())
}

fn kwrite(fname: &str, group: &str, key: &str, value: &str) {
    if have("kwriteconfig6") {
        let t = if value == "true" || value == "false" { "bool" } else { "string" };
        run(&sv(&["kwriteconfig6", "--file", fname, "--group", group, "--key", key, "--type", t, value]), 20.0);
    }
}

fn gset(key: &str, value: &str) {
    if have("gsettings") {
        run(&sv(&["gsettings", "set", "org.gnome.desktop.sound", key, value]), 20.0);
    }
}

fn gget(key: &str) -> String {
    if !have("gsettings") {
        return String::new();
    }
    let r = run(&sv(&["gsettings", "get", "org.gnome.desktop.sound", key]), 20.0);
    if r.rc == 0 {
        r.out.trim().trim_matches('\'').to_string()
    } else {
        String::new()
    }
}

fn kread(fname: &str, group: &str, key: &str) -> String {
    if !have("kreadconfig6") {
        return String::new();
    }
    let r = run(&sv(&["kreadconfig6", "--file", fname, "--group", group, "--key", key]), 20.0);
    if r.rc == 0 {
        r.out.trim().to_string()
    } else {
        String::new()
    }
}

fn apply_alert(conf: &mut Conf) -> R<()> {
    let theme_dir = join(&join(&p().data_home, "sounds"), ALERT_THEME);
    if conf.get("alert") == "default" {
        let _ = std::fs::remove_dir_all(&theme_dir);
        let prev = conf.get("theme");
        if kread("kdeglobals", "Sounds", "Theme") == ALERT_THEME {
            kwrite("kdeglobals", "Sounds", "Theme", if prev.is_empty() { "ocean" } else { prev.as_str() });
        }
        if gget("theme-name") == ALERT_THEME {
            gset("theme-name", if prev.is_empty() { "freedesktop" } else { prev.as_str() });
        }
        conf.set("theme", "");
        return Ok(());
    }
    let f = alert_file(&conf.get("alert"));
    if f.is_empty() {
        return fail(format!("unknown alert sound {}", repr(&conf.get("alert"))));
    }
    let k = kread("kdeglobals", "Sounds", "Theme");
    let gn = gget("theme-name");
    if conf.get("theme").is_empty() {
        let base = if !k.is_empty() && k != ALERT_THEME {
            k.clone()
        } else if !gn.is_empty() && gn != ALERT_THEME {
            gn.clone()
        } else {
            String::new()
        };
        conf.set("theme", &base);
    }
    let theme = conf.get("theme");
    let inherits = if theme.is_empty() { "ocean".to_string() } else { theme };
    let stereo = join(&theme_dir, "stereo");
    io(std::fs::create_dir_all(&stereo))?;
    if let Ok(rd) = std::fs::read_dir(&stereo) {
        for e in rd.flatten() {
            let _ = std::fs::remove_file(e.path());
        }
    }
    let ext = ext_of(&f);
    for n in ["bell", "bell-window-system", "bell-terminal"] {
        let dst = join(&stereo, &format!("{}{}", n, ext));
        if std::os::unix::fs::symlink(&f, &dst).is_err() {
            io(std::fs::copy(&f, &dst))?;
        }
    }
    io(write_text(
        &join(&theme_dir, "index.theme"),
        &format!(
            "[Sound Theme]\nName=KwickOS Alert Sound\nInherits={},freedesktop\nDirectories=stereo\n\n[stereo]\nOutputProfile=stereo\n",
            inherits
        ),
    ))?;
    kwrite("kdeglobals", "Sounds", "Theme", ALERT_THEME);
    gset("theme-name", ALERT_THEME);
    Ok(())
}

fn apply_alert_volume(v: i64) {
    if !have("pw-metadata") {
        return;
    }
    let lin = round6(to_linear(v as f64));
    let body = pyjson::dumps(&json!({"volume": lin, "mute": v == 0, "channels": ["FL", "FR"], "volumes": [lin, lin]}));
    run(
        &sv(&["pw-metadata", "-n", "route-settings", "0", "restore.stream.Output/Audio.media.role:Notification", &body, "Spa:String:JSON"]),
        20.0,
    );
}

fn apply_rate(rate: i64) {
    if have("pw-metadata") {
        run(&sv(&["pw-metadata", "-n", "settings", "0", "clock.force-rate", &rate.to_string()]), 20.0);
    }
}

fn filters_conf(conf: &Conf) -> String {
    let mut mods = Vec::new();
    if conf.on("noise") {
        mods.push(NOISE_MODULE);
    }
    if conf.on("mono") {
        mods.push(MONO_MODULE);
    }
    if mods.is_empty() {
        return String::new();
    }
    format!("{}{}\n]\n", FILTERS_HEAD, mods.join("\n"))
}

fn own_pid(pidfile: &str, needle: &str) -> i32 {
    let pid = match py_int(&read_text(pidfile)) {
        Some(p) if p > 0 && p <= i32::MAX as i64 => p as i32,
        _ => return 0,
    };
    let cmd = read_cmdline(pid);
    if cmd.contains(needle) {
        pid
    } else {
        0
    }
}

fn read_cmdline(pid: i32) -> String {
    match std::fs::read(format!("/proc/{}/cmdline", pid)) {
        Ok(b) => String::from_utf8_lossy(&b).replace('\0', " "),
        Err(_) => String::new(),
    }
}

fn kill_pidfile(pidfile: &str, needle: &str) -> i32 {
    let pid = own_pid(pidfile, needle);
    if pid != 0 {
        unsafe {
            libc::kill(pid, libc::SIGTERM);
        }
    }
    remove(pidfile);
    pid
}

fn apply_filters(conf: &Conf) -> R<()> {
    let text = filters_conf(conf);
    kill_pidfile(&p().filters_pid, &p().filters);
    if text.is_empty() {
        remove(&p().filters);
        return Ok(());
    }
    io(write_text(&p().filters, &text))?;
    if !have("pipewire") {
        return fail("pipewire is not installed");
    }
    if let Some(c) = spawn(&sv(&["pipewire", "-c", &p().filters])) {
        io(write_text(&p().filters_pid, &format!("{}\n", c.id())))?;
    }
    Ok(())
}

fn spa_str(s: &str) -> String {
    let mut o = String::new();
    pyjson::string(&mut o, s);
    o
}

fn devices_conf(d: &Devs) -> String {
    let mut rules = Vec::new();
    let mut names: Vec<(&String, &Value)> = d.names.iter().collect();
    names.sort_by(|a, b| a.0.cmp(b.0));
    for (name, label) in names {
        let l = spa_str(&py_str(label));
        rules.push(format!(
            "  {{ matches = [ {{ node.name = {} }} ] actions = {{ update-props = {{ node.description = {} node.nick = {} }} }} }}",
            spa_str(name),
            l,
            l
        ));
    }
    for h in &d.hidden {
        let dev = get(h, "kind") == "device";
        let key = if dev { "device.name" } else { "node.name" };
        let prop = if dev { "device.disabled" } else { "node.disabled" };
        rules.push(format!(
            "  {{ matches = [ {{ {} = {} }} ] actions = {{ update-props = {{ {} = true }} }} }}",
            key,
            spa_str(&py_str(get(h, "name"))),
            prop
        ));
    }
    if rules.is_empty() {
        return String::new();
    }
    let body = rules.join("\n");
    format!("monitor.alsa.rules = [\n{}\n]\nmonitor.bluez.rules = [\n{}\n]\n", body, body)
}

fn own_processes(name: &str) -> Vec<i32> {
    let mut out = Vec::new();
    let uid = getuid();
    let rd = match std::fs::read_dir("/proc") {
        Ok(r) => r,
        Err(_) => return out,
    };
    use std::os::unix::fs::MetadataExt;
    for e in rd.flatten() {
        let n = osstr(&e.file_name());
        if n.is_empty() || !n.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        match std::fs::metadata(format!("/proc/{}", n)) {
            Ok(m) if m.uid() == uid => {}
            _ => continue,
        }
        if read_text(&format!("/proc/{}/comm", n)).trim() == name {
            if let Ok(p) = n.parse() {
                out.push(p);
            }
        }
    }
    out
}

fn alive(pid: i32) -> bool {
    let st = match std::fs::read_to_string(format!("/proc/{}/stat", pid)) {
        Ok(s) => s,
        Err(_) => return false,
    };
    match st.rfind(')') {
        Some(i) => !st[i + 1..].trim_start().starts_with('Z'),
        None => true,
    }
}

fn stop(names: &[&str]) -> Vec<i32> {
    let mut pids = Vec::new();
    for n in names {
        for pid in own_processes(n) {
            if unsafe { libc::kill(pid, libc::SIGTERM) } == 0 {
                pids.push(pid);
            }
        }
    }
    let end = now() + 3.0;
    while now() < end && pids.iter().any(|p| alive(*p)) {
        sleep(0.05);
    }
    pids
}

fn restart_wireplumber() {
    stop(&["wireplumber"]);
    if have("wireplumber") {
        spawn(&sv(&["wireplumber"]));
    }
}

fn restart_audio() {
    stop(&["pipewire-pulse", "wireplumber"]);
    kill_pidfile(&p().filters_pid, &p().filters);
    stop(&["pipewire"]);
    if access_x(std::path::Path::new(&p().session)) {
        spawn(&[p().session.clone()]);
    } else {
        for n in ["pipewire", "wireplumber", "pipewire-pulse"] {
            if have(n) {
                spawn(&sv(&[n]));
                sleep(0.3);
            }
        }
    }
}

fn apply_upmix(on: bool) -> R<()> {
    for (d, avail) in [("pipewire-pulse.conf.d", "pipewire-pulse.conf.avail"), ("client.conf.d", "client.conf.avail")] {
        let dst = join(&join(&join(&p().config, "pipewire"), d), "60-kwick-upmix.conf");
        if !on {
            remove(&dst);
            continue;
        }
        let src = format!("/usr/share/pipewire/{}/20-upmix.conf", avail);
        let text = read_text(&src);
        io(write_text(&dst, if text.is_empty() { UPMIX_DEFAULT } else { &text }))?;
    }
    Ok(())
}

fn set_setting(key: &str, value: &str) -> R<String> {
    let key = key.replace('-', "_");
    let mut conf = read_conf();
    if BOOLS.contains(&key.as_str()) {
        let on = parse_bool(value)?;
        conf.set(&key, onoff(on));
        if key == "noise" && on && !noise_available() {
            return fail("noise suppression needs PipeWire's WebRTC echo-cancel plugin (libspa-aec-webrtc)");
        }
        io(write_conf(&conf))?;
        let tf = if on { "true" } else { "false" };
        match key.as_str() {
            "noise" | "mono" => apply_filters(&conf)?,
            "ui_sounds" => {
                kwrite("kdeglobals", "Sounds", "Enable", tf);
                gset("event-sounds", tf);
            }
            "feedback" => {
                kwrite("plasmaparc", "General", "AudioFeedback", tf);
                gset("input-feedback-sounds", tf);
            }
            "boost" => {
                kwrite("plasmaparc", "General", "RaiseMaximumVolume", tf);
                gset("allow-volume-above-100-percent", tf);
                if !on {
                    let st = build_state(&dump(), Some(&conf), None);
                    for d in list_of(&st, "outputs") {
                        if i_of(d, "volume") > 100 {
                            set_volume(&st, &py_str(get(d, "id")), "100", Some("output"), None)?;
                        }
                    }
                }
            }
            "ducking" => {
                if on {
                    io(write_text(&p().wp_ducking, DUCKING))?;
                } else {
                    remove(&p().wp_ducking);
                }
                restart_wireplumber();
            }
            "upmix" => {
                apply_upmix(on)?;
                stop(&["pipewire-pulse"]);
                if have("pipewire-pulse") {
                    spawn(&sv(&["pipewire-pulse"]));
                }
            }
            _ => {}
        }
        return Ok(conf.get(&key));
    }
    if key == "alert" {
        let ids: Vec<&str> = alert_catalog().iter().map(|a| a.id).collect();
        if !ids.contains(&value) {
            return fail(format!("alert sound must be one of: {}", ids.join(", ")));
        }
        conf.set("alert", value);
        apply_alert(&mut conf)?;
        io(write_conf(&conf))?;
        return Ok(value.to_string());
    }
    if key == "alert_volume" {
        let v = match py_float(value.trim_end_matches('%')) {
            Some(f) if f.is_finite() => py_round_int(f).clamp(0, 100),
            _ => return fail("alert volume must be a number from 0 to 100"),
        };
        conf.alert_volume = v;
        io(write_conf(&conf))?;
        apply_alert_volume(v);
        return Ok(v.to_string());
    }
    if key == "rate" {
        let r = parse_rate(value)?;
        conf.set("rate", &r.to_string());
        io(write_conf(&conf))?;
        apply_rate(r);
        return Ok(r.to_string());
    }
    fail(format!("unknown setting {}", repr(&key)))
}

fn parse_rate(value: &str) -> R<i64> {
    let s = value.trim().to_lowercase().replace("hz", "").replace(' ', "");
    if matches!(s.as_str(), "" | "0" | "auto" | "automatic") {
        return Ok(0);
    }
    let k = s.ends_with('k');
    let f = py_float(s.trim_end_matches('k')).unwrap_or(-1.0);
    let bad = || fail(format!("rate must be auto or one of {}", RATES[1..].iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ")));
    if !f.is_finite() {
        return bad();
    }
    let r = if k || (0.0 < f && f < 1000.0) { py_round_int(f * 1000.0) } else { f.trunc() as i64 };
    if !RATES.contains(&r) {
        return bad();
    }
    Ok(r)
}

fn rename(state: &Value, rf: &str, label: &str) -> R<String> {
    let (d, _) = need_node(state, rf, None)?;
    let label = label.trim();
    if label.chars().count() > 64 || label.chars().any(|c| (c as u32) < 32) {
        return fail("names are up to 64 characters on one line");
    }
    let mut devs = read_devices();
    let name = s_of(&d, "name");
    let original = s_of(&d, "original");
    if !label.is_empty() && label != original {
        devs.names.insert(name, json!(label));
    } else {
        devs.names.shift_remove(&name);
    }
    io(write_devices(&devs))?;
    sync_wp_devices(&devs)?;
    Ok(if label.is_empty() { original } else { label.to_string() })
}

fn sync_wp_devices(devs: &Devs) -> R<bool> {
    let text = devices_conf(devs);
    let old = read_text(&p().wp_devices);
    if text == old {
        return Ok(false);
    }
    if !text.is_empty() {
        io(write_text(&p().wp_devices, &text))?;
    } else {
        remove(&p().wp_devices);
    }
    restart_wireplumber();
    Ok(true)
}

fn hide(state: &Value, rf: &str) -> R<Value> {
    let (d, is_out) = need_node(state, rf, None)?;
    let mut devs = read_devices();
    let name = s_of(&d, "name");
    let mut entry = Map::new();
    entry.insert("name".into(), json!(name));
    entry.insert("kind".into(), json!("node"));
    entry.insert("label".into(), get(&d, "label").clone());
    entry.insert("direction".into(), json!(if is_out { "output" } else { "input" }));
    entry.insert("type".into(), get(&d, "type").clone());
    let entry = Value::Object(entry);
    devs.hidden.retain(|h| get(h, "name") != &json!(name));
    devs.hidden.push(entry.clone());
    io(write_devices(&devs))?;
    sync_wp_devices(&devs)?;
    Ok(entry)
}

fn unhide(name: &str) -> R<()> {
    let mut devs = read_devices();
    let before = devs.hidden.len();
    devs.hidden.retain(|h| get(h, "name") != name);
    if devs.hidden.len() == before {
        return fail(format!("{} is not hidden", name));
    }
    io(write_devices(&devs))?;
    sync_wp_devices(&devs)?;
    Ok(())
}

fn play(path: &str, target: &str, volume: Option<f64>, channel: &str, role: &str) -> Option<Vec<String>> {
    if path.is_empty() || !have("pw-play") {
        return None;
    }
    let mut args = sv(&[
        "pw-play",
        "--media-role",
        role,
        "-P",
        &format!(
            "{{ application.name = {} application.icon-name = preferences-desktop-sound state.restore-props = false state.restore-target = false }}",
            SELF
        ),
    ]);
    if !target.is_empty() {
        args.push("--target".into());
        args.push(target.into());
    }
    if let Some(v) = volume {
        args.push("--volume".into());
        args.push(format!("{:.4}", to_linear(v).clamp(0.0, 1.0)));
    }
    if !channel.is_empty() {
        args.push("--channel-map".into());
        args.push(channel.into());
    }
    args.push(path.into());
    Some(args)
}

fn play_wait(args: Option<Vec<String>>, timeout: f64) {
    if let Some(a) = args {
        run(&a, timeout);
    }
}

fn test_output(state: &Value, rf: &str) -> R<()> {
    let (d, _) = need_node(state, rf, Some("output"))?;
    let mut chans: Vec<String> = positions(&d).into_iter().filter(|c| channel_sound(c).is_some()).collect();
    if chans.is_empty() {
        chans = vec!["FL".into(), "FR".into()];
    }
    let name = s_of(&d, "name");
    if chans.len() == 1 {
        let mut f = sound_file("freedesktop/stereo/audio-channel-mono.oga");
        if f.is_empty() {
            f = sound_any(&THEME_DEFAULT);
        }
        play_wait(play(&f, &name, None, "", "Test"), 15.0);
        return Ok(());
    }
    for c in chans.iter().take(8) {
        let f = sound_file(&format!("freedesktop/stereo/audio-channel-{}.oga", channel_sound(c).unwrap()));
        if !f.is_empty() {
            play_wait(play(&f, &name, None, c, "Test"), 15.0);
        }
    }
    Ok(())
}

fn int_arg(s: &str) -> R<i64> {
    match py_int(s) {
        Some(i) => Ok(i),
        None => fail(format!("invalid literal for int() with base 10: {}", repr(s))),
    }
}

fn record(state: &Value, rf: &str, seconds: &str) -> R<String> {
    let (d, _) = need_node(state, rf, Some("input"))?;
    if !have("pw-record") {
        return fail("pw-record is not installed");
    }
    let rec = p().recording.clone();
    remove(&rec);
    let secs = int_arg(seconds)?.clamp(1, 10);
    let props = format!("{{ application.name = {} node.name = kwick_meter }}", SELF);
    let mut child = match spawn(&sv(&["pw-record", "--target", &s_of(&d, "name"), "--rate", "48000", "--channels", "1", "-P", &props, &rec])) {
        Some(c) => c,
        None => return fail("pw-record failed"),
    };
    sleep(secs as f64);
    stop_child(&mut child, 3.0);
    if !isfile(&rec) {
        return fail("nothing was recorded");
    }
    Ok(rec)
}

fn playback(state: &Value) -> R<()> {
    let rec = p().recording.clone();
    if !isfile(&rec) {
        return fail("record something first");
    }
    let (d, _) = need_node(state, "default", Some("output"))?;
    play_wait(play(&rec, &s_of(&d, "name"), None, "", "Test"), 20.0);
    remove(&rec);
    Ok(())
}

fn level_text(peak: i32) -> String {
    let p = peak as f64 / 32768.0;
    let v = if p <= 0.0001 { 0.0 } else { ((20.0 * p.log10() + 60.0) / 60.0).clamp(0.0, 1.0) };
    format!("{:.3}\n", v)
}

fn meter(state: &Value, rf: &str, seconds: i64) -> R<()> {
    let (d, _) = need_node(state, rf, Some("input"))?;
    if !have("pw-record") {
        return fail("pw-record is not installed");
    }
    let out = p().level.clone();
    let pidfile = p().meter_pid.clone();
    let me = std::process::id() as i32;
    kill_pidfile(&pidfile, "meter");
    io(write_text(&pidfile, &format!("{}\n", me)))?;
    let parent = getppid();
    catch_signals();
    let props = format!("{{ application.name = {} node.name = kwick_meter stream.monitor = true }}", SELF);
    let mut child = io(spawn_piped(&sv(&[
        "pw-record", "--target", &s_of(&d, "name"), "--rate", "16000", "--channels", "1", "--format", "s16", "--raw", "--latency", "66ms",
        "-P", &props, "-",
    ])))?;
    use std::os::unix::io::AsRawFd;
    let fd = child.stdout.as_ref().map(|s| s.as_raw_fd()).unwrap_or(-1);
    let end = now() + seconds.clamp(1, 120) as f64;
    let mut buf = vec![0u8; 16384];
    let mut carry: Option<u8> = None;
    let mut peak: i32 = 0;
    let mut count = 0usize;
    let mut last = String::new();
    let mut checked = 0.0;
    let write_level = |t: String, last: &mut String| {
        if *last != t {
            let _ = write_text(&out, &t);
            *last = t;
        }
    };
    loop {
        if stopping() {
            break;
        }
        let t = now();
        let left = end - t;
        if left <= 0.0 {
            break;
        }
        let r = poll_in(fd, ((left * 1000.0).ceil() as i32).clamp(1, 500));
        if stopping() || getppid() != parent {
            break;
        }
        let t = now();
        if t - checked >= 0.25 {
            if own_pid(&pidfile, "meter") != me {
                break;
            }
            checked = t;
        }
        if r < 0 {
            continue;
        }
        if r == 0 {
            write_level("0\n".into(), &mut last);
            continue;
        }
        let n = read_fd(fd, &mut buf);
        if n <= 0 {
            break;
        }
        let mut data = &buf[..n as usize];
        if let Some(lo) = carry.take() {
            let s = i16::from_le_bytes([lo, data[0]]) as i32;
            peak = peak.max(s.abs());
            count += 1;
            data = &data[1..];
        }
        let mut chunks = data.chunks_exact(2);
        for c in &mut chunks {
            let s = (i16::from_le_bytes([c[0], c[1]]) as i32).abs();
            if s > peak {
                peak = s;
            }
            count += 1;
            if count >= METER_CHUNK {
                write_level(level_text(peak), &mut last);
                peak = 0;
                count = 0;
            }
        }
        if let [b] = chunks.remainder() {
            carry = Some(*b);
        }
    }
    stop_child(&mut child, 2.0);
    if own_pid(&pidfile, "meter") == me {
        remove(&pidfile);
    }
    let _ = write_text(&out, "0\n");
    reraise();
    Ok(())
}

fn conf_stamp() -> Vec<Option<(i128, u64)>> {
    use std::os::unix::fs::MetadataExt;
    [p().conf.as_str(), p().devices.as_str()]
        .iter()
        .map(|f| std::fs::metadata(f).ok().map(|m| (m.mtime() as i128 * 1_000_000_000 + m.mtime_nsec() as i128, m.size())))
        .collect()
}

fn hash_of(st: &Value) -> String {
    s_of(st, "hash")
}

fn wait(prev: &str, timeout: i64) -> R<()> {
    let mut st = current_state();
    if hash_of(&st) != prev || !b_of(&st, "available") || !have("pw-dump") {
        if !b_of(&st, "available") && hash_of(&st) == prev {
            sleep(timeout.min(10) as f64);
            st = current_state();
        }
        println_out(&pyjson::dumps(&st));
        return Ok(());
    }
    let pidfile = p().wait_pid.clone();
    let me = std::process::id() as i32;
    kill_pidfile(&pidfile, "wait");
    io(write_text(&pidfile, &format!("{}\n", me)))?;
    let parent = getppid();
    catch_signals();
    let mut child = io(spawn_piped(&sv(&["pw-dump", "-m", "-N"])))?;
    use std::os::unix::io::AsRawFd;
    let fd = child.stdout.as_ref().map(|s| s.as_raw_fd()).unwrap_or(-1);
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = vec![0u8; 1 << 16];
    let mut dirty = false;
    let end = now() + timeout as f64;
    let mut stamp = conf_stamp();
    let mut result: Option<Value> = None;
    let mut quiet = false;
    loop {
        if stopping() {
            break;
        }
        let left = end - now();
        if left <= 0.0 {
            break;
        }
        let ms = if dirty { 80 } else { (left.min(2.0) * 1000.0).ceil() as i32 };
        let r = poll_in(fd, ms.max(1));
        if stopping() {
            break;
        }
        if getppid() != parent || own_pid(&pidfile, "wait") != me {
            quiet = true;
            break;
        }
        if r < 0 {
            continue;
        }
        if r > 0 {
            let n = read_fd(fd, &mut chunk);
            if n <= 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n as usize]);
            let (count, used) = split_arrays(&buf);
            buf.drain(..used);
            if count > 0 {
                dirty = true;
            }
            continue;
        }
        if dirty {
            dirty = false;
            let s = current_state();
            if hash_of(&s) != prev {
                result = Some(s);
                break;
            }
        }
        let ns = conf_stamp();
        if ns != stamp {
            stamp = ns;
            dirty = true;
        }
    }
    stop_child(&mut child, 2.0);
    if own_pid(&pidfile, "wait") == me {
        remove(&pidfile);
    }
    reraise();
    if quiet {
        return Ok(());
    }
    let out = match result {
        Some(r) => r,
        None => current_state(),
    };
    println_out(&pyjson::dumps(&out));
    Ok(())
}

fn session() -> R<()> {
    let conf = read_conf();
    let deadline = now() + 8.0;
    let mut st: Option<Value> = None;
    while now() < deadline {
        let s = build_state(&dump(), Some(&conf), None);
        let done = b_of(&s, "available") && (!list_of(&s, "outputs").is_empty() || now() > deadline - 5.0);
        st = Some(s);
        if done {
            break;
        }
        sleep(0.25);
    }
    let rate = conf.get("rate");
    if rate != "" && rate != "0" {
        apply_rate(int_arg(&rate)?);
    }
    let text = filters_conf(&conf);
    if !text.is_empty() && !(own_pid(&p().filters_pid, &p().filters) != 0 && read_text(&p().filters) == text) {
        let _ = apply_filters(&conf);
    }
    let marker = join(&p().runtime, "kwick-sound-session");
    if exists(&marker) {
        return Ok(());
    }
    io(write_text(&marker, &format!("{}\n", now() as i64)))?;
    if conf.on("startup") {
        if let Some(s) = &st {
            if !list_of(s, "outputs").is_empty() {
                play_wait(play(&sound_any(&STARTUP), "", Some(conf.alert_volume as f64), "", "Notification"), 15.0);
            }
        }
    }
    Ok(())
}

fn trunc(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn status_text(st: &Value) -> String {
    if !b_of(st, "available") {
        return "PipeWire is not running.\n".into();
    }
    let mut lines = Vec::new();
    for (title, key) in [("Output", "outputs"), ("Input", "inputs")] {
        lines.push(format!("{} devices:", title));
        let list = list_of(st, key);
        if list.is_empty() {
            lines.push("  (none)".into());
        }
        for d in list {
            let extra = if b_of(d, "mute") { "muted".to_string() } else { format!("{}%", i_of(d, "volume")) };
            lines.push(format!(
                "  {} {:<4} {:<32} {:<10} {}",
                if b_of(d, "default") { "*" } else { " " },
                i_of(d, "id"),
                trunc(&s_of(d, "label"), 32),
                s_of(d, "type"),
                extra
            ));
        }
    }
    let apps = list_of(st, "apps");
    if !apps.is_empty() {
        lines.push("Apps playing:".into());
        for s in apps {
            let t = s_of(s, "target");
            lines.push(format!(
                "    {:<4} {:<24} {}{}",
                i_of(s, "id"),
                trunc(&s_of(s, "app"), 24),
                if b_of(s, "mute") { "muted".to_string() } else { format!("{}%", i_of(s, "volume")) },
                if t.is_empty() { String::new() } else { format!(" -> {}", t) }
            ));
        }
    }
    let rec = list_of(st, "recording");
    if !rec.is_empty() {
        lines.push("Apps recording:".into());
        for s in rec {
            lines.push(format!("    {:<4} {}", i_of(s, "id"), s_of(s, "app")));
        }
    }
    let se = get(st, "settings");
    lines.push(format!(
        "Alert sound: {} at {}%; UI sounds {}; volume feedback {}; startup sound {}",
        s_of(se, "alert"),
        i_of(se, "alert_volume"),
        onoff(b_of(se, "ui_sounds")),
        onoff(b_of(se, "feedback")),
        onoff(b_of(se, "startup"))
    ));
    let rate = i_of(se, "rate");
    lines.push(format!(
        "Mono {}; noise suppression {}; volume above 100% {}; lower other sounds during calls {}; sample rate {}",
        onoff(b_of(se, "mono")),
        onoff(b_of(se, "noise")),
        onoff(b_of(se, "boost")),
        onoff(b_of(se, "ducking")),
        if rate == 0 { "automatic".to_string() } else { format!("{} Hz", rate) }
    ));
    lines.join("\n") + "\n"
}

fn get_value(st: &Value, key: &str) -> R<Value> {
    let key = key.replace('-', "_");
    let out = find_node(st, "default", Some("output")).map(|x| x.0);
    let inp = find_node(st, "default", Some("input")).map(|x| x.0);
    let field = |d: &Option<Value>, k: &str| d.as_ref().map(|d| get(d, k).clone()).unwrap_or(Value::Null);
    Ok(match key.as_str() {
        "output" => out.as_ref().map(|d| get(d, "label").clone()).unwrap_or(json!("")),
        "input" => inp.as_ref().map(|d| get(d, "label").clone()).unwrap_or(json!("")),
        "volume" => field(&out, "volume"),
        "mute" => field(&out, "mute"),
        "balance" => field(&out, "balance"),
        "input_volume" => field(&inp, "volume"),
        "input_mute" => field(&inp, "mute"),
        k => match get(st, "settings").get(k) {
            Some(v) => v.clone(),
            None => return fail(format!("unknown setting {}", repr(k))),
        },
    })
}

fn main_cmd(argv: Vec<String>) -> R<i32> {
    let js = argv.iter().any(|a| a == "--json");
    let args: Vec<String> = argv.into_iter().filter(|a| a != "--json").collect();
    let cmd = args.first().cloned().unwrap_or_else(|| "status".into());
    let mut rest: Vec<String> = args.iter().skip(1).cloned().collect();
    let arg = |rest: &Vec<String>, i: usize, what: &str| -> R<String> {
        match rest.get(i) {
            Some(v) => Ok(v.clone()),
            None => fail(format!("missing {}\n{}", what, USAGE)),
        }
    };
    match cmd.as_str() {
        "-h" | "--help" | "help" => {
            println_out(USAGE);
            return Ok(0);
        }
        "status" | "show" | "json" => {
            let st = current_state();
            if js || cmd == "json" {
                emit(&(pyjson::dumps(&st) + "\n"));
            } else {
                emit(&status_text(&st));
            }
            return Ok(if b_of(&st, "available") { 0 } else { 1 });
        }
        "devices" => {
            let st = current_state();
            if js {
                let mut m = Map::new();
                m.insert("outputs".into(), get(&st, "outputs").clone());
                m.insert("inputs".into(), get(&st, "inputs").clone());
                println_out(&pyjson::dumps(&Value::Object(m)));
            } else {
                let mut s = String::new();
                for (kind, key) in [("output", "outputs"), ("input", "inputs")] {
                    for d in list_of(&st, key) {
                        s.push_str(&format!(
                            "{}\t{}\t{}\t{}\n",
                            kind,
                            s_of(d, "name"),
                            s_of(d, "label"),
                            if b_of(d, "default") { "default" } else { "" }
                        ));
                    }
                }
                emit(&s);
            }
            return Ok(0);
        }
        "alerts" => {
            let mut s = String::new();
            for a in alert_catalog() {
                s.push_str(&format!("{}\t{}\n", a.id, a.label));
            }
            emit(&s);
            return Ok(0);
        }
        "wait" => {
            let mut timeout = 300;
            if let Some(i) = rest.iter().position(|a| a == "--timeout") {
                let v = match rest.get(i + 1) {
                    Some(v) => int_arg(v)?,
                    None => return fail("list index out of range"),
                };
                timeout = v.clamp(1, 3600);
                rest.drain(i..i + 2);
            }
            wait(rest.first().map(|s| s.as_str()).unwrap_or(""), timeout)?;
            return Ok(0);
        }
        "stop-wait" => {
            kill_pidfile(&p().wait_pid, "wait");
            kill_pidfile(&p().meter_pid, "meter");
            return Ok(0);
        }
        "stop-meter" => {
            kill_pidfile(&p().meter_pid, "meter");
            return Ok(0);
        }
        "session" => {
            session()?;
            return Ok(0);
        }
        "restart" => {
            restart_audio();
            return Ok(0);
        }
        "get" => {
            let v = get_value(&current_state(), &arg(&rest, 0, "key")?)?;
            if js {
                println_out(&pyjson::dumps(&v));
            } else {
                println_out(&match &v {
                    Value::Bool(true) => "on".to_string(),
                    Value::Bool(false) => "off".to_string(),
                    Value::Null => String::new(),
                    other => pyjson::text(other),
                });
            }
            return Ok(0);
        }
        "play-alert" => {
            let conf = read_conf();
            let mut f = alert_file(rest.first().map(|s| s.as_str()).unwrap_or(&conf.get("alert")));
            if f.is_empty() {
                f = sound_any(&THEME_DEFAULT);
            }
            play_wait(play(&f, "", Some(conf.alert_volume as f64), "", "Notification"), 15.0);
            return Ok(0);
        }
        "feedback" => {
            let st = current_state();
            let d = find_node(&st, rest.first().map(|s| s.as_str()).unwrap_or("default"), Some("output"));
            let name = d.map(|x| s_of(&x.0, "name")).unwrap_or_default();
            play_wait(play(&sound_any(&FEEDBACK), &name, None, "", "Notification"), 15.0);
            return Ok(0);
        }
        "restart-wireplumber" => {
            restart_wireplumber();
            return Ok(0);
        }
        "unhide" => {
            let name = arg(&rest, 0, "device name")?;
            let _l = Locked::new();
            unhide(&name)?;
            return Ok(0);
        }
        "playback" => {
            playback(&current_state())?;
            return Ok(0);
        }
        _ => {}
    }
    let objs = dump();
    if objs.is_none() && cmd != "set" {
        return fail("PipeWire is not running");
    }
    let st = build_state(&objs, None, None);
    match cmd.as_str() {
        "set" => {
            let key = arg(&rest, 0, "key")?.replace('-', "_");
            let val = arg(&rest, 1, "value")?;
            match key.as_str() {
                "output" | "input" => println_out(&s_of(&set_default(&st, &val, Some(&key))?, "label")),
                "volume" => println_out(&set_volume(&st, "default", &val, Some("output"), Some(&objs))?.to_string()),
                "input_volume" => println_out(&set_volume(&st, "default", &val, Some("input"), Some(&objs))?.to_string()),
                "mute" => println_out(onoff(set_mute(&st, "default", &val, Some("output"))?)),
                "input_mute" => println_out(onoff(set_mute(&st, "default", &val, Some("input"))?)),
                "balance" => println_out(&set_balance(&st, "default", &val, &objs)?.to_string()),
                _ => {
                    let v = {
                        let _l = Locked::new();
                        set_setting(&key, &val)?
                    };
                    println_out(&v);
                }
            }
        }
        "volume" => {
            let d = arg(&rest, 0, "device")?;
            let v = arg(&rest, 1, "percent")?;
            println_out(&set_volume(&st, &d, &v, None, Some(&objs))?.to_string());
        }
        "mute" => {
            let d = arg(&rest, 0, "device")?;
            let v = arg(&rest, 1, "on|off|toggle")?;
            println_out(onoff(set_mute(&st, &d, &v, None)?));
        }
        "balance" => {
            let d = arg(&rest, 0, "device")?;
            let v = arg(&rest, 1, "balance")?;
            println_out(&set_balance(&st, &d, &v, &objs)?.to_string());
        }
        "default" => {
            let d = arg(&rest, 0, "device")?;
            println_out(&s_of(&set_default(&st, &d, None)?, "label"));
        }
        "profile" => {
            let d = arg(&rest, 0, "device")?;
            let v = arg(&rest, 1, "profile")?;
            println_out(&py_str(&set_profile(&st, &d, &v)?));
        }
        "port" => {
            let d = arg(&rest, 0, "device")?;
            let v = arg(&rest, 1, "port")?;
            println_out(&py_str(&set_port(&st, &d, &v)?));
        }
        "app-volume" => {
            let s = arg(&rest, 0, "stream")?;
            let v = arg(&rest, 1, "percent")?;
            println_out(&stream_volume(&st, &s, &v)?.to_string());
        }
        "app-mute" => {
            let s = arg(&rest, 0, "stream")?;
            let v = arg(&rest, 1, "on|off|toggle")?;
            println_out(onoff(stream_mute(&st, &s, &v)?));
        }
        "app-move" => {
            let s = arg(&rest, 0, "stream")?;
            let d = arg(&rest, 1, "device")?;
            move_stream(&st, &s, &d)?;
        }
        "rename" => {
            let d = arg(&rest, 0, "device")?;
            let l = rest.get(1).cloned().unwrap_or_default();
            let _l = Locked::new();
            println_out(&rename(&st, &d, &l)?);
        }
        "hide" => {
            let d = arg(&rest, 0, "device")?;
            let _l = Locked::new();
            println_out(&s_of(&hide(&st, &d)?, "label"));
        }
        "test" => test_output(&st, rest.first().map(|s| s.as_str()).unwrap_or("default"))?,
        "record" => {
            let d = arg(&rest, 0, "device")?;
            let secs = rest.get(1).cloned().unwrap_or_else(|| "3".into());
            println_out(&record(&st, &d, &secs)?);
        }
        "meter" => {
            let d = arg(&rest, 0, "device")?;
            let secs = match rest.get(1) {
                Some(s) => int_arg(s)?,
                None => 30,
            };
            meter(&st, &d, secs)?;
        }
        _ => return fail(format!("unknown command {}\n{}", repr(&cmd), USAGE)),
    }
    Ok(0)
}

fn main() {
    let argv: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    match main_cmd(argv) {
        Ok(code) => std::process::exit(code),
        Err(Fail(msg)) => {
            let _ = writeln!(std::io::stderr(), "{}: {}", PROG, msg);
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ps(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn cubic_scale_matches_wpctl() {
        assert_eq!(to_percent(0.125), 50);
        assert_eq!(to_percent(1.0), 100);
        assert_eq!(to_percent(3.375), 150);
        assert_eq!(to_percent(-1.0), 0);
        for p in [0, 7, 33, 50, 99, 100, 150] {
            assert_eq!(to_percent(to_linear(p as f64)), p);
        }
    }

    #[test]
    fn balance_from_channels() {
        assert_eq!(balance_of(&[0.125, 0.125], &ps(&["FL", "FR"])), 0);
        assert_eq!(balance_of(&[0.343, 0.125], &ps(&["FL", "FR"])), -29);
        assert_eq!(balance_of(&[0.0, 1.0], &ps(&["FL", "FR"])), 100);
        assert_eq!(balance_of(&[1.0], &ps(&["MONO"])), 0);
        assert_eq!(balance_of(&[1.0, 1.0, 1.0, 1.0, 0.125, 0.125], &ps(&["FL", "FR", "FC", "LFE", "RL", "RR"])), 0);
    }

    #[test]
    fn channel_volumes_keep_balance() {
        assert_eq!(channel_volumes(50.0, 0, &ps(&["FL", "FR"])), vec![0.125, 0.125]);
        assert_eq!(channel_volumes(100.0, 50, &ps(&["FL", "FR"])), vec![0.125, 1.0]);
        let six = ps(&["FL", "FR", "FC", "LFE", "RL", "RR"]);
        let vols = channel_volumes(70.0, -40, &six);
        assert_eq!(balance_of(&vols, &six), -40);
        assert_eq!(to_percent(vols.iter().cloned().fold(f64::MIN, f64::max)), 70);
    }

    #[test]
    fn peak_level() {
        assert_eq!(level_text(0), "0.000\n");
        assert_eq!(level_text(2), "0.000\n");
        assert_eq!(level_text(32767), "1.000\n");
        assert_eq!(level_text(32768), "1.000\n");
        assert_eq!(level_text(328), "0.333\n");
    }

    #[test]
    fn rates() {
        assert_eq!(parse_rate("auto").ok(), Some(0));
        assert_eq!(parse_rate("48000").ok(), Some(48000));
        assert_eq!(parse_rate("44.1kHz").ok(), Some(44100));
        assert_eq!(parse_rate("96k").ok(), Some(96000));
        assert_eq!(parse_rate("192").ok(), Some(192000));
        for bad in ["22050", "fast", "-1", "nan", "inf"] {
            assert!(parse_rate(bad).is_err(), "{}", bad);
        }
    }

    #[test]
    fn split_arrays_finds_whole_dumps() {
        let a = b"[\n  {\n    \"id\": 1\n  }\n]\n";
        let b = b"[\n  {\n    \"id\": 2,\n    \"info\": null\n  }\n]\n";
        let mut buf = a.to_vec();
        buf.extend_from_slice(&b[..5]);
        let (n, used) = split_arrays(&buf);
        assert_eq!((n, used), (1, a.len()));
        let mut rest = buf[used..].to_vec();
        rest.extend_from_slice(&b[5..]);
        assert_eq!(split_arrays(&rest), (1, rest.len()));
        assert_eq!(split_arrays(b"[]\n"), (1, 3));
    }

    #[test]
    fn metadata_defaults() {
        let objs = vec![json!({"id": 5, "type": "PipeWire:Interface:Metadata", "props": {"metadata.name": "default"},
            "metadata": [{"subject": 0, "key": "default.audio.sink", "type": "Spa:String:JSON", "value": "{\"name\": \"x\"}"}]})];
        let g = Graph::new(&objs);
        assert_eq!(g.default_name("sink"), "x");
        assert_eq!(g.default_name("source"), "");
    }

    #[test]
    fn repr_matches_python() {
        assert_eq!(repr("abc"), "'abc'");
        assert_eq!(repr("it's"), "\"it's\"");
        assert_eq!(repr("a\nb"), "'a\\nb'");
        assert_eq!(repr("x'\""), "'x\\'\"'");
    }

    #[test]
    fn tool_errors_skip_log_lines() {
        assert_eq!(tool_error("E 12:00:01 thing\nreal problem\n", "", "wpctl"), "real problem");
        assert_eq!(tool_error("", "", "wpctl"), "wpctl failed");
    }
}
