use std::{
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub fn local(t: i64) -> String {
    let mut tm = unsafe { std::mem::zeroed::<libc::tm>() };
    if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        return "--:--".into();
    }
    format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
}
pub fn parts(elapsed: i64) -> [String; 3] {
    let t = elapsed.max(0);
    [
        format!("{:02}", t / 3600),
        format!("{:02}", t / 60 % 60),
        format!("{:02}", t % 60),
    ]
}

#[derive(Clone, Copy)]
pub struct Login {
    pub start: i64,
    pub verified: bool,
}
impl Login {
    pub fn read() -> Self {
        let ts = Command::new("timeout")
            .args([
                "-k",
                "0.2s",
                "2s",
                "/bin/sh",
                "-c",
                include_str!("../login-time.sh"),
            ])
            .stdin(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .and_then(|s| s.trim().parse::<i64>().ok())
            .filter(|&x| x > 0 && x <= now());
        Self {
            start: ts.unwrap_or_else(now),
            verified: ts.is_some(),
        }
    }
}
pub fn precise() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}
pub fn day(t: i64) -> (i64, i64, String) {
    let mut m = unsafe { std::mem::zeroed::<libc::tm>() };
    unsafe {
        libc::localtime_r(&t, &mut m);
    }
    let label = format!("{}-{:02}-{:02}", m.tm_year + 1900, m.tm_mon + 1, m.tm_mday);
    m.tm_sec = 0;
    m.tm_min = 0;
    m.tm_hour = 0;
    m.tm_isdst = -1;
    let mut tomorrow = m;
    tomorrow.tm_mday += 1;
    unsafe { (libc::mktime(&mut m), libc::mktime(&mut tomorrow), label) }
}
pub fn parse_hm(input: &str) -> Option<i64> {
    let (h, m) = input.split_once(':')?;
    if !(1..=2).contains(&h.len())
        || m.len() != 2
        || !h.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let hours = h.parse::<i64>().ok()?;
    let mins = m.parse::<i64>().ok()?;
    if mins >= 60 || hours > 24 || (hours == 24 && mins > 0) {
        return None;
    }
    Some(hours * 3600 + mins * 60)
}
pub fn fmt(t: f64) -> String {
    let mins = (t.max(0.) / 60.).round_ties_even() as i64;
    format!("{}h {:02}m", mins / 60, mins % 60)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rollovers() {
        assert_eq!(parts(-1), ["00", "00", "00"]);
        assert_eq!(parts(59), ["00", "00", "59"]);
        assert_eq!(parts(3600), ["01", "00", "00"]);
        assert_eq!(parts(86399), ["23", "59", "59"]);
        assert_eq!(parts(360001), ["100", "00", "01"]);
    }
    #[test]
    fn minutes() {
        assert_eq!(fmt(30.), "0h 00m");
        assert_eq!(fmt(90.), "0h 02m");
        assert_eq!(fmt(2520.7478), "0h 42m");
    }
    #[test]
    fn input() {
        assert_eq!(parse_hm("8:09"), Some(29340));
        for s in ["-1:00", "08:60", "8:1", "3:3:3", "25:00", "24:01", "abc"] {
            assert!(parse_hm(s).is_none())
        }
    }
}
