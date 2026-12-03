use crate::apply::{Ctx, apply_kde, do_apply, should_write};
use crate::chord::*;
use crate::core::*;
use crate::kde::{Kga, Who};
use crate::keymap::{Keymap, LAYOUTS, Overrides, SESSIONS};
use crate::paths::Paths;
use crate::{apply_cmd, apply_stamp, kde_missing};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

fn data_dir() -> String {
    format!("{}/../../../desktop/rootfs/usr/share/kwick/keys", env!("CARGO_MANIFEST_DIR"))
}

fn tmp() -> String {
    static N: AtomicUsize = AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!("kwick-keys-unit-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.to_string_lossy().into_owned()
}

fn paths(home: &str) -> Paths {
    let config = format!("{home}/config");
    let state_dir = format!("{home}/state/kwick");
    Paths {
        home: home.to_string(),
        data: data_dir(),
        app: "/nonexistent".to_string(),
        user_file: format!("{config}/kwick/keys.json"),
        state_file: format!("{state_dir}/keys-applied.json"),
        gnome_grabs: format!("{config}/kwick/keys/gnome.json"),
        hypr_file: format!("{config}/hypr/kwick-keys.conf"),
        sway_file: format!("{config}/sway/kwick-keys.conf"),
        kde_rc: format!("{config}/kglobalshortcutsrc"),
        apps: format!("{home}/data/applications"),
        runtime: home.to_string(),
        data_home: format!("{home}/data"),
        data_dirs: vec![format!("{home}/share")],
        config,
        state_dir,
    }
}

fn keymap() -> (Keymap, Paths) {
    let home = tmp();
    let p = paths(&home);
    (Keymap::load(&p).unwrap(), p)
}

fn s(c: &Chord) -> String {
    c.to_string()
}

fn strs(v: &[Chord]) -> Vec<String> {
    v.iter().map(s).collect()
}

fn each(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

fn parses(text: &str, want: &str, e: Option<&[&str]>) {
    let ev = e.map(each);
    let got = match parse(text, ev.as_deref()) {
        Ok(c) => s(&c),
        Err(e) => format!("error: {e}"),
    };
    assert_eq!(got, want, "parse {text:?}");
}

fn rejects(text: &str, words: &str, e: Option<&[&str]>) {
    let ev = e.map(each);
    match parse(text, ev.as_deref()) {
        Ok(c) => panic!("{text:?} accepted as {c}"),
        Err(err) => assert!(err.0.contains(words), "{text:?}: {}", err.0),
    }
}

#[test]
fn parsing() {
    parses("Meta+Space", "Meta+Space", None);
    parses("super+space", "Meta+Space", None);
    parses("Cmd+Option+K", "Meta+Alt+K", None);
    parses("⌘+⇧+S", "Meta+Shift+S", None);
    parses("Shift+Meta+s", "Meta+Shift+S", None);
    parses("control + alt + t", "Ctrl+Alt+T", None);
    parses("Win+Ctrl+Left", "Meta+Ctrl+Left", None);
    parses("Meta+Enter", "Meta+Return", None);
    parses("Meta+slash", "Meta+/", None);
    parses("Meta+Page Up", "Meta+PgUp", None);
    parses("Mod4+minus", "Meta+-", None);
    parses("F5", "F5", None);
    parses("Print", "Print", None);
    parses("Shift+Print", "Shift+Print", None);
    parses("ScreenSaver", "ScreenSaver", None);
    parses("Ctrl+Alt+Del", "Ctrl+Alt+Del", None);
    parses("Meta+Alt+3", "Meta+Alt+#", Some(&EACH_DIGITS));
    parses("Meta+Shift+Left", "Meta+Shift+#", Some(&EACH_ARROWS));
    parses("Meta+Ctrl+#", "Meta+Ctrl+#", Some(&EACH_DIGITS));
    rejects("", "empty", None);
    rejects("   ", "empty", None);
    rejects("A", "needs a modifier", None);
    rejects("Space", "needs a modifier", None);
    rejects("Shift+A", "Shift on its own", None);
    rejects("Shift+Space", "Shift on its own", None);
    rejects("Meta+Meta+A", "twice", None);
    rejects("Meta+A+B", "more than one key", None);
    rejects("Meta+Ctrl", "no key", None);
    rejects("Meta+", "can't end with +", None);
    rejects("Meta++A", "empty part", None);
    rejects("Meta+Banana", "unknown key", None);
    rejects("Hyper+Fn+A", "unknown key", None);
    rejects("Ctrl+Alt+F3", "text consoles", None);
    rejects("Ctrl+Alt+Backspace", "display server", None);
    rejects("Meta+Shift+/", "different character", None);
    rejects("Meta+#", "only fits numbered", None);
    rejects("Meta+X", "use # in place", Some(&EACH_DIGITS));
    rejects("Meta+5", "use # in place", Some(&EACH_ARROWS));
    let long = format!("Meta+{}", "\u{1b}x".repeat(400));
    let e = parse(&long, None).unwrap_err();
    assert_eq!(e.0.chars().count(), 300);
    assert!(!e.0.contains('\u{1b}'));
}

#[test]
fn encodings() {
    let p = |t: &str| parse(t, None).unwrap();
    assert_eq!(p("Meta+Space").qt(), 0x10000020);
    assert_eq!(p("Ctrl+Alt+T").qt(), 0x0C000054);
    assert_eq!(p("Meta+Shift+S").qt(), 0x12000053);
    assert_eq!(p("Meta+Ctrl+Right").qt(), 0x14000000 | 0x01000014);
    assert_eq!(p("Alt+F4").qt(), 0x08000000 | 0x01000033);
    assert_eq!(qt_names(&[p("Meta+Alt+Esc").qt() as i64]), vec!["Meta+Alt+Esc"]);
    assert_eq!(p("Meta+Space").hypr(), ("SUPER".to_string(), "Space".to_string()));
    assert_eq!(p("Meta+Shift+S").hypr(), ("SUPER SHIFT".to_string(), "S".to_string()));
    assert_eq!(p("Meta+/").hypr(), ("SUPER".to_string(), "slash".to_string()));
    assert_eq!(p("Print").hypr(), (String::new(), "Print".to_string()));
    assert_eq!(p("Meta+Shift+S").sway(), "Mod4+Shift+s");
    assert_eq!(p("Meta+Alt+Return").sway(), "Mod4+Mod1+Return");
    assert_eq!(p("Meta+Shift+S").gnome(), "<Super><Shift>s");
    assert_eq!(p("Ctrl+Alt+T").gnome(), "<Control><Alt>t");
    assert_eq!(s(&parse_gnome("<Primary><Alt>t").unwrap()), "Ctrl+Alt+T");
    assert_eq!(s(&parse_gnome("<Super>Page_Down").unwrap()), "Meta+PgDown");
    assert!(parse_gnome("<Fancy>x").is_none());
    assert_eq!(s(&parse_loose("Volume Up").unwrap()), "VolumeUp");
    assert!(parse_loose("Meta+Shift+Question").is_none());
    assert_eq!(caps(&p("Meta+Shift+S"), "macos", None), vec!["⇧", "⌘", "S"]);
    assert_eq!(caps(&p("Meta+Ctrl+Alt+Shift+K"), "macos", None), vec!["⌃", "⌥", "⇧", "⌘", "K"]);
    assert_eq!(caps(&p("Meta+Shift+S"), "windows", None), vec!["Win", "Shift", "S"]);
    assert_eq!(caps(&p("Meta+Return"), "linux", None), vec!["Super", "Enter"]);
    assert_eq!(caps(&p("Meta+Return"), "macos", None), vec!["⌘", "↩"]);
    let d = each(&EACH_DIGITS);
    assert_eq!(caps(&parse("Meta+Ctrl+#", Some(&d)).unwrap(), "macos", Some("1–9")), vec!["⌃", "⌘", "1–9"]);
}

#[test]
fn defaults() {
    let (km, _) = keymap();
    assert!(km.actions.len() > 30);
    assert_eq!(km.by_id.len(), km.actions.len());
    for s in SESSIONS {
        for l in LAYOUTS {
            let found = conflicts(&km, s, l, &[], None, None);
            assert!(found.is_empty(), "{s}/{l}: {found:?}");
        }
    }
    for a in &km.actions {
        assert!(SESSIONS.iter().any(|s| LAYOUTS.iter().any(|l| a.available(s, l))), "{}", a.id);
    }
    let ch = |id: &str, s: &str, l: &str| strs(&km.chords(km.find(id).unwrap(), s, l));
    assert_eq!(ch("keys", "kde", "linux"), vec!["Meta+K"]);
    assert_eq!(ch("keys", "kde", "macos"), vec!["Meta+/"]);
    assert_eq!(ch("keys", "hyprland", "macos"), vec!["Meta+K", "Meta+/"]);
    assert_eq!(ch("spotlight", "kde", "windows"), vec!["Meta+S", "Meta+Space"]);
    assert_eq!(ch("spotlight", "gnome", "windows"), vec!["Meta+Space"]);
    let launcher = km.find("launcher").unwrap();
    assert!(!launcher.available("kde", "macos") && launcher.available("sway", "linux"));
    let snap = km.find("snaplayouts").unwrap();
    assert!(snap.available("kde", "windows") && !snap.available("kde", "macos"));
    let stop = km.find("agents.stop").unwrap();
    assert!(stop.fixed && !runnable(stop, "kde", "macos"));
    for s in SESSIONS {
        assert_eq!(ch("forcequit", s, "macos"), vec!["Meta+Alt+Esc"]);
        for l in ["windows", "linux"] {
            assert!(ch("forcequit", s, l).is_empty());
        }
        assert_eq!(ch("emoji", s, "macos"), vec!["Meta+Ctrl+Space"]);
        assert_eq!(ch("emoji", s, "windows"), vec!["Meta+."]);
    }
    let fq = km.find("forcequit").unwrap();
    assert_eq!(fq.shares(), Some("agents.stop"));
    assert_eq!(fq.command, "kwick-force-quit --hotkey");
    assert_eq!(hypr_lines(&km, "macos").iter().filter(|l| *l == "bind = SUPER ALT, Escape, exec, kwick-force-quit --hotkey").count(), 1);
    assert!(sway_conf(&km, "macos").lines().any(|l| l == "bindsym Mod4+Mod1+Escape exec kwick-force-quit --hotkey"));
    assert!(!hypr_lines(&km, "windows").iter().chain(sway_conf(&km, "linux").lines().map(str::to_string).collect::<Vec<_>>().iter()).any(|l| l.contains("Escape")));
    assert_eq!(km.find("emoji").unwrap().raw["kde"]["service"], "org.kde.plasma.emojier.desktop");
    let lock = km.find("lock").unwrap();
    assert!(!LAYOUTS.iter().any(|l| lock.available("gnome", l)));
    assert!(["kde", "hyprland", "sway"].iter().all(|s| lock.available(s, "macos")));
    assert!(!km.expanded("gnome", "macos").iter().any(|(c, _, _)| s(c) == "Meta+L"));
}

#[test]
fn override_conflicts() {
    let (mut km, _) = keymap();
    km.overrides = Overrides::from([("spotlight".to_string(), vec![parse("Meta+W", None).unwrap()])]);
    let found = conflicts(&km, "kde", "macos", &[], None, None);
    assert!(found.iter().any(|x| x["action"] == "spotlight" && x["withId"] == "overview"), "{found:?}");
    let found = conflicts(&km, "hyprland", "macos", &[], None, None);
    assert!(found.iter().any(|x| x["action"] == "spotlight" && x["withId"] == "window.close"));
    let ov = km.overrides.clone();
    let found = all_internal(&km, &ov, "spotlight", "kde", "macos");
    assert!(found.iter().any(|x| x["withId"] == "window.close" && x["where"].as_array().unwrap().contains(&json!("Hyprland"))));
    let d = each(&EACH_DIGITS);
    km.overrides = Overrides::from([
        ("workspace".to_string(), vec![parse("Meta+Alt+#", Some(&d)).unwrap()]),
        ("inputsource".to_string(), vec![parse("Meta+Alt+3", None).unwrap()]),
    ]);
    let found = conflicts(&km, "kde", "linux", &[], None, None);
    assert!(found.iter().any(|x| x["action"] == "inputsource" && x["chord"] == "Meta+Alt+3"));
}

const RC: &str = "[$Version]
update_info=kglobalaccel.upd:kde6

[kwin]
_k_friendly_name=KWin
Overview=Meta+W,Meta+W,Toggle Overview
Window Close=Alt+F4,Alt+F4,Close Window
Expose=Ctrl+F9,Ctrl+F9,Toggle Present Windows (Current desktop)
Window Quick Tile Top=none,Meta+Up,Quick Tile Window to the Top
Activate Window Demanding Attention=Meta+Ctrl+A,Meta+Ctrl+A,Activate Window Demanding Attention

[plasmashell]
_k_friendly_name=plasmashell
activate application launcher=Meta\\tAlt+F1,Meta\\tAlt+F1,Activate Application Launcher
show-on-mouse-pos=Meta+K,Meta+V,Show Clipboard Items at Mouse Position

[services][org.kde.konsole.desktop]
_launch=Ctrl+Alt+T

[services][org.kde.kcalc.desktop]
_launch=Meta+E\\tCalculator
";

fn input<'a>(kde: Option<&'a str>, gnome: Option<&'a GnomeValues>, hypr: Option<&'a Value>, sway: Option<&'a str>) -> ForeignInput<'a> {
    ForeignInput { kde_text: kde, gnome_values: gnome, hypr_binds: hypr, sway_text: sway }
}

#[test]
fn foreign_kde() {
    let (km, p) = keymap();
    let (entries, names) = read_kde_rc(Some(RC), "");
    let e = |c: &str, a: &str| entries[&(c.to_string(), a.to_string())].0.clone();
    assert_eq!(e("kwin", "Overview"), vec!["Meta+W"]);
    assert!(e("kwin", "Window Quick Tile Top").is_empty());
    assert_eq!(e("org.kde.konsole.desktop", "_launch"), vec!["Ctrl+Alt+T"]);
    assert_eq!(names["kwin"], "KWin");
    assert_eq!(split_rc_value("Meta+\\,,Meta+\\,,Comma"), vec!["Meta+,", "Meta+,", "Comma"]);
    let fr = foreign_bindings(&km, &p, "kde", "linux", &input(Some(RC), None, None, None)).unwrap();
    let found = conflicts(&km, "kde", "linux", &fr, None, None);
    let w = |x: &serde_json::Map<String, Value>| x["with"].as_str().unwrap().to_string();
    assert!(!found.iter().any(|x| w(x).starts_with("Toggle Overview") || w(x).contains("Close Window")));
    assert!(found.iter().any(|x| x["action"] == "keys" && w(x).contains("Clipboard")));
    assert!(found.iter().any(|x| x["action"] == "files" && x["target"] == json!(["kde", "org.kde.kcalc.desktop", "_launch"])));
    assert!(!found.iter().any(|x| x["chord"] == "Ctrl+F9"));
    let agent = RC.replace("_k_friendly_name=KWin\n", "_k_friendly_name=KWin\nKwickAgentsStop=Meta+Alt+Esc,Meta+Alt+Esc,Stop AI agent control (KwickOS)\n");
    assert_eq!(read_kde_rc(Some(&agent), "").0[&("kwin".to_string(), "KwickAgentsStop".to_string())].0, vec!["Meta+Alt+Esc"]);
    let fr = foreign_bindings(&km, &p, "kde", "macos", &input(Some(&agent), None, None, None)).unwrap();
    assert!(!conflicts(&km, "kde", "macos", &fr, None, None).iter().any(|x| x["chord"] == "Meta+Alt+Esc"));
}

#[test]
fn foreign_gnome_hypr_sway() {
    let (km, p) = keymap();
    let mut gv = GnomeValues::new();
    gv.insert(("org.gnome.desktop.wm.keybindings".into(), "close".into()), vec!["<Alt>F4".into()]);
    gv.insert(("org.gnome.desktop.wm.keybindings".into(), "panel-run-dialog".into()), vec!["<Super>k".into()]);
    gv.insert(("org.gnome.shell.keybindings".into(), "toggle-message-tray".into()), vec!["<Super>v".into(), "<Super>m".into()]);
    gv.insert(("custom:/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom0/".into(), "Notes".into()), vec!["<Super>e".into()]);
    let fr = foreign_bindings(&km, &p, "gnome", "linux", &input(None, Some(&gv), None, None)).unwrap();
    let found = conflicts(&km, "gnome", "linux", &fr, None, None);
    let w = |x: &serde_json::Map<String, Value>| x["with"].as_str().unwrap().to_string();
    assert!(!found.iter().any(|x| w(x).contains("close")));
    assert!(found.iter().any(|x| x["action"] == "keys" && w(x).contains("panel run dialog")));
    assert!(found.iter().any(|x| x["action"] == "clipboard"));
    assert!(found.iter().any(|x| x["action"] == "files" && w(x).contains("custom")));
    let binds = json!([
        {"modmask": 64, "key": "Space", "dispatcher": "exec", "arg": "kwick-search"},
        {"modmask": 64, "key": "W", "dispatcher": "killactive", "arg": ""},
        {"modmask": 64, "key": "N", "dispatcher": "exec", "arg": "notes"},
        {"modmask": 64, "key": "K", "dispatcher": "exec", "arg": "kitty"},
        {"modmask": 0, "key": "XF86AudioMute", "dispatcher": "exec", "arg": "wpctl"},
        {"modmask": 64, "key": "mouse:272", "dispatcher": "movewindow", "arg": "", "mouse": true}
    ]);
    let fr = foreign_bindings(&km, &p, "hyprland", "linux", &input(None, None, Some(&binds), None)).unwrap();
    let found = conflicts(&km, "hyprland", "linux", &fr, None, None);
    assert!(!found.iter().any(|x| x["chord"] == "Meta+Space" || x["chord"] == "Meta+W"));
    assert!(found.iter().any(|x| x["action"] == "keys" && x["chord"] == "Meta+K"));
    assert!(!found.iter().any(|x| x["chord"] == "Meta+N"));
    let stop = json!([{"modmask": 72, "key": "Escape", "dispatcher": "exec", "arg": "/usr/bin/kwick-agents control stop"}]);
    let fr = foreign_bindings(&km, &p, "hyprland", "macos", &input(None, None, Some(&stop), None)).unwrap();
    assert!(conflicts(&km, "hyprland", "macos", &fr, None, None).is_empty());
    let xkill = json!([{"modmask": 72, "key": "Escape", "dispatcher": "exec", "arg": "xkill"}]);
    let fr = foreign_bindings(&km, &p, "hyprland", "macos", &input(None, None, Some(&xkill), None)).unwrap();
    assert!(conflicts(&km, "hyprland", "macos", &fr, None, None).iter().any(|x| x["action"] == "forcequit"));
    let bad = json!([{"modmask": "x", "key": "K"}]);
    assert!(foreign_bindings(&km, &p, "hyprland", "macos", &input(None, None, Some(&bad), None)).is_none());
    let sway = "set $mod Mod4\nbindsym $mod+Return exec foot\nbindsym $mod+n exec notes\nbindsym --locked XF86AudioMute exec wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle\nmode \"resize\" {\n  bindsym Return mode default\n}\n";
    let fr = foreign_bindings(&km, &p, "sway", "linux", &input(None, None, None, Some(sway))).unwrap();
    let found = conflicts(&km, "sway", "linux", &fr, None, None);
    assert!(found.iter().any(|x| x["action"] == "terminal"));
    assert_eq!(found.iter().filter(|x| x["chord"] == "Return").count(), 0);
    let fr = foreign_bindings(&km, &p, "sway", "linux", &input(None, None, None, Some("bindsym --release XF86AudioPlay\n"))).unwrap();
    assert!(fr.is_empty());
}

#[test]
fn generated_configs() {
    let (km, _) = keymap();
    let conf = hypr_conf(&km, "linux");
    assert!(conf.contains("bind = SUPER, K, exec, kwick-keys show"));
    assert!(conf.contains("bind = SUPER SHIFT, 9, movetoworkspace, 9"));
    assert!(conf.contains("submap = kwick-record"));
    assert!(!conf.contains("Escape"));
    let conf = sway_conf(&km, "linux");
    assert!(conf.contains("bindsym Mod4+Left focus left"));
    assert!(conf.contains("bindsym Mod4+Shift+c reload"));
    assert_eq!(gnome_grabs(&km, "linux"), json!({"clipboard": ["<Super>v"], "capture": ["<Super><Shift>s"]}));
}

#[test]
fn write_policy() {
    let v = |x: &[&str]| x.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let mut st = json!({"written": {}});
    assert!(!should_write(&mut st, "t", &v(&["Meta+L"]), Some(&v(&["Meta+L", "ScreenSaver"])), false));
    assert!(should_write(&mut st, "t", &v(&["Meta+W"]), Some(&v(&["Meta+Tab"])), false));
    let mut st = json!({"written": {"t": ["Meta+W"]}});
    assert!(!should_write(&mut st, "t", &v(&["Meta+W"]), Some(&v(&["Meta+Tab"])), false));
    let mut st = json!({"written": {"t": ["Meta+Q"]}});
    assert!(should_write(&mut st, "t", &v(&["Meta+W"]), Some(&v(&["Meta+Q"])), false));
    assert!(should_write(&mut st, "t", &v(&["Meta+Q"]), Some(&v(&["Meta+Tab"])), true));
}

#[test]
fn saved_overrides() {
    let (mut km, p) = keymap();
    km.overrides = Overrides::from([("spotlight".to_string(), vec![parse("Meta+Alt+Space", None).unwrap()])]);
    km.save().unwrap();
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&p.user_file).unwrap()).unwrap();
    assert_eq!(saved["bindings"], json!({"spotlight": ["Meta+Alt+Space"]}));
    let km2 = Keymap::load(&p).unwrap();
    assert_eq!(strs(&km2.chords(km2.find("spotlight").unwrap(), "kde", "macos")), vec!["Meta+Alt+Space"]);
    std::fs::write(&p.user_file, r#"{"bindings": {"spotlight": ["Q"], "agents.stop": ["Meta+X"], "nope": ["Meta+X"]}}"#).unwrap();
    assert!(Keymap::load(&p).unwrap().overrides.is_empty());
}

#[derive(Default)]
struct Fake {
    ready: bool,
    keys: HashMap<(String, String), Vec<i64>>,
    log: Vec<String>,
}

impl Kga for Fake {
    fn ready(&mut self) -> bool {
        self.ready
    }
    fn get(&mut self, c: &str, a: &str) -> Option<Vec<i64>> {
        Some(self.keys.get(&(c.to_string(), a.to_string())).cloned().unwrap_or_default())
    }
    fn register(&mut self, ids: &[&str]) -> bool {
        self.log.push(format!("register {}", ids.join(",")));
        true
    }
    fn set(&mut self, ids: &[&str], keys: &[i32]) -> bool {
        self.log.push(format!("set {} {:?}", ids.join(","), keys));
        self.keys.insert((ids[0].to_string(), ids[1].to_string()), keys.iter().filter(|k| **k != 0).map(|k| *k as i64).collect());
        true
    }
    fn set_foreign(&mut self, ids: &[&str], keys: &[i32]) -> bool {
        self.log.push(format!("foreign {} {:?}", ids.join(","), keys));
        self.keys.insert((ids[0].to_string(), ids[1].to_string()), keys.iter().filter(|k| **k != 0).map(|k| *k as i64).collect());
        true
    }
    fn who(&mut self, qt: i32) -> Option<Vec<Who>> {
        Some(self.keys.iter().filter(|(_, v)| v.contains(&(qt as i64))).map(|((c, a), _)| (c.clone(), c.clone(), a.clone(), a.clone())).collect())
    }
    fn invoke(&mut self, _: &str, _: &str) -> bool {
        true
    }
    fn block(&mut self, _: bool) -> bool {
        true
    }
    fn wait(&mut self, _: f64) -> bool {
        self.ready
    }
}

#[test]
fn kde_stamp_and_missing() {
    let (km, p) = keymap();
    let mut fake = Fake::default();
    {
        let mut cx = Ctx { paths: &p, kga: &mut fake, wrote: false, bus: true };
        let probs = do_apply(&mut cx, &km, "kde", "macos", true, true, &[]);
        assert!(probs[0].contains("next login"), "{probs:?}");
    }
    let state = crate::apply::load_state(&p);
    assert!(state["written"].get("kde:kwick-keys-keys.desktop:_launch").is_none());
    assert!(kde_missing(&km, &p, "macos"));
    std::fs::create_dir_all(&p.apps).unwrap();
    std::fs::create_dir_all(&p.config).unwrap();
    let mut rc = String::new();
    let mut owned = Vec::new();
    for a in &km.actions {
        if a.fixed || !a.available("kde", "macos") || km.chords(a, "kde", "macos").is_empty() {
            continue;
        }
        let Some(t) = a.target("kde", "macos") else { continue };
        if t.get("own").is_none() {
            continue;
        }
        owned.push(a.id.clone());
        for v in a.values() {
            let name = kde_target(&t, a, v).unwrap().comp;
            std::fs::write(format!("{}/{}", p.apps, name), "").unwrap();
            rc.push_str(&format!("[services][{}]\n_launch={}\n", name, km.chords(a, "kde", "macos")[0]));
        }
    }
    assert!(owned.contains(&"keys".to_string()));
    std::fs::write(&p.kde_rc, &rc).unwrap();
    assert!(read_kde_rc(None, &p.kde_rc).0.contains_key(&("kwick-keys-keys.desktop".to_string(), "_launch".to_string())));
    assert!(!kde_missing(&km, &p, "macos"));
    let stamp = apply_stamp(&p, "kde", "macos");
    assert!(stamp.starts_with("kde macos "));
    assert_ne!(stamp, apply_stamp(&p, "kde", "windows"));
    std::fs::create_dir_all(&p.state_dir).unwrap();
    std::fs::write(p.stamp("kde"), &stamp).unwrap();
    let args: Vec<String> = ["--session", "kde", "--layout", "macos", "--if-needed", "--quiet"].iter().map(|s| s.to_string()).collect();
    let mut calls = 0;
    let rc1 = apply_cmd(&p, &args, &mut fake, &mut |_, _, _, _, _, _| {
        calls += 1;
        Vec::new()
    });
    assert_eq!((rc1, calls), (0, 0));
    std::fs::remove_file(&p.kde_rc).unwrap();
    let mut calls = 0;
    let rc2 = apply_cmd(&p, &args, &mut fake, &mut |_, _, _, _, _, _| {
        calls += 1;
        Vec::new()
    });
    assert_eq!((rc2, calls), (1, 0));
    fake.ready = true;
    let mut calls = 0;
    let rc3 = apply_cmd(&p, &args, &mut fake, &mut |_, _, _, _, _, _| {
        calls += 1;
        Vec::new()
    });
    assert_eq!((rc3, calls), (0, 1));
}

#[test]
fn kde_apply_writes_and_steals() {
    let (km, p) = keymap();
    std::fs::create_dir_all(format!("{}/applications", p.data_dirs[0])).unwrap();
    std::fs::write(format!("{}/applications/org.kde.dolphin.desktop", p.data_dirs[0]), "").unwrap();
    std::fs::create_dir_all(&p.config).unwrap();
    std::fs::write(&p.kde_rc, "[kwin]\nOverview=Meta+W,Meta+W,Toggle Overview\nWindow Close=Alt+F4,Alt+F4,Close Window\n").unwrap();
    let km = Keymap::load(&p).unwrap_or(km);
    let mut fake = Fake { ready: true, ..Default::default() };
    let meta_e = parse("Meta+E", None).unwrap().qt() as i64;
    fake.keys.insert(("org.kde.kcalc.desktop".into(), "_launch".into()), vec![meta_e]);
    let mut state = json!({"written": {}});
    let problems = {
        let mut cx = Ctx { paths: &p, kga: &mut fake, wrote: false, bus: true };
        apply_kde(&mut cx, &km, "macos", &mut state, &[])
    };
    assert!(problems.is_empty(), "{problems:?}");
    let desktop = std::fs::read_to_string(format!("{}/kwick-keys-keys.desktop", p.apps)).unwrap();
    assert!(desktop.contains("Exec=kwick-keys run keys\n"));
    assert!(desktop.contains("Name=Keyboard Shortcuts\n"));
    assert_eq!(fake.keys[&("kwick-keys-keys.desktop".to_string(), "_launch".to_string())], vec![parse("Meta+/", None).unwrap().qt() as i64]);
    assert_eq!(fake.keys[&("org.kde.dolphin.desktop".to_string(), "_launch".to_string())], vec![meta_e]);
    assert!(fake.keys[&("org.kde.kcalc.desktop".to_string(), "_launch".to_string())].is_empty());
    assert!(state["stolen"].as_array().unwrap().iter().any(|s| s["target"] == json!(["org.kde.kcalc.desktop", "_launch"]) && s["chord"] == "Meta+E"));
    assert_eq!(state["written"]["kde:kwick-keys-keys.desktop:_launch"], json!(["Meta+/"]));
    assert!(fake.log.iter().any(|l| l.starts_with("register kwick-keys-keys.desktop,_launch,Keyboard Shortcuts,Launch Keyboard Shortcuts")));
    std::fs::write(format!("{}/kwick-keys-stale.desktop", p.apps), "").unwrap();
    let mut cx = Ctx { paths: &p, kga: &mut fake, wrote: false, bus: true };
    apply_kde(&mut cx, &km, "macos", &mut state, &[]);
    assert!(!std::path::Path::new(&format!("{}/kwick-keys-stale.desktop", p.apps)).exists());
}

#[test]
fn json_like_python() {
    let v = json!({"b": [1, {"x": []}], "a": "é\u{1b}\"\\", "c": {}});
    assert_eq!(crate::py::dumps(&v, &crate::py::SPACED), "{\"b\": [1, {\"x\": []}], \"a\": \"é\\u001b\\\"\\\\\", \"c\": {}}");
    assert_eq!(crate::py::dumps(&v, &crate::py::COMPACT), "{\"b\":[1,{\"x\":[]}],\"a\":\"é\\u001b\\\"\\\\\",\"c\":{}}");
    assert_eq!(crate::py::indented(&v, 1, true, true), "{\n \"a\": \"\\u00e9\\u001b\\\"\\\\\",\n \"b\": [\n  1,\n  {\n   \"x\": []\n  }\n ],\n \"c\": {}\n}");
    assert_eq!(crate::py::dumps(&json!("😀"), &crate::py::SPACED_ASCII), "\"\\ud83d\\ude00\"");
    assert_eq!(crate::py::splitlines("a\r\nb\rc\n\nd\u{2028}e\n"), vec!["a", "b", "c", "", "d", "e"]);
    assert_eq!(gvariant_strings(Some("['<Super>a', 'it\\'s', '\\\\x']")), vec!["<Super>a", "it's", "\\\\x"]);
    assert_eq!(gvariant_list(&["it's".to_string(), "a\\b".to_string()]), "['it\\'s', 'a\\\\b']");
    assert_eq!(gvariant_list(&[]), "@as []");
}
