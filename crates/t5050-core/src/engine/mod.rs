//! Turns decoded reports into input events, applying the user's settings.
mod events;
mod finger;
mod mapping;
mod pressure;
mod smooth;
#[cfg(test)]
mod tests;

pub use events::*;
pub use mapping::{Mapping, Rect, map_area};
pub use pressure::{HARDEST_START, apply_curve};

use crate::action::{Action, Click, Direction};
use crate::config::{Config, Control};
use crate::protocol::{Pad, Pen};
use finger::Contact;
use pressure::Presses;
use smooth::Smooth;
use std::{collections::HashMap, time::Instant};

/// What the virtual pen last reported.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Shown { tool: Option<u16>, x: i32, y: i32, pressure: i32, tip: bool, stylus: bool, stylus2: bool }

pub struct Engine {
    config: Config,
    paused: bool,
    shown: Shown,
    smooth: Option<Smooth>,
    down: Vec<Control>,
    held: HashMap<Control, Action>,
    keys: HashMap<u16, u32>,
    presses: Presses,
    /// Which entry of `config.apps` applies to the window in front.
    app: Option<usize>,
    /// Whether the dial has been switched to its second set of actions.
    pub second_dial: bool,
    pub pressure_out: i32,
    /// Whether the pen acts like a finger now, and whether it should.
    finger: bool,
    want_finger: bool,
    contact: Contact,
    mapping: Mapping,
    pointer: Option<(i32, i32)>,
    /// Whether the near-tip button is down, and whether it was used to select.
    select: Option<bool>,
    touches: i32,
}

impl Engine {
    pub fn new(config: Config, presses: Vec<i32>) -> Self {
        Engine {
            config, paused: false, shown: Shown::default(), smooth: None, down: vec![], held: HashMap::new(),
            keys: HashMap::new(), presses: Presses::new(presses), app: None, second_dial: false, pressure_out: 0,
            finger: false, want_finger: false, contact: Contact::None, mapping: Mapping::default(), pointer: None, select: None, touches: 0,
        }
    }
    /// The press that counts as full pressure when it is learned.
    pub fn hardest(&self) -> i32 { self.presses.hardest }
    /// The strokes that it was learned from, to keep for next time.
    pub fn strokes(&self) -> &[i32] { &self.presses.strokes }
    /// Goes up whenever `strokes` changes.
    pub fn lessons(&self) -> u32 { self.presses.lessons }
    pub fn forget_presses(&mut self) { self.presses = Presses::new(vec![]); }
    /// Tells which app shortcuts apply. What is held now finishes as it started.
    pub fn set_app(&mut self, app: Option<usize>) { self.app = app; }
    pub fn config(&self) -> &Config { &self.config }

    /// Switches settings. Anything held is let go first, so no key gets stuck.
    pub fn set_config(&mut self, config: Config, out: &mut impl Output) {
        self.release_all(out);
        self.config = config;
    }
    /// Chooses between drawing and acting like a finger. Takes effect once the pen is not touching.
    pub fn set_finger(&mut self, finger: bool, out: &mut impl Output) {
        self.want_finger = finger;
        self.change_mode(out);
    }
    pub fn is_finger(&self) -> bool { self.finger }
    pub fn set_mapping(&mut self, mapping: Mapping) { self.mapping = mapping; }
    fn change_mode(&mut self, out: &mut impl Output) {
        let busy = self.contact != Contact::None || self.shown.tip || self.select.is_some() || self.down.contains(&Control::PenNearTip);
        if self.finger != self.want_finger && !busy {
            self.lift(out);
            self.finger = self.want_finger;
        }
    }

    pub fn set_paused(&mut self, paused: bool, out: &mut impl Output) {
        if paused && !self.paused { self.release_all(out); }
        self.paused = paused;
    }
    pub fn release_all(&mut self, out: &mut impl Output) {
        let held: Vec<_> = self.held.keys().copied().collect();
        for c in held { self.let_go(c, out); }
        self.end_contact(out);
        self.select = None;
        self.lift(out);
    }

    pub fn pen(&mut self, pen: Pen, now: Instant, out: &mut impl Output) {
        self.change_mode(out);
        self.control(Control::PenFar, pen.near && pen.far_button, out);
        if self.finger { return self.touch(pen, now, out); }
        // Buttons first, so that a frame already has the right tool.
        self.control(Control::PenNearTip, pen.near && pen.near_tip_button, out);
        if !pen.near {
            self.lift(out);
            return;
        }
        let holds = |a: &Action| self.held.iter().any(|(c, h)| matches!(c, Control::PenNearTip | Control::PenFar) && h == a);
        let tool = if holds(&Action::Eraser) { BTN_TOOL_RUBBER } else { BTN_TOOL_PEN };
        let (stylus, stylus2) = (holds(&Action::Mouse(Click::Middle)), holds(&Action::Mouse(Click::Right)));
        if self.shown.tool.is_some_and(|t| t != tool) { self.lift(out); }

        let pressure = self.pressure(&pen, true);
        let (sx, sy) = self.position(&pen, now);

        let new = Shown { tool: Some(tool), x: sx.round() as i32, y: sy.round() as i32, pressure, tip: pressure > 0, stylus, stylus2 };
        let old = self.shown;
        let fresh = old.tool.is_none();
        let mut ev: Vec<Event> = Vec::with_capacity(7);
        if fresh { ev.push((EV_KEY, tool, 1)); }
        if fresh || old.x != new.x { ev.push((EV_ABS, ABS_X, new.x)); }
        if fresh || old.y != new.y { ev.push((EV_ABS, ABS_Y, new.y)); }
        if old.pressure != new.pressure { ev.push((EV_ABS, ABS_PRESSURE, new.pressure)); }
        for (code, was, is) in [(BTN_TOUCH, old.tip, new.tip), (BTN_STYLUS, old.stylus, stylus), (BTN_STYLUS2, old.stylus2, stylus2)] {
            if was != is { ev.push((EV_KEY, code, i32::from(is))); }
        }
        self.shown = new;
        if !ev.is_empty() { out.emit(Device::Pen, &ev); }
    }

