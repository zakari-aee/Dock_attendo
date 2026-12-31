use crate::clock::{self, day, fmt, local, Login};
use serde_json::Value;
use std::{
    env, fs,
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

pub const SEAT: &str = "/run/42-lock/seat0.json";

#[derive(Default, Debug)]
struct Intervals {
    name: String,
    periods: Vec<(f64, Option<f64>)>,
    locked: bool,
}
impl Intervals {
    fn read(path: &Path, check_uid: bool) -> Option<Self> {
        let mut buf = Vec::new();
        fs::File::open(path)
            .ok()?
            .take(4 * 1024 * 1024)
            .read_to_end(&mut buf)
            .ok()?;
        Self::parse(&buf, check_uid)
    }
    fn parse(buf: &[u8], check_uid: bool) -> Option<Self> {
        let v: Value = serde_json::from_slice(buf).ok()?;
        if check_uid
            && v.get("uid").is_some()
            && v["uid"].as_u64() != Some(unsafe { libc::getuid() } as u64)
        {
            return None;
        }
        let name = v["username"]
            .as_str()
            .unwrap_or("")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(*c, '-' | '_' | '.'))
            .take(32)
            .collect();
        let mut locked = v["locked"].as_bool().unwrap_or(false);
        let mut periods = Vec::new();
        let rows: &[Value] = match v.get("intervals") {
            Some(rows) => rows.as_array()?,
            None if v.is_object() && v.get("session").is_some() => &[],
            _ => return None,
        };
        for pair in rows {
            let fields = pair.as_array()?;
            if fields.len() != 2 {
                return None;
            }
            let start = fields[0].as_f64()?;
            let end = if fields[1].is_null() {
                locked = true;
                None
            } else {
                Some(fields[1].as_f64()?)
            };
            periods.push((start, end));
        }
        Some(Self {
            name,
            periods,
            locked,
        })
    }
    // Same overlap and open-interval rules as check_lock.py. Use real local midnights.
    fn total(&self, from: f64, to: f64, now: f64) -> f64 {
        self.periods
            .iter()
            .map(|&(s, e)| (e.unwrap_or(now).min(to) - s.max(from)).max(0.))
            .sum()
    }
}

