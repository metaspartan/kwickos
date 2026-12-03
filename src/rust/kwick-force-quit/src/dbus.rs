use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

pub enum Arg<'a> {
    Str(&'a str),
}

pub struct Msg {
    pub kind: u8,
    pub flags: u8,
    pub serial: u32,
    pub reply_serial: u32,
    pub path: String,
    pub interface: String,
    pub member: String,
    pub sender: String,
    pub signature: String,
    pub body: Vec<u8>,
    pub big: bool,
}

pub struct Conn {
    sock: BufReader<UnixStream>,
    serial: u32,
    pub unique: String,
    pub results: Vec<String>,
    pub path: &'static str,
    pub iface: &'static str,
    pub method: &'static str,
}

fn unescape(v: &str) -> Vec<u8> {
    let b = v.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let h = (b[i + 1] as char).to_digit(16);
            let l = (b[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (h, l) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    out
}

fn connect_addr(addr: &str) -> io::Result<UnixStream> {
    let mut last = io::Error::new(io::ErrorKind::NotFound, "no usable D-Bus address");
    for entry in addr.split(';') {
        let Some((transport, params)) = entry.split_once(':') else { continue };
        if transport != "unix" {
            continue;
        }
        for kv in params.split(',') {
            let Some((k, v)) = kv.split_once('=') else { continue };
            let v = unescape(v);
            let r = match k {
                "path" => UnixStream::connect(std::ffi::OsStr::new(&String::from_utf8_lossy(&v).into_owned())),
                "abstract" => {
                    use std::os::linux::net::SocketAddrExt;
                    std::os::unix::net::SocketAddr::from_abstract_name(&v).and_then(|a| UnixStream::connect_addr(&a))
                }
                _ => continue,
            };
            match r {
                Ok(s) => return Ok(s),
                Err(e) => last = e,
            }
        }
    }
    Err(last)
}

fn pad(buf: &mut Vec<u8>, n: usize) {
    while buf.len() % n != 0 {
        buf.push(0);
    }
}

fn put_u32(buf: &mut Vec<u8>, v: u32) {
    pad(buf, 4);
    buf.extend_from_slice(&v.to_le_bytes());
}

fn put_str(buf: &mut Vec<u8>, s: &str) {
    put_u32(buf, s.len() as u32);
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
}

fn put_sig(buf: &mut Vec<u8>, s: &str) {
    buf.push(s.len() as u8);
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
}

fn field(buf: &mut Vec<u8>, code: u8, sig: &str, val: &str) {
    pad(buf, 8);
    buf.push(code);
    put_sig(buf, sig);
    match sig {
        "g" => put_sig(buf, val),
        "u" => put_u32(buf, val.parse().unwrap_or(0)),
        _ => put_str(buf, val),
    }
}

struct Rd<'a> {
    b: &'a [u8],
    p: usize,
    big: bool,
}

impl<'a> Rd<'a> {
    fn align(&mut self, n: usize) {
        self.p = (self.p + n - 1) / n * n;
    }
    fn u8(&mut self) -> Option<u8> {
        let v = *self.b.get(self.p)?;
        self.p += 1;
        Some(v)
    }
    fn u32(&mut self) -> Option<u32> {
        self.align(4);
        let s: [u8; 4] = self.b.get(self.p..self.p + 4)?.try_into().ok()?;
        self.p += 4;
        Some(if self.big { u32::from_be_bytes(s) } else { u32::from_le_bytes(s) })
    }
    fn str(&mut self) -> Option<String> {
        let n = self.u32()? as usize;
        let s = self.b.get(self.p..self.p + n)?;
        self.p += n + 1;
        Some(String::from_utf8_lossy(s).into_owned())
    }
    fn sig(&mut self) -> Option<String> {
        let n = self.u8()? as usize;
        let s = self.b.get(self.p..self.p + n)?;
        self.p += n + 1;
        Some(String::from_utf8_lossy(s).into_owned())
    }
}

impl Msg {
    pub fn first_str(&self) -> Option<String> {
        if !self.signature.starts_with('s') {
            return None;
        }
        Rd { b: &self.body, p: 0, big: self.big }.str()
    }
    pub fn first_i32(&self) -> Option<i32> {
        if !self.signature.starts_with('i') {
            return None;
        }
        Rd { b: &self.body, p: 0, big: self.big }.u32().map(|v| v as i32)
    }
}

impl Conn {
    pub fn session(path: &'static str, iface: &'static str, method: &'static str, timeout: Duration) -> io::Result<Conn> {
        let addr = match std::env::var("DBUS_SESSION_BUS_ADDRESS") {
            Ok(a) if !a.is_empty() => a,
            _ => {
                let rt = std::env::var("XDG_RUNTIME_DIR").unwrap_or_default();
                if rt.is_empty() {
                    return Err(io::Error::new(io::ErrorKind::NotFound, "no session bus"));
                }
                format!("unix:path={}/bus", rt)
            }
        };
        let s = connect_addr(&addr)?;
        s.set_read_timeout(Some(timeout))?;
        s.set_write_timeout(Some(timeout))?;
        let mut sock = BufReader::new(s);
        let uid = unsafe { libc::getuid() }.to_string();
        let hex: String = uid.bytes().map(|b| format!("{:02x}", b)).collect();
        sock.get_mut().write_all(format!("\0AUTH EXTERNAL {}\r\n", hex).as_bytes())?;
        let mut line = String::new();
        sock.read_line(&mut line)?;
        if !line.starts_with("OK ") {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "D-Bus authentication failed"));
        }
        sock.get_mut().write_all(b"BEGIN\r\n")?;
        let mut c = Conn { sock, serial: 0, unique: String::new(), results: Vec::new(), path, iface, method };
        let deadline = Instant::now() + timeout;
        let r = c.call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "Hello", "", &[], deadline)?;
        c.unique = r.first_str().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "bad Hello reply"))?;
        Ok(c)
    }

    fn send(&mut self, kind: u8, flags: u8, fields: &[(u8, &str, String)], sig: &str, args: &[Arg]) -> io::Result<u32> {
        self.serial += 1;
        let mut body = Vec::new();
        for a in args {
            match a {
                Arg::Str(s) => put_str(&mut body, s),
            }
        }
        let mut f = Vec::new();
        for (code, s, v) in fields {
            field(&mut f, *code, s, v);
        }
        if !sig.is_empty() {
            field(&mut f, 8, "g", sig);
        }
        let mut m = vec![b'l', kind, flags, 1];
        m.extend_from_slice(&(body.len() as u32).to_le_bytes());
        m.extend_from_slice(&self.serial.to_le_bytes());
        m.extend_from_slice(&(f.len() as u32).to_le_bytes());
        m.extend_from_slice(&f);
        pad(&mut m, 8);
        m.extend_from_slice(&body);
        self.sock.get_mut().write_all(&m)?;
        Ok(self.serial)
    }

    fn read_msg(&mut self, deadline: Instant) -> io::Result<Msg> {
        let now = Instant::now();
        if now >= deadline {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "timed out"));
        }
        self.sock.get_mut().set_read_timeout(Some(deadline - now))?;
        let mut head = [0u8; 16];
        self.sock.read_exact(&mut head)?;
        let big = head[0] == b'B';
        let rd = |b: [u8; 4]| if big { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) };
        let body_len = rd(head[4..8].try_into().unwrap()) as usize;
        let serial = rd(head[8..12].try_into().unwrap());
        let flen = rd(head[12..16].try_into().unwrap()) as usize;
        if body_len > 1 << 26 || flen > 1 << 26 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "message too large"));
        }
        let hlen = (16 + flen + 7) / 8 * 8;
        let mut rest = vec![0u8; hlen - 16 + body_len];
        self.sock.read_exact(&mut rest)?;
        let mut all = head.to_vec();
        all.extend_from_slice(&rest);
        let mut m = Msg {
            kind: head[1],
            flags: head[2],
            serial,
            reply_serial: 0,
            path: String::new(),
            interface: String::new(),
            member: String::new(),
            sender: String::new(),
            signature: String::new(),
            body: all[hlen..].to_vec(),
            big,
        };
        let mut r = Rd { b: &all[..16 + flen], p: 16, big };
        while r.p < 16 + flen {
            r.align(8);
            if r.p >= 16 + flen {
                break;
            }
            let bad = || io::Error::new(io::ErrorKind::InvalidData, "bad header");
            let code = r.u8().ok_or_else(bad)?;
            let sig = r.sig().ok_or_else(bad)?;
            match sig.as_str() {
                "s" | "o" => {
                    let v = r.str().ok_or_else(bad)?;
                    match code {
                        1 => m.path = v,
                        2 => m.interface = v,
                        3 => m.member = v,
                        7 => m.sender = v,
                        _ => {}
                    }
                }
                "g" => {
                    let v = r.sig().ok_or_else(bad)?;
                    if code == 8 {
                        m.signature = v;
                    }
                }
                "u" => {
                    let v = r.u32().ok_or_else(bad)?;
                    if code == 5 {
                        m.reply_serial = v;
                    }
                }
                _ => return Err(bad()),
            }
        }
        Ok(m)
    }

    fn handle_call(&mut self, m: &Msg) -> io::Result<()> {
        let ours = m.path == self.path && (m.interface.is_empty() || m.interface == self.iface) && m.member == self.method && m.signature == "s";
        if ours {
            if let Some(s) = m.first_str() {
                self.results.push(s);
            }
        }
        if m.flags & 1 != 0 {
            return Ok(());
        }
        let mut fields = vec![(5u8, "u", m.serial.to_string())];
        if !m.sender.is_empty() {
            fields.push((6, "s", m.sender.clone()));
        }
        if ours {
            self.send(2, 1, &fields, "", &[])?;
        } else {
            fields.push((4, "s", "org.freedesktop.DBus.Error.UnknownMethod".to_string()));
            self.send(3, 1, &fields, "s", &[Arg::Str("No such method")])?;
        }
        Ok(())
    }

    pub fn call(&mut self, dest: &str, path: &str, iface: &str, member: &str, sig: &str, args: &[Arg], deadline: Instant) -> io::Result<Msg> {
        let fields = vec![(1u8, "o", path.to_string()), (2, "s", iface.to_string()), (3, "s", member.to_string()), (6, "s", dest.to_string())];
        let serial = self.send(1, 0, &fields, sig, args)?;
        loop {
            let m = self.read_msg(deadline)?;
            match m.kind {
                1 => self.handle_call(&m)?,
                2 if m.reply_serial == serial => return Ok(m),
                3 if m.reply_serial == serial => return Err(io::Error::new(io::ErrorKind::Other, "D-Bus error reply")),
                _ => {}
            }
        }
    }

    pub fn wait_result(&mut self, deadline: Instant) {
        while self.results.is_empty() {
            match self.read_msg(deadline) {
                Ok(m) if m.kind == 1 => {
                    if self.handle_call(&m).is_err() {
                        return;
                    }
                }
                Ok(_) => {}
                Err(_) => return,
            }
        }
    }
}
