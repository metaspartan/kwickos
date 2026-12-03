mod agent;
mod app;
mod blocker;
mod blocking;
mod icons;
mod import;
mod look;
mod mcp;
mod pages;
mod passwords;
mod paths;
mod prefs;
mod prefs_ui;
mod protocol;
mod store;
mod tab;
mod urlx;
mod window;

use std::process::ExitCode;

const HELP: &str = "K Browser — a fast, low-memory web browser for KwickOS

Usage:
  kwick-browser [URL...]            open URLs (in the running browser if there is one)
  kwick-browser --private [URL...]  open a private window
  kwick-browser --new-window [URL]  open a new window
  kwick-browser --mcp               serve the browser to an AI agent over MCP (stdio)
  kwick-browser --rpc METHOD [JSON] [--out FILE]
                                    call one automation method as agent $KWICK_AGENT (default \"cli\")
  kwick-browser --version

The automation socket is $XDG_RUNTIME_DIR/kwick-browser/automation.sock (JSON-RPC 2.0, one request per line).";

fn rpc(args: &[String]) -> ExitCode {
    let Some(method) = args.first() else {
        eprintln!("kwick-browser --rpc METHOD [JSON]");
        return ExitCode::from(2);
    };
    let mut params = serde_json::json!({});
    let mut out = None;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--out" {
            out = args.get(i + 1).cloned();
            i += 2;
            continue;
        }
        match serde_json::from_str::<serde_json::Value>(&args[i]) {
            Ok(v) if v.is_object() => params = v,
            _ => {
                eprintln!("kwick-browser: params must be a JSON object");
                return ExitCode::from(2);
            }
        }
        i += 1;
    }
    let agent = std::env::var("KWICK_AGENT").ok().filter(|a| !a.trim().is_empty()).unwrap_or_else(|| "cli".into());
    let mut c = mcp::Client::new(agent.clone());
    if method != "session.hello" {
        if let Err((_, e)) = c.call("session.hello", serde_json::json!({"agent": agent, "scripts": method == "page.eval"})) {
            eprintln!("kwick-browser: {e}");
            return ExitCode::from(1);
        }
    }
    match c.call(method, params) {
        Ok(mut v) => {
            if let (Some(path), Some(png)) = (out, v.get("png").and_then(|p| p.as_str()).map(str::to_string)) {
                let bytes = gtk::glib::base64_decode(&png);
                if let Err(e) = std::fs::write(&path, &bytes) {
                    eprintln!("kwick-browser: {path}: {e}");
                    return ExitCode::from(1);
                }
                v["png"] = serde_json::json!(path);
            }
            println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
            ExitCode::SUCCESS
        }
        Err((code, e)) => {
            eprintln!("kwick-browser: {e} ({code})");
            ExitCode::from(1)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--mcp") => return ExitCode::from(mcp::run() as u8),
        Some("--rpc") => return rpc(&args[1..]),
        Some("--version") | Some("-V") => {
            println!("kwick-browser {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Some("--help") | Some("-h") => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        _ => {}
    }
    let code = app::run();
    if code == gtk::glib::ExitCode::SUCCESS {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
