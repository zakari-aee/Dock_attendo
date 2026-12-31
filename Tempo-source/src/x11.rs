use crate::{draw::Surface, ui};
use std::{env, ffi::CString, mem, ptr};
use x11_dl::{xlib as x, xrandr as rr};

#[link(name = "libXext.so.6", kind = "dylib", modifiers = "+verbatim")]
extern "C" {
    fn XShapeCombineRectangles(
        d: *mut x::Display,
        w: x::Window,
        kind: i32,
        x: i32,
        y: i32,
        rects: *mut x::XRectangle,
        n: i32,
        op: i32,
        order: i32,
    );
}
pub struct Server {
    pub lib: x::Xlib,
    pub d: *mut x::Display,
    pub root: u64,
    pub visual: *mut x::Visual,
    pub depth: i32,
    pub alpha: bool,
    cmap: u64,
    pub changes: i32,
    randr: Option<rr::Xrandr>,
    pub select: u64,
    pub request: u64,
    hand: u64,
    arrow: u64,
}
impl Drop for Server {
    fn drop(&mut self) {
        unsafe {
            (self.lib.XCloseDisplay)(self.d);
        }
    }
}
unsafe extern "C" fn on_error(_: *mut x::Display, e: *mut x::XErrorEvent) -> i32 {
    // X11 windows may disappear between receiving a focus event and restoring focus.
    if !matches!((*e).error_code, 3 | 8) {
        eprintln!(
            "X11 error {} on request {}",
            (*e).error_code,
            (*e).request_code
        );
    }
    0
}
#[derive(Clone, Copy)]
pub struct Monitor {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub k: f64,
}
impl Server {
    pub fn connect() -> Result<Self, String> {
        unsafe {
            let lib = x::Xlib::open().map_err(|e| e.to_string())?;
            let d = (lib.XOpenDisplay)(ptr::null());
            if d.is_null() {
                return Err(
                    "No X display. Run Tempo from a graphical X11 or XWayland desktop.".into(),
                );
            }
            (lib.XSetErrorHandler)(Some(on_error));
            let screen = (lib.XDefaultScreen)(d);
            let root = (lib.XDefaultRootWindow)(d);
            let atom = |s: &str| (lib.XInternAtom)(d, CString::new(s).unwrap().as_ptr(), 0);
            let composite =
                (lib.XGetSelectionOwner)(d, atom(&format!("_NET_WM_CM_S{screen}"))) != 0;
            let mut vi = mem::zeroed::<x::XVisualInfo>();
            let alpha =
                composite && (lib.XMatchVisualInfo)(d, screen, 32, x::TrueColor, &mut vi) != 0;
            let visual = if alpha {
                vi.visual
            } else {
                (lib.XDefaultVisual)(d, screen)
            };
            let depth = if alpha {
                32
            } else {
                (lib.XDefaultDepth)(d, screen)
            };
            let cmap = (lib.XCreateColormap)(d, root, visual, x::AllocNone);
            let mut changes = -1;
            let randr = rr::Xrandr::open().ok().filter(|r| {
                let (mut major, mut minor, mut err) = (0, 0, 0);
                if (r.XRRQueryExtension)(d, &mut changes, &mut err) == 0
                    || (r.XRRQueryVersion)(d, &mut major, &mut minor) == 0
                    || (major, minor) < (1, 5)
                {
                    changes = -1;
                    false
                } else {
                    (r.XRRSelectInput)(
                        d,
                        root,
                        rr::RRScreenChangeNotifyMask
                            | rr::RRCrtcChangeNotifyMask
                            | rr::RROutputChangeNotifyMask,
                    );
                    true
                }
            });
            let select = atom(&format!("_TEMPO_42_INSTANCE_{screen}"));
            let request = atom("_TEMPO_42_COMMAND");
            let hand = (lib.XCreateFontCursor)(d, 60);
            let arrow = (lib.XCreateFontCursor)(d, 68);
            Ok(Self {
                lib,
                d,
                root,
                visual,
                depth,
                alpha,
                cmap,
                changes,
                randr,
                select,
                request,
                hand,
                arrow,
            })
        }
    }
    pub fn signal(&self, cmd: i64) -> bool {
        unsafe {
            let owner = (self.lib.XGetSelectionOwner)(self.d, self.select);
            if owner == 0 {
                return false;
            }
            let mut e = mem::zeroed::<x::XEvent>();
            e.client_message.type_ = x::ClientMessage;
            e.client_message.window = owner;
            e.client_message.message_type = self.request;
            e.client_message.format = 32;
            e.client_message.data.set_long(0, cmd);
            (self.lib.XSendEvent)(self.d, owner, 0, 0, &mut e);
            (self.lib.XSync)(self.d, 0);
            true
        }
    }
    pub fn claim(&self, w: u64) {
        unsafe {
            (self.lib.XSetSelectionOwner)(self.d, self.select, w, x::CurrentTime);
        }
    }
    pub fn monitor(&self, scale: Option<f64>) -> Monitor {
        unsafe {
            let mut a = mem::zeroed::<x::XWindowAttributes>();
            (self.lib.XGetWindowAttributes)(self.d, self.root, &mut a);
            let (mut x, mut y, mut w, mut h, mut mm) = (0, 0, a.width, a.height, 0);
            if let Some(r) = &self.randr {
                let mut n = 0;
                let p = (r.XRRGetMonitors)(self.d, self.root, 1, &mut n);
                if !p.is_null() {
                    let monitors = std::slice::from_raw_parts(p, n.max(0) as usize);
                    if let Some(m) = monitors
                        .iter()
                        .find(|i| i.primary != 0)
                        .or(monitors.first())
                    {
                        (x, y, w, h, mm) = (m.x, m.y, m.width, m.height, m.mwidth)
                    }
                    (r.XRRFreeMonitors)(p);
                }
            }
            let physical = if mm > 100 {
                (w as f64 / mm as f64 * 20. / 76.).clamp(0.85, 2.5)
            } else {
                env::var("GDK_SCALE")
                    .ok()
                    .and_then(|s| s.parse::<f64>().ok())
                    .unwrap_or(1.)
                    .clamp(1., 2.)
            };
            let k = scale
                .unwrap_or(physical)
                .min((w as f64 - 12.) / ui::W)
                .min((h as f64 - 12.) / ui::H)
                .max(0.4);
            Monitor { x, y, w, h, k }
        }
    }
    pub fn create(&self, name: &str) -> u64 {
        unsafe {
            let mut a = mem::zeroed::<x::XSetWindowAttributes>();
            a.colormap = self.cmap;
            a.override_redirect = 1;
            a.border_pixel = 0;
            a.background_pixel = 0;
            a.event_mask = x::ExposureMask
                | x::ButtonPressMask
                | x::ButtonReleaseMask
                | x::EnterWindowMask
                | x::LeaveWindowMask
                | x::KeyPressMask
                | x::PointerMotionMask
                | x::FocusChangeMask;
            let m = x::CWOverrideRedirect
                | x::CWColormap
                | x::CWBackPixel
                | x::CWBorderPixel
                | x::CWEventMask;
            let id = (self.lib.XCreateWindow)(
                self.d,
                self.root,
                0,
                0,
                1,
                1,
                0,
                self.depth,
                x::InputOutput as u32,
                self.visual,
                m,
                &mut a,
            );
            (self.lib.XStoreName)(self.d, id, CString::new(name).unwrap().as_ptr());
            let mut class = x::XClassHint {
                res_name: c"tempo-dock".as_ptr() as *mut _,
                res_class: c"Tempo".as_ptr() as *mut _,
            };
            (self.lib.XSetClassHint)(self.d, id, &mut class);
            id
        }
    }
    // A non-composited X server clips mouse input to the visible outline.
    // Keep a separate transparent input strip on those desktops so the edge still works.
    pub fn input_window(&self, dock: u64) -> u64 {
        if self.alpha {
            return dock;
        }
        unsafe {
            let mut a = mem::zeroed::<x::XSetWindowAttributes>();
            a.override_redirect = 1;
            a.event_mask = x::EnterWindowMask | x::LeaveWindowMask | x::ButtonPressMask;
            (self.lib.XCreateWindow)(
                self.d,
                self.root,
                0,
                0,
                1,
                1,
                0,
                0,
                x::InputOnly as u32,
                ptr::null_mut(),
                x::CWOverrideRedirect | x::CWEventMask,
                &mut a,
            )
        }
    }
    pub fn place(&self, id: u64, x: i32, y: i32, w: i32, h: i32) {
        unsafe {
            (self.lib.XMoveResizeWindow)(self.d, id, x, y, w as u32, h as u32);
        }
    }
    pub fn map(&self, id: u64) {
        unsafe {
            (self.lib.XMapRaised)(self.d, id);
        }
    }
    pub fn unmap(&self, id: u64) {
        unsafe {
            (self.lib.XUnmapWindow)(self.d, id);
        }
    }
    pub fn cursor(&self, id: u64, active: bool) {
        unsafe {
            (self.lib.XDefineCursor)(self.d, id, if active { self.hand } else { self.arrow });
        }
    }
    pub fn focus(&self, id: u64) {
        unsafe {
            (self.lib.XSetInputFocus)(self.d, id, x::RevertToPointerRoot, x::CurrentTime);
        }
    }
    pub fn focused(&self) -> u64 {
        unsafe {
            let (mut id, mut r) = (0, 0);
            (self.lib.XGetInputFocus)(self.d, &mut id, &mut r);
            id
        }
    }
    pub fn wait(&self, ms: i32) {
        unsafe {
            (self.lib.XFlush)(self.d);
            if (self.lib.XPending)(self.d) > 0 {
                return;
            }
            let mut p = libc::pollfd {
                fd: (self.lib.XConnectionNumber)(self.d),
                events: libc::POLLIN,
                revents: 0,
            };
            libc::poll(&mut p, 1, ms);
        }
    }
    pub fn event(&self) -> Option<x::XEvent> {
        unsafe {
            if (self.lib.XPending)(self.d) == 0 {
                return None;
            }
            let mut e = mem::zeroed();
            (self.lib.XNextEvent)(self.d, &mut e);
            Some(e)
        }
    }
    pub fn shape(&self, id: u64, input_id: u64, w: i32, h: i32, k: f64, p: f64, expanded: bool) {
        unsafe {
            let hh = if expanded {
                (52. * k).ceil() as i32
            } else {
                (7. * k).ceil() as i32
            };
            let ww = (if expanded { 84. } else { 76. } * k).round() as i32;
            let mut input = x::XRectangle {
                x: ((w - ww) / 2) as i16,
                y: (h - hh) as i16,
                width: ww as u16,
                height: hh as u16,
            };
            XShapeCombineRectangles(self.d, input_id, 2, 0, 0, &mut input, 1, 0, 0);
            if !self.alpha {
                let t = ui::dock_ease(p);
                let bw = (28. + 48. * t) * k;
                let bh = (3. + 35. * t) * k;
                let r = bh * 0.5;
                let mut rows = Vec::new();
                for j in 0..bh.ceil() as i32 {
                    let y = h as f64 - (3. + 5. * t) * k - bh + j as f64;
                    let top = (r * r - (j as f64 + 0.5 - r).powi(2)).max(0.).sqrt();
                    let half = bw * 0.5 - r + top;
                    rows.push(x::XRectangle {
                        x: (w as f64 * 0.5 - half).round() as i16,
                        y: y.round() as i16,
                        width: (2. * half).round() as u16,
                        height: 1,
                    });
                }
                XShapeCombineRectangles(
                    self.d,
                    id,
                    0,
                    0,
                    0,
                    rows.as_mut_ptr(),
                    rows.len() as i32,
                    0,
                    0,
                );
            }
        }
    }
}
// Present each frame in one operation, even on a desktop without composition.
pub struct Buffer<'a> {
    server: &'a Server,
    pix: u64,
    window: u64,
    gc: x::GC,
    pub surface: Option<Surface>,
    pub w: i32,
    pub h: i32,
}
impl<'a> Buffer<'a> {
    pub fn new(s: &'a Server, window: u64, w: i32, h: i32) -> Self {
        unsafe {
            let pix = (s.lib.XCreatePixmap)(s.d, window, w as u32, h as u32, s.depth as u32);
            let gc = (s.lib.XCreateGC)(s.d, window, 0, ptr::null_mut());
            (s.lib.XSetGraphicsExposures)(s.d, gc, 0);
            let surface = Some(Surface::x11(s.d, pix, s.visual, w, h));
            Self {
                server: s,
                pix,
                window,
                gc,
                surface,
                w,
                h,
            }
        }
    }
    pub fn ctx(&self) -> crate::draw::Ctx {
        self.surface.as_ref().unwrap().ctx()
    }
    pub fn present(&self) {
        unsafe {
            let s = self.server;
            self.surface.as_ref().unwrap().flush();
            (s.lib.XCopyArea)(
                s.d,
                self.pix,
                self.window,
                self.gc,
                0,
                0,
                self.w as u32,
                self.h as u32,
                0,
                0,
            );
        }
    }
}
impl Drop for Buffer<'_> {
    fn drop(&mut self) {
        unsafe {
            self.surface.take();
            let s = self.server;
            (s.lib.XFreePixmap)(s.d, self.pix);
            (s.lib.XFreeGC)(s.d, self.gc);
        }
    }
}

