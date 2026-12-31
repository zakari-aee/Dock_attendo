mod clock;
mod draw;
mod model;
mod startup;
mod ui;
mod x11;

use crate::{
    model::{Snapshot, Timer},
    startup::Startup,
    ui::{Hit, View},
    x11::{Buffer, Monitor, Server},
};
use std::{
    env,
    path::PathBuf,
    time::{Duration, Instant},
};
use x11_dl::{keysym as key, xlib as x};
#[derive(Default)]
struct Config {
    state: Option<PathBuf>,
    intra: Option<i64>,
    scale: Option<f64>,
    open: bool,
    quit: bool,
    status: bool,
    no_blur: bool,
    reduced: bool,
}
impl Config {
    fn parse() -> Result<Self, String> {
        let mut c = Config::default();
        let mut args = env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--state" => c.state = Some(args.next().ok_or("Missing state path")?.into()),
                "--intra" => {
                    c.intra = Some(
                        clock::parse_hm(&args.next().unwrap_or_default())
                            .ok_or("Expected --intra HH:MM")?,
                    )
                }
                "--scale" => {
                    c.scale = Some(
                        args.next()
                            .and_then(|x| x.parse::<f64>().ok())
                            .filter(|x| (0.65..=3.).contains(x))
                            .ok_or("Scale must be 0.65 to 3.0")?,
                    )
                }
                "--show" => c.open = true,
                "--quit" => c.quit = true,
                "--status" => c.status = true,
                "--no-blur" => c.no_blur = true,
                "--reduced-motion" => c.reduced = true,
                "--version" => {
                    println!("Tempo {}", env!("CARGO_PKG_VERSION"));
                    std::process::exit(0)
                }
                "--help" | "-h" => {
                    println!("Tempo • 42 working-time dock\n\nHover at the bottom center. Click for details. Escape closes.\n  --show                open the panel immediately\n  --intra HH:MM         today's Intra total including locks\n  --state FILE          alternate 42 JSON for testing\n  --status              print a one-time calculation, no desktop needed\n  --scale N             override monitor sizing, 0.65 to 3\n  --no-blur             dim without capturing the desktop\n  --reduced-motion      skip transitions\n  --quit                stop the running dock on this display\n\nDefault lock data: {}",model::SEAT);
                    std::process::exit(0)
                }
                _ => return Err(format!("Unknown option {arg}. Try --help.")),
            }
        }
        Ok(c)
    }
}

