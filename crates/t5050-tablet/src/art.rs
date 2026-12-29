//! Pictures of the tablet and the pen, drawn to look like the real ones: a black
//! slab with a silver strip of keys around a metal dial, and a tapered pen with
//! a gold ring.
use gtk::{cairo::{self, Context, LinearGradient}, gdk::RGBA};
use std::f64::consts::{PI, TAU};

/// Width divided by height.
pub const RATIO: f64 = 1.74;

#[derive(Clone, Copy)]
pub struct Tablet { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }

/// What is happening on the tablet right now.
#[derive(Clone, Copy, Default)]
pub struct Look { pub lit: u8, pub dial_lit: bool, pub dial_angle: f64, pub chosen_key: Option<u8>, pub chosen_dial: bool }

impl Tablet {
    /// The largest tablet that fits in a space, in its middle.
    pub fn fit(x: f64, y: f64, w: f64, h: f64) -> Tablet {
        let tw = w.min(h * RATIO);
        let th = tw / RATIO;
        Tablet { x: x + (w - tw) / 2.0, y: y + (h - th) / 2.0, w: tw, h: th }
    }
    /// Key 0 is at the top. There are four above the dial and four below.
    pub fn key(&self, i: u8) -> (f64, f64, f64, f64) {
        let h = 0.0738 * self.h;
        let top = if i < 4 { 0.08 } else { 0.625 } * self.h;
        (self.x + 0.0535 * self.w, self.y + top + f64::from(i % 4) * h, 0.042 * self.w, h)
    }
    pub fn dial(&self) -> (f64, f64, f64) { (self.x + 0.0745 * self.w, self.y + 0.5 * self.h, 0.047 * self.w) }
    /// Between the corner marks, where the pen works.
    pub fn active(&self) -> (f64, f64, f64, f64) { (self.x + 0.19 * self.w, self.y + 0.115 * self.h, 0.735 * self.w, 0.77 * self.h) }

