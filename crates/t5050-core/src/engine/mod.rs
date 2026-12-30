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
use crate::protocol::{MAX_X, MAX_Y, Pad, Pen};
use finger::{Contact, Tap};
use pressure::{Presses, WAKE, on_device};
use smooth::Smooth;
use std::{collections::{HashMap, VecDeque}, time::{Duration, Instant}};

/// Holding a button this long does its other action, if it has one.
const HOLD: Duration = Duration::from_millis(350);
/// How much slower the pen moves for detail.
const PRECISE: f64 = 0.3;
/// A straight line picks its direction after 1.5 mm, in tablet units.
const RULER: f64 = 106.0;
/// Desktops merge what arrives at the same moment, so the end of a line takes its time.
const TAIL: Duration = Duration::from_millis(4);

/// What the virtual pen last reported.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Shown { tool: Option<u16>, x: i32, y: i32, pressure: i32, tip: bool, stylus: bool, stylus2: bool }

/// Where a straight line starts, and which way it goes once that is clear.
struct Ruler { start: (f64, f64), way: Option<(f64, f64)> }

struct Tail { points: VecDeque<smooth::Point>, due: Instant, pen: Pen }

pub struct Engine {
    config: Config,
    paused: bool,
    shown: Shown,
    smooth: Option<Smooth>,
    down: Vec<Control>,
    held: HashMap<Control, Action>,
    /// Buttons that are down and could still turn out to be pressed or held.
    waiting: Vec<(Control, Instant)>,
    /// Where the pen was, in and out, when it was slowed down.
    anchor: Option<((f64, f64), (f64, f64))>,
    /// The end of a steadied line that is still being drawn after the pen lifted, when
    /// its next point is due, and what the pen did meanwhile.
    tail: Option<Tail>,
    ruler: Option<Ruler>,
    /// How many controls hold each key or mouse button down.
    keys: HashMap<(Device, u16), u32>,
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
    /// The last pen report while the tip was down, for when no new ones come.
    resting: Option<Pen>,
    tapped: Option<Tap>,
    /// Whether the near-tip button is down, and whether it was used to select.
    select: Option<bool>,
    touches: i32,
}

