use super::*;
use apps::Entry;
use std::os::unix::fs::symlink;
use std::path::Path;

struct Fx {
    tmp: String,
    proc_: String,
    sys: String,
    media: String,
    movie: String,
    notes: String,
    mounts: Vec<(String, String)>,
}

fn write(p: &str, data: &str) -> String {
    std::fs::write(p, data).unwrap();
    p.to_string()
}

fn stat_line(pid: i64, comm: &str, ppid: i64, state: &str, start: i64) -> String {
    let mut f = vec![state.to_string(), ppid.to_string()];
    f.extend(std::iter::repeat("0".to_string()).take(17));
    f.push(start.to_string());
    f.extend(std::iter::repeat("0".to_string()).take(10));
    format!("{} ({}) {}\n", pid, comm, f.join(" "))
}

#[derive(Default)]
struct Add<'a> {
    uid: Option<i64>,
    fds: Vec<String>,
    cwd: Option<&'a str>,
    exe: Option<&'a str>,
    maps: Vec<String>,
    ppid: Option<i64>,
    start: Option<i64>,
    state: Option<&'a str>,
    hide_fd: bool,
}

impl Fx {
    fn new() -> Fx {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let base = std::env::temp_dir().join(format!("kwick-whats-using-test-{}-{}", std::process::id(), n));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let tmp = std::fs::canonicalize(&base).unwrap().to_string_lossy().into_owned();
        let proc_ = format!("{}/proc", tmp);
        let media = format!("{}/media/USB Stick", tmp);
        std::fs::create_dir_all(format!("{}/Movies", media)).unwrap();
        std::fs::create_dir_all(&proc_).unwrap();
        let movie = write(&format!("{}/Movies/movie.mkv", media), "x");
        let notes = write(&format!("{}/notes.txt", tmp), "x");
        let mut f = Fx { sys: format!("{}/sys", tmp), tmp, proc_, mounts: vec![("/".into(), "/dev/sda1".into()), (media.clone(), "/dev/sdb1".into())], media, movie, notes };
        f.write_mounts();
        f
    }

    fn write_mounts(&mut self) {
        std::fs::create_dir_all(format!("{}/self", self.proc_)).unwrap();
        let lines: Vec<String> = self
            .mounts
            .iter()
            .enumerate()
            .map(|(i, (p, s))| format!("{} 1 8:{} / {} rw,relatime shared:1 - ext4 {} rw", 20 + i, i, p.replace(' ', "\\040"), s))
            .collect();
        write(&format!("{}/self/mountinfo", self.proc_), &(lines.join("\n") + "\n"));
    }

    fn add(&self, pid: i64, comm: &str, a: Add) -> String {
        let uid = a.uid.unwrap_or(me());
        let d = format!("{}/{}", self.proc_, pid);
        std::fs::create_dir_all(&d).unwrap();
        let start = a.start.unwrap_or(1000);
        write(&format!("{}/stat", d), &stat_line(pid, comm, a.ppid.unwrap_or(1), a.state.unwrap_or("S"), start));
        write(&format!("{}/status", d), &format!("Name:\t{}\nUid:\t{}\t{}\t{}\t{}\n", comm, uid, uid, uid, uid));
        write(&format!("{}/cmdline", d), &format!("/usr/bin/{}\0", comm));
        let exe = a.exe.map(String::from).unwrap_or(format!("/usr/bin/{}", comm));
        symlink(&exe, format!("{}/exe", d)).unwrap();
        symlink(a.cwd.unwrap_or("/"), format!("{}/cwd", d)).unwrap();
        symlink("/", format!("{}/root", d)).unwrap();
        if a.hide_fd {
            symlink(format!("{}/nowhere", self.tmp), format!("{}/fd", d)).unwrap();
        } else {
            std::fs::create_dir_all(format!("{}/fd", d)).unwrap();
            for (i, t) in a.fds.iter().enumerate() {
                symlink(t, format!("{}/fd/{}", d, i)).unwrap();
            }
        }
        let mut lines: Vec<String> = a.maps.iter().map(|m| format!("7f0000000000-7f0000001000 r--p 00000000 08:11 1234                       {}", m)).collect();
        lines.push("7ffd00000000-7ffd00021000 rw-p 00000000 00:00 0                          [stack]".into());
        write(&format!("{}/maps", d), &(lines.join("\n") + "\n"));
        format!("{}:{}", pid, start)
    }