    /// Everything that never moves.
    pub fn draw_body(&self, cr: &Context) {
        let Tablet { x, y, w, h } = *self;
        let r = 0.036 * w;
        for i in 0..12 {
            let g = f64::from(i) * 1.5;
            rounded(cr, x - g + 2.0, y - g + 8.0, w + 2.0 * g - 4.0, h + 2.0 * g - 4.0, r + g);
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.022);
            let _ = cr.fill();
        }
        rounded(cr, x, y, w, h, r);
        fill(cr, (x, y), (x + w * 0.25, y + h), &[(0.0, 0x46484b), (0.45, 0x353739), (1.0, 0x27282a)]);
        rounded(cr, x + 0.75, y + 0.75, w - 1.5, h - 1.5, r - 0.75);
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.16);
        cr.set_line_width(1.2);
        let _ = cr.stroke();
        // The drawing surface is a very slightly raised sheet.
        rounded(cr, x + 0.135 * w, y + 0.026 * h, 0.853 * w, 0.948 * h, r * 0.6);
        fill(cr, (x, y), (x, y + h), &[(0.0, 0x3b3d40), (1.0, 0x333537)]);
        rounded(cr, x + 0.135 * w, y + 0.026 * h, 0.853 * w, 0.948 * h, r * 0.6);
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.35);
        cr.set_line_width(1.0);
        let _ = cr.stroke();

        let (ax, ay, aw, ah) = self.active();
        let arm = 0.018 * w;
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.6);
        cr.set_line_width(1.3);
        for (cx, cy, dx, dy) in [(ax, ay, 1.0, 1.0), (ax + aw, ay, -1.0, 1.0), (ax + aw, ay + ah, -1.0, -1.0), (ax, ay + ah, 1.0, -1.0)] {
            cr.move_to(cx + dx * arm, cy);
            cr.line_to(cx + dx * 3.0, cy);
            cr.curve_to(cx, cy, cx, cy, cx, cy + dy * 3.0);
            cr.line_to(cx, cy + dy * arm);
            let _ = cr.stroke();
        }
        for (cx, cy) in [(ax + aw / 2.0, ay), (ax + aw / 2.0, ay + ah), (ax, ay + ah / 2.0), (ax + aw, ay + ah / 2.0)] {
            cr.arc(cx, cy, 1.2, 0.0, TAU);
            let _ = cr.fill();
        }

        // The silver strip, wider around the dial.
        let (dx, dy, dr) = self.dial();
        rounded(cr, x + 0.0435 * w, y + 0.036 * h, 0.062 * w, 0.928 * h, 0.012 * w);
        cr.new_sub_path();
        cr.arc(dx, dy, dr * 1.13, 0.0, TAU);
        fill(cr, (x + 0.02 * w, y), (x + 0.13 * w, y + h * 0.4), &[(0.0, 0x8b8e92), (0.35, 0xb7babd), (0.6, 0xa3a6a9), (1.0, 0x85888b)]);
        for first in [0, 4] {
            let (kx, ky, kw, kh) = self.key(first);
            rounded(cr, kx - 2.0, ky - 2.0, kw + 4.0, kh * 4.0 + 4.0, 0.009 * w);
            cr.set_source_rgb(0.09, 0.092, 0.096);
            let _ = cr.fill();
        }
    }

    /// The keys and the dial, which light up and turn.
    pub fn draw_controls(&self, cr: &Context, look: Look, accent: &RGBA) {
        for i in 0..8 {
            let (x, y, w, h) = self.key(i);
            let on = look.lit >> i & 1 != 0;
            rounded(cr, x + 0.5, y + 1.0, w - 1.0, h - 2.0, 0.006 * self.w);
            if on { set(cr, accent, 1.0); let _ = cr.fill(); }
            else { fill(cr, (x, y), (x, y + h), &[(0.0, 0x4a4c50), (0.12, 0x3c3e41), (1.0, 0x2e3032)]); }
            // The small dimple in each key.
            let (cx, cy, r) = (x + w / 2.0, y + h / 2.0, h * 0.17);
            cr.arc(cx, cy, r, 0.0, TAU);
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.35);
            let _ = cr.fill();
            cr.arc(cx, cy, r, 0.15 * PI, 0.85 * PI);
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.22);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            if look.chosen_key == Some(i) {
                rounded(cr, x - 1.0, y - 0.5, w + 2.0, h + 1.0, 0.008 * self.w);
                set(cr, accent, 1.0);
                cr.set_line_width(2.5);
                let _ = cr.stroke();
            }
        }
        let (cx, cy, r) = self.dial();
        for i in 0..5 {
            cr.arc(cx + 0.5, cy + 2.0, r + f64::from(i), 0.0, TAU);
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.10);
            let _ = cr.fill();
        }
        metal(cr, cx, cy, r, 0.93);
        cr.arc(cx, cy, r - 0.5, 0.0, TAU);
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.35);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
        cr.set_source_rgba(0.12, 0.12, 0.13, 0.75);
        cr.set_line_width((r * 0.045).max(1.0));
        for i in 0..24 {
            let a = look.dial_angle + f64::from(i) * TAU / 24.0;
            cr.move_to(cx + a.cos() * r * 0.76, cy + a.sin() * r * 0.76);
            cr.line_to(cx + a.cos() * r * 0.90, cy + a.sin() * r * 0.90);
            let _ = cr.stroke();
        }
        cr.arc(cx, cy, r * 0.5, 0.0, TAU);
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.4);
        let _ = cr.fill();
        if look.dial_lit { cr.arc(cx, cy, r * 0.46, 0.0, TAU); set(cr, accent, 1.0); let _ = cr.fill(); } else { metal(cr, cx, cy, r * 0.46, 1.0); }
        if look.chosen_dial {
            cr.arc(cx, cy, r + 2.5, 0.0, TAU);
            set(cr, accent, 1.0);
            cr.set_line_width(2.5);
            let _ = cr.stroke();
        }
    }
}

/// The pen, with its tip at a point.
pub struct Pen { pub tip: (f64, f64), /** Radians, from the tip towards the end. */ pub angle: f64, pub length: f64, /** How far the tip is above the surface. */ pub lift: f64, pub near_lit: bool, pub far_lit: bool, pub near_chosen: bool, pub far_chosen: bool }

/// Distance from the tip and half the width, as parts of the length.
const OUTLINE: [(f64, f64); 7] = [(0.022, 0.0065), (0.135, 0.028), (0.24, 0.036), (0.36, 0.0345), (0.52, 0.029), (0.8, 0.0235), (0.985, 0.0205)];
/// Where the two buttons start and end along the pen.
pub const NEAR: (f64, f64) = (0.182, 0.262);
pub const FAR: (f64, f64) = (0.272, 0.352);

