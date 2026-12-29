//! From a place on the tablet to a place on the screen.
use crate::{config::Area, protocol::{HEIGHT_MM, MAX_X, MAX_Y, WIDTH_MM}};
use super::events::FINE;

/// Part of the desktop, where 0 to 1 is all of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }
impl Rect { pub const ALL: Rect = Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 }; }

/// Where the pen lands, for the devices that the desktop can't map by itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mapping { pub pen: Rect, pub focused: Rect }
impl Default for Mapping { fn default() -> Self { Mapping { pen: Rect::ALL, focused: Rect::ALL } } }

/// Tablet position to a position on the virtual pen, whose full range covers the screen.
pub fn map_area(a: &Area, x: f64, y: f64) -> (f64, f64) {
    let u = ((x / f64::from(MAX_X) * WIDTH_MM - a.x) / a.width).clamp(0.0, 1.0);
    let v = ((y / f64::from(MAX_Y) * HEIGHT_MM - a.y) / a.height).clamp(0.0, 1.0);
    let (u, v) = match a.rotation { 90 => (1.0 - v, u), 180 => (1.0 - u, 1.0 - v), 270 => (v, 1.0 - u), _ => (u, v) };
    (u * f64::from(MAX_X), v * f64::from(MAX_Y))
}

/// A place on the desktop as a place on one screen, in the finger's range.
pub(super) fn on_screen(screen: Rect, at: (f64, f64)) -> (i32, i32) {
    let f = |v: f64, from: f64, size: f64| (((v - from) / size).clamp(0.0, 1.0) * f64::from(FINE)).round() as i32;
    (f(at.0, screen.x, screen.w), f(at.1, screen.y, screen.h))
}