    fn target(&self, p: &str) -> Target {
        resolve_target(p, &self.proc_, &|| true)
    }

    fn scan(&self, paths: &[&str], skip: &[i64]) -> (Vec<P>, i64) {
        let t: Vec<Target> = paths.iter().map(|p| self.target(p)).collect();
        scan::scan(&t, &self.proc_, &skip.iter().copied().collect(), me())
    }

    fn namer(&self) -> Namer {
        Namer::with(&self.proc_, false, None, None)
    }
}

impl Drop for Fx {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.tmp);
    }
}

fn s(v: &str) -> String {
    v.to_string()
}

#[test]
fn open_file_cwd_and_maps() {
    let f = Fx::new();
    let movies = format!("{}/Movies", f.media);
    f.add(100, "vlc", Add { fds: vec![s("/dev/null"), s("socket:[123]"), s("pipe:[9]"), f.movie.clone()], ..Default::default() });
    f.add(101, "bash", Add { cwd: Some(&movies), ..Default::default() });
    f.add(102, "python3", Add { maps: vec![s("/usr/lib/libc.so.6"), f.movie.clone()], ..Default::default() });
    f.add(103, "other", Add { fds: vec![f.notes.clone()], cwd: Some(&f.tmp), ..Default::default() });
    let (found, hidden) = f.scan(&[&f.media], &[]);
    let got: Vec<(String, Vec<(String, Vec<&str>)>)> =
        found.iter().map(|p| (p.comm.clone(), p.items.iter().map(|i| (i.path.clone(), i.kinds.clone())).collect())).collect();
    assert_eq!(got, vec![(s("vlc"), vec![(f.movie.clone(), vec!["fd"])]), (s("bash"), vec![(movies.clone(), vec!["cwd"])]),
                         (s("python3"), vec![(f.movie.clone(), vec!["map"])])]);
    assert_eq!(hidden, 0);
}

#[test]
fn file_target_matches_only_that_file() {
    let f = Fx::new();
    let movies = format!("{}/Movies", f.media);
    f.add(100, "vlc", Add { fds: vec![f.movie.clone()], ..Default::default() });
    f.add(101, "bash", Add { cwd: Some(&movies), ..Default::default() });
    f.add(102, "kate", Add { fds: vec![format!("{}.part", f.movie)], ..Default::default() });
    let (found, _) = f.scan(&[&f.movie], &[]);
    assert_eq!(found.iter().map(|p| p.comm.as_str()).collect::<Vec<_>>(), vec!["vlc"]);
}

#[test]
fn prefix_is_not_a_parent() {
    let f = Fx::new();
    let sibling = format!("{} 2", f.media);
    std::fs::create_dir_all(&sibling).unwrap();
    let a = write(&format!("{}/a", sibling), "x");
    f.add(100, "cp", Add { fds: vec![a], ..Default::default() });
    assert!(f.scan(&[&f.media], &[]).0.is_empty());
}

#[test]
fn deleted_files_and_folders() {
    let f = Fx::new();
    let movies = format!("{}/Movies", f.media);
    f.add(100, "app", Add { fds: vec![format!("{} (deleted)", f.movie), movies.clone()], ..Default::default() });
    let (found, _) = f.scan(&[&f.media], &[]);
    let items: Vec<(String, Vec<&str>, bool)> = found[0].items.iter().map(|i| (i.path.clone(), i.kinds.clone(), i.deleted)).collect();
    assert_eq!(items, vec![(movies, vec!["dir"], false), (f.movie.clone(), vec!["fd"], true)]);
}

#[test]
fn running_program_from_drive() {
    let f = Fx::new();
    let exe = write(&format!("{}/tool", f.media), "x");
    f.add(100, "tool", Add { exe: Some(&exe), maps: vec![exe.clone()], ..Default::default() });
    let (found, _) = f.scan(&[&f.media], &[]);
    assert_eq!(found[0].items[0].kinds, vec!["exe", "map"]);
    let groups = build_groups(&found, &[f.target(&f.media)], me(), &mut f.namer());
    assert_eq!(groups[0].procs[0].items[0].kinds, vec!["exe"]);
    assert_eq!(groups[0].procs[0].items[0].text, "Running program");
}