impl Pen {
    /// A place along the pen, in the picture.
    pub fn along(&self, t: f64) -> (f64, f64) { (self.tip.0 + self.angle.cos() * t * self.length, self.tip.1 + self.angle.sin() * t * self.length - self.lift) }

    /// The shadow falls only on `surface`, if there is one.
    pub fn draw(&self, cr: &Context, accent: &RGBA, surface: Option<&Tablet>) {
        let _ = cr.save();
        if let Some(t) = surface { rounded(cr, t.x, t.y, t.w, t.h, 0.036 * t.w); cr.clip(); }
        let l = self.length;
        // Each layer is flattened first, so that its outline doesn't show through.
        for i in 0..8 {
            let _ = cr.save();
            cr.push_group();
            cr.translate(self.tip.0 + 3.0 + self.lift * 0.7, self.tip.1 + 4.0 + self.lift * 0.5);
            cr.rotate(self.angle + 0.045);
            body(cr, l);
            cr.set_source_rgb(0.0, 0.0, 0.0);
            cr.set_line_width(f64::from(i) * 2.0 + self.lift * 0.2);
            cr.set_line_join(cairo::LineJoin::Round);
            let _ = cr.fill_preserve();
            let _ = cr.stroke();
            if cr.pop_group_to_source().is_ok() { let _ = cr.paint_with_alpha(0.05); }
            let _ = cr.restore();
        }
        let _ = cr.restore();
        let _ = cr.save();
        cr.translate(self.tip.0, self.tip.1 - self.lift);
        cr.rotate(self.angle);
        // Light comes from above whichever way the pen points.
        let up = if self.angle.cos() >= 0.0 { -1.0 } else { 1.0 };
        let across = |v: f64| (0.0, v * up * 0.036 * l);
        cr.move_to(0.0, 0.0);
        cr.curve_to(0.0, -0.005 * l, 0.01 * l, -0.0055 * l, 0.024 * l, -0.0062 * l);
        cr.line_to(0.024 * l, 0.0062 * l);
        cr.curve_to(0.01 * l, 0.0055 * l, 0.0, 0.005 * l, 0.0, 0.0);
        fill(cr, across(0.2), across(-0.2), &[(0.0, 0x9a9da1), (1.0, 0x4c4f53)]);
        body(cr, l);
        fill(cr, across(1.0), across(-1.0), &[(0.0, 0x1b1c1e), (0.22, 0x5a5d61), (0.4, 0x2d2f31), (0.75, 0x141516), (1.0, 0x08090a)]);
        // Gold ring.
        let half = 0.0312 * l;
        cr.rectangle(0.452 * l, -half, 0.0085 * l, 2.0 * half);
        fill(cr, across(1.0), across(-1.0), &[(0.0, 0x8a6a25), (0.25, 0xf6df9a), (0.5, 0xc99a3c), (1.0, 0x6e5218)]);
        // End cap seam.
        cr.move_to(0.955 * l, -0.0208 * l);
        cr.line_to(0.955 * l, 0.0208 * l);
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.18);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
        // The button plate sits towards the light.
        let mid = up * 0.004 * l;
        rounded(cr, 0.17 * l, mid - 0.0135 * l, 0.194 * l, 0.027 * l, 0.0135 * l);
        fill(cr, across(0.5), across(-0.4), &[(0.0, 0xc3c6c9), (0.5, 0x94979a), (1.0, 0x6f7275)]);
        for ((from, to), lit, chosen) in [(NEAR, self.near_lit, self.near_chosen), (FAR, self.far_lit, self.far_chosen)] {
            rounded(cr, from * l, mid - 0.0092 * l, (to - from) * l, 0.0184 * l, 0.0085 * l);
            if lit { set(cr, accent, 1.0); let _ = cr.fill_preserve(); }
            else {
                let g = LinearGradient::new(0.0, mid + up * 0.0092 * l, 0.0, mid - up * 0.0092 * l);
                stops(&g, &[(0.0, 0x4b4e52), (1.0, 0x1d1e20)]);
                if cr.set_source(&g).is_ok() { let _ = cr.fill_preserve(); }
            }
            if chosen { set(cr, accent, 1.0); cr.set_line_width((0.006 * l).max(2.0)); let _ = cr.stroke(); } else { cr.new_path(); }
        }
        let _ = cr.restore();
    }
}

