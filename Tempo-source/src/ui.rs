use crate::{
    clock::{self, fmt, parts},
    draw::{Ctx, Surface},
    model::Snapshot,
};
use std::f64::consts::{PI, TAU};
pub const W: f64 = 398.;
pub const H: f64 = 506.;
const INK: u32 = 0xf6fafa;
const SOFT: u32 = 0xa6b2b9;
const MINT: u32 = 0x79f4d3;
const AMBER: u32 = 0xffc775;
pub fn smooth(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
pub fn ease(t: f64) -> f64 {
    1. - (1. - t.clamp(0., 1.)).powi(4)
}
pub fn dock_ease(t: f64) -> f64 {
    let t = t.clamp(0., 1.) - 1.;
    1. + 2.12 * t * t * t + 1.12 * t * t
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Hit {
    #[default]
    None,
    Outside,
    Close,
    Quit,
    Startup,
    Edit,
    Clear,
    Save,
    HourUp,
    HourDown,
    MinUp,
    MinDown,
    Hours,
    Minutes,
}
#[derive(Default)]
pub struct View {
    pub hot: Hit,
    pub startup: bool,
    pub startup_error: bool,
    pub edit: Option<Editor>,
    pub quit: bool,
    pub reduced: bool,
}
pub struct Editor {
    pub digits: String,
    pub selected: bool,
    pub mins: bool,
}
impl Editor {
    pub fn new(s: &Snapshot) -> Self {
        let total = ((s.raw / 60.).round_ties_even() as i64).min(1440);
        Self {
            digits: format!("{:02}{:02}", total / 60, total % 60),
            selected: true,
            mins: false,
        }
    }
    pub fn display(&self) -> String {
        let mut d = if self.digits.len() == 3 && self.digits.as_bytes()[0] > b'2' {
            format!("0{}", self.digits)
        } else {
            self.digits.clone()
        };
        while d.len() < 4 {
            d.push('_')
        }
        format!("{}:{}", &d[..2], &d[2..])
    }
    pub fn value(&self) -> Option<i64> {
        clock::parse_hm(&self.display())
    }
    pub fn adjust(&mut self, by: i64) {
        let total = (self.value().unwrap_or(0) / 60 + by).clamp(0, 1440);
        self.digits = format!("{:02}{:02}", total / 60, total % 60);
        self.selected = true;
    }
    pub fn push(&mut self, c: char) {
        if self.selected {
            self.digits.clear();
            self.selected = false;
        }
        if self.digits.len() < 4 {
            self.digits.push(c);
        }
        self.mins = self.digits.len() >= 2;
    }
}
pub fn hit(x: f64, y: f64, edit: bool) -> Hit {
    if !(0.0..W).contains(&x) || !(0.0..H).contains(&y) {
        return Hit::Outside;
    }
    if y < 60. && x > 341. {
        return Hit::Close;
    }
    if edit {
        if y >= 393. && y < 451. && x > 30. && x < W - 30. {
            return Hit::Save;
        }
        if y >= 454. && y <= 494. && (85.0..313.).contains(&x) {
            return Hit::Clear;
        }
        if (82.0..316.).contains(&x) {
            let h = x < W / 2.;
            if (155.0..208.).contains(&y) {
                return if h { Hit::HourUp } else { Hit::MinUp };
            }
            if (276.0..326.).contains(&y) {
                return if h { Hit::HourDown } else { Hit::MinDown };
            }
            if (208.0..276.).contains(&y) {
                return if h { Hit::Hours } else { Hit::Minutes };
            }
        }
    } else {
        if y < 60. && x > 296. {
            return Hit::Quit;
        }
        if y > 448. && y < 497. && x < 198. {
            return Hit::Startup;
        }
        if y > 448. && y < 497. && x >= 212. {
            return Hit::Edit;
        }
        if (352.0..436.).contains(&y) && x > 20. && x < 194. {
            return Hit::Edit;
        }
    }
    Hit::None
}
fn accent(s: &Snapshot) -> u32 {
    if s.paused {
        AMBER
    } else if s.locks.is_none() {
        0xadc6f8
    } else {
        MINT
    }
}
fn logo(c: &Ctx, x: f64, y: f64) {
    c.color(MINT, 1.);
    for i in 0..3 {
        let a = x + i as f64 * 6.;
        let b = y + [3., 0., 5.][i];
        let h = [12., 18., 8.][i];
        c.line(a, b + h, a + 4., b, 3.35);
    }
}
fn shadow(c: &Ctx, x: f64, y: f64, w: f64, h: f64, r: f64, a: f64) {
    for i in (1..=12).rev() {
        let d = i as f64 * 1.75;
        c.color(0x010408, a * 0.043 * (1. - d / 30.));
        c.round(x - d, y - d + d * 0.5, w + 2. * d, h + 2. * d, r + d);
        c.fill();
    }
}
// The base stays on the last screen row throughout the animation.
// Measurements are logical pixels before the monitor scale is applied.
const IDLE_SIZE: (f64, f64) = (66., 12.);
const OPEN_SIZE: (f64, f64) = (84., 48.);

fn notch(c: &Ctx, cx: f64, edge: f64, width: f64, height: f64, t: f64) {
    let top = edge - height;
    let left = cx - width * 0.5;
    let radius = 8. + 9. * t;
    let shoulder = 5. + 5. * t;

    // Extend the lower corners offscreen. Only the top two corners are visible.
    c.color(0x030405, 1.);
    c.round(left, top, width, height + radius + 2., radius);

    // Inverted quarter circles smoothly join the sides to the screen edge.
    // Fill the complete path once so adjacent strips have no alpha seams.
    const STEPS: usize = 48;
    let step = shoulder / STEPS as f64;
    for i in 0..STEPS {
        let dy = (i as f64 + 0.5) * step;
        let extra = shoulder - (shoulder * shoulder - dy * dy).max(0.).sqrt();
        let y = edge - shoulder + i as f64 * step;
        c.round(left - extra, y, width + 2. * extra, step + 0.025, 0.);
    }
    c.fill();
}

pub fn capsule(c: &Ctx, x: f64, y: f64, p: f64, s: &Snapshot, show: bool) {
    let t = dock_ease(p);
    let width = IDLE_SIZE.0 + (OPEN_SIZE.0 - IDLE_SIZE.0) * t;
    let height = IDLE_SIZE.1 + (OPEN_SIZE.1 - IDLE_SIZE.1) * t;
    notch(c, x, y, width, height, t);

    let hint = 1. - smooth(p / 0.26);
    if hint > 0. {
        c.color(INK, 0.46 * hint);
        c.round(x - 13., y - height * 0.5 - 1., 26., 2., 1.);
        c.fill();
    }
    if !show || p <= 0.15 {
        return;
    }
    let a = smooth((p - 0.15) / 0.65);
    let cy = y - height * 0.5 + 1. + (1. - a) * 2.;
    let color = accent(s);
    c.glow(x - 27., cy, 9., color, 0.22 * a);
    c.color(color, a);
    c.dot(x - 27., cy, 3.25);
    let m = (s.duration / 60.).round_ties_even() as i64;
    c.color(INK, a);
    c.text(
        &format!("{:02}:{:02}", m / 60, m % 60),
        x + 6.,
        cy,
        17.5,
        true,
        0.5,
    );
}
fn header(c: &Ctx, v: &View) {
    logo(c, 26., 25.);
    c.color(INK, 1.);
    c.text("Tempo", 52., 34., 17., true, 0.);
    if v.edit.is_none() {
        if v.hot == Hit::Quit || v.quit {
            c.color(0xff938a, 0.10);
            c.dot(319., 34., 16.);
        }
        c.color(
            if v.hot == Hit::Quit || v.quit {
                0xffa59b
            } else {
                SOFT
            },
            1.,
        );
        c.arc(319., 34.7, 6.6, -PI * 0.29, PI * 1.29);
        c.stroke(1.65);
        c.line(319., 26., 319., 33., 1.65);
        if v.quit || v.hot == Hit::Quit {
            c.text(
                if v.quit {
                    "Click again to quit"
                } else {
                    "Quit"
                },
                295.,
                34.,
                12.,
                false,
                1.,
            );
        }
    }
    c.color(INK, if v.hot == Hit::Close { 0.14 } else { 0.055 });
    c.dot(361., 34., 15.);
    c.color(INK, 0.88);
    c.line(357., 30., 365., 38., 1.6);
    c.line(357., 38., 365., 30., 1.6);
}
fn dial(c: &Ctx, s: &Snapshot, progress: f64) {
    c.save();
    c.translate(W / 2., 202.);
    let color = accent(s);
    let sec = (s.duration as i64 % 60) as f64;
    let f = sec / 60. * ease(progress);
    c.glow(0., -2., 162., color, 0.047);
    c.color(INK, 0.038);
    c.arc(0., 0., 113., 0., TAU);
    c.stroke(1.);
    // A 60-second chapter ring, with longer hour marks and a luminous moving tip.
    for i in 0..120 {
        let a = i as f64 * TAU / 120. - PI / 2.;
        let (si, co) = a.sin_cos();
        let major = i % 10 == 0;
        let r = if major {
            138.
        } else if i % 2 == 0 {
            134.
        } else {
            131.5
        };
        let active = (i as f64) < f * 120.;
        c.color(
            if active { color } else { 0xe2edf4 },
            match (active, major) {
                (true, true) => 1.,
                (true, false) => 0.58,
                (false, true) => 0.52,
                _ => 0.18,
            },
        );
        c.line(
            co * 128.,
            si * 128.,
            co * r,
            si * r,
            if major { 2. } else { 1.2 },
        );
    }
    c.color(0x344147, 0.88);
    c.arc(0., 0., 120., 0., TAU);
    c.stroke(5.);
    let angle = TAU * f - PI / 2.;
    if f > 0. {
        c.gradient(
            -110.,
            80.,
            85.,
            -100.,
            &[
                (0., color, 0.98),
                (
                    1.,
                    if s.paused {
                        0xff996a
                    } else if s.locks.is_none() {
                        0x80a3ef
                    } else {
                        0x29c9ab
                    },
                    1.,
                ),
            ],
        );
        c.arc(0., 0., 120., -PI / 2., angle);
        c.stroke(5.);
    }
    let (px, py) = (angle.cos() * 120., angle.sin() * 120.);
    c.glow(px, py, 23., color, 0.36);
    c.color(color, 1.);
    c.dot(px, py, 5.5);
    c.color(0xfafffc, 1.);
    c.dot(px, py, 2.5);
    let label = if s.paused { "Work paused" } else { s.title };
    c.color(color, 1.);
    c.dot(-3.35 * label.len() as f64 - 4., -47., 3.);
    c.text(label, 5., -47., 13.5, true, 0.5);
    let t = parts(s.duration as i64);
    c.color(INK, 1.);
    for i in 0..3 {
        let center = (i as f64 - 1.) * 71.;
        for (j, d) in t[i].chars().enumerate() {
            c.text(
                &d.to_string(),
                center + (j as f64 - 0.5) * 26.4,
                0.,
                43.5,
                true,
                0.5,
            );
        }
    }
    for x in [-35.5, 35.5] {
        c.color(SOFT, 0.77);
        c.dot(x, -7., 2.8);
        c.dot(x, 7., 2.8);
    }
    c.color(SOFT, 1.);
    c.text(&s.subtitle, 0., 47., 13.5, false, 0.5);
    c.restore();
}
fn metrics(c: &Ctx, s: &Snapshot, v: &View) {
    for i in 0..2 {
        let x = 24. + i as f64 * 180.;
        c.color(
            INK,
            if i == 0 && v.hot == Hit::Edit {
                0.093
            } else {
                0.048
            },
        );
        c.round(x, 358., 170., 77., 18.);
        c.fill();
        c.color(INK, 0.06);
        c.round(x + 0.5, 358.5, 169., 76., 17.5);
        c.stroke(1.);
        let ix = x + 23.;
        let iy = 381.;
        c.color(SOFT, 1.);
        if i == 0 {
            c.arc(ix, iy, 6.65, 0., TAU);
            c.stroke(1.4);
            c.line(ix, iy, ix, iy - 3.5, 1.45);
            c.line(ix, iy, ix + 2.7, iy + 1.5, 1.45);
        } else {
            c.arc(ix, iy - 2., 3.9, PI, TAU);
            c.stroke(1.45);
            c.round(ix - 5.6, iy - 1.8, 11.2, 8.5, 2.);
            c.stroke(1.5);
            c.line(ix, iy + 1.6, ix, iy + 3.3, 1.45);
        }
        c.text(
            if i == 0 { s.base } else { "Locked" },
            x + 38.,
            iy,
            13.,
            false,
            0.,
        );
        let val = if i == 0 {
            fmt(s.raw)
        } else {
            s.locks
                .map(fmt)
                .unwrap_or_else(|| "Unavailable".to_string())
        };
        c.color(INK, 1.);
        c.text(
            &val,
            x + 16.,
            410.,
            if val == "Unavailable" { 16. } else { 20.5 },
            true,
            0.,
        );
    }
    let cy = 470.;
    c.color(if v.startup { MINT } else { 0x465057 }, 1.);
    c.round(26., cy - 9., 33., 18., 9.);
    c.fill();
    c.color(if v.startup { 0x122d26 } else { INK }, 1.);
    c.dot(35. + if v.startup { 15. } else { 0. }, cy, 6.);
    c.color(
        if v.startup_error {
            AMBER
        } else if v.hot == Hit::Startup {
            INK
        } else {
            SOFT
        },
        1.,
    );
    c.text(
        if v.startup_error {
            "Couldn't save"
        } else {
            "Start at login"
        },
        69.,
        cy,
        13.,
        false,
        0.,
    );
    c.color(if v.hot == Hit::Edit { INK } else { MINT }, 1.);
    c.text(
        if s.manual {
            "Edit Intra time"
        } else {
            "Set Intra time"
        },
        352.,
        cy,
        13.5,
        true,
        1.,
    );
    c.line(363., cy + 4., 371., cy - 4., 2.9);
    c.dot(361., cy + 6., 1.);
}
fn editor(c: &Ctx, e: &Editor, v: &View) {
    let cx = W / 2.;
    c.color(INK, 1.);
    c.text("Set Intra time", cx, 98., 25., true, 0.5);
    c.color(SOFT, 1.);
    c.text(
        "Enter today's total, including locked time.",
        cx,
        131.,
        14.,
        false,
        0.5,
    );
    let d = e.display();
    for i in 0..2 {
        let x = cx + (i as f64 - 0.5) * 119.;
        let (up, down) = if i == 0 {
            (Hit::HourUp, Hit::HourDown)
        } else {
            (Hit::MinUp, Hit::MinDown)
        };
        c.color(INK, 0.053);
        c.round(x - 50., 203., 100., 73., 17.);
        c.fill();
        if e.mins == (i == 1) {
            c.color(MINT, 0.48);
            c.round(x - 49.5, 203.5, 99., 72., 16.5);
            c.stroke(1.5)
        }
        c.color(INK, 1.);
        c.text(
            if i == 0 { &d[..2] } else { &d[3..] },
            x,
            240.,
            44.,
            true,
            0.5,
        );
        for (a, y, sign) in [(up, 181., 1.), (down, 299., -1.)] {
            c.color(if v.hot == a { MINT } else { SOFT }, 1.);
            c.line(x - 6., y + sign * 3., x, y - sign * 3., 2.);
            c.line(x + 6., y + sign * 3., x, y - sign * 3., 2.);
        }
    }
    c.color(SOFT, 1.);
    c.dot(cx, 233., 2.6);
    c.dot(cx, 247., 2.6);
    let ok = e.value().is_some();
    c.color(if ok { SOFT } else { AMBER }, 1.);
    c.text(
        if ok {
            "Counts from now until local midnight."
        } else {
            "Type HH:MM, from 00:00 to 24:00."
        },
        cx,
        349.,
        13.5,
        false,
        0.5,
    );
    c.color(
        if v.hot == Hit::Save { 0xa7ffe9 } else { MINT },
        if ok { 1. } else { 0.32 },
    );
    c.round(32., 394., W - 64., 50., 16.);
    c.fill();
    c.color(0x10261f, 1.);
    c.text("Save time", cx, 419., 15.5, true, 0.5);
    c.color(if v.hot == Hit::Clear { INK } else { SOFT }, 1.);
    c.text("Use automatic time", cx, 473., 13.5, false, 0.5);
}
pub fn card(s: &Snapshot, v: &View, k: f64, p: f64) -> Surface {
    let pad = 36.;
    let surface = Surface::image(
        ((W + 2. * pad) * k).ceil() as i32,
        ((H + 2. * pad) * k).ceil() as i32,
    );
    let c = surface.ctx();
    c.scale(k);
    c.translate(pad, pad);
    shadow(&c, 0., 0., W, H, 32., 1.);
    c.gradient(
        0.,
        0.,
        W,
        H,
        &[
            (0., 0x20292e, 0.996),
            (0.57, 0x11161c, 0.996),
            (1., 0x141a20, 0.996),
        ],
    );
    c.round(0., 0., W, H, 32.);
    c.fill();
    c.save();
    c.round(0., 0., W, H, 32.);
    c.clip();
    c.glow(96., -35., 340., 0x54cfae, 0.085);
    c.restore();
    c.gradient(
        0.,
        0.,
        100.,
        H,
        &[(0., 0xdafff4, 0.23), (0.5, INK, 0.11), (1., INK, 0.14)],
    );
    c.round(0.5, 0.5, W - 1., H - 1., 31.5);
    c.stroke(1.);
    header(&c, v);
    if let Some(e) = &v.edit {
        editor(&c, e, v)
    } else {
        dial(&c, s, p);
        metrics(&c, s, v);
    }
    surface
}
pub fn pose(p: f64, screen: f64, k: f64) -> (f64, f64, f64) {
    let move_t = ease(p);
    let y = screen * 0.5 + (screen * 0.5 - OPEN_SIZE.1 * 0.5 * k) * (1. - move_t);
    let scale = 0.25 + 0.75 * dock_ease(p);
    let alpha = smooth(p / 0.48);
    (y, scale, alpha)
}