struct Panel<'a> {
    frame: Buffer<'a>,
    back: Option<draw::Surface>,
    prev: u64,
    progress: f64,
    closing: bool,
    show: bool,
    quit_at: Option<Instant>,
}
impl<'a> Panel<'a> {
    fn open(s: &'a Server, m: Monitor, dock: u64, win: u64, c: &Config) -> Self {
        let prev = s.focused();
        s.unmap(dock);
        let back = x11::background(s, m, c.no_blur);
        s.place(win, m.x, m.y, m.w, m.h);
        s.cursor(win, false);
        let frame = Buffer::new(s, win, m.w, m.h);
        Self {
            frame,
            back,
            prev,
            progress: 0.,
            closing: false,
            show: false,
            quit_at: None,
        }
    }
    fn render(&mut self, s: &Server, m: Monitor, win: u64, data: &Snapshot, v: &View) {
        let p = self.progress;
        let cx = m.w as f64 * 0.5;
        let (cy, scale, alpha) = ui::pose(p, m.h as f64, m.k);
        let c = self.frame.ctx();
        c.color(0x0b1018, if s.alpha { 0. } else { 1. });
        c.replace();
        let fade = ui::smooth(p / 0.8);
        if let Some(bg) = &self.back {
            c.save();
            c.scale(8.);
            c.image(bg, 0., 0.);
            c.extend();
            c.paint(if s.alpha { fade } else { 1. });
            c.restore();
        }
        c.color(
            0x040912,
            if self.back.is_some() {
                0.41 * fade
            } else {
                0.56 * fade
            },
        );
        c.paint(1.);
        let card = ui::card(data, v, m.k, p);
        c.save();
        c.translate(cx, cy);
        c.scale(scale);
        c.image(
            &card,
            (-(ui::W / 2. + 36.) * m.k).round(),
            (-(ui::H / 2. + 36.) * m.k).round(),
        );
        c.paint(alpha);
        c.restore();
        drop(c);
        if !self.show {
            s.map(win);
            s.focus(win);
            self.show = true
        }
        self.frame.present();
    }
    fn hide(&self, s: &Server, win: u64) {
        if s.focused() == win && self.prev != win {
            s.focus(self.prev)
        }
        s.unmap(win);
    }
}
fn target(x: i32, y: i32, m: Monitor, v: &View) -> Hit {
    ui::hit(
        (x as f64 - m.w as f64 / 2.) / m.k + ui::W / 2.,
        (y as f64 - m.h as f64 / 2.) / m.k + ui::H / 2.,
        v.edit.is_some(),
    )
}
fn handle(
    h: Hit,
    p: &mut Panel<'_>,
    v: &mut View,
    t: &mut Timer,
    startup: &mut Startup,
    snap: &Snapshot,
) -> bool {
    if h != Hit::Quit {
        p.quit_at = None;
        v.quit = false
    }
    match h {
        Hit::Quit => {
            if v.quit {
                return true;
            }
            v.quit = true;
            p.quit_at = Some(Instant::now())
        }
        Hit::Outside => p.closing = true,
        Hit::Close => {
            if v.edit.is_some() {
                v.edit = None
            } else {
                p.closing = true
            }
        }
        Hit::Edit => v.edit = Some(ui::Editor::new(snap)),
        Hit::Clear => {
            t.set(None);
            v.edit = None
        }
        Hit::Save => {
            if let Some(n) = v.edit.as_ref().and_then(|e| e.value()) {
                t.set(Some(n));
                v.edit = None
            }
        }
        Hit::Startup => {
            let r = startup.toggle();
            v.startup_error = r.is_err();
            if let Err(e) = r {
                eprintln!("Could not update Start at login: {e}")
            }
            v.startup = startup.enabled
        }
        _ => {
            if let Some(e) = &mut v.edit {
                e.mins = matches!(h, Hit::Minutes | Hit::MinUp | Hit::MinDown);
                match h {
                    Hit::HourUp => e.adjust(60),
                    Hit::HourDown => e.adjust(-60),
                    Hit::MinUp => e.adjust(1),
                    Hit::MinDown => e.adjust(-1),
                    _ => {}
                }
            }
        }
    }
    v.hot = Hit::None;
    false
}
fn keypress(v: &mut View, sym: u32, ctrl: bool) -> Hit {
    if sym == key::XK_Escape {
        return Hit::Close;
    }
    if let Some(e) = &mut v.edit {
        match sym {
            key::XK_Return | key::XK_KP_Enter => return Hit::Save,
            key::XK_Delete | key::XK_BackSpace => {
                if e.selected {
                    e.digits.clear()
                } else {
                    e.digits.pop();
                }
                e.selected = false;
            }
            key::XK_Up => e.adjust(if e.mins { 1 } else { 60 }),
            key::XK_Down => e.adjust(if e.mins { -1 } else { -60 }),
            key::XK_Left => e.mins = false,
            key::XK_Tab | key::XK_Right => e.mins = !e.mins,
            key::XK_a if ctrl => e.selected = true,
            key::XK_0..=key::XK_9 => e.push(char::from_u32(sym).unwrap()),
            key::XK_KP_0..=key::XK_KP_9 => {
                e.push(char::from_digit(sym - key::XK_KP_0, 10).unwrap())
            }
            key::XK_colon => {
                if e.digits.len() == 1 {
                    e.digits.insert(0, '0')
                }
                e.mins = true
            }
            _ => {}
        }
    } else if sym == key::XK_i || sym == key::XK_Return {
        return Hit::Edit;
    }
    Hit::None
}