fn body(cr: &Context, l: f64) {
    cr.new_path();
    for side in [-1.0, 1.0] {
        let p: Vec<(f64, f64)> = if side < 0.0 { OUTLINE.to_vec() } else { OUTLINE.iter().rev().copied().collect() };
        if side < 0.0 { cr.move_to(p[0].0 * l, side * p[0].1 * l); }
        else { let (u, v) = p[0]; cr.curve_to((u + 0.018) * l, -v * l, (u + 0.018) * l, v * l, u * l, v * l); }
        for q in p.windows(2) {
            let third = (q[1].0 - q[0].0) / 3.0;
            cr.curve_to((q[0].0 + third) * l, side * (q[0].1 + (q[1].1 - q[0].1) * 0.45) * l, (q[1].0 - third) * l, side * (q[1].1 + (q[0].1 - q[1].1) * 0.1) * l, q[1].0 * l, side * q[1].1 * l);
        }
    }
    cr.close_path();
}

/// A soft light around a point.
pub fn glow(cr: &Context, at: (f64, f64), r: f64, c: &RGBA, alpha: f64) {
    let g = cairo::RadialGradient::new(at.0, at.1, 0.0, at.0, at.1, r);
    let (red, green, blue) = (c.red().into(), c.green().into(), c.blue().into());
    g.add_color_stop_rgba(0.0, red, green, blue, alpha);
    g.add_color_stop_rgba(0.45, red, green, blue, alpha * 0.45);
    g.add_color_stop_rgba(1.0, red, green, blue, 0.0);
    if cr.set_source(&g).is_ok() { cr.arc(at.0, at.1, r, 0.0, TAU); let _ = cr.fill(); }
}

/// Turned metal: thin wedges that catch the light in two places.
fn metal(cr: &Context, cx: f64, cy: f64, r: f64, bright: f64) {
    cr.arc(cx, cy, r, 0.0, TAU);
    cr.set_source_rgb(0.72 * bright, 0.73 * bright, 0.74 * bright);
    let _ = cr.fill();
    let n = 72;
    for i in 0..n {
        let a = f64::from(i) * TAU / f64::from(n);
        let shine = 0.5 + 0.5 * (2.0 * (a + 0.9)).cos();
        let v = (0.60 + 0.38 * shine.powi(2)) * bright;
        cr.move_to(cx, cy);
        cr.arc(cx, cy, r, a - 0.01, a + TAU / f64::from(n) + 0.02);
        cr.set_source_rgb(v, v * 1.003, v * 1.01);
        let _ = cr.fill();
    }
}

pub fn rounded(cr: &Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 1.5 * PI);
    cr.close_path();
}
fn stops(g: &LinearGradient, colours: &[(f64, u32)]) {
    for (at, c) in colours {
        let part = |shift: u32| f64::from(c >> shift & 0xff) / 255.0;
        g.add_color_stop_rgb(*at, part(16), part(8), part(0));
    }
}
fn fill(cr: &Context, from: (f64, f64), to: (f64, f64), colours: &[(f64, u32)]) {
    let g = LinearGradient::new(from.0, from.1, to.0, to.1);
    stops(&g, colours);
    if cr.set_source(&g).is_ok() { let _ = cr.fill(); }
}
pub fn set(cr: &Context, c: &RGBA, alpha: f64) { cr.set_source_rgba(c.red().into(), c.green().into(), c.blue().into(), alpha); }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parts_stay_on_the_tablet_and_apart() {
        let t = Tablet::fit(10.0, 20.0, 700.0, 300.0);
        assert!((t.w / t.h - RATIO).abs() < 1e-9 && t.h <= 300.0 && t.x >= 10.0);
        let (_, dy, dr) = t.dial();
        assert!(t.key(3).1 + t.key(3).3 < dy - dr && t.key(4).1 > dy + dr);
        for i in 0..8 { let (x, y, w, h) = t.key(i); assert!(x > t.x && y > t.y && x + w < t.active().0 && y + h < t.y + t.h); }
        let (ax, ay, aw, ah) = t.active();
        assert!(ax + aw < t.x + t.w && ay + ah < t.y + t.h);
    }
}
