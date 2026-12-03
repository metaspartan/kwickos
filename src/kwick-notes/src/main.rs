mod json;
mod md;
mod store;
mod time;

use json::Json;
use std::io::{BufRead, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use store::{Notes, Res, TRASH};

const PROG: &str = "kwick-notes";

fn which(cmd: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(cmd)).find(|p| p.is_file())
}

fn run(argv: &[&str]) -> Option<String> {
    let out = Command::new(argv[0]).args(&argv[1..]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        None
    }
}

fn detach(argv: &[&str]) -> bool {
    Command::new(argv[0]).args(&argv[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn().is_ok()
}

fn appearance() -> Json {
    let cfg = store::config_dir().join("kwick");
    let rd = |n: &str, d: &str| std::fs::read_to_string(cfg.join(n)).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| d.to_string());
    let mut layout = rd("layout", "macos");
    if !["macos", "windows", "linux"].contains(&layout.as_str()) {
        layout = "macos".into();
    }
    let light = rd("appearance", "dark") == "light";
    let mut out = Json::obj().with("layout", layout.as_str()).with("appearance", if light { "light" } else { "dark" });
    if which("kwick-layout").is_some() {
        if let Some(c) = run(&["kwick-layout", "colors", "--json"]).and_then(|t| json::parse(&t).ok()) {
            if let Some(s) = c.get(if light { "light" } else { "dark" }) {
                for (k, src) in [("accent", "accent"), ("accentText", "text"), ("fill", "fill")] {
                    if let Some(v) = s.str_of(src) {
                        out.set(k, Json::from(v));
                    }
                }
            }
        }
    }
    if which("kwick-fonts").is_some() {
        if let Some(t) = run(&["kwick-fonts", "names", &layout]) {
            let lines: Vec<&str> = t.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
            if let Some(f) = lines.first() {
                out.set("font", Json::from(*f));
            }
            if let Some(m) = lines.get(1) {
                out.set("mono", Json::from(*m));
            }
        }
    }
    out
}

fn query_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn share(kind: &str, path: &str, text: &str, title: &str) -> bool {
    match kind {
        "nearby" => !path.is_empty() && which("kwick-nearby").is_some() && detach(&["kwick-nearby", "--share", path]),
        "mail" => {
            let title = if title.is_empty() { "Note" } else { title };
            if which("xdg-email").is_some() {
                let mut argv = vec!["xdg-email", "--subject", title, "--body", text];
                if !path.is_empty() {
                    argv.extend(["--attach", path]);
                }
                detach(&argv)
            } else {
                detach(&["xdg-open", &format!("mailto:?subject={}&body={}", query_encode(title), query_encode(text))])
            }
        }
        "reveal" => {
            let uri = format!("file://{}", store::percent_encode(path));
            if which("gdbus").is_some()
                && run(&["gdbus", "call", "--session", "--dest", "org.freedesktop.FileManager1", "--object-path", "/org/freedesktop/FileManager1", "--method", "org.freedesktop.FileManager1.ShowItems", &format!("['{}']", uri.replace('\'', "%27")), ""]).is_some()
            {
                return true;
            }
            let dir = Path::new(path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            detach(&["xdg-open", &dir])
        }
        "open" => detach(&["xdg-open", path]),
        _ => false,
    }
}

struct Server {
    notes: Notes,
    last_purge: f64,
}

impl Server {
    fn handle(&mut self, cmd: &str, a: &Json) -> Res {
        let s = |k: &str| a.str_of(k).unwrap_or("").to_string();
        let id = a.str_of("id").map(str::to_string);
        let id = id.as_deref();
        let n = &mut self.notes;
        match cmd {
            "ping" => Ok(Json::obj().with("ok", true).with("pid", std::process::id() as f64)),
            "init" => {
                n.ensure()?;
                if time::now() - self.last_purge > 3600.0 {
                    self.last_purge = time::now();
                    n.purge(time::now()).ok();
                }
                let mut out = n.listing();
                out.set("config", store::read_config());
                Ok(out)
            }
            "list" => Ok(n.listing()),
            "state" => Ok(Json::obj().with("stamp", n.stamp())),
            "appearance" => Ok(appearance()),
            "read" => n.read(id),
            "save" => n.save(id, &s("body"), a.get("raw").map(Json::truthy).unwrap_or(false), a.str_of("mtime")),
            "create" => n.create(&s("folder"), &s("body"), a.get("quick").map(Json::truthy).unwrap_or(false)),
            "delete" => n.delete(id),
            "discard" => n.discard(id),
            "restore" => n.restore(id),
            "move" => n.move_note(id, &s("folder")),
            "duplicate" => n.duplicate(id),
            "pin" => n.pin(id, a.get("on").map(Json::truthy).unwrap_or(false)),
            "empty-trash" => n.empty_trash(),
            "purge" => n.purge(time::now()),
            "search" => n.search(&s("q"), a.str_of("scope"), 500),
            "attach" => n.attach(id, &s("path")),
            "attached" => {
                let p = n.abs(id)?;
                let name = s("name");
                let base = Path::new(&name).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                Ok(n.attachment_ref(&p, &n.root.join(store::ATTACH).join(base)))
            }
            "folder-create" => n.folder_create(&s("name"), &s("parent")),
            "folder-rename" => n.folder_rename(&s("id"), &s("name")),
            "folder-delete" => n.folder_delete(&s("id")),
            "export" => n.export(id, &a.str_of("format").unwrap_or("md").to_string(), &s("path")),
            "temp-export" => {
                let dir = std::env::temp_dir().join(format!("kwick-notes-{}-{}", std::process::id(), (time::now() * 1000.0) as u64));
                std::fs::create_dir_all(&dir).map_err(store::io_msg)?;
                let fmt = a.str_of("format").unwrap_or("md").to_string();
                let title = md::file_name(&s("title"));
                n.export(id, &fmt, &dir.join(format!("{}.{}", title, fmt)).to_string_lossy())
            }
            "text" => {
                let p = n.abs(id)?;
                let t = std::fs::read(&p).map_err(store::io_msg)?;
                let (_, body) = store::split_front(&String::from_utf8_lossy(&t));
                Ok(Json::obj().with("markdown", body.as_str()).with("text", md::to_text(&body)))
            }
            "share" => Ok(Json::obj().with("ok", share(&s("kind"), &s("path"), &s("text"), &s("title")))),
            "config" => {
                let mut cfg = store::read_config();
                let mut new_dir = false;
                for k in ["sort", "dir", "folder", "view", "sidebar", "group"] {
                    if let Some(v) = a.get(k) {
                        if *v == Json::Null {
                            cfg.remove(k);
                        } else {
                            cfg.set(k, v.clone());
                        }
                        new_dir |= k == "dir";
                    }
                }
                store::write_config(&cfg)?;
                if new_dir {
                    self.notes.save_index();
                    self.notes = Notes::open();
                }
                Ok(cfg)
            }
            _ => Err(format!("unknown command {}", cmd)),
        }
    }

    fn serve(&mut self) {
        let stdin = std::io::stdin();
        let stdout = std::io::stdout();
        let mut out = stdout.lock();
        for line in stdin.lock().lines() {
            let line = match line {
                Ok(l) => l,
                Err(_) => break,
            };
            let req = match json::parse(&line) {
                Ok(r @ Json::Obj(_)) => r,
                _ => continue,
            };
            let rid = req.get("id").cloned().unwrap_or(Json::Null);
            let cmd = req.str_of("cmd").unwrap_or("").to_string();
            let args = match req.get("args") {
                Some(a @ Json::Obj(_)) => a.clone(),
                _ => Json::obj(),
            };
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.handle(&cmd, &args)));
            let (rc, res) = match result {
                Ok(Ok(v)) => (0.0, v),
                Ok(Err(e)) => (1.0, Json::obj().with("error", e)),
                Err(_) => (1.0, Json::obj().with("error", "Something went wrong.")),
            };
            let reply = Json::obj().with("id", rid).with("rc", rc).with("out", res);
            if writeln!(out, "{}", reply.dump()).is_err() || out.flush().is_err() {
                break;
            }
            self.notes.save_index();
        }
        self.notes.save_index();
    }
}

