use kwick_nix_index as ix;
use kwick_nix_index::py;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;

fn jout(v: &Value) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{}", py::dumps(v));
    let _ = o.flush();
}

fn run(argv: Vec<String>) -> i32 {
    if argv.is_empty() {
        eprint!("usage: kwick-nix-index build [--force] [--if-stale SECONDS] [--from FILE] | path | search QUERY [--json] [--limit N] | info ATTR | profile [--manifest PATH] | updates [--manifest PATH] | tsv | element ATTR | progress\n");
        return 2;
    }
    let cmd = argv[0].as_str();
    let rest = &argv[1..];
    let flags: Vec<&str> = rest.iter().filter(|a| a.starts_with("--")).map(|s| s.as_str()).collect();
    let mut opt: HashMap<&str, String> = HashMap::new();
    let mut args: Vec<String> = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        let a = rest[i].as_str();
        if ["--if-stale", "--from", "--limit", "--manifest", "--index"].contains(&a) && i + 1 < rest.len() {
            opt.insert(a, rest[i + 1].clone());
            i += 2;
            continue;
        }
        if !a.starts_with("--") {
            args.push(a.to_string());
        }
        i += 1;
    }
    let ipath = opt.get("--index").cloned();
    let ipath_ref = ipath.as_deref();
    match cmd {
        "build" => {
            let stale = opt.get("--if-stale").filter(|s| py::is_digits(s)).and_then(|s| s.parse::<i64>().ok());
            let r = match ix::build(flags.contains(&"--force"), stale, opt.get("--from").map(|s| s.as_str())) {
                Ok(v) => v,
                Err(e) => json!({"ok": false, "error": e}),
            };
            jout(&r);
            if r.get("ok").map(py::truthy).unwrap_or(false) {
                0
            } else {
                1
            }
        }
        "path" => {
            let p = match ipath.clone().or_else(|| ix::index_path(false)) {
                Some(p) => p,
                None => return 1,
            };
            let m = ix::load_meta(&p);
            jout(&json!({
                "path": p,
                "revision": m.get("revision").cloned().unwrap_or(json!("")),
                "built": m.get("built").cloned().unwrap_or(json!(0)),
                "count": m.get("count").cloned().unwrap_or(json!(0)),
                "branch": m.get("branch").cloned().unwrap_or(json!("")),
                "system": m.get("system").cloned().unwrap_or(json!(ix::nix_system())),
            }));
            0
        }
        "search" => {
            let q = args.join(" ");
            let limit = opt.get("--limit").filter(|s| py::is_digits(s)).and_then(|s| s.parse::<usize>().ok()).unwrap_or(50);
            let res = ix::search(&q, limit, ipath_ref);
            if flags.contains(&"--json") {
                let indexed = ipath.as_deref().map(|s| !s.is_empty()).unwrap_or(false) || ix::index_path(false).is_some();
                jout(&json!({"query": q, "results": res, "indexed": indexed}));
            } else {
                let mut o = std::io::stdout().lock();
                for r in &res {
                    let _ = writeln!(o, "{} ({})  {}", py::get_str(r, "attr"), py::get_str(r, "version"), py::get_str(r, "description"));
                }
            }
            0
        }
        "info" => {
            if args.is_empty() || !ix::attr_ok(&args[0]) {
                jout(&json!({"error": "invalid attribute"}));
                return 1;
            }
            let mut found = ix::lookup(&[args[0].clone()], ipath_ref);
            match found.remove(&args[0]) {
                Some(r) => {
                    jout(&Value::Object(r));
                    0
                }
                None => {
                    jout(&json!({"error": format!("not in the index: {}", args[0])}));
                    1
                }
            }
        }
        "profile" | "updates" => {
            let mut res = ix::profile(opt.get("--manifest").map(|s| s.as_str()), ipath_ref);
            if cmd == "updates" {
                res.retain(|o| o.get("update").map(py::truthy).unwrap_or(false));
            }
            let key = if cmd == "profile" { "elements" } else { "updates" };
            jout(&json!({ key: res }));
            0
        }
        "tsv" => {
            let mut o = std::io::stdout().lock();
            for l in ix::tsv_all(ipath_ref) {
                let _ = writeln!(o, "{}", l);
            }
            0
        }
        "element" => {
            let n = ix::element_for(args.first().map(|s| s.as_str()).unwrap_or(""), opt.get("--manifest").map(|s| s.as_str()));
            if !n.is_empty() {
                let _ = writeln!(std::io::stdout(), "{}", n);
                0
            } else {
                1
            }
        }
        "progress" => {
            let stdin = std::io::stdin();
            ix::progress(stdin.lock(), std::io::stdout());
            0
        }
        _ => {
            eprint!("kwick-nix-index: unknown command {}\n", cmd);
            2
        }
    }
}

fn main() {
    let argv: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let rc = run(argv);
    let _ = std::io::stdout().flush();
    std::process::exit(rc);
}