#[test]
fn skips_zombies_kernel_threads_and_self() {
    let f = Fx::new();
    f.add(100, "dead", Add { fds: vec![f.movie.clone()], state: Some("Z"), ..Default::default() });
    f.add(101, "kworker/0:1", Add { fds: vec![f.movie.clone()], ppid: Some(2), ..Default::default() });
    f.add(102, "me", Add { fds: vec![f.movie.clone()], ..Default::default() });
    assert!(f.scan(&[&f.media], &[102]).0.is_empty());
}

#[test]
fn unreadable_other_users_are_counted() {
    let f = Fx::new();
    f.add(100, "rootd", Add { uid: Some(me() + 1), hide_fd: true, ..Default::default() });
    f.add(101, "mine", Add { hide_fd: true, ..Default::default() });
    assert_eq!(f.scan(&[&f.media], &[]).1, 0);
    DENY_FD.with(|c| c.set(true));
    let (found, hidden) = f.scan(&[&f.media], &[]);
    DENY_FD.with(|c| c.set(false));
    assert!(found.is_empty());
    assert_eq!(hidden, 1);
}

#[test]
fn drive_target() {
    let f = Fx::new();
    let t = f.target(&f.media);
    assert_eq!((t.kind.as_str(), t.device.as_str(), t.mount.as_str()), ("drive", "/dev/sdb1", f.media.as_str()));
    assert!(t.ejectable);
    assert_eq!(t.name, "USB Stick");
    assert_eq!(f.target(&format!("{}/Movies", f.media)).kind, "folder");
    assert_eq!(f.target(&f.movie).mount, f.media);
    assert_eq!(f.target(&f.tmp).kind, "folder");
    assert_eq!(f.target(&f.tmp).mount, "/");
    assert_eq!(resolve_target(&f.media, &f.proc_, &|| false).ejectable, false);
}

#[test]
fn missing_and_remote_targets() {
    let f = Fx::new();
    assert_eq!(f.target(&format!("{}/gone", f.tmp)).error, "This item no longer exists.");
    let r = resolve_target("smb://host/share", &f.proc_, &|| true);
    assert_eq!((r.error.as_str(), r.path.as_str(), r.name.as_str()), ("Only items on this computer can be checked.", "smb://host/share", "share"));
    assert_eq!(resolve_target("file://server/x", &f.proc_, &|| true).error, "Only items on this computer can be checked.");
    let u = resolve_target(&format!("file://{}/USB%20Stick#frag", f.tmp.replace(' ', "%20") + "/media"), &f.proc_, &|| true);
    assert_eq!((u.path.as_str(), u.kind.as_str()), (f.media.as_str(), "drive"));
    let (found, hidden) = f.scan(&[&format!("{}/gone", f.tmp)], &[]);
    assert!(found.is_empty());
    assert_eq!(hidden, 0);
    let n = format!("{}/notes.txt/x", f.tmp);
    assert_eq!(f.target(&n).error, "Not a directory.");
}

#[test]
fn mount_escapes() {
    let f = Fx::new();
    assert_eq!(mount_table(&f.proc_)[1].point, f.media);
    assert_eq!(unescape("/media/a\\040b\\011c"), "/media/a b\tc");
}

#[test]
fn labels() {
    let f = Fx::new();
    let roots = vec![(f.media.clone(), true)];
    assert_eq!(label(&f.movie, &roots), "USB Stick/Movies/movie.mkv");
    assert_eq!(label(&f.media, &roots), "USB Stick");
    assert_eq!(label(&f.notes, &[(f.notes.clone(), false)]), "notes.txt");
    assert_eq!(label("/etc/x", &[(s("/"), true)]), "/etc/x");
    assert_eq!(label("/home/a/b", &[(s("/home"), true)]), "home/a/b");
}

