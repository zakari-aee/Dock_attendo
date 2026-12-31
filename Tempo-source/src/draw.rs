// Small RAII bindings to the stable Cairo and FreeType ABIs used on Ubuntu.
use std::{
    f64::consts::{PI, TAU},
    ffi::{c_void, CString},
    ptr,
};
use x11_dl::xlib::{Display, Drawable, Visual};
type Ptr = *mut c_void;
#[link(name = "libcairo.so.2", kind = "dylib", modifiers = "+verbatim")]
extern "C" {
    fn cairo_image_surface_create(fmt: i32, w: i32, h: i32) -> Ptr;
    fn cairo_image_surface_get_data(s: Ptr) -> *mut u8;
    fn cairo_surface_mark_dirty(s: Ptr);
    fn cairo_surface_flush(s: Ptr);
    fn cairo_surface_status(s: Ptr) -> i32;
    fn cairo_xlib_surface_create(
        d: *mut Display,
        drawable: Drawable,
        v: *mut Visual,
        w: i32,
        h: i32,
    ) -> Ptr;
    fn cairo_surface_destroy(s: Ptr);
    fn cairo_create(s: Ptr) -> Ptr;
    fn cairo_destroy(c: Ptr);
    fn cairo_save(c: Ptr);
    fn cairo_restore(c: Ptr);
    fn cairo_set_source_rgba(c: Ptr, r: f64, g: f64, b: f64, a: f64);
    fn cairo_set_source_surface(c: Ptr, s: Ptr, x: f64, y: f64);
    fn cairo_set_source(c: Ptr, p: Ptr);
    fn cairo_set_operator(c: Ptr, op: i32);
    fn cairo_paint_with_alpha(c: Ptr, a: f64);
    fn cairo_paint(c: Ptr);
    fn cairo_translate(c: Ptr, x: f64, y: f64);
    fn cairo_scale(c: Ptr, x: f64, y: f64);
    fn cairo_move_to(c: Ptr, x: f64, y: f64);
    fn cairo_line_to(c: Ptr, x: f64, y: f64);
    fn cairo_set_line_cap(c: Ptr, k: i32);
    fn cairo_set_line_width(c: Ptr, w: f64);
    fn cairo_new_sub_path(c: Ptr);
    fn cairo_close_path(c: Ptr);
    fn cairo_arc(c: Ptr, x: f64, y: f64, r: f64, a: f64, b: f64);
    fn cairo_fill(c: Ptr);
    fn cairo_clip(c: Ptr);
    fn cairo_stroke(c: Ptr);
    fn cairo_ft_font_face_create_for_ft_face(f: Ptr, flags: i32) -> Ptr;
    fn cairo_set_font_face(c: Ptr, f: Ptr);
    fn cairo_set_font_size(c: Ptr, size: f64);
    fn cairo_text_extents(c: Ptr, t: *const i8, m: *mut f64);
    fn cairo_show_text(c: Ptr, t: *const i8);
    fn cairo_pattern_create_linear(x: f64, y: f64, x2: f64, y2: f64) -> Ptr;
    fn cairo_pattern_create_radial(x: f64, y: f64, r: f64, x2: f64, y2: f64, r2: f64) -> Ptr;
    fn cairo_pattern_add_color_stop_rgba(p: Ptr, t: f64, r: f64, g: f64, b: f64, a: f64);
    fn cairo_pattern_destroy(p: Ptr);
    fn cairo_pattern_set_extend(p: Ptr, e: i32);
    fn cairo_get_source(c: Ptr) -> Ptr;
}
#[link(name = "libfreetype.so.6", kind = "dylib", modifiers = "+verbatim")]
extern "C" {
    fn FT_Init_FreeType(lib: *mut Ptr) -> i32;
    fn FT_New_Memory_Face(lib: Ptr, bytes: *const u8, len: i64, idx: i64, face: *mut Ptr) -> i32;
}
// The two memory fonts live for the process lifetime and are reused by every frame.
thread_local! {static FONTS:[Ptr;2]=unsafe{
    let mut lib=ptr::null_mut();
    assert_eq!(FT_Init_FreeType(&mut lib),0);
    let bytes:[&'static [u8];2]=[include_bytes!("../assets/Inter-Medium.otf"),include_bytes!("../assets/Inter-SemiBold.otf")];
    bytes.map(|data|{let mut face=ptr::null_mut();assert_eq!(FT_New_Memory_Face(lib,data.as_ptr(),data.len() as i64,0,&mut face),0);
    cairo_ft_font_face_create_for_ft_face(face,2)})
};}
pub struct Surface(Ptr);
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe { cairo_surface_destroy(self.0) }
    }
}
impl Surface {
    fn wrap(p: Ptr) -> Self {
        unsafe {
            assert_eq!(cairo_surface_status(p), 0);
        }
        Self(p)
    }
    pub unsafe fn x11(
        d: *mut Display,
        w: Drawable,
        v: *mut Visual,
        width: i32,
        height: i32,
    ) -> Self {
        Self::wrap(cairo_xlib_surface_create(d, w, v, width, height))
    }
    pub fn image(w: i32, h: i32) -> Self {
        unsafe { Self::wrap(cairo_image_surface_create(0, w, h)) }
    }
    pub fn pixels(w: i32, h: i32, p: &[u32]) -> Self {
        assert_eq!(p.len(), w as usize * h as usize);
        let s = Self::image(w, h);
        unsafe {
            cairo_surface_flush(s.0);
            ptr::copy_nonoverlapping(
                p.as_ptr(),
                cairo_image_surface_get_data(s.0).cast(),
                p.len(),
            );
            cairo_surface_mark_dirty(s.0);
        }
        s
    }
    pub fn flush(&self) {
        unsafe { cairo_surface_flush(self.0) }
    }
    pub fn ctx(&self) -> Ctx {
        unsafe {
            let c = cairo_create(self.0);
            cairo_set_line_cap(c, 1);
            Ctx(c)
        }
    }
}
pub struct Ctx(Ptr);
impl Drop for Ctx {
    fn drop(&mut self) {
        unsafe { cairo_destroy(self.0) }
    }
}
fn rgb(c: u32) -> [f64; 3] {
    [
        ((c >> 16) & 255) as f64 / 255.,
        ((c >> 8) & 255) as f64 / 255.,
        (c & 255) as f64 / 255.,
    ]
}
impl Ctx {
    pub fn color(&self, k: u32, a: f64) {
        let [r, g, b] = rgb(k);
        unsafe { cairo_set_source_rgba(self.0, r, g, b, a) }
    }
    pub fn save(&self) {
        unsafe { cairo_save(self.0) }
    }
    pub fn restore(&self) {
        unsafe { cairo_restore(self.0) }
    }
    pub fn translate(&self, x: f64, y: f64) {
        unsafe { cairo_translate(self.0, x, y) }
    }
    pub fn scale(&self, k: f64) {
        unsafe { cairo_scale(self.0, k, k) }
    }
    pub fn clip(&self) {
        unsafe { cairo_clip(self.0) }
    }
    pub fn stroke(&self, w: f64) {
        unsafe {
            cairo_set_line_width(self.0, w);
            cairo_stroke(self.0)
        }
    }
    pub fn fill(&self) {
        unsafe { cairo_fill(self.0) }
    }
    pub fn paint(&self, a: f64) {
        unsafe { cairo_paint_with_alpha(self.0, a) }
    }
    pub fn replace(&self) {
        unsafe {
            cairo_set_operator(self.0, 1);
            cairo_paint(self.0);
            cairo_set_operator(self.0, 2);
        }
    }
    pub fn image(&self, s: &Surface, x: f64, y: f64) {
        unsafe { cairo_set_source_surface(self.0, s.0, x, y) }
    }
    pub fn extend(&self) {
        unsafe { cairo_pattern_set_extend(cairo_get_source(self.0), 3) }
    }
    pub fn line(&self, x: f64, y: f64, xx: f64, yy: f64, w: f64) {
        unsafe {
            cairo_move_to(self.0, x, y);
            cairo_line_to(self.0, xx, yy);
        }
        self.stroke(w)
    }
    pub fn arc(&self, x: f64, y: f64, r: f64, a: f64, b: f64) {
        unsafe {
            cairo_new_sub_path(self.0);
            cairo_arc(self.0, x, y, r, a, b);
        }
    }
    pub fn dot(&self, x: f64, y: f64, r: f64) {
        self.arc(x, y, r, 0., TAU);
        self.fill()
    }
    pub fn round(&self, x: f64, y: f64, w: f64, h: f64, r: f64) {
        let r = r.min(w / 2.).min(h / 2.);
        unsafe {
            cairo_new_sub_path(self.0);
            for (i, (cx, cy)) in [
                (x + w - r, y + r),
                (x + w - r, y + h - r),
                (x + r, y + h - r),
                (x + r, y + r),
            ]
            .into_iter()
            .enumerate()
            {
                cairo_arc(
                    self.0,
                    cx,
                    cy,
                    r,
                    (i as f64 - 1.) * PI / 2.,
                    i as f64 * PI / 2.,
                );
            }
            cairo_close_path(self.0);
        }
    }
    fn stops(&self, p: Ptr, stops: &[(f64, u32, f64)]) {
        unsafe {
            for &(t, k, a) in stops {
                let [r, g, b] = rgb(k);
                cairo_pattern_add_color_stop_rgba(p, t, r, g, b, a)
            }
            cairo_set_source(self.0, p);
            cairo_pattern_destroy(p);
        }
    }
    pub fn gradient(&self, x: f64, y: f64, xx: f64, yy: f64, s: &[(f64, u32, f64)]) {
        unsafe { self.stops(cairo_pattern_create_linear(x, y, xx, yy), s) }
    }
    pub fn glow(&self, x: f64, y: f64, r: f64, k: u32, a: f64) {
        unsafe {
            self.stops(
                cairo_pattern_create_radial(x, y, 0., x, y, r),
                &[(0., k, a), (1., k, 0.)],
            )
        }
        self.dot(x, y, r);
    }
    pub fn text(&self, t: &str, x: f64, y: f64, size: f64, bold: bool, align: f64) {
        let t = CString::new(t).unwrap();
        let mut m = [0.; 6];
        unsafe {
            FONTS.with(|f| cairo_set_font_face(self.0, f[bold as usize]));
            cairo_set_font_size(self.0, size);
            cairo_text_extents(self.0, t.as_ptr(), m.as_mut_ptr());
            cairo_move_to(self.0, x - m[4] * align, y + size * 0.36);
            cairo_show_text(self.0, t.as_ptr());
        }
    }
}
