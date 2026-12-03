use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const PAGE_A: &str = "<!doctype html><html><head><title>Agent form</title></head><body><h1>Agent test</h1><nav><a href=\"/b?from=link\">Next page</a></nav><form action=\"/b\"><label>Name <input name=\"q\"></label><button>Go</button></form><div style=\"height:4000px\"></div><p id=\"end\">The end</p></body></html>";

fn page_b(query: &str) -> String {
    format!("<!doctype html><html><head><title>Second</title></head><body><p>Arrived with {}</p></body></html>", query.replace('<', ""))
}

fn serve() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut line = String::new();
            if r.read_line(&mut line).is_err() {
                continue;
            }
            loop {
                let mut h = String::new();
                if r.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
                    break;
                }
            }
            let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
            let body = if path.starts_with("/b") { page_b(path.split_once('?').map(|x| x.1).unwrap_or("")) } else if path == "/" { PAGE_A.to_string() } else { String::new() };
            let status = if body.is_empty() { "404 Not Found" } else { "200 OK" };
            let mut s = s;
            let _ = write!(s, "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    port
}

struct Browser {
    child: Child,
    home: PathBuf,
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

struct Conn {
    r: BufReader<UnixStream>,
    id: u64,
}

impl Conn {
    fn call(&mut self, method: &str, params: Value) -> Result<Value, (i64, String)> {
        self.id += 1;
        let line = json!({"jsonrpc": "2.0", "id": self.id, "method": method, "params": params}).to_string() + "\n";
        self.r.get_mut().write_all(line.as_bytes()).unwrap();
        let mut resp = String::new();
        self.r.read_line(&mut resp).unwrap();
        let v: Value = serde_json::from_str(&resp).unwrap();
        assert_eq!(v["id"], json!(self.id));
        match v.get("error") {
            Some(e) => Err((e["code"].as_i64().unwrap(), e["message"].as_str().unwrap_or("").to_string())),
            None => Ok(v["result"].clone()),
        }
    }