#[test]
fn kernel_holders_found() {
    let mut f = Fx::new();
    let inner = format!("{}/Movies", f.media);
    f.mounts.push((inner.clone(), "/dev/sdc1".into()));
    f.write_mounts();
    std::fs::create_dir_all(format!("{}/block/loop0/loop", f.sys)).unwrap();
    write(&format!("{}/block/loop0/loop/backing_file", f.sys), &format!("{}\n", f.movie));
    std::fs::create_dir_all(format!("{}/block/loop1/loop", f.sys)).unwrap();
    write(&format!("{}/block/loop1/loop/backing_file", f.sys), &format!("{}\n", f.notes));
    let got = kernel_holders(&[f.target(&f.media)], &f.proc_, &f.sys);
    let pairs: Vec<(String, String)> = got.iter().map(|k| (k["kind"].as_str().unwrap().into(), k["path"].as_str().unwrap().into())).collect();
    assert_eq!(pairs, vec![(s("mount"), inner), (s("loop"), f.movie.clone())]);
    assert_eq!(got[1]["label"], "USB Stick/Movies/movie.mkv");
    assert_eq!(got[1]["device"], "/dev/loop0");
}

#[test]
fn groups_by_app_and_resolves_parents() {
    let f = Fx::new();
    let m = me();
    f.add(50, "konsole", Add::default());
    f.add(100, "vlc", Add { fds: vec![f.movie.clone()], start: Some(5), ..Default::default() });
    f.add(101, "vlc", Add { fds: vec![f.movie.clone()], start: Some(6), ..Default::default() });
    f.add(102, "bash", Add { cwd: Some(&f.media), ppid: Some(50), ..Default::default() });
    f.add(103, "plasmashell", Add { cwd: Some(&f.media), ..Default::default() });
    f.add(104, "rsync", Add { fds: vec![f.movie.clone()], ppid: Some(1), ..Default::default() });
    f.add(105, "sshd", Add { uid: Some(m + 1), fds: vec![f.movie.clone()], ..Default::default() });
    let mut apps = Apps::empty();
    apps.insert(Entry { id: "vlc".into(), name: "VLC media player".into(), icon: Some("vlc".into()), ..Default::default() });
    apps.insert(Entry { id: "org.kde.konsole".into(), name: "Konsole".into(), icon: Some("utilities-terminal".into()), ..Default::default() });
    let mut namer = Namer::with(&f.proc_, true, Some(apps), Some(Box::new(|n: &str| format!("/icons/{}.svg", n))));
    let (found, _) = f.scan(&[&f.media], &[]);
    let groups = build_groups(&found, &[f.target(&f.media)], m, &mut namer);
    let by: HashMap<&str, &Group> = groups.iter().map(|g| (g.name.as_str(), g)).collect();
    let mut names: Vec<&str> = by.keys().copied().collect();
    names.sort();
    assert_eq!(names, vec!["Konsole", "VLC media player", "plasmashell", "rsync", "sshd"]);
    assert_eq!(by["VLC media player"].pids, vec![100, 101]);
    assert_eq!(by["VLC media player"].tokens, vec!["100:5", "101:6"]);
    assert_eq!(by["VLC media player"].icon, "/icons/vlc.svg");
    assert_eq!(by["VLC media player"].id, format!("vlc@{}", m));
    assert_eq!(by["rsync"].id, format!("cmd:rsync@{}", m));
    assert_eq!(by["Konsole"].procs[0].name, "bash");
    assert_eq!(by["Konsole"].procs[0].items[0].text, "Working folder");
    assert!(by["plasmashell"].protected);
    assert!(by["plasmashell"].tokens.is_empty());
    assert!(!by["sshd"].mine);
    assert_eq!(groups.last().unwrap().name, "sshd");
    assert_eq!(groups.iter().filter(|g| g.mine).last().unwrap().name, "plasmashell");
    let j = dumps(&groups[0].json(), Style::Compact, false);
    assert!(j.starts_with(&format!("{{\"id\":\"org.kde.konsole@{}\",\"name\":\"Konsole\",\"icon\":\"/icons/utilities-terminal.svg\",\"uid\":{},", m, m)), "{}", j);
}

#[test]
fn item_limit() {
    let f = Fx::new();
    let files: Vec<String> = (0..ITEMS + 7).map(|i| write(&format!("{}/f{:03}", f.media, i), "x")).collect();
    f.add(100, "indexer", Add { fds: files, ..Default::default() });
    let (found, _) = f.scan(&[&f.media], &[]);
    let g = &build_groups(&found, &[f.target(&f.media)], me(), &mut f.namer())[0];
    assert_eq!((g.procs[0].items.len(), g.procs[0].more), (ITEMS, 7));
}

