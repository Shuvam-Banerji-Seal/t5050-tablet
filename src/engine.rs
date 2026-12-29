//! Turns decoded reports into input events, applying the user's settings.
use crate::action::{Action, Click, Direction};
use crate::config::{Area, Config, Control, Pressure};
use crate::protocol::{HEIGHT_MM, MAX_PRESSURE, MAX_X, MAX_Y, Pad, Pen, WIDTH_MM};
use std::collections::HashMap;

pub const EV_KEY: u16 = 1;
pub const EV_REL: u16 = 2;
pub const EV_ABS: u16 = 3;
pub const ABS_X: u16 = 0;
pub const ABS_Y: u16 = 1;
pub const ABS_PRESSURE: u16 = 24;
pub const REL_X: u16 = 0;
pub const REL_Y: u16 = 1;
pub const REL_HWHEEL: u16 = 6;
pub const REL_WHEEL: u16 = 8;
pub const REL_WHEEL_HI_RES: u16 = 11;
pub const REL_HWHEEL_HI_RES: u16 = 12;
pub const BTN_LEFT: u16 = 272;
pub const BTN_TOOL_PEN: u16 = 320;
pub const BTN_TOOL_RUBBER: u16 = 321;
pub const BTN_TOUCH: u16 = 330;
pub const BTN_STYLUS: u16 = 331;
pub const BTN_STYLUS2: u16 = 332;

pub type Event = (u16, u16, i32);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device { Pen, Keyboard, Mouse }

pub trait Output {
    /// Sends events that belong together, as one frame.
    fn emit(&mut self, device: Device, events: &[Event]);
    fn run(&mut self, command: &str);
}

/// What the virtual pen last reported.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Shown { tool: Option<u16>, x: i32, y: i32, pressure: i32, tip: bool, stylus: bool, stylus2: bool }

pub struct Engine {
    config: Config,
    paused: bool,
    shown: Shown,
    smooth: Option<(f64, f64)>,
    down: Vec<Control>,
    held: HashMap<Control, Action>,
    keys: HashMap<u16, u32>,
    peak: Peak,
    pub pressure_out: i32,
}

/// Without any history, assume presses reach this far. It is low on purpose:
/// one firm press raises it, whereas starting high would leave a light hand
/// with almost no pressure at all.
pub const PEAK_START: i32 = 1000;

/// The hardest press so far. A value must hold for three reports to count.
struct Peak { value: i32, recent: [i32; 3] }
impl Peak {
    fn see(&mut self, raw: i32) {
        self.recent = [self.recent[1], self.recent[2], raw];
        self.value = self.value.max(*self.recent.iter().min().unwrap_or(&0));
    }
}

/// Raw pressure to output pressure. Zero means not touching.
pub fn curve(p: &Pressure, peak: i32, raw: i32) -> i32 {
    let hardest = if p.auto { peak.max(p.lightest + 50) } else { p.hardest };
    if raw <= p.lightest { return 0; }
    let t = (f64::from(raw - p.lightest) / f64::from(hardest - p.lightest)).min(1.0);
    ((t.powf(2f64.powf(-1.5 * p.softness)) * f64::from(MAX_PRESSURE)).round() as i32).max(1)
}

/// Tablet position to a position on the virtual pen, whose full range covers the screen.
pub fn map_area(a: &Area, x: f64, y: f64) -> (f64, f64) {
    let u = ((x / f64::from(MAX_X) * WIDTH_MM - a.x) / a.width).clamp(0.0, 1.0);
    let v = ((y / f64::from(MAX_Y) * HEIGHT_MM - a.y) / a.height).clamp(0.0, 1.0);
    let (u, v) = match a.rotation { 90 => (1.0 - v, u), 180 => (1.0 - u, 1.0 - v), 270 => (v, 1.0 - u), _ => (u, v) };
    (u * f64::from(MAX_X), v * f64::from(MAX_Y))
}

impl Engine {
    pub fn new(config: Config, peak: i32) -> Self {
        Engine {
            config, paused: false, shown: Shown::default(), smooth: None, down: vec![], held: HashMap::new(),
            keys: HashMap::new(), peak: Peak { value: peak.clamp(PEAK_START, MAX_PRESSURE), recent: [0; 3] }, pressure_out: 0,
        }
    }
    pub fn peak(&self) -> i32 { self.peak.value }
    pub fn forget_peak(&mut self) { self.peak = Peak { value: PEAK_START, recent: [0; 3] }; }
    pub fn config(&self) -> &Config { &self.config }