    fn pressure(&mut self, pen: &Pen, learn: bool) -> i32 {
        self.pressure_out = if pen.tip { apply_curve(&self.config.pressure, self.presses.hardest, pen.pressure) } else { 0 };
        // Learning happens between strokes, so that a line never changes under the pen.
        if pen.tip && learn { self.presses.see(pen.pressure) } else { self.presses.finish() }
        self.pressure_out
    }
    fn position(&mut self, pen: &Pen, now: Instant) -> (f64, f64) {
        let to = map_area(&self.config.area, f64::from(pen.x), f64::from(pen.y));
        let strength = self.config.pen.smoothing;
        self.smooth.get_or_insert_with(|| Smooth::new(to, now)).step(to, strength, now)
    }

    /// Takes the virtual pen away from the tablet.
    fn lift(&mut self, out: &mut impl Output) {
        let old = std::mem::take(&mut self.shown);
        self.smooth = None;
        self.pointer = None;
        self.pressure_out = 0;
        self.presses.finish();
        let Some(tool) = old.tool else { return };
        let mut ev = Vec::new();
        if old.pressure != 0 { ev.push((EV_ABS, ABS_PRESSURE, 0)); }
        for (code, was) in [(BTN_TOUCH, old.tip), (BTN_STYLUS, old.stylus), (BTN_STYLUS2, old.stylus2)] {
            if was { ev.push((EV_KEY, code, 0)); }
        }
        ev.push((EV_KEY, tool, 0));
        out.emit(Device::Pen, &ev);
    }

    pub fn pad(&mut self, pad: Pad, out: &mut impl Output) {
        for i in 0..8 { self.control(Control::Button(i), pad.buttons >> i & 1 != 0, out); }
        self.control(Control::DialPress, pad.dial_pressed, out);
        let turned = match (pad.dial, self.second_dial) {
            (0, _) => return,
            (1.., false) => Control::DialClockwise,
            (1.., true) => Control::Dial2Clockwise,
            (_, false) => Control::DialCounter,
            (_, true) => Control::Dial2Counter,
        };
        self.control(turned, true, out);
        self.control(turned, false, out);
    }

    fn control(&mut self, c: Control, is_down: bool, out: &mut impl Output) {
        let was_down = self.down.contains(&c);
        if is_down && !was_down {
            self.down.push(c);
            // The pen's own buttons keep working while the app shows live input.
            if !self.paused || matches!(c, Control::PenNearTip | Control::PenFar) { self.press(c, out); }
        } else if !is_down && was_down {
            self.down.retain(|d| *d != c);
            self.let_go(c, out);
        }
    }

    fn press(&mut self, c: Control, out: &mut impl Output) {
        let (action, _) = self.config.action_in(self.app, c);
        let on_pen = !self.finger && matches!(c, Control::PenNearTip | Control::PenFar);
        match &action {
            Action::Keys(codes) => for k in codes {
                let n = self.keys.entry(*k).or_default();
                *n += 1;
                if *n == 1 { out.emit(Device::Keyboard, &[(EV_KEY, *k, 1)]); }
            },
            Action::Scroll(d) => {
                let (axis, fine, step) = match d {
                    Direction::Up => (REL_WHEEL, REL_WHEEL_HI_RES, 1),
                    Direction::Down => (REL_WHEEL, REL_WHEEL_HI_RES, -1),
                    Direction::Right => (REL_HWHEEL, REL_HWHEEL_HI_RES, 1),
                    Direction::Left => (REL_HWHEEL, REL_HWHEEL_HI_RES, -1),
                };
                out.emit(Device::Mouse, &[(EV_REL, axis, step), (EV_REL, fine, step * 120)]);
            }
            Action::Mouse(b) if !pen_sends(on_pen, *b) => out.emit(Device::Mouse, &[(EV_KEY, mouse_code(*b), 1)]),
            Action::Run(cmd) => out.run(cmd),
            Action::NextMonitor => out.next_monitor(),
            Action::SwitchCover => out.switch_cover(),
            Action::SwitchPen => out.switch_pen(),
            Action::SwitchDial => self.second_dial = !self.second_dial,
            Action::Mouse(_) | Action::Eraser | Action::Nothing => {}
        }
        self.held.insert(c, action);
    }

    fn let_go(&mut self, c: Control, out: &mut impl Output) {
        let on_pen = !self.finger && matches!(c, Control::PenNearTip | Control::PenFar);
        match self.held.remove(&c) {
            Some(Action::Keys(codes)) => for k in codes.iter().rev() {
                let n = self.keys.entry(*k).or_default();
                *n = n.saturating_sub(1);
                if *n == 0 { out.emit(Device::Keyboard, &[(EV_KEY, *k, 0)]); }
            },
            Some(Action::Mouse(b)) if !pen_sends(on_pen, b) => out.emit(Device::Mouse, &[(EV_KEY, mouse_code(b), 0)]),
            _ => {}
        }
    }
}

/// Right and middle clicks on the pen go out as real pen buttons, so drawing apps can tell them apart.
fn pen_sends(on_pen: bool, b: Click) -> bool { on_pen && matches!(b, Click::Right | Click::Middle) }
fn mouse_code(b: Click) -> u16 {
    BTN_LEFT + match b { Click::Left => 0, Click::Right => 1, Click::Middle => 2, Click::Back => 3, Click::Forward => 4 }
}