const USAGE: &str = "usage: kwick-notes                          open Notes
       kwick-notes --quick                  start a Quick Note
       kwick-notes --open FILE              open a note
       kwick-notes list [--json]            every note, newest first
       kwick-notes search [--json] TEXT     notes that contain every word of TEXT
       kwick-notes new [TEXT]               a note from TEXT or standard input
       kwick-notes export NOTE FILE         as Markdown (.md) or plain text (.txt)
       kwick-notes purge                    delete notes deleted more than 30 days ago
       kwick-notes dir [PATH]               where notes are kept (default ~/Notes)";

fn arr(j: Option<&Json>) -> Vec<Json> {
    match j {
        Some(Json::Arr(a)) => a.clone(),
        _ => Vec::new(),
    }
}

fn cli(args: Vec<String>) -> i32 {
    let cmd = args.first().map(String::as_str).unwrap_or("");
    let rest: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
    if matches!(cmd, "-h" | "--help" | "help") {
        println!("{}", USAGE);
        return 0;
    }
    if cmd == "serve" {
        Server { notes: Notes::open(), last_purge: 0.0 }.serve();
        return 0;
    }
    let mut n = Notes::open();
    let result: Result<i32, String> = (|| match cmd {
        "list" => {
            let data = n.listing();
            let mut notes: Vec<Json> = arr(data.get("notes")).into_iter().filter(|x| x.str_of("folder") != Some(TRASH)).collect();
            let key = |x: &Json| (x.get("pinned") != Some(&Json::Bool(true)), -(x.get("modified").and_then(Json::as_f64).unwrap_or(0.0) as i64));
            notes.sort_by_key(key);
            if rest.contains(&"--json") {
                println!("{}", Json::Arr(notes).pretty());
            } else {
                for x in notes {
                    let l = time::local(x.get("modified").and_then(Json::as_f64).unwrap_or(0.0));
                    println!("{:04}-{:02}-{:02} {:02}:{:02}  {}{}", l.year, l.month, l.day, l.hour, l.minute, if x.get("pinned") == Some(&Json::Bool(true)) { "\u{1F4CC} " } else { "" }, x.str_of("id").unwrap_or(""));
                }
            }
            Ok(0)
        }
        "search" => {
            let as_json = rest.contains(&"--json");
            let q = rest.iter().filter(|a| **a != "--json").cloned().collect::<Vec<_>>().join(" ");
            let res = arr(n.search(&q, None, 500)?.get("results"));
            if as_json {
                println!("{}", Json::Arr(res.clone()).pretty());
            } else {
                for r in &res {
                    println!("{}: {}", r.str_of("id").unwrap_or(""), r.str_of("match").unwrap_or(""));
                }
            }
            Ok(if res.is_empty() { 1 } else { 0 })
        }
        "new" => {
            let text = if rest.is_empty() {
                let mut s = String::new();
                std::io::Read::read_to_string(&mut std::io::stdin(), &mut s).map_err(store::io_msg)?;
                s
            } else {
                rest.join(" ")
            };
            let s = n.create("", &text, false)?;
            println!("{}", n.root.join(s.str_of("id").unwrap_or("")).to_string_lossy());
            Ok(0)
        }
        "export" => {
            if rest.len() != 2 {
                eprintln!("{}", USAGE);
                return Ok(2);
            }
            let p = Path::new(rest[0]);
            let id = if p.is_absolute() || p.exists() { n.rel(&store::expand(rest[0])) } else { rest[0].to_string() };
            let fmt = if rest[1].to_lowercase().ends_with(".txt") { "txt" } else { "md" };
            println!("{}", n.export(Some(&id), fmt, rest[1])?.str_of("path").unwrap_or(""));
            Ok(0)
        }
        "purge" => {
            let r = n.purge(time::now())?;
            println!("removed {}", r.get("removed").and_then(Json::as_f64).unwrap_or(0.0));
            Ok(0)
        }
        "dir" => {
            if let Some(d) = rest.first() {
                let mut cfg = store::read_config();
                cfg.set("dir", Json::from(store::expand(d).to_string_lossy().into_owned()));
                store::write_config(&cfg)?;
            }
            println!("{}", store::notes_dir().to_string_lossy());
            Ok(0)
        }
        "id" => {
            let p = rest.first().map(|r| store::expand(r)).unwrap_or_default();
            if p.starts_with(&n.root) && p.to_string_lossy().ends_with(".md") {
                println!("{}", n.rel(&p));
                Ok(0)
            } else {
                Ok(1)
            }
        }
        _ => {
            eprintln!("{}", USAGE);
            Ok(2)
        }
    })();
    n.save_index();
    match result {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{}: {}", PROG, e);
            1
        }
    }
}

fn main() {
    std::process::exit(cli(std::env::args().skip(1).collect()));
}
