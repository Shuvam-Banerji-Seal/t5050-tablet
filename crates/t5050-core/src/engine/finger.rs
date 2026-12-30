//! The pen as a finger on a phone, for everything that isn't drawing.
use super::{Engine, Output, events::*, mapping::{Rect, on_screen}};
use crate::{config::Control, protocol::{MAX_X, MAX_Y, Pen}};
use std::time::{Duration, Instant};

/// What the tip is doing while the pen acts like a finger.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Contact {
    #[default]
    None,
    /// Down, but it could still become a tap, a drag or a long press.
    Undecided { from: (i32, i32), at: (f64, f64), since: Instant },
    Scrolling { screen: Rect },
    Selecting,
    /// Already did its job. Wait for the tip to lift.
    Done,
}
/// The last tap, by its place on the desktop and on the tablet.
#[derive(Clone, Copy)]
pub(super) struct Tap { when: Instant, place: (f64, f64), pen: (i32, i32) }
/// Moving further than this turns a tap into a drag: 1.5 mm, in tablet units.
const SLOP: f64 = 106.0;
/// A second tap this soon and this close lands on the same spot as the first, because
/// apps only take it for a double click if the pointer hardly moved.
const AGAIN: Duration = Duration::from_millis(450);
const NEARBY: f64 = 250.0;

impl Engine {
    /// The pen as a finger: tap to click, drag to scroll, hold for a right click,
    /// and drag with the near-tip button down to select.
    pub(super) fn touch(&mut self, pen: Pen, now: Instant, out: &mut impl Output) {
        self.resting = pen.near.then_some(pen);
        let held = pen.near && pen.near_tip_button;
        match self.select {
            None if held => self.select = Some(false),
            Some(used) if !held => {
                self.select = None;
                // Pressed and let go without selecting: do what the button is set to.
                if !used && pen.near {
                    self.press(Control::PenNearTip, out);
                    self.let_go(Control::PenNearTip, out);
                }
            }
            _ => {}
        }
        // Scrolling takes a lighter touch than drawing, so it teaches nothing about pressure.
        let tip = pen.near && self.pressure(&pen, false) > 0;
        if !pen.near {
            if matches!(self.contact, Contact::Undecided { .. }) { self.tap(now, out); }
            self.end_contact(out);
            self.lift(out);
            return;
        }
        let (x, y) = self.place(&pen);
        let r = self.mapping.pen;
        let at = (r.x + x / f64::from(MAX_X) * r.w, r.y + y / f64::from(MAX_Y) * r.h);
        match self.contact {
            Contact::None if !tip => self.point(at, out),
            Contact::None => {
                let again = self.tapped.filter(|t| now.duration_since(t.when) <= AGAIN && f64::from(pen.x - t.pen.0).hypot(f64::from(pen.y - t.pen.1)) <= NEARBY);
                self.point(again.map_or(at, |t| t.place), out);
                self.contact = if let Some(used) = &mut self.select {
                    *used = true;
                    out.emit(Device::Pointer, &[(EV_KEY, BTN_LEFT, 1)]);
                    Contact::Selecting
                } else {
                    Contact::Undecided { from: (pen.x, pen.y), at, since: now }
                };
            }
            Contact::Undecided { from, at: start, since } => {
                if !tip {
                    self.tap(now, out);
                } else if f64::from(pen.x - from.0).hypot(f64::from(pen.y - from.1)) > SLOP {
                    let screen = self.mapping.focused;
                    self.touches = (self.touches + 1) % 60000;
                    let ((sx, sy), (x, y)) = (on_screen(screen, start), on_screen(screen, at));
                    out.emit(Device::Finger, &[(EV_ABS, ABS_MT_SLOT, 0), (EV_ABS, ABS_MT_ID, self.touches), (EV_ABS, ABS_MT_X, sx), (EV_ABS, ABS_MT_Y, sy),
                        (EV_KEY, BTN_TOUCH, 1), (EV_ABS, ABS_X, sx), (EV_ABS, ABS_Y, sy)]);
                    out.emit(Device::Finger, &[(EV_ABS, ABS_MT_X, x), (EV_ABS, ABS_MT_Y, y), (EV_ABS, ABS_X, x), (EV_ABS, ABS_Y, y)]);
                    self.contact = Contact::Scrolling { screen };
                } else if self.config.touch.hold_ms > 0 && now.duration_since(since) >= Duration::from_millis(self.config.touch.hold_ms.into()) {
                    self.click(BTN_LEFT + 1, out);
                    self.contact = Contact::Done;
                }
            }
            Contact::Scrolling { screen } if tip => {
                let (x, y) = on_screen(screen, at);
                out.emit(Device::Finger, &[(EV_ABS, ABS_MT_X, x), (EV_ABS, ABS_MT_Y, y), (EV_ABS, ABS_X, x), (EV_ABS, ABS_Y, y)]);
            }
            Contact::Selecting if tip => self.point(at, out),
            Contact::Done if tip => {}
            Contact::Scrolling { .. } | Contact::Selecting | Contact::Done => self.end_contact(out),
        }
    }
    pub(super) fn end_contact(&mut self, out: &mut impl Output) {
        match std::mem::take(&mut self.contact) {
            Contact::Scrolling { .. } => out.emit(Device::Finger, &[(EV_ABS, ABS_MT_ID, -1), (EV_KEY, BTN_TOUCH, 0)]),
            Contact::Selecting => out.emit(Device::Pointer, &[(EV_KEY, BTN_LEFT, 0)]),
            Contact::None | Contact::Undecided { .. } | Contact::Done => {}
        }
    }
    fn point(&mut self, at: (f64, f64), out: &mut impl Output) {
        let new = ((at.0 * f64::from(FINE)).round() as i32, (at.1 * f64::from(FINE)).round() as i32);
        if self.pointer != Some(new) { out.emit(Device::Pointer, &[(EV_ABS, ABS_X, new.0), (EV_ABS, ABS_Y, new.1)]); }
        self.pointer = Some(new);
    }
    fn tap(&mut self, now: Instant, out: &mut impl Output) {
        let Contact::Undecided { from, at, .. } = std::mem::take(&mut self.contact) else { return };
        self.click(BTN_LEFT, out);
        self.tapped = Some(Tap { when: now, place: at, pen: from });
    }
    fn click(&mut self, button: u16, out: &mut impl Output) {
        for v in [1, 0] { out.emit(Device::Pointer, &[(EV_KEY, button, v)]); }
    }
}