impl Engine {
    pub fn new(config: Config, presses: Vec<i32>) -> Self {
        Engine {
            config, paused: false, shown: Shown::default(), smooth: None, down: vec![], held: HashMap::new(), waiting: vec![], anchor: None, tail: None, ruler: None,
            keys: HashMap::new(), presses: Presses::new(presses), app: None, second_dial: false, pressure_out: 0,
            finger: false, want_finger: false, contact: Contact::None, mapping: Mapping::default(), pointer: None, resting: None, tapped: None, select: None, touches: 0,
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
        let busy = self.tail.is_some() || self.contact != Contact::None || self.shown.tip || self.select.is_some() || self.down.iter().any(|c| matches!(c, Control::PenNearTip | Control::PenFar));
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
        self.waiting.clear();
        for c in held { self.let_go(c, out); }
        self.end_contact(out);
        self.select = None;
        self.lift(out);
    }

    pub fn pen(&mut self, pen: Pen, now: Instant, out: &mut impl Output) {
        self.change_mode(out);
        self.control(Control::PenFar, pen.near && pen.far_button, now, out);
        if self.finger { return self.touch(pen, now, out); }
        if let Some(tail) = &mut self.tail {
            tail.pen = pen;
            if !pen.tip { return self.draw_tail(now, out); }
            // Already on to the next stroke.
            self.cut_tail(out);
        }
        // Buttons first, so that a frame already has the right tool.
        self.control(Control::PenNearTip, pen.near && pen.near_tip_button, now, out);
        if !pen.tip && self.start_tail(pen, now, out) { return; }
        if !pen.near {
            self.lift(out);
            return;
        }
        let holds = |a: &Action| self.held.iter().any(|(c, h)| matches!(c, Control::PenNearTip | Control::PenFar) && h == a);
        let tool = if holds(&Action::Eraser) { BTN_TOOL_RUBBER } else { BTN_TOOL_PEN };
        let (stylus, stylus2) = (holds(&Action::Mouse(Click::Middle)), holds(&Action::Mouse(Click::Right)));
        if self.shown.tool.is_some_and(|t| t != tool) { self.lift(out); }

        let mut pressure = self.pressure(&pen, true);
        let (mut sx, mut sy) = self.place(&pen);
        if pressure > 0 {
            (sx, sy) = self.straighten((sx, sy));
            let strength = self.config.smoothing_in(self.app);
            // The pressure goes through the same filter, so that it stays with its place on the line.
            let [x, y, p] = self.smooth.get_or_insert_with(|| Smooth::new([sx, sy, pressure.into()], strength)).step([sx, sy, pressure.into()], now);
            (sx, sy, pressure) = (x, y, (p.round() as i32).max(1));
        } else {
            (self.smooth, self.ruler) = (None, None);
        }

        // Apps would take a pen that arrives already touching for one with a worn tip.
        if self.shown.tool.is_none() && pressure > 0 { self.show(Shown { tool: Some(tool), x: sx.round() as i32, y: sy.round() as i32, ..Shown::default() }, out); }
        let new = Shown { tool: Some(tool), x: sx.round() as i32, y: sy.round() as i32, pressure: on_device(pressure), tip: pressure > 0, stylus, stylus2 };
        // A light touch first needs a nudge to count as one, and then tells the truth at once.
        if new.tip && !self.shown.tip && new.pressure < WAKE { self.show(Shown { pressure: WAKE, ..new }, out); }
        self.show(new, out);
    }

    /// Once the pen lifts, draws the part of a steadied line that still trails behind. True if there is one.
    fn start_tail(&mut self, pen: Pen, now: Instant, out: &mut impl Output) -> bool {
        self.ruler = None;
        let Some(smooth) = self.smooth.take().filter(|_| self.shown.tip) else { return false };
        let points: VecDeque<_> = smooth.finish().into();
        if points.is_empty() { return false; }
        self.tail = Some(Tail { points, due: now, pen });
        self.draw_tail(now, out);
        true
    }
    fn draw_tail(&mut self, now: Instant, out: &mut impl Output) {
        let Some(tail) = &mut self.tail else { return };
        if now < tail.due { return; }
        tail.due = now + TAIL;
        match tail.points.pop_front() {
            Some([x, y, p]) => self.show(Shown { x: x.round() as i32, y: y.round() as i32, pressure: on_device((p.round() as i32).max(1)), ..self.shown }, out),
            None => { let pen = tail.pen; self.tail = None; self.pen(pen, now, out); }
        }
    }
    /// Ends the line at once.
    fn cut_tail(&mut self, out: &mut impl Output) {
        let Some(tail) = self.tail.take() else { return };
        if let Some([x, y, p]) = tail.points.back() { self.show(Shown { x: x.round() as i32, y: y.round() as i32, pressure: on_device((p.round() as i32).max(1)), ..self.shown }, out); }
        self.lift(out);
    }
    /// Keeps the pen on a line, if a button asks for it.
    fn straighten(&mut self, to: (f64, f64)) -> (f64, f64) {
        if !self.held.values().any(|a| *a == Action::Straight) { self.ruler = None; return to; }
        let Ruler { start, way } = self.ruler.get_or_insert(Ruler { start: to, way: None });
        let (dx, dy) = (to.0 - start.0, to.1 - start.1);
        if way.is_none() && dx.hypot(dy) > RULER {
            // The nearest of eight directions.
            let turn = std::f64::consts::FRAC_PI_4;
            let angle = (dy.atan2(dx) / turn).round() * turn;
            *way = Some((angle.cos(), angle.sin()));
        }
        // Until it is clear which way the line goes, it waits at its start.
        way.map_or(*start, |(ux, uy)| {
            // How far the line can go in both directions before it leaves the tablet.
            let (mut back, mut on) = (f64::MIN, f64::MAX);
            for (from, u, size) in [(start.0, ux, f64::from(MAX_X)), (start.1, uy, f64::from(MAX_Y))] {
                if u.abs() < 1e-9 { continue; }
                let (a, b) = (-from / u, (size - from) / u);
                (back, on) = (back.max(a.min(b)), on.min(a.max(b)));
            }
            let along = (dx * ux + dy * uy).max(back).min(on);
            (start.0 + ux * along, start.1 + uy * along)
        })
    }

    /// Reports what changed since the last time.
    fn show(&mut self, new: Shown, out: &mut impl Output) {
        let old = self.shown;
        let fresh = old.tool.is_none();
        let mut ev: Vec<Event> = Vec::with_capacity(7);
        if let (true, Some(tool)) = (fresh, new.tool) { ev.push((EV_KEY, tool, 1)); }
        if fresh || old.x != new.x { ev.push((EV_ABS, ABS_X, new.x)); }
        if fresh || old.y != new.y { ev.push((EV_ABS, ABS_Y, new.y)); }
        if old.pressure != new.pressure { ev.push((EV_ABS, ABS_PRESSURE, new.pressure)); }
        for (code, was, is) in [(BTN_TOUCH, old.tip, new.tip), (BTN_STYLUS, old.stylus, new.stylus), (BTN_STYLUS2, old.stylus2, new.stylus2)] {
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
    /// Where the pen points, before any steadying.
    fn place(&mut self, pen: &Pen) -> (f64, f64) {
        let mut to = map_area(&self.config.area, f64::from(pen.x), f64::from(pen.y));
        if self.held.values().any(|a| *a == Action::Precise) {
            let (from, at) = *self.anchor.get_or_insert((to, to));
            to = (at.0 + (to.0 - from.0) * PRECISE, at.1 + (to.1 - from.1) * PRECISE);
        } else {
            self.anchor = None;
        }
        to
    }

    /// Takes the virtual pen away from the tablet.
    fn lift(&mut self, out: &mut impl Output) {
        (self.smooth, self.ruler, self.tail) = (None, None, None);
        let old = std::mem::take(&mut self.shown);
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

    /// How soon `tick` has to be called, if something depends on time passing.
    pub fn next_tick(&self) -> Option<Duration> {
        if self.tail.is_some() { return Some(TAIL); }
        if self.smooth.as_ref().is_some_and(Smooth::is_behind) { return Some(Duration::from_millis(8)); }
        let undecided = matches!(self.contact, Contact::Undecided { .. }) && self.config.touch.hold_ms > 0;
        (undecided || !self.waiting.is_empty()).then_some(Duration::from_millis(16))
    }
    /// Lets time pass for buttons that are held down, and for the ends of lines.
    pub fn tick(&mut self, now: Instant, out: &mut impl Output) {
        self.draw_tail(now, out);
        // A pen that is held still may send nothing at all.
        if matches!(self.contact, Contact::Undecided { .. }) && let Some(pen) = self.resting { self.touch(pen, now, out); }
        if self.shown.tip && let Some([x, y, p]) = self.smooth.as_mut().and_then(|s| s.rest(now)) {
            self.show(Shown { x: x.round() as i32, y: y.round() as i32, pressure: on_device((p.round() as i32).max(1)), ..self.shown }, out);
        }
        while let Some(i) = self.waiting.iter().position(|(_, since)| now.duration_since(*since) >= HOLD) {
            let (c, _) = self.waiting.remove(i);
            let (action, _) = self.config.hold_in(self.app, c);
            self.start(c, action, out);
        }
    }

    pub fn pad(&mut self, pad: Pad, now: Instant, out: &mut impl Output) {
        self.tick(now, out);
        for i in 0..8 { self.control(Control::Button(i), pad.buttons >> i & 1 != 0, now, out); }
        self.control(Control::DialPress, pad.dial_pressed, now, out);
        let turned = match (pad.dial, self.second_dial) {
            (0, _) => return,
            (1.., false) => Control::DialClockwise,
            (1.., true) => Control::Dial2Clockwise,
            (_, false) => Control::DialCounter,
            (_, true) => Control::Dial2Counter,
        };
        self.control(turned, true, now, out);
        self.control(turned, false, now, out);
    }

    fn control(&mut self, c: Control, is_down: bool, now: Instant, out: &mut impl Output) {
        let was_down = self.down.contains(&c);
        if is_down && !was_down {
            self.down.push(c);
            // The pen's own buttons keep working while the app shows live input.
            if self.paused && !matches!(c, Control::PenNearTip | Control::PenFar) { return; }
            if self.config.hold_in(self.app, c).0 == Action::Nothing { self.press(c, out); } else { self.waiting.push((c, now)); }
        } else if !is_down && was_down {
            self.down.retain(|d| *d != c);
            // Let go before it counted as held, so it was just pressed.
            if let Some(i) = self.waiting.iter().position(|w| w.0 == c) { self.waiting.remove(i); self.press(c, out); }
            self.let_go(c, out);
        }
    }

    fn press(&mut self, c: Control, out: &mut impl Output) {
        let (action, _) = self.config.action_in(self.app, c);
        self.start(c, action, out);
    }
    fn start(&mut self, c: Control, action: Action, out: &mut impl Output) {
        let on_pen = !self.finger && matches!(c, Control::PenNearTip | Control::PenFar);
        match &action {
            Action::Keys(codes) => for k in codes { self.key(Device::Keyboard, *k, true, out); },
            Action::Scroll(d) => {
                let (axis, fine, step) = match d {
                    Direction::Up => (REL_WHEEL, REL_WHEEL_HI_RES, 1),
                    Direction::Down => (REL_WHEEL, REL_WHEEL_HI_RES, -1),
                    Direction::Right => (REL_HWHEEL, REL_HWHEEL_HI_RES, 1),
                    Direction::Left => (REL_HWHEEL, REL_HWHEEL_HI_RES, -1),
                };
                let step = step * if matches!(c, Control::Button(_) | Control::DialPress) { 1 } else { self.config.dial.scroll_steps };
                out.emit(Device::Mouse, &[(EV_REL, axis, step), (EV_REL, fine, step * 120)]);
            }
            Action::Mouse(b) if !pen_sends(on_pen, *b) => self.key(Device::Mouse, mouse_code(*b), true, out),
            Action::Run(cmd) => out.run(cmd),
            Action::NextMonitor => out.next_monitor(),
            Action::SwitchCover => out.switch_cover(),
            Action::SwitchPen => out.switch_pen(),
            Action::SwitchDial => self.second_dial = !self.second_dial,
            Action::Mouse(_) | Action::Eraser | Action::Precise | Action::Straight | Action::Nothing => {}
        }
        self.held.insert(c, action);
    }

    /// Presses or lets go of a key that several controls may be holding.
    fn key(&mut self, device: Device, code: u16, down: bool, out: &mut impl Output) {
        let n = self.keys.entry((device, code)).or_default();
        let before = *n;
        *n = if down { before + 1 } else { before.saturating_sub(1) };
        if (before == 0) != (*n == 0) { out.emit(device, &[(EV_KEY, code, i32::from(down))]); }
    }

    fn let_go(&mut self, c: Control, out: &mut impl Output) {
        let on_pen = !self.finger && matches!(c, Control::PenNearTip | Control::PenFar);
        match self.held.remove(&c) {
            Some(Action::Keys(codes)) => for k in codes.iter().rev() { self.key(Device::Keyboard, *k, false, out); },
            Some(Action::Mouse(b)) if !pen_sends(on_pen, b) => self.key(Device::Mouse, mouse_code(b), false, out),
            _ => {}
        }
    }
}

/// Right and middle clicks on the pen go out as real pen buttons, so drawing apps can tell them apart.
fn pen_sends(on_pen: bool, b: Click) -> bool { on_pen && matches!(b, Click::Right | Click::Middle) }
fn mouse_code(b: Click) -> u16 {
    BTN_LEFT + match b { Click::Left => 0, Click::Right => 1, Click::Middle => 2, Click::Back => 3, Click::Forward => 4 }
}