    fn ok(&mut self, method: &str, params: Value) -> Value {
        match self.call(method, params.clone()) {
            Ok(v) => v,
            Err(e) => panic!("{method} {params}: {e:?}"),
        }
    }
}

fn wait_for(p: &Path, secs: u64) {
    let start = Instant::now();
    while !p.exists() {
        assert!(start.elapsed() < Duration::from_secs(secs), "{} did not appear", p.display());
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn start() -> (Browser, PathBuf) {
    let home = std::env::temp_dir().join(format!("kb-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let run = home.join("run");
    std::fs::create_dir_all(&run).unwrap();
    std::fs::create_dir_all(home.join(".config/kwick-browser")).unwrap();
    std::fs::write(home.join(".config/kwick-browser/settings.json"), r#"{"restore_session": false, "search_suggestions": false}"#).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o700)).unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_kwick-browser"))
        .arg("about:blank")
        .env("HOME", &home)
        .env("XDG_RUNTIME_DIR", &run)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS", "1")
        .env("GTK_A11Y", "none")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let b = Browser { child, home: home.clone() };
    let sock = run.join("kwick-browser/automation.sock");
    wait_for(&sock, 40);
    let db = home.join(".local/share/kwick-browser/browser.sqlite");
    wait_for(&db, 10);
    let c = rusqlite::Connection::open(&db).unwrap();
    c.busy_timeout(Duration::from_secs(5)).unwrap();
    c.execute("INSERT OR REPLACE INTO agents(agent, decision, js) VALUES('e2e', 'allow', 1)", []).unwrap();
    (b, sock)
}

fn connect(sock: &Path) -> Conn {
    let s = UnixStream::connect(sock).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(90))).unwrap();
    Conn { r: BufReader::new(s), id: 0 }
}

#[test]
fn agent_drives_a_local_page() {
    if std::env::var_os("KWICK_BROWSER_E2E").is_none() || std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        eprintln!("skipped: set KWICK_BROWSER_E2E=1 and run under a display (xvfb-run)");
        return;
    }
    let port = serve();
    let base = format!("http://127.0.0.1:{port}/");
    let (_b, sock) = start();
    let mut c = connect(&sock);
    assert_eq!(c.call("tabs.list", json!({})).unwrap_err().0, -32001);
    let h = c.ok("session.hello", json!({"agent": "e2e", "scripts": true}));
    assert_eq!(h["granted"], json!(true));
    assert_eq!(h["scripts"], json!(true));

    let t = c.ok("tabs.open", json!({"url": base}));
    assert_eq!(t["title"], json!("Agent form"));
    let tab = t["id"].as_u64().unwrap();

    let snap = c.ok("page.accessibility", json!({}));
    let outline = snap["outline"].as_str().unwrap().to_string();
    assert!(outline.contains("heading \"Agent test\" [level=1]"), "{outline}");
    assert!(outline.contains("link \"Next page\""), "{outline}");
    assert!(outline.contains("textbox \"Name\""), "{outline}");
    assert!(outline.contains("- navigation\n"), "{outline}");
    let line = outline.lines().find(|l| l.contains("link \"Next page\"")).unwrap().to_string();
    let link_ref: String = line.split("ref=").nth(1).unwrap().chars().take_while(|c| c.is_ascii_alphanumeric()).collect();

    let typed = c.ok("page.type", json!({"selector": "input[name=q]", "text": "hello agent", "submit": true}));
    assert_eq!(typed["navigated"], json!(true), "{typed}");
    assert!(typed["url"].as_str().unwrap().contains("/b?q=hello+agent"), "{typed}");
    let text = c.ok("page.text", json!({}));
    assert!(text["text"].as_str().unwrap().contains("Arrived with q=hello+agent"), "{text}");

    let back = c.ok("page.back", json!({}));
    assert_eq!(back["url"], json!(base));
    c.ok("page.accessibility", json!({}));
    let clicked = c.ok("page.click", json!({"ref": link_ref}));
    assert_eq!(clicked["navigated"], json!(true), "{clicked}");
    assert!(clicked["url"].as_str().unwrap().ends_with("/b?from=link"));
    c.ok("page.back", json!({}));

    let scrolled = c.ok("page.scroll", json!({"to": "bottom"}));
    assert!(scrolled["y"].as_f64().unwrap() > 1000.0, "{scrolled}");
    let found = c.ok("page.wait", json!({"selector": "#end", "timeout_ms": 5000}));
    assert_eq!(found["found"], json!(true));

    let shot = c.ok("page.screenshot", json!({"max_width": 400}));
    assert_eq!(shot["width"], json!(400));
    let png = shot["png"].as_str().unwrap();
    assert!(png.starts_with("iVBORw0KGgo"), "not a PNG");

    let ev = c.ok("page.eval", json!({"script": "return {title: document.title, n: document.links.length}"}));
    assert_eq!(ev["value"], json!({"title": "Agent form", "n": 1}));

    assert_eq!(c.call("page.navigate", json!({"url": "file:///etc/passwd"})).unwrap_err().0, -32007);
    assert_eq!(c.call("page.click", json!({"selector": "#missing"})).unwrap_err().0, -32005);
    assert_eq!(c.call("tabs.close", json!({"tab": 999999})).unwrap_err().0, -32004);

    let tabs = c.ok("tabs.list", json!({}));
    assert!(tabs["tabs"].as_array().unwrap().iter().any(|t| t["id"].as_u64() == Some(tab) && t["active"] == json!(true)));
    c.ok("tabs.close", json!({"tab": tab}));
    let mut raw = String::new();
    let mut other = connect(&sock);
    other.r.get_mut().write_all(b"not json\n").unwrap();
    other.r.read_line(&mut raw).unwrap();
    assert!(raw.contains("-32700"), "{raw}");
}
