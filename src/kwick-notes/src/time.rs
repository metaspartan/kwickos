use std::os::raw::{c_int, c_long};
use std::time::{SystemTime, UNIX_EPOCH};

#[repr(C)]
#[derive(Default)]
struct Tm {
    sec: c_int,
    min: c_int,
    hour: c_int,
    mday: c_int,
    mon: c_int,
    year: c_int,
    wday: c_int,
    yday: c_int,
    isdst: c_int,
    gmtoff: c_long,
    zone: usize,
}

extern "C" {
    fn localtime_r(t: *const i64, tm: *mut Tm) -> *mut Tm;
    fn tzset();
}

pub struct Local {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub offset: i64,
}

pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

pub fn local(ts: f64) -> Local {
    let t = ts.floor() as i64;
    let mut tm = Tm::default();
    let ok = unsafe {
        tzset();
        !localtime_r(&t, &mut tm).is_null()
    };
    if !ok {
        return from_utc(t, 0);
    }
    Local {
        year: tm.year as i64 + 1900,
        month: tm.mon as u32 + 1,
        day: tm.mday as u32,
        hour: tm.hour as u32,
        minute: tm.min as u32,
        second: tm.sec as u32,
        offset: tm.gmtoff as i64,
    }
}

fn from_utc(t: i64, offset: i64) -> Local {
    let s = t + offset;
    let days = s.div_euclid(86400);
    let rem = s.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    Local { year: y, month: m, day: d, hour: (rem / 3600) as u32, minute: (rem % 3600 / 60) as u32, second: (rem % 60) as u32, offset }
}

pub fn iso(ts: f64) -> String {
    let l = local(ts);
    let sign = if l.offset < 0 { '-' } else { '+' };
    let off = l.offset.abs();
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{}{:02}:{:02}", l.year, l.month, l.day, l.hour, l.minute, l.second, sign, off / 3600, off % 3600 / 60)
}

pub fn now_iso() -> String {
    iso(now())
}

pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = m as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn num(s: &str) -> Option<i64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

pub fn parse(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.len() < 10 {
        return None;
    }
    let b = s.as_bytes();
    if b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let y = num(&s[0..4])?;
    let mo = num(&s[5..7])? as u32;
    let d = num(&s[8..10])? as u32;
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    let mut rest = &s[10..];
    let (mut h, mut mi, mut sec, mut frac) = (0i64, 0i64, 0i64, 0.0f64);
    if rest.starts_with('T') || rest.starts_with('t') || rest.starts_with(' ') {
        rest = &rest[1..];
        if rest.len() < 5 || rest.as_bytes()[2] != b':' {
            return None;
        }
        h = num(&rest[0..2])?;
        mi = num(&rest[3..5])?;
        rest = &rest[5..];
        if rest.starts_with(':') && rest.len() >= 3 {
            sec = num(&rest[1..3])?;
            rest = &rest[3..];
            if rest.starts_with('.') || rest.starts_with(',') {
                let end = rest[1..].find(|c: char| !c.is_ascii_digit()).map(|i| i + 1).unwrap_or(rest.len());
                frac = format!("0.{}", &rest[1..end]).parse().unwrap_or(0.0);
                rest = &rest[end..];
            }
        }
    }
    let base = days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 + sec;
    let offset = if rest.is_empty() {
        let guess = local(base as f64).offset;
        local((base - guess) as f64).offset
    } else if rest == "Z" || rest == "z" {
        0
    } else {
        let sign = match rest.as_bytes()[0] {
            b'+' => 1,
            b'-' => -1,
            _ => return None,
        };
        let digits: String = rest[1..].chars().filter(|c| *c != ':').collect();
        if digits.len() != 4 && digits.len() != 2 {
            return None;
        }
        let oh = num(&digits[0..2])?;
        let om = if digits.len() == 4 { num(&digits[2..4])? } else { 0 };
        sign * (oh * 3600 + om * 60)
    };
    Some((base - offset) as f64 + frac)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_offsets() {
        assert_eq!(parse("1970-01-01T00:00:00Z"), Some(0.0));
        assert_eq!(parse("2026-01-02T03:04:05+00:00"), Some(1767323045.0));
        assert_eq!(parse("2026-01-02T05:04:05+02:00"), Some(1767323045.0));
        assert_eq!(parse("2026-01-02T03:04:05.5Z"), Some(1767323045.5));
        assert_eq!(parse("nope"), None);
        assert_eq!(parse("2026-13-01"), None);
    }

    #[test]
    fn iso_round_trip() {
        let t = 1767323045.0;
        assert_eq!(parse(&iso(t)), Some(t));
        assert_eq!(parse(&now_iso()).map(|v| (v - now()).abs() < 2.0), Some(true));
    }

    #[test]
    fn civil() {
        for days in [-1000i64, 0, 1, 365, 20000, 738000] {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, m, d), days);
        }
    }
}