#[derive(Clone, Copy)]
struct Anchor {
    at: f64,
    intra: i64,
}
pub struct Timer {
    login: Login,
    path: PathBuf,
    check_uid: bool,
    anchor: Option<Anchor>,
    cache: Option<PathBuf>,
    data: Option<Intervals>,
    last_read: i64,
}
pub struct Snapshot {
    pub duration: f64,
    pub raw: f64,
    pub locks: Option<f64>,
    pub paused: bool,
    pub manual: bool,
    pub title: &'static str,
    pub base: &'static str,
    pub subtitle: String,
    pub date: String,
    pub name: String,
}
impl Snapshot {
    pub fn print(&self) {
        println!("Date:          {}\nUser:          {}", self.date, self.name);
        println!("{:<15}{}", format!("{}:", self.base), fmt(self.raw));
        if let Some(locked) = self.locks {
            println!(
                "Locked time:   {}\nWorking time:  {}",
                fmt(locked),
                fmt(self.duration)
            );
        } else {
            println!(
                "Locked time:   unavailable\nWorking time:  unavailable (showing unadjusted time)"
            );
        }
        println!("{}", self.subtitle);
    }
}
impl Timer {
    pub fn new(path: Option<PathBuf>, intra: Option<i64>) -> Self {
        let login = Login::read();
        let check_uid = path.is_none() || path.as_deref() == Some(Path::new(SEAT));
        let cache = if check_uid && login.verified {
            env::var_os("XDG_RUNTIME_DIR")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|p| p.join("tempo-dock-intra"))
        } else {
            None
        };
        let now = clock::precise();
        let anchor = intra.map(|n| Anchor { at: now, intra: n }).or_else(|| {
            let txt = fs::read_to_string(cache.as_ref()?).ok()?;
            let mut fields = txt.split_ascii_whitespace();
            if fields.next()?.parse::<i64>().ok()? != login.start {
                return None;
            }
            let at = fields.next()?.parse::<f64>().ok()?;
            let intra = fields.next()?.parse::<i64>().ok()?;
            if !(0..=86400).contains(&intra) || !(day(now as i64).0 as f64..=now).contains(&at) {
                return None;
            }
            Some(Anchor { at, intra })
        });
        Self {
            login,
            path: path.unwrap_or_else(|| PathBuf::from(SEAT)),
            check_uid,
            cache,
            anchor,
            data: None,
            last_read: 0,
        }
    }
    pub fn set(&mut self, intra: Option<i64>) {
        self.anchor = intra.map(|n| Anchor {
            at: clock::precise(),
            intra: n,
        });
        if let Some(p) = &self.cache {
            if let Some(a) = self.anchor {
                let r = fs::OpenOptions::new()
                    .write(true)
                    .mode(0o600)
                    .create(true)
                    .truncate(true)
                    .custom_flags(libc::O_NOFOLLOW)
                    .open(p)
                    .and_then(|mut f| writeln!(f, "{} {} {}", self.login.start, a.at, a.intra));
                if let Err(e) = r {
                    eprintln!("Could not save Intra time for this session: {e}")
                }
            } else {
                let _ = fs::remove_file(p);
            }
        }
    }
    pub fn status(&mut self, exact: Option<i64>) -> Snapshot {
        let now = clock::precise();
        self.data = Intervals::read(&self.path, self.check_uid);
        if let Some(n) = exact {
            self.anchor = Some(Anchor { at: now, intra: n });
        }
        self.calculate(now)
    }
    pub fn snapshot(&mut self, force: bool) -> Snapshot {
        let now = clock::precise();
        if force || now as i64 != self.last_read {
            self.data = Intervals::read(&self.path, self.check_uid);
            self.last_read = now as i64;
        }
        self.calculate(now)
    }
    fn calculate(&mut self, now: f64) -> Snapshot {
        let (midnight, tomorrow, date) = day(now as i64);
        if self.anchor.is_some_and(|a| a.at < midnight as f64) {
            self.anchor = None
        }
        let auto_start = self.login.start.max(midnight);
        let (raw, from, base, subtitle) = if let Some(a) = self.anchor {
            (
                a.intra as f64 + (now - a.at).max(0.),
                midnight,
                "Intra time",
                format!("Intra set at {}", local(a.at as i64)),
            )
        } else {
            let base = if self.login.verified {
                "Logged in"
            } else {
                "App timer"
            };
            (
                (now - auto_start as f64).max(0.),
                auto_start,
                base,
                format!(
                    "{} {}",
                    if self.login.verified {
                        "Logged in at"
                    } else {
                        "App started at"
                    },
                    local(auto_start)
                ),
            )
        };
        let locks = self
            .data
            .as_ref()
            .map(|d| d.total(from as f64, tomorrow as f64, now));
        let duration = (raw - locks.unwrap_or(0.)).max(0.);
        let title = if locks.is_some() {
            "Working time"
        } else if self.anchor.is_some() {
            "Intra time"
        } else if self.login.verified {
            "Login time"
        } else {
            "App timer"
        };
        Snapshot {
            duration,
            raw,
            locks,
            manual: self.anchor.is_some(),
            paused: self.data.as_ref().is_some_and(|d| d.locked),
            title,
            base,
            subtitle,
            date,
            name: self
                .data
                .as_ref()
                .map(|d| d.name.clone())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| env::var("USER").unwrap_or_default()),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sample() {
        let locks = Intervals::parse(
            br#"{"intervals":[[1798684050.6172655,1798686571.3651206]]}"#,
            false,
        )
        .unwrap();
        let t = locks.total(1798675000., 1798700000., 1798690000.);
        assert!((t - 2520.747855).abs() < 0.00001);
        assert_eq!(fmt(8. * 3600. - t), "7h 18m");
    }
    #[test]
    fn overlap() {
        let x =
            Intervals::parse(br#"{"intervals":[[1,8],[9,15],[80,110],[30,null]]}"#, false).unwrap();
        assert!(x.locked);
        assert_eq!(x.total(10., 100., 60.), 55.);
    }
    #[test]
    fn rejects_foreign_or_invalid() {
        for s in [
            r#"{"uid":98765432109,"intervals":[]}"#,
            r#"{"intervals":[[0]]}"#,
            "{}",
            "bad",
        ] {
            assert!(Intervals::parse(s.as_bytes(), true).is_none());
        }
    }
    #[test]
    fn pause_and_rollover() {
        let (start, end, _) = day(clock::now());
        let mut timer = Timer {
            login: Login {
                start: start + 500,
                verified: true,
            },
            path: PathBuf::new(),
            check_uid: false,
            cache: None,
            anchor: Some(Anchor {
                at: (start + 600) as f64,
                intra: 200,
            }),
            last_read: 0,
            data: Some(Intervals {
                periods: vec![
                    ((start + 50) as f64, Some((start + 100) as f64)),
                    ((start + 650) as f64, None),
                ],
                ..Default::default()
            }),
        };
        assert_eq!(timer.calculate((start + 810) as f64).duration, 200.);
        assert_eq!(timer.calculate((start + 910) as f64).duration, 200.);
        timer.anchor.as_mut().unwrap().intra = 0;
        assert_eq!(timer.calculate((start + 660) as f64).duration, 0.);
        let r = timer.calculate((end + 10) as f64);
        assert!(!r.manual);
        assert_eq!(r.duration, 0.);
    }
}