pub fn background(s: &Server, m: Monitor, disable: bool) -> Option<Surface> {
    if disable
        || env::var("XDG_SESSION_TYPE").is_ok_and(|v| v == "wayland")
        || env::var_os("WAYLAND_DISPLAY").is_some()
    {
        return None;
    }
    // Only a temporary in-memory, downsampled image of the monitor is retained.
    let factor = 8;
    let (w, h) = (
        ((m.w + factor - 1) / factor) as usize,
        ((m.h + factor - 1) / factor) as usize,
    );
    let mut data = vec![0u32; w * h];
    unsafe {
        let img = (s.lib.XGetImage)(
            s.d,
            s.root,
            m.x,
            m.y,
            m.w as u32,
            m.h as u32,
            !0,
            x::ZPixmap,
        );
        if img.is_null() {
            return None;
        }
        if (*img).bits_per_pixel != 32 || (*img).red_mask != 0xff0000 || (*img).blue_mask != 0xff {
            (s.lib.XDestroyImage)(img);
            return None;
        }
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0u32; 3];
                for dy in [1, 5] {
                    for dx in [1, 5] {
                        let yy = (y as i32 * 8 + dy).min(m.h - 1);
                        let xx = (x as i32 * 8 + dx).min(m.w - 1);
                        let p = (*img)
                            .data
                            .add((yy * (*img).bytes_per_line + xx * 4) as usize)
                            .cast::<u32>()
                            .read_unaligned();
                        for i in 0..3 {
                            sum[i] += (p >> (8 * i)) & 255;
                        }
                    }
                }
                data[y * w + x] = 0xff000000 | (sum[2] / 4 << 16) | (sum[1] / 4 << 8) | sum[0] / 4;
            }
        }
        (s.lib.XDestroyImage)(img);
    }
    let mut tmp = data.clone();
    let radius = (2.5 * m.k).round() as i32;
    for _ in 0..3 {
        for vertical in [false, true] {
            for y in 0..h {
                for x in 0..w {
                    let mut ch = [0u32; 3];
                    for i in -radius..=radius {
                        let idx = if vertical {
                            (y as i32 + i).clamp(0, h as i32 - 1) as usize * w + x
                        } else {
                            y * w + (x as i32 + i).clamp(0, w as i32 - 1) as usize
                        };
                        let p = data[idx];
                        for k in 0..3 {
                            ch[k] += (p >> (8 * k)) & 255;
                        }
                    }
                    let count = (radius * 2 + 1) as u32;
                    tmp[y * w + x] =
                        0xff000000 | (ch[2] / count << 16) | (ch[1] / count << 8) | ch[0] / count;
                }
            }
            mem::swap(&mut data, &mut tmp);
        }
    }
    Some(Surface::pixels(w as i32, h as i32, &data))
}