#[test]
fn block_device_target() {
    let f = Fx::new();
    let t = Target { arg: s("/dev/sdb1"), path: s("/dev/sdb1"), name: s("sdb1"), kind: s("device"), mount: String::new(), device: s("/dev/sdb1"),
        ejectable: false, error: String::new(), roots: vec![(s("/dev/sdb1"), false), (f.media.clone(), true)] };
    f.add(100, "vlc", Add { fds: vec![f.movie.clone()], ..Default::default() });
    f.add(101, "dd", Add { fds: vec![s("/dev/sdb1")], ..Default::default() });
    let (found, _) = scan::scan(&[t], &f.proc_, &HashSet::new(), me());
    let mut c: Vec<&str> = found.iter().map(|p| p.comm.as_str()).collect();
    c.sort();
    assert_eq!(c, vec!["dd", "vlc"]);
}

#[test]
fn proc_json_round_trip() {
    let f = Fx::new();
    f.add(100, "vlc", Add { fds: vec![f.movie.clone()], ..Default::default() });
    let (found, _) = f.scan(&[&f.media], &[]);
    let j = found[0].json();
    let text = dumps(&j, Style::Compact, false);
    assert!(text.starts_with(&format!("{{\"pid\":100,\"ppid\":1,\"start\":\"1000\",\"state\":\"S\",\"uid\":{},\"comm\":\"vlc\",\"exe\":\"/usr/bin/vlc\",\"argv\":[\"/usr/bin/vlc\"],\"base\":\"vlc\",\"token\":\"100:1000\",\"kernel\":false,\"items\":[{{\"path\":", me())), "{}", text);
    let back = P::from_json(&j).unwrap();
    assert_eq!(back.items, found[0].items);
    assert!(P::from_json(&json!({"token": "5", "pid": 5})).is_none());
}

#[test]
fn friendly_eject_errors() {
    assert!(friendly("Error unmounting /dev/sdb1: GDBus.Error:org.freedesktop.UDisks2.Error.DeviceBusy: target is busy", "USB").contains("still using"));
    assert!(friendly("GDBus.Error:org.freedesktop.UDisks2.Error.NotAuthorizedCanObtain: Not authorized", "USB").contains("wasn’t allowed"));
    assert_eq!(friendly("", "USB"), "“USB” couldn’t be ejected.");
    assert_eq!(friendly("Error powering off /dev/sdb: GDBus.Error:org.x.Failed: Disk gone", "USB"), "Disk gone");
    assert_eq!(friendly("Error off /dev/sdb: x", "USB"), "Error off /dev/sdb: x");
    assert_eq!(friendly("Error ejecting /dev/sdb: GDBus.Error:org.x.Failed: Disk gone", "USB"), "Disk gone");
    assert_eq!(friendly("x\nGDBus.Error:org.x_y.Z: nope", "USB"), "nope");
}

#[test]
fn valid_procs() {
    let good = json!({"token": "5:6", "pid": 5, "ppid": 1, "uid": 0, "comm": "x", "base": "x", "start": "6", "items": [], "argv": []});
    assert!(P::from_json(&good).is_some());
    let mut bad = good.clone();
    bad["token"] = json!("5");
    assert!(P::from_json(&bad).is_none());
    let mut bad = good.clone();
    bad["pid"] = json!("5");
    assert!(P::from_json(&bad).is_none());
    assert!(P::from_json(&json!([])).is_none());
}

#[test]
fn items_text() {
    let (items, more) = items_out(&[Item { path: s("/m/a"), kinds: vec!["map", "exe", "cwd"], deleted: true }], &[(s("/m"), true)]);
    assert_eq!((items[0].text.as_str(), items[0].label.as_str(), more), ("Running program, working folder (deleted)", "m/a", 0));
}

#[test]
fn local_paths() {
    assert_eq!(local_path("file:///a%20b/c?x#y").as_deref(), Some("/a b/c"));
    assert_eq!(local_path("file://localhost/a").as_deref(), Some("/a"));
    assert_eq!(local_path("file://host/a"), None);
    assert_eq!(local_path("sftp://x/y"), None);
    assert_eq!(local_path("/a/../b//c").as_deref(), Some("/b/c"));
}