fn event_loop(
    s: &Server,
    c: &Config,
    timer: &mut Timer,
    startup: &mut Startup,
    dock: u64,
    win: u64,
    first: bool,
    input: u64,
) -> bool {
    let m = s.monitor(c.scale);
    let k = m.k;
    let (w, h) = ((122. * k).ceil() as i32, (72. * k).ceil() as i32);
    s.place(dock, m.x + (m.w - w) / 2, m.y + m.h - h, w, h);
    if input != dock {
        s.place(input, m.x + (m.w - w) / 2, m.y + m.h - h, w, h);
    }
    let bar = Buffer::new(s, dock, w, h);
    let mut v = View {
        startup: startup.enabled,
        reduced: c.reduced,
        ..View::default()
    };
    let mut air: Option<Panel> = None;
    let mut snap = timer.snapshot(true);
    let mut opening = first && c.open;
    let mut welcome = first;
    let mut hover = false;
    let mut progress: f64 = 0.;
    let mut dirty = true;
    let mut mapped = false;
    let mut force = false;
    let started = Instant::now();
    let mut last = started;
    let mut last_update = clock::now();
    let mut previous_shape = None;
    s.cursor(input, true);
    loop {
        while let Some(mut e) = s.event() {
            unsafe {
                let id = e.any.window;
                let typ = e.get_type();
                if s.changes >= 0 && (typ == s.changes || typ == s.changes + 1) {
                    if let Some(p) = air.take() {
                        p.hide(s, win)
                    }
                    s.unmap(dock);
                    if input != dock {
                        s.unmap(input);
                    }
                    return true;
                }
                match typ {
                    x::SelectionClear => return false,
                    x::ClientMessage if e.client_message.message_type == s.request => {
                        let cmd = e.client_message.data.get_long(0);
                        if cmd == 1 {
                            if let Some(p) = air.take() {
                                p.hide(s, win);
                            }
                            return false;
                        }
                        if (2..=86402).contains(&cmd) {
                            timer.set(Some(cmd - 2));
                            force = true;
                        }
                        opening = air.is_none();
                        dirty = true;
                    }
                    x::Expose => dirty = true,
                    x::EnterNotify if id == input && air.is_none() => {
                        hover = true;
                        welcome = false;
                        force = true;
                        dirty = true;
                    }
                    x::LeaveNotify if id == input && air.is_none() => {
                        hover = false;
                        welcome = false;
                        dirty = true;
                    }
                    x::ButtonPress if id == input && air.is_none() && e.button.button == 1 => {
                        opening = true
                    }
                    _ => {
                        if let Some(p) = air.as_mut() {
                            if id != win || p.closing {
                                continue;
                            }
                            let mut action = Hit::None;
                            match typ {
                                x::FocusOut
                                    if e.focus_change.mode == x::NotifyNormal
                                        && s.focused() != win =>
                                {
                                    p.closing = true;
                                    dirty = true
                                }
                                x::MotionNotify => {
                                    let next = target(e.motion.x, e.motion.y, m, &v);
                                    if next != v.hot {
                                        v.hot = next;
                                        s.cursor(win, !matches!(v.hot, Hit::None | Hit::Outside));
                                        dirty = true;
                                    }
                                }
                                x::ButtonPress if e.button.button == 1 && p.progress > 0.52 => {
                                    action = target(e.button.x, e.button.y, m, &v)
                                }
                                x::KeyPress => {
                                    let mut sym = (s.lib.XLookupKeysym)(
                                        &mut e.key,
                                        if e.key.state & x::ShiftMask != 0 {
                                            1
                                        } else {
                                            0
                                        },
                                    ) as u32;
                                    if (79..=91).contains(&e.key.keycode)
                                        && e.key.state & x::Mod2Mask != 0
                                    {
                                        let alt = (s.lib.XLookupKeysym)(&mut e.key, 1) as u32;
                                        if (key::XK_KP_0..=key::XK_KP_9).contains(&alt) {
                                            sym = alt
                                        }
                                    }
                                    action =
                                        keypress(&mut v, sym, e.key.state & x::ControlMask != 0);
                                    dirty = true;
                                }
                                _ => {}
                            }
                            if action != Hit::None {
                                if handle(action, p, &mut v, timer, startup, &snap) {
                                    p.hide(s, win);
                                    return false;
                                }
                                dirty = true;
                                force = true;
                            }
                        }
                    }
                }
            }
        }
        if opening {
            if input != dock {
                s.unmap(input);
            }
            air = Some(Panel::open(s, m, dock, win, c));
            v.hot = Hit::None;
            v.edit = None;
            v.quit = false;
            opening = false;
            welcome = false;
            hover = false;
            progress = 0.;
            mapped = false;
            force = true;
            dirty = true;
            last = Instant::now() - Duration::from_millis(14);
        }
        let frame = Instant::now();
        let dt = frame.duration_since(last).as_secs_f64().min(0.045);
        last = frame;
        if welcome && started.elapsed().as_secs_f64() > 1.8 {
            welcome = false;
            dirty = true;
        }
        let show = welcome || hover;
        let time = clock::now();
        if force || ((air.is_some() || show) && time != last_update) {
            snap = timer.snapshot(force);
            force = false;
            last_update = time;
            dirty = true;
        }
        let timeout;
        if let Some(p) = air.as_mut() {
            if p.quit_at.is_some_and(|at| at.elapsed().as_secs() > 2) {
                v.quit = false;
                p.quit_at = None;
                dirty = true
            }
            if p.closing || p.progress < 1. {
                let change = if v.reduced {
                    1.
                } else if p.closing {
                    dt / 0.28
                } else {
                    dt / 0.46
                };
                p.progress = (p.progress + if p.closing { -change } else { change }).clamp(0., 1.);
                dirty = true;
            }
            if p.closing && p.progress <= 0. {
                p.hide(s, win);
                air = None;
                previous_shape = None;
                dirty = true;
                continue;
            }
            if dirty {
                p.render(s, m, win, &snap, &v);
            }
            timeout = if p.closing || p.progress < 1. {
                16
            } else {
                (1000. - clock::precise().fract() * 1000.).ceil() as i32 + 1
            };
        } else {
            let goal = if show { 1. } else { 0. };
            if progress != goal {
                let change = if v.reduced {
                    1.
                } else {
                    dt / if show { 0.31 } else { 0.23 }
                };
                progress = (progress + if show { change } else { -change }).clamp(0., 1.);
                dirty = true;
            }
            if dirty {
                let expanded = show || progress > 0.12;
                if previous_shape != Some(expanded) || !s.alpha {
                    s.shape(dock, input, w, h, k, progress, expanded);
                    previous_shape = Some(expanded);
                }
                let ctx = bar.ctx();
                ctx.color(0, 0.);
                ctx.replace();
                ctx.scale(k);
                ui::capsule(
                    &ctx,
                    w as f64 / (2. * k),
                    h as f64 / k,
                    progress,
                    &snap,
                    true,
                );
                drop(ctx);
                if !mapped {
                    s.map(dock);
                    if input != dock {
                        s.map(input);
                    }
                    mapped = true
                }
                bar.present();
            }
            timeout = if progress != goal {
                16
            } else if welcome {
                100
            } else if show {
                500
            } else {
                -1
            };
        }
        dirty = false;
        s.wait(if timeout == 16 {
            (16 - frame.elapsed().as_millis() as i32).max(1)
        } else {
            timeout
        });
    }
}
fn run() -> Result<(), String> {
    let c = Config::parse()?;
    if c.status {
        let mut t = Timer::new(c.state, c.intra);
        t.status(c.intra).print();
        return Ok(());
    }
    let s = Server::connect()?;
    if s.signal(if c.quit {
        1
    } else {
        c.intra.map_or(0, |n| n + 2)
    }) || c.quit
    {
        return Ok(());
    }
    let dock = s.create("Tempo Dock");
    let win = s.create("Tempo Session");
    let input = s.input_window(dock);
    s.claim(dock);
    let mut t = Timer::new(c.state.clone(), c.intra);
    let mut startup = Startup::new(c.state.as_ref(), c.no_blur, c.scale, c.reduced);
    let mut first = true;
    while event_loop(&s, &c, &mut t, &mut startup, dock, win, first, input) {
        first = false
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("Tempo: {e}");
        std::process::exit(1)
    }
}