    /// Switches settings. Anything held is let go first, so no key gets stuck.
    pub fn set_config(&mut self, config: Config, out: &mut impl Output) {
        self.release_all(out);
        self.config = config;
    }
    pub fn set_paused(&mut self, paused: bool, out: &mut impl Output) {
        if paused && !self.paused { self.release_all(out); }
        self.paused = paused;
    }
    pub fn release_all(&mut self, out: &mut impl Output) {
        let held: Vec<_> = self.held.keys().copied().collect();
        for c in held { self.let_go(c, out); }
        self.lift(out);
    }

    pub fn pen(&mut self, pen: Pen, out: &mut impl Output) {
        // Barrel buttons first, so that a frame already has the right tool.
        self.control(Control::PenNearTip, pen.near && pen.near_tip_button, out);
        self.control(Control::PenFar, pen.near && pen.far_button, out);
        if !pen.near {
            self.lift(out);
            return;
        }
        let holds = |a: &Action| self.held.iter().any(|(c, h)| matches!(c, Control::PenNearTip | Control::PenFar) && h == a);
        let tool = if holds(&Action::Eraser) { BTN_TOOL_RUBBER } else { BTN_TOOL_PEN };
        let (stylus, stylus2) = (holds(&Action::Mouse(Click::Middle)), holds(&Action::Mouse(Click::Right)));
        if self.shown.tool.is_some_and(|t| t != tool) { self.lift(out); }

        let pressure = if pen.tip {
            self.peak.see(pen.pressure);
            curve(&self.config.pressure, self.peak.value, pen.pressure)
        } else {
            self.peak.recent = [0; 3];
            0
        };
        self.pressure_out = pressure;

        let (tx, ty) = map_area(&self.config.area, f64::from(pen.x), f64::from(pen.y));
        let follow = 1.0 - 0.92 * self.config.pen.smoothing;
        let (sx, sy) = self.smooth.map_or((tx, ty), |(x, y)| (x + (tx - x) * follow, y + (ty - y) * follow));
        self.smooth = Some((sx, sy));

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

    /// Takes the virtual pen away from the tablet.
    fn lift(&mut self, out: &mut impl Output) {
        let old = std::mem::take(&mut self.shown);
        self.smooth = None;
        self.pressure_out = 0;
        self.peak.recent = [0; 3];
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
        let turned = match pad.dial { 0 => return, 1.. => Control::DialClockwise, _ => Control::DialCounter };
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
        let action = self.config.action(c);
        let on_pen = matches!(c, Control::PenNearTip | Control::PenFar);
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
            Action::Mouse(_) | Action::Eraser | Action::Nothing => {}
        }
        self.held.insert(c, action);
    }