fn spawn_holder(target: &str, ignore_term: bool) -> std::process::Child {
    let script = if ignore_term { "trap '' TERM; exec 3<\"$1\"; exec sleep 60" } else { "exec 3<\"$1\"; exec sleep 60" };
    let c = Command::new("sh").args(["-c", script, "sh", target]).spawn().unwrap();
    let fd3 = format!("/proc/{}/fd/3", c.id());
    for _ in 0..200 {
        let ok = std::fs::read_link(&fd3).map(|l| l.to_string_lossy() == target).unwrap_or(false)
            && std::fs::read_to_string(format!("/proc/{}/comm", c.id())).map(|s| s.trim() == "sleep").unwrap_or(false);
        if ok {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    c
}

fn snap(path: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn session_end_and_force_end() {
    if !Path::new("/proc/self/fd").is_dir() {
        return;
    }
    let f = Fx::new();
    let held = write(&format!("{}/held.bin", f.tmp), "x");
    let state_dir = format!("{}/job", f.tmp);
    std::fs::create_dir_all(&state_dir).unwrap();
    let state = format!("{}/state.json", state_dir);
    let mut polite = spawn_holder(&held, false);
    let mut stubborn = spawn_holder(&held, true);
    let mut s = Session::new(vec![resolve_target(&held, "/proc", &|| false)], &state, "/proc", Some(Namer::with("/proc", false, None, None)));
    s.tick();
    let v = snap(&state);
    assert_eq!(v["scanned"], true);
    let mut pids: Vec<i64> = v["groups"].as_array().unwrap().iter().flat_map(|g| g["pids"].as_array().unwrap().iter().map(|p| p.as_i64().unwrap())).collect();
    pids.sort();
    let mut want = vec![polite.id() as i64, stubborn.id() as i64];
    want.sort();
    assert_eq!(pids, want);
    let tokens: Vec<String> = s.groups.iter().flat_map(|g| g.tokens.clone()).collect();
    s.handle("end", tokens);
    s.handle("end", vec![String::from("1:1")]);
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let mut stuck = String::new();
    while std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
        let _ = polite.try_wait();
        s.tick();
        let v = snap(&state);
        let e = v["ending"].as_object().unwrap();
        if e.len() == 1 && e.values().next().unwrap() == "stuck" {
            stuck = e.keys().next().unwrap().clone();
            break;
        }
    }
    assert_eq!(stuck.split(':').next().unwrap(), stubborn.id().to_string());
    assert!(polite.try_wait().unwrap().is_some());
    s.handle("kill", vec![stuck]);
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        std::thread::sleep(Duration::from_millis(50));
        let _ = stubborn.try_wait();
        s.tick();
        let v = snap(&state);
        if v["groups"].as_array().unwrap().is_empty() && v["ending"].as_object().unwrap().is_empty() {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "{}", v);
    }
    use std::os::unix::process::ExitStatusExt;
    assert_eq!(stubborn.wait().unwrap().signal(), Some(libc::SIGKILL));
    assert!(v_serial(&state) > 2);
}

fn v_serial(state: &str) -> i64 {
    snap(state)["serial"].as_i64().unwrap()
}

#[test]
fn requests_are_read_from_the_state_folder() {
    let f = Fx::new();
    let held = write(&format!("{}/held2.bin", f.tmp), "x");
    let state_dir = format!("{}/job2", f.tmp);
    std::fs::create_dir_all(&state_dir).unwrap();
    let state = format!("{}/state.json", state_dir);
    let mut p = spawn_holder(&held, false);
    let mut s = Session::new(vec![resolve_target(&held, "/proc", &|| false)], &state, "/proc", Some(Namer::with("/proc", false, None, None)));
    s.tick();
    write(&format!("{}/req-00000000000000000001-1.json", state_dir), "{\"op\": \"endall\", \"tokens\": []}");
    write(&format!("{}/req-00000000000000000000-1.json", state_dir), "not json");
    s.tick();
    assert!(std::fs::read_dir(&state_dir).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with("req-")));
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while p.try_wait().unwrap().is_none() {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(50));
    }
    s.tick();
    let v = snap(&state);
    assert!(v["groups"].as_array().unwrap().is_empty());
    let text = std::fs::read_to_string(&state).unwrap();
    assert!(text.starts_with("{\"targets\":[{\"arg\":"));
    assert!(text.contains(",\"admin\":\"off\",\"adminMessage\":\"\",\"canAdmin\":"));
}