    fn let_go(&mut self, c: Control, out: &mut impl Output) {
        let on_pen = matches!(c, Control::PenNearTip | Control::PenFar);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Log { events: Vec<(Device, Event)>, ran: Vec<String> }
    impl Output for Log {
        fn emit(&mut self, d: Device, e: &[Event]) { self.events.extend(e.iter().map(|e| (d, *e))); }
        fn run(&mut self, c: &str) { self.ran.push(c.into()); }
    }
    impl Log {
        fn take(&mut self) -> Vec<(Device, Event)> { std::mem::take(&mut self.events) }
        fn keys(&mut self) -> Vec<(u16, i32)> { self.take().into_iter().filter(|(d, _)| *d == Device::Keyboard).map(|(_, (_, c, v))| (c, v)).collect() }
        fn pen(&mut self) -> Vec<Event> { self.take().into_iter().filter(|(d, _)| *d == Device::Pen).map(|(_, e)| e).collect() }
    }
    fn engine(edit: impl FnOnce(&mut Config)) -> (Engine, Log) {
        let mut c = Config::default();
        c.pressure.auto = false;
        edit(&mut c);
        (Engine::new(c, 0), Log::default())
    }
    fn hover() -> Pen { Pen { near: true, x: 100, y: 200, ..Pen::default() } }
    fn touch(pressure: i32) -> Pen { Pen { tip: true, pressure, ..hover() } }
    fn buttons(b: u8) -> Pad { Pad { buttons: b, ..Pad::default() } }

    #[test]
    fn a_stroke() {
        let (mut e, mut o) = engine(|_| {});
        e.pen(hover(), &mut o);
        assert_eq!(o.pen(), [(EV_KEY, BTN_TOOL_PEN, 1), (EV_ABS, ABS_X, 100), (EV_ABS, ABS_Y, 200)]);
        e.pen(touch(4000), &mut o);
        assert_eq!(o.pen(), [(EV_ABS, ABS_PRESSURE, 4000), (EV_KEY, BTN_TOUCH, 1)]);
        e.pen(touch(4000), &mut o);
        assert_eq!(o.pen(), []);
        e.pen(Pen::default(), &mut o);
        assert_eq!(o.pen(), [(EV_ABS, ABS_PRESSURE, 0), (EV_KEY, BTN_TOUCH, 0), (EV_KEY, BTN_TOOL_PEN, 0)]);
    }
    #[test]
    fn pen_buttons_are_middle_and_right() {
        let (mut e, mut o) = engine(|_| {});
        e.pen(hover(), &mut o); o.take();
        e.pen(Pen { near_tip_button: true, ..hover() }, &mut o);
        assert_eq!(o.take(), [(Device::Pen, (EV_KEY, BTN_STYLUS, 1))]);
        e.pen(Pen { far_button: true, ..hover() }, &mut o);
        assert_eq!(o.take(), [(Device::Pen, (EV_KEY, BTN_STYLUS, 0)), (Device::Pen, (EV_KEY, BTN_STYLUS2, 1))]);
        e.pen(Pen::default(), &mut o);
        assert_eq!(o.pen(), [(EV_KEY, BTN_STYLUS2, 0), (EV_KEY, BTN_TOOL_PEN, 0)]);
    }
    #[test]
    fn eraser_swaps_the_tool_and_back() {
        let (mut e, mut o) = engine(|c| c.pen.far = "eraser".into());
        e.pen(touch(500), &mut o); o.take();
        e.pen(Pen { far_button: true, ..touch(500) }, &mut o);
        let ev = o.pen();
        assert_eq!(ev[..3], [(EV_ABS, ABS_PRESSURE, 0), (EV_KEY, BTN_TOUCH, 0), (EV_KEY, BTN_TOOL_PEN, 0)]);
        assert!(ev[3..].contains(&(EV_KEY, BTN_TOOL_RUBBER, 1)) && ev[3..].contains(&(EV_KEY, BTN_TOUCH, 1)));
        e.pen(hover(), &mut o);
        let ev = o.pen();
        assert!(ev.contains(&(EV_KEY, BTN_TOOL_RUBBER, 0)) && ev.contains(&(EV_KEY, BTN_TOOL_PEN, 1)));
    }
    #[test]
    fn shortcuts_hold_and_share_modifiers() {
        let (mut e, mut o) = engine(|_| {});
        e.pad(buttons(0b1), &mut o);
        assert_eq!(o.keys(), [(29, 1), (44, 1)]);
        e.pad(buttons(0b10_0001), &mut o); // button 6 is ctrl, already down
        assert_eq!(o.keys(), []);
        e.pad(buttons(0b10_0000), &mut o);
        assert_eq!(o.keys(), [(44, 0)]);
        e.pad(buttons(0), &mut o);
        assert_eq!(o.keys(), [(29, 0)]);
    }
    #[test]
    fn dial_taps_in_both_directions() {
        let (mut e, mut o) = engine(|_| {});
        e.pad(Pad { dial: 1, ..Pad::default() }, &mut o);
        assert_eq!(o.keys(), [(29, 1), (13, 1), (13, 0), (29, 0)]);
        e.pad(Pad { dial: -1, ..Pad::default() }, &mut o);
        assert_eq!(o.keys(), [(29, 1), (12, 1), (12, 0), (29, 0)]);
    }
    #[test]
    fn scroll_mouse_and_commands() {
        let (mut e, mut o) = engine(|c| {
            c.dial.clockwise = "scroll:up".into(); c.buttons[0] = "mouse:left".into(); c.buttons[1] = "run:true".into();
        });
        e.pad(Pad { dial: 1, ..Pad::default() }, &mut o);
        assert_eq!(o.take(), [(Device::Mouse, (EV_REL, REL_WHEEL, 1)), (Device::Mouse, (EV_REL, REL_WHEEL_HI_RES, 120))]);
        e.pad(buttons(1), &mut o);
        e.pad(buttons(0), &mut o);
        assert_eq!(o.take(), [(Device::Mouse, (EV_KEY, BTN_LEFT, 1)), (Device::Mouse, (EV_KEY, BTN_LEFT, 0))]);
        e.pad(buttons(2), &mut o);
        assert_eq!(o.ran, ["true"]);
    }
    #[test]
    fn nothing_stays_stuck() {
        let (mut e, mut o) = engine(|_| {});
        e.pad(buttons(1), &mut o); o.take();
        e.set_config(Config::default(), &mut o);
        assert_eq!(o.keys(), [(44, 0), (29, 0)]);
        e.pad(buttons(1), &mut o); // still physically down: must not fire again
        e.pad(buttons(0), &mut o);
        assert_eq!(o.keys(), []);
        e.set_paused(true, &mut o);
        e.pad(buttons(1), &mut o);
        e.set_paused(false, &mut o);
        e.pad(buttons(0), &mut o);
        assert_eq!(o.keys(), []);
        e.pad(buttons(1), &mut o);
        assert_eq!(o.keys(), [(29, 1), (44, 1)]);
    }
    #[test]
    fn pressure_curve() {
        let p = |f: fn(&mut Pressure)| { let mut p = Pressure { auto: false, ..Pressure::default() }; f(&mut p); p };
        assert_eq!(curve(&p(|_| {}), 0, 4096), 4096);
        assert_eq!(curve(&p(|c| c.lightest = 100), 0, 100), 0);
        assert_eq!(curve(&p(|c| c.hardest = 500), 0, 500), MAX_PRESSURE);
        assert_eq!(curve(&p(|c| c.hardest = 500), 0, 3000), MAX_PRESSURE);
        assert!(curve(&p(|c| c.softness = 1.0), 0, 1000) > 2000);
        assert!(curve(&p(|c| c.softness = -1.0), 0, 1000) < 100);
        assert_eq!(curve(&p(|_| {}), 0, 1), 1);
        let mut last = 0;
        for raw in 0..=MAX_PRESSURE { let v = curve(&p(|c| c.softness = 0.7), 0, raw); assert!(v >= last); last = v; }
    }
    #[test]
    fn automatic_range_learns_but_ignores_spikes() {
        let (mut e, mut o) = engine(|c| c.pressure.auto = true);
        assert_eq!(e.peak(), PEAK_START);
        for _ in 0..3 { e.pen(touch(500), &mut o); }
        assert_eq!((e.peak(), e.pressure_out), (PEAK_START, 4096));
        e.pen(touch(8000), &mut o);
        e.pen(touch(500), &mut o);
        assert_eq!(e.peak(), PEAK_START);
        for _ in 0..3 { e.pen(touch(4000), &mut o); }
        assert_eq!((e.peak(), e.pressure_out), (4000, MAX_PRESSURE));
        e.forget_peak();
        assert_eq!(e.peak(), PEAK_START);
    }
    #[test]
    fn area_and_rotation() {
        let near = |(a, b): (f64, f64), (c, d): (f64, f64)| (a - c).abs() < 1.0 && (b - d).abs() < 1.0;
        let (w, h) = (f64::from(MAX_X), f64::from(MAX_Y));
        let half = Area { x: WIDTH_MM / 4.0, width: WIDTH_MM / 2.0, ..Area::default() };
        assert!(near(map_area(&half, w / 4.0, 0.0), (0.0, 0.0)) && near(map_area(&half, w * 0.75, h), (w, h)));
        assert!(near(map_area(&half, 0.0, 0.0), (0.0, 0.0)));
        let turned = |r| Area { rotation: r, ..Area::default() };
        // The tablet's top left corner, after turning the tablet clockwise.
        assert!(near(map_area(&turned(90), 0.0, 0.0), (w, 0.0)));
        assert!(near(map_area(&turned(180), 0.0, 0.0), (w, h)));
        assert!(near(map_area(&turned(270), 0.0, 0.0), (0.0, h)));
    }
    #[test]
    fn smoothing_lags_then_arrives() {
        let (mut e, mut o) = engine(|c| c.pen.smoothing = 0.5);
        e.pen(hover(), &mut o); o.take();
        let far = Pen { x: 1100, ..hover() };
        e.pen(far, &mut o);
        let x = o.pen()[0].2;
        assert!(x > 500 && x < 800, "{x}");
        for _ in 0..30 { e.pen(far, &mut o); }
        assert_eq!(e.shown.x, 1100);
    }
}
