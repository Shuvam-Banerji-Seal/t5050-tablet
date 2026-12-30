use super::*;
use crate::{config::{Area, Pressure}, protocol::{MAX_PRESSURE, MAX_X, MAX_Y, WIDTH_MM}};
use crate::curve::PRESETS;

#[derive(Default)]
struct Log { events: Vec<(Device, Event)>, ran: Vec<String>, switched: u32 }
impl Output for Log {
    fn emit(&mut self, d: Device, e: &[Event]) { self.events.extend(e.iter().map(|e| (d, *e))); }
    fn run(&mut self, c: &str) { self.ran.push(c.into()); }
    fn next_monitor(&mut self) { self.switched += 1; }
    fn switch_cover(&mut self) {}
    fn switch_pen(&mut self) {}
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
    (Engine::new(c, vec![]), Log::default())
}
fn hover() -> Pen { Pen { near: true, x: 100, y: 200, ..Pen::default() } }
fn touch(pressure: i32) -> Pen { Pen { tip: true, pressure, ..hover() } }
fn buttons(b: u8) -> Pad { Pad { buttons: b, ..Pad::default() } }

#[test]
fn a_stroke() {
    let (mut e, mut o) = engine(|_| {});
    e.pen(hover(), Instant::now(), &mut o);
    assert_eq!(o.pen(), [(EV_KEY, BTN_TOOL_PEN, 1), (EV_ABS, ABS_X, 100), (EV_ABS, ABS_Y, 200)]);
    e.pen(touch(4000), Instant::now(), &mut o);
    assert_eq!(o.pen(), [(EV_ABS, ABS_PRESSURE, on_device(4000)), (EV_KEY, BTN_TOUCH, 1)]);
    e.pen(touch(4000), Instant::now(), &mut o);
    assert_eq!(o.pen(), []);
    e.pen(Pen::default(), Instant::now(), &mut o);
    assert_eq!(o.pen(), [(EV_ABS, ABS_PRESSURE, 0), (EV_KEY, BTN_TOUCH, 0), (EV_KEY, BTN_TOOL_PEN, 0)]);
}
#[test]
fn pen_buttons_are_middle_and_right() {
    let (mut e, mut o) = engine(|_| {});
    e.pen(hover(), Instant::now(), &mut o); o.take();
    e.pen(Pen { near_tip_button: true, ..hover() }, Instant::now(), &mut o);
    assert_eq!(o.take(), [(Device::Pen, (EV_KEY, BTN_STYLUS, 1))]);
    e.pen(Pen { far_button: true, ..hover() }, Instant::now(), &mut o);
    assert_eq!(o.take(), [(Device::Pen, (EV_KEY, BTN_STYLUS, 0)), (Device::Pen, (EV_KEY, BTN_STYLUS2, 1))]);
    e.pen(Pen::default(), Instant::now(), &mut o);
    assert_eq!(o.pen(), [(EV_KEY, BTN_STYLUS2, 0), (EV_KEY, BTN_TOOL_PEN, 0)]);
}
#[test]
fn eraser_swaps_the_tool_and_back() {
    let (mut e, mut o) = engine(|c| c.pen.far = "eraser".into());
    e.pen(touch(500), Instant::now(), &mut o); o.take();
    e.pen(Pen { far_button: true, ..touch(500) }, Instant::now(), &mut o);
    let ev = o.pen();
    assert_eq!(ev[..3], [(EV_ABS, ABS_PRESSURE, 0), (EV_KEY, BTN_TOUCH, 0), (EV_KEY, BTN_TOOL_PEN, 0)]);
    assert!(ev[3..].contains(&(EV_KEY, BTN_TOOL_RUBBER, 1)) && ev[3..].contains(&(EV_KEY, BTN_TOUCH, 1)));
    e.pen(hover(), Instant::now(), &mut o);
    let ev = o.pen();
    assert!(ev.contains(&(EV_KEY, BTN_TOOL_RUBBER, 0)) && ev.contains(&(EV_KEY, BTN_TOOL_PEN, 1)));
}
#[test]
fn shortcuts_hold_and_share_modifiers() {
    let (mut e, mut o) = engine(|_| {});
    e.pad(buttons(0b1), Instant::now(), &mut o);
    assert_eq!(o.keys(), [(29, 1), (44, 1)]);
    e.pad(buttons(0b10_0001), Instant::now(), &mut o); // button 6 is ctrl, already down
    assert_eq!(o.keys(), []);
    e.pad(buttons(0b10_0000), Instant::now(), &mut o);
    assert_eq!(o.keys(), [(44, 0)]);
    e.pad(buttons(0), Instant::now(), &mut o);
    assert_eq!(o.keys(), [(29, 0)]);
}
#[test]
fn dial_taps_in_both_directions() {
    let (mut e, mut o) = engine(|_| {});
    e.pad(Pad { dial: 1, ..Pad::default() }, Instant::now(), &mut o);
    assert_eq!(o.keys(), [(29, 1), (13, 1), (13, 0), (29, 0)]);
    e.pad(Pad { dial: -1, ..Pad::default() }, Instant::now(), &mut o);
    assert_eq!(o.keys(), [(29, 1), (12, 1), (12, 0), (29, 0)]);
}
#[test]
fn scroll_mouse_and_commands() {
    let (mut e, mut o) = engine(|c| {
        c.dial.clockwise = "scroll:up".into(); c.buttons[0] = "mouse:left".into(); c.buttons[1] = "run:true".into();
    });
    e.pad(Pad { dial: 1, ..Pad::default() }, Instant::now(), &mut o);
    assert_eq!(o.take(), [(Device::Mouse, (EV_REL, REL_WHEEL, 1)), (Device::Mouse, (EV_REL, REL_WHEEL_HI_RES, 120))]);
    e.pad(buttons(1), Instant::now(), &mut o);
    e.pad(buttons(0), Instant::now(), &mut o);
    assert_eq!(o.take(), [(Device::Mouse, (EV_KEY, BTN_LEFT, 1)), (Device::Mouse, (EV_KEY, BTN_LEFT, 0))]);
    e.pad(buttons(2), Instant::now(), &mut o);
    assert_eq!(o.ran, ["true"]);
}
#[test]
fn a_pen_button_switches_monitor_once_per_press() {
    let (mut e, mut o) = engine(|c| c.pen.far = "monitor:next".into());
    let pressed = Pen { far_button: true, ..hover() };
    for p in [hover(), pressed, pressed, hover(), pressed] { e.pen(p, Instant::now(), &mut o); }
    assert_eq!(o.switched, 2);
    assert!(!o.take().iter().any(|(_, (kind, code, _))| *kind == EV_KEY && *code != BTN_TOOL_PEN));
}
/// An engine in finger mode with the pen hovering, on the right half of a wide desktop.
fn finger() -> (Engine, Log, Instant) {
    let (mut e, mut o) = engine(|_| {});
    let right = Rect { x: 0.5, y: 0.0, w: 0.5, h: 1.0 };
    e.set_mapping(Mapping { pen: right, focused: right });
    e.set_finger(true, &mut o);
    let t = Instant::now();
    e.pen(at(8960, 5120), t, &mut o);
    assert_eq!(o.take(), [(Device::Pointer, (EV_ABS, ABS_X, 24575)), (Device::Pointer, (EV_ABS, ABS_Y, 16384))]);
    (e, o, t)
}
fn at(x: i32, y: i32) -> Pen { Pen { near: true, x, y, ..Pen::default() } }
fn down(p: Pen) -> Pen { Pen { tip: true, pressure: 400, ..p } }
fn button(p: Pen) -> Pen { Pen { near_tip_button: true, ..p } }
fn click(b: u16) -> [(Device, Event); 2] { [(Device::Pointer, (EV_KEY, b, 1)), (Device::Pointer, (EV_KEY, b, 0))] }

#[test]
fn finger_tap_is_a_left_click() {
    let (mut e, mut o, t) = finger();
    e.pen(down(at(8960, 5120)), t, &mut o);
    e.pen(down(at(8990, 5150)), t + Duration::from_millis(80), &mut o); // a small wobble
    assert_eq!(o.take(), []);
    e.pen(at(8990, 5150), t + Duration::from_millis(90), &mut o);
    assert_eq!(o.take(), click(BTN_LEFT));
    // Lifting straight out of range is a tap as well.
    e.pen(down(at(8960, 5120)), t, &mut o); o.take();
    e.pen(Pen::default(), t, &mut o);
    assert_eq!(o.take(), click(BTN_LEFT));
}
#[test]
fn finger_drag_scrolls_with_touch() {
    let (mut e, mut o, t) = finger();
    e.pen(down(at(8960, 5120)), t, &mut o);
    e.pen(down(at(8960, 4096)), t, &mut o);
    let ev = o.take();
    assert!(ev.iter().all(|(d, _)| *d == Device::Finger));
    let ys: Vec<i32> = ev.iter().filter(|(_, (_, c, _))| *c == ABS_MT_Y).map(|(_, (_, _, v))| *v).collect();
    assert_eq!(ys, [16384, 13107]); // starts where the tip went down
    // The right half of the desktop is this whole screen, so the middle is the middle.
    assert!(ev.contains(&(Device::Finger, (EV_ABS, ABS_MT_X, 16384))));
    e.pen(down(at(8960, 2048)), t + Duration::from_millis(1200), &mut o);
    assert!(o.take().contains(&(Device::Finger, (EV_ABS, ABS_MT_Y, 6553))));
    e.pen(at(8960, 2048), t, &mut o);
    assert_eq!(o.take(), [(Device::Finger, (EV_ABS, ABS_MT_ID, -1)), (Device::Finger, (EV_KEY, BTN_TOUCH, 0))]);
}
#[test]
fn finger_held_still_is_one_right_click() {
    let (mut e, mut o, t) = finger();
    e.pen(down(at(8960, 5120)), t, &mut o);
    for ms in [300, 650, 900] { e.pen(down(at(8960, 5120)), t + Duration::from_millis(ms), &mut o); }
    e.pen(down(at(8960, 1000)), t + Duration::from_millis(950), &mut o);
    e.pen(at(8960, 1000), t + Duration::from_millis(960), &mut o);
    assert_eq!(o.take(), click(BTN_LEFT + 1));
}
#[test]
fn finger_with_the_near_tip_button_selects() {
    let (mut e, mut o, t) = finger();
    e.pen(button(at(8960, 5120)), t, &mut o);
    e.pen(button(down(at(8960, 5120))), t, &mut o);
    assert_eq!(o.take(), [(Device::Pointer, (EV_KEY, BTN_LEFT, 1))]);
    e.pen(button(down(at(9960, 5120))), t, &mut o);
    assert_eq!(o.take().len(), 2); // the pointer moves, nothing scrolls
    e.pen(down(at(9960, 5120)), t, &mut o); // the button may be let go early
    assert_eq!(o.take(), []);
    e.pen(at(9960, 5120), t, &mut o);
    assert_eq!(o.take(), [(Device::Pointer, (EV_KEY, BTN_LEFT, 0))]);
}
#[test]
fn finger_near_tip_button_alone_keeps_its_action() {
    let (mut e, mut o, t) = finger();
    e.pen(button(at(8960, 5120)), t, &mut o);
    assert_eq!(o.take(), []);
    e.pen(at(8960, 5120), t, &mut o);
    assert_eq!(o.take(), [(Device::Mouse, (EV_KEY, BTN_LEFT + 2, 1)), (Device::Mouse, (EV_KEY, BTN_LEFT + 2, 0))]);
}
#[test]
fn mode_changes_wait_for_the_tip_to_lift() {
    let (mut e, mut o) = engine(|_| {});
    let t = Instant::now();
    e.pen(touch(500), t, &mut o); o.take();
    e.set_finger(true, &mut o);
    e.pen(touch(600), t, &mut o);
    assert!(!e.is_finger() && o.take().iter().all(|(d, _)| *d == Device::Pen));
    e.pen(hover(), t, &mut o); o.take();
    e.pen(hover(), t, &mut o);
    assert!(e.is_finger());
    let ev = o.take();
    assert!(ev.contains(&(Device::Pen, (EV_KEY, BTN_TOOL_PEN, 0))) && ev.iter().any(|(d, _)| *d == Device::Pointer));
    // And back, in the middle of a scroll.
    e.pen(down(at(100, 200)), t, &mut o);
    e.pen(down(at(100, 2000)), t, &mut o); o.take();
    e.set_finger(false, &mut o);
    e.pen(down(at(100, 2500)), t, &mut o);
    assert!(e.is_finger() && o.take().iter().all(|(d, _)| *d == Device::Finger));
}
#[test]
fn letting_go_ends_a_scroll_and_a_selection() {
    for select in [false, true] {
        let (mut e, mut o, t) = finger();
        let held = |p: Pen| Pen { near_tip_button: select, ..p };
        e.pen(held(at(8960, 5120)), t, &mut o);
        e.pen(held(down(at(8960, 5120))), t, &mut o);
        e.pen(held(down(at(8960, 1000))), t, &mut o); o.take();
        e.release_all(&mut o);
        let last = if select { (Device::Pointer, (EV_KEY, BTN_LEFT, 0)) } else { (Device::Finger, (EV_KEY, BTN_TOUCH, 0)) };
        assert_eq!(o.take().last(), Some(&last));
    }
}
#[test]
fn nothing_stays_stuck() {
    let (mut e, mut o) = engine(|_| {});
    e.pad(buttons(1), Instant::now(), &mut o); o.take();
    e.set_config(Config::default(), &mut o);
    assert_eq!(o.keys(), [(44, 0), (29, 0)]);
    e.pad(buttons(1), Instant::now(), &mut o); // still physically down: must not fire again
    e.pad(buttons(0), Instant::now(), &mut o);
    assert_eq!(o.keys(), []);
    e.set_paused(true, &mut o);
    e.pad(buttons(1), Instant::now(), &mut o);
    e.set_paused(false, &mut o);
    e.pad(buttons(0), Instant::now(), &mut o);
    assert_eq!(o.keys(), []);
    e.pad(buttons(1), Instant::now(), &mut o);
    assert_eq!(o.keys(), [(29, 1), (44, 1)]);
}
#[test]
fn pressure_curve() {
    let p = |f: fn(&mut Pressure)| { let mut p = Pressure { auto: false, ..Pressure::default() }; f(&mut p); p };
    assert_eq!(apply_curve(&p(|_| {}), 0, 4096), 4096);
    assert_eq!(apply_curve(&p(|c| c.lightest = 100), 0, 100), 0);
    assert_eq!(apply_curve(&p(|c| c.hardest = 500), 0, 500), MAX_PRESSURE);
    assert_eq!(apply_curve(&p(|c| c.hardest = 500), 0, 3000), MAX_PRESSURE);
    assert!(apply_curve(&p(|c| c.curve = PRESETS[1].1.to_vec()), 0, 1000) > 2000);
    assert!(apply_curve(&p(|c| c.curve = PRESETS[2].1.to_vec()), 0, 1000) < 500);
    // A raised start gives every touch some pressure, but no touch gives none.
    let raised = p(|c| c.curve = vec![[0.0, 0.25], [1.0, 1.0]]);
    assert!(apply_curve(&raised, 0, 1) > 2000 && apply_curve(&raised, 0, 0) == 0);
    assert_eq!(apply_curve(&p(|_| {}), 0, 1), 1);
    let mut last = 0;
    for raw in 0..=MAX_PRESSURE { let v = apply_curve(&p(|c| c.curve = PRESETS[3].1.to_vec()), 0, raw); assert!(v >= last); last = v; }
}
/// Draws a stroke whose hardest moment is `raw`.
fn stroke(e: &mut Engine, o: &mut Log, raw: i32) {
    for i in 0..20 { e.pen(touch(raw * (10 - i32::abs(i - 10)).max(1) / 10), Instant::now(), o); e.pen(touch(raw * (10 - i32::abs(i - 10)).max(1) / 10), Instant::now(), o); e.pen(touch(raw * (10 - i32::abs(i - 10)).max(1) / 10), Instant::now(), o); }
    e.pen(hover(), Instant::now(), o);
}
#[test]
fn pressure_range_follows_how_this_person_presses() {
    let (mut e, mut o) = engine(|c| c.pressure.auto = true);
    assert_eq!(e.hardest(), HARDEST_START);
    for _ in 0..40 { stroke(&mut e, &mut o, 400); }
    assert_eq!(e.hardest(), 800); // a usual stroke peaks at half pressure
    // Even a dozen very hard presses don't make the usual ones faint.
    for _ in 0..12 { stroke(&mut e, &mut o, 7500); }
    assert_eq!(e.hardest(), 800);
    // Pressing harder most of the time does count, up to what a hand can keep up.
    for _ in 0..30 { stroke(&mut e, &mut o, 900); }
    assert_eq!(e.hardest(), 1800);
    for _ in 0..40 { stroke(&mut e, &mut o, 8000); }
    assert_eq!(e.hardest(), 3500);
    // A dot or a spike is not a stroke.
    let (before, lessons) = (e.strokes().to_vec(), e.lessons());
    for _ in 0..5 { e.pen(touch(3000), Instant::now(), &mut o); }
    e.pen(hover(), Instant::now(), &mut o);
    assert_eq!((e.strokes(), e.lessons()), (&before[..], lessons));
    // It never changes in the middle of a stroke.
    for _ in 0..200 { e.pen(touch(500), Instant::now(), &mut o); }
    assert_eq!(e.hardest(), 3500);
    let kept = e.strokes().to_vec();
    assert_eq!(Engine::new(Config::default(), kept).hardest(), 3500);
    e.forget_presses();
    assert_eq!(e.hardest(), HARDEST_START);
    assert_eq!(Engine::new(Config::default(), vec![-5, 0, 99999]).hardest(), HARDEST_START);
}

/// What an app feels, by the rules of libinput: a pen touches from 5% of the
/// scale, stops at 1%, and 1% is what it reports as zero.
#[derive(Default)]
struct Felt { value: i32, near: bool, down: bool, touches: u32, pressures: Vec<f64> }
impl Felt {
    fn frame(&mut self, events: &[Event]) {
        let was_near = self.near;
        for (kind, code, v) in events { match (*kind, *code) { (EV_ABS, ABS_PRESSURE) => self.value = *v, (EV_KEY, BTN_TOOL_PEN) => self.near = *v == 1, _ => {} } }
        assert!(was_near || !self.near || self.value == 0, "arrives already pressed, which libinput takes for a worn tip");
        let (hi, lo) = (MAX_PRESSURE * 5 / 100, MAX_PRESSURE / 100);
        if self.value >= hi && !self.down { self.down = true; self.touches += 1; } else if self.value <= lo { self.down = false; }
        if self.down { self.pressures.push(f64::from(self.value - lo) / f64::from(MAX_PRESSURE - lo)); }
    }
}
#[derive(Default)]
struct App(Felt);
impl Output for App {
    fn emit(&mut self, d: Device, e: &[Event]) { if d == Device::Pen { self.0.frame(e); } }
    fn run(&mut self, _: &str) {}
    fn next_monitor(&mut self) {}
    fn switch_cover(&mut self) {}
    fn switch_pen(&mut self) {}
}
#[test]
fn apps_feel_even_the_lightest_touch() {
    for hover_first in [true, false] { for raw in [1, 2, 5, 20, 80, 200, 400, 409, 410, 411, 1000, 8191] {
        let (mut e, _) = engine(|_| {});
        let mut app = App::default();
        if hover_first { e.pen(hover(), Instant::now(), &mut app); }
        for _ in 0..4 { e.pen(touch(raw), Instant::now(), &mut app); }
        assert!(app.0.down, "{raw} is not felt");
        // Right after the nudge, the value is the true one.
        let (got, want) = (*app.0.pressures.last().unwrap(), f64::from(raw) / f64::from(MAX_PRESSURE));
        assert!((got - want).abs() < 0.0004, "{raw}: {got} instead of {want}");
        e.pen(hover(), Instant::now(), &mut app);
        assert!(!app.0.down);
        assert_eq!(app.0.touches, 1);
    } }
}
#[test]
fn a_stroke_that_fades_to_almost_nothing_is_not_cut_in_two() {
    let (mut e, _) = engine(|_| {});
    let mut app = App::default();
    e.pen(hover(), Instant::now(), &mut app);
    for raw in [900, 300, 60, 10, 1, 10, 60, 300, 900] { e.pen(touch(raw), Instant::now(), &mut app); }
    assert_eq!((app.0.touches, app.0.down), (1, true));
}
#[test]
fn scrolling_teaches_nothing_about_pressure() {
    let (mut e, mut o, t) = finger();
    for _ in 0..50 { e.pen(down(at(8960, 5120)), t, &mut o); }
    e.pen(at(8960, 5120), t, &mut o);
    assert!(e.strokes().is_empty());
}
#[test]
fn the_dial_switches_between_zooming_and_scrolling() {
    let (mut e, mut o) = engine(|_| {});
    let turn = |d| Pad { dial: d, ..Pad::default() };
    let press = Pad { dial_pressed: true, ..Pad::default() };
    for p in [press, Pad::default()] { e.pad(p, Instant::now(), &mut o); }
    assert!(e.second_dial && o.take().is_empty());
    e.pad(turn(1), Instant::now(), &mut o);
    assert_eq!(o.take()[0], (Device::Mouse, (EV_REL, REL_WHEEL, -1)));
    e.pad(turn(-1), Instant::now(), &mut o);
    assert_eq!(o.take()[0], (Device::Mouse, (EV_REL, REL_WHEEL, 1)));
    for p in [press, Pad::default()] { e.pad(p, Instant::now(), &mut o); }
    e.pad(turn(1), Instant::now(), &mut o);
    assert_eq!(o.keys(), [(29, 1), (13, 1), (13, 0), (29, 0)]);
}
#[test]
fn an_apps_own_shortcut_wins_and_ends_as_it_began() {
    let (mut e, mut o) = engine(|c| c.apps = vec![crate::config::AppShortcuts { app: "krita".into(), shortcuts: [("button1".to_string(), "f5".to_string())].into(), smoothing: None }]);
    e.set_app(Some(0));
    e.pad(buttons(1), Instant::now(), &mut o);
    e.set_app(None);
    e.pad(buttons(0), Instant::now(), &mut o);
    assert_eq!(o.keys(), [(63, 1), (63, 0)]);
    e.pad(buttons(1), Instant::now(), &mut o);
    assert_eq!(o.keys(), [(29, 1), (44, 1)]);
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
/// Draws a path given in millimetres over time, and returns the line that came out, as (x, y, time).
fn draw(strength: f64, seconds: f64, path: impl Fn(f64) -> (f64, f64)) -> Vec<(f64, f64, f64)> {
    let (mut e, mut o) = engine(|c| c.pen.smoothing = strength);
    let (start, unit) = (Instant::now(), f64::from(MAX_X) / WIDTH_MM);
    let mut line = vec![];
    let steps = (seconds / 0.006) as u32;
    for i in 0..=steps {
        let t = f64::from(i) * 0.006;
        let (x, y) = path(t);
        e.pen(Pen { x: (x * unit) as i32, y: (y * unit) as i32, ..touch(500) }, start + Duration::from_secs_f64(t), &mut o);
        line.push((f64::from(e.shown.x) / unit, f64::from(e.shown.y) / unit, t));
    }
    line
}
fn spread(v: impl Iterator<Item = f64>) -> f64 { let (lo, hi) = v.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v))); hi - lo }

#[test]
fn steadying_removes_a_tremor() {
    let mut table = vec![];
    // A slow line across, with the hand trembling 0.4 mm to each side, at several speeds a hand trembles at.
    for speed in [5.0, 10.0, 22.0] { for shakes in [7.0, 9.0, 12.0] {
        let wobble = |strength| spread(draw(strength, 3.0, |t| (20.0 + speed * t, 60.0 + 0.4 * (t * shakes * std::f64::consts::TAU).sin())).iter().filter(|p| p.2 > 0.6).map(|p| p.1));
        table.push((speed, shakes, wobble(0.0), wobble(0.5), wobble(1.0)));
        assert!(wobble(0.0) > 0.75);
        assert!(wobble(0.5) < 0.40, "{} left at half strength, {shakes} per second at {speed} mm/s", wobble(0.5));
        assert!(wobble(1.0) < 0.10, "{} left at full strength, {shakes} per second at {speed} mm/s", wobble(1.0));
    } }
    for row in table { println!("mm/s, tremor per second, mm at off, half and full: {row:.2?}"); }
}
#[test]
fn steadying_keeps_small_letters() {
    // Loops 3 mm high, three a second, like quick handwriting.
    let loops = |strength| spread(draw(strength, 2.0, |t| (30.0 + 12.0 * t + 1.5 * (t * 3.0 * std::f64::consts::TAU).cos(), 60.0 + 1.5 * (t * 3.0 * std::f64::consts::TAU).sin())).iter().filter(|p| p.2 > 0.5).map(|p| p.1));
    assert!(loops(0.0) > 2.95);
    println!("3 mm letters at half and full: {:.2} {:.2}", loops(0.5), loops(1.0));
    assert!(loops(0.5) > 2.6 && loops(1.0) > 2.2, "{} {}", loops(0.5), loops(1.0));
}
#[test]
fn a_steadied_line_stays_close_and_ends_where_the_pen_did() {
    for speed in [3.0f64, 10.0, 40.0, 120.0, 400.0] {
        for strength in [0.0, 0.3, 1.0] {
            let line = draw(strength, (180.0 / speed).min(1.5), |t| (20.0 + speed * t, 60.0));
            let (x, _, t) = line[line.len() - 1];
            let behind = 20.0 + speed * t - x;
            assert!(behind <= 2.8 * f64::powf(strength, 0.6) + 0.02 + speed * 0.006, "{behind} mm behind at {speed} mm/s, strength {strength}");
        }
    }
    for lift in [hover(), Pen::default()] {
        let (mut e, mut o) = engine(|c| c.pen.smoothing = 1.0);
        let mut t = Instant::now();
        for i in 0..100 { e.pen(Pen { x: 2000 + i * 20, y: 3000, ..touch(500) }, t, &mut o); t += Duration::from_millis(6); }
        assert!(e.shown.x < 3900);
        o.take();
        // The rest of the line comes a point at a time, because desktops merge what arrives together.
        e.pen(lift, t, &mut o);
        let mut seen = vec![e.shown.x];
        while e.shown.tip {
            assert!(e.next_tick().is_some() && e.shown.pressure > on_device(400));
            e.tick(t, &mut o);
            t += Duration::from_millis(4);
            e.tick(t, &mut o);
            if e.shown.tip { seen.push(e.shown.x); }
        }
        assert!(seen.len() >= 5 && seen.len() <= 12 && seen.windows(2).all(|w| w[0] < w[1]), "{seen:?}");
        assert_eq!(seen.last(), Some(&3980));
        assert_eq!((e.shown.tool.is_some(), e.next_tick()), (lift.near, None));
        // A new stroke right away doesn't get joined to the last one.
        for i in 0..100 { e.pen(Pen { x: 2000 + i * 20, y: 3000, ..touch(500) }, t, &mut o); t += Duration::from_millis(6); }
        e.pen(lift, t, &mut o);
        o.take();
        e.pen(Pen { x: 9000, y: 9000, ..touch(500) }, t, &mut o);
        let ev = o.pen();
        let up = ev.iter().position(|e| *e == (EV_KEY, BTN_TOUCH, 0)).unwrap();
        assert!(ev[..up].contains(&(EV_ABS, ABS_X, 3980)) && ev[up..].contains(&(EV_ABS, ABS_X, 9000)) && ev[up..].contains(&(EV_KEY, BTN_TOUCH, 1)));
    }
}
#[test]
fn pressure_stays_with_its_place_on_a_steadied_line() {
    // Pressed hard only in the middle of the line.
    let (mut e, mut o) = engine(|c| c.pen.smoothing = 1.0);
    let start = Instant::now();
    let mut hardest = (0, 0);
    for i in 0..300 {
        let raw = 300 + (3000.0 * (-(f64::from(i) - 150.0).powi(2) / 400.0).exp()) as i32;
        e.pen(Pen { x: 3000 + i * 10, y: 3000, ..touch(raw) }, start + Duration::from_millis(6 * i as u64), &mut o);
        if e.shown.pressure > hardest.0 { hardest = (e.shown.pressure, e.shown.x); }
    }
    assert!((hardest.1 - 4500).abs() < 40, "thickest at {} instead of 4500", hardest.1);
}
#[test]
fn straight_lines_stay_straight() {
    let (mut e, mut o) = engine(|c| c.buttons[0] = "pen:straight".into());
    let t = Instant::now();
    e.pen(hover(), t, &mut o);
    e.pad(buttons(1), t, &mut o);
    let mut at = |x, y| { e.pen(Pen { x, y, ..touch(500) }, t, &mut o); (e.shown.x, e.shown.y) };
    assert_eq!(at(5000, 5000), (5000, 5000));
    assert_eq!(at(5050, 5010), (5000, 5000)); // not clear yet which way
    assert_eq!(at(5200, 5030), (5200, 5000));
    assert_eq!(at(7000, 5400), (7000, 5000)); // it keeps its direction
    assert_eq!(at(4000, 5400), (4000, 5000));
    // The next line starts afresh, here at a slant.
    e.pen(hover(), t, &mut o);
    let mut at = |x, y| { e.pen(Pen { x, y, ..touch(500) }, t, &mut o); (e.shown.x, e.shown.y) };
    at(1000, 1000);
    let (x, y) = at(2100, 1900);
    assert_eq!((x, y), (2000, 2000));
    assert_eq!(at(17000, 10000), (10240, 10240)); // stops at the bottom, still on its line
}
#[test]
fn pointing_and_scrolling_are_never_smoothed() {
    let (mut e, mut o) = engine(|c| c.pen.smoothing = 1.0);
    let t = Instant::now();
    e.pen(hover(), t, &mut o); o.take();
    e.pen(Pen { x: 9000, ..hover() }, t + Duration::from_millis(6), &mut o);
    assert_eq!(o.pen(), [(EV_ABS, ABS_X, 9000)]);
    // A stroke starts exactly where the pen touches.
    e.pen(Pen { x: 9400, ..touch(500) }, t + Duration::from_millis(12), &mut o);
    assert!(o.pen().contains(&(EV_ABS, ABS_X, 9400)));
}
#[test]
fn a_button_can_do_something_else_when_held() {
    let (mut e, mut o) = engine(|c| { c.hold.insert("button1".into(), "f5".into()); });
    let t = Instant::now();
    let ms = Duration::from_millis;
    // Pressed: nothing happens until it is let go.
    e.pad(buttons(1), t, &mut o);
    assert!(e.next_tick().is_some() && o.keys().is_empty());
    e.pad(buttons(0), t + ms(120), &mut o);
    assert_eq!(o.keys(), [(29, 1), (44, 1), (44, 0), (29, 0)]);
    // Held.
    e.pad(buttons(1), t, &mut o);
    e.tick(t + ms(300), &mut o);
    assert!(o.keys().is_empty());
    e.tick(t + ms(360), &mut o);
    assert_eq!(o.keys(), [(63, 1)]);
    assert!(!e.next_tick().is_some());
    e.pad(buttons(0), t + ms(900), &mut o);
    assert_eq!(o.keys(), [(63, 0)]);
    // Buttons without a second action don't wait.
    e.pad(buttons(4), t, &mut o);
    assert_eq!(o.keys(), [(48, 1)]);
    e.pad(buttons(5), t, &mut o);
    e.release_all(&mut o);
    assert!(!e.next_tick().is_some() && o.keys() == [(48, 0)]);
}
#[test]
fn precise_slows_the_pen_down_around_where_it_was() {
    let (mut e, mut o) = engine(|c| c.buttons[0] = "pen:precise".into());
    let t = Instant::now();
    let at_x = |x| Pen { x, ..hover() };
    e.pen(at_x(5000), t, &mut o);
    e.pad(buttons(1), t, &mut o);
    e.pen(at_x(5000), t, &mut o);
    e.pen(at_x(6000), t, &mut o);
    assert_eq!(e.shown.x, 5300);
    e.pen(at_x(4000), t, &mut o);
    assert_eq!(e.shown.x, 4700);
    e.pad(buttons(0), t, &mut o);
    e.pen(at_x(4000), t, &mut o);
    assert_eq!(e.shown.x, 4000);
}
#[test]
fn the_dial_can_scroll_faster_but_buttons_do_not() {
    let (mut e, mut o) = engine(|c| { c.dial.scroll_steps = 3; c.dial.clockwise = "scroll:down".into(); c.buttons[0] = "scroll:down".into(); });
    e.pad(Pad { dial: 1, ..Pad::default() }, Instant::now(), &mut o);
    assert_eq!(o.take(), [(Device::Mouse, (EV_REL, REL_WHEEL, -3)), (Device::Mouse, (EV_REL, REL_WHEEL_HI_RES, -360))]);
    e.pad(buttons(1), Instant::now(), &mut o);
    assert_eq!(o.take()[0], (Device::Mouse, (EV_REL, REL_WHEEL, -1)));
}
#[test]
fn holding_the_finger_still_can_be_turned_off() {
    let (mut e, mut o, t) = finger();
    let mut c = e.config().clone();
    c.touch.hold_ms = 0;
    e.set_config(c, &mut o); o.take();
    e.pen(down(at(8960, 5120)), t, &mut o);
    e.pen(down(at(8960, 5120)), t + Duration::from_secs(9), &mut o);
    e.pen(at(8960, 5120), t + Duration::from_secs(9), &mut o);
    assert_eq!(o.take().iter().filter(|(_, (k, c, v))| (*k, *c, *v) == (EV_KEY, BTN_LEFT, 1)).count(), 1);
}

#[test]
fn holding_still_right_clicks_even_if_the_tablet_goes_silent() {
    let (mut e, mut o, t) = finger();
    e.pen(down(at(8960, 5120)), t, &mut o);
    let mut now = t;
    while let Some(wait) = e.next_tick() { now += wait; e.tick(now, &mut o); assert!(now - t < Duration::from_secs(2)); }
    assert_eq!(o.take(), click(BTN_LEFT + 1));
    assert!((now - t).as_millis() < 640);
    e.pen(at(8960, 5120), now, &mut o);
    assert_eq!(o.take(), []);
}
#[test]
fn a_steadied_line_catches_up_when_the_pen_pauses() {
    let (mut e, mut o) = engine(|c| c.pen.smoothing = 1.0);
    let mut t = Instant::now();
    for i in 0..100 { e.pen(Pen { x: 2000 + i * 20, y: 3000, ..touch(500) }, t, &mut o); t += Duration::from_millis(6); }
    assert!(e.shown.x < 3900);
    let paused = t;
    while let Some(wait) = e.next_tick() { t += wait; e.tick(t, &mut o); assert!(t - paused < Duration::from_secs(1), "still at {}", e.shown.x); }
    assert!((e.shown.x - 3980).abs() <= 3 && e.shown.tip);
    // Lifting then has nothing left to draw.
    e.pen(hover(), t, &mut o);
    while let Some(wait) = e.next_tick() { t += wait; e.tick(t, &mut o); }
    assert!(!e.shown.tip);
}
#[test]
fn a_double_tap_lands_on_one_spot() {
    let (mut e, mut o, t) = finger();
    let ms = Duration::from_millis;
    let tap = |e: &mut Engine, o: &mut Log, p: Pen, t| { e.pen(down(p), t, o); e.pen(p, t + ms(60), o); };
    let place = |e: &Engine| e.pointer.unwrap();
    tap(&mut e, &mut o, at(8960, 5120), t);
    let first = place(&e);
    e.pen(at(9100, 5200), t + ms(120), &mut o);
    assert_ne!(place(&e), first);
    o.take();
    e.pen(down(at(9110, 5210)), t + ms(200), &mut o);
    assert_eq!(place(&e), first);
    e.pen(at(9110, 5210), t + ms(260), &mut o);
    assert!(o.take().ends_with(&click(BTN_LEFT)) || place(&e) != first);
    // Not if it comes later, or somewhere else.
    tap(&mut e, &mut o, at(9110, 5210), t + ms(1500));
    let third = place(&e);
    assert_ne!(third, first);
    e.pen(down(at(9800, 5210)), t + ms(1700), &mut o);
    assert_ne!(place(&e), third);
}
#[test]
fn steadying_can_differ_in_one_app() {
    let (mut e, mut o) = engine(|c| c.apps = vec![crate::config::AppShortcuts { app: "krita".into(), smoothing: Some(1.0), ..Default::default() }]);
    let mut behind = |e: &mut Engine| {
        let mut t = Instant::now();
        for i in 0..100 { e.pen(Pen { x: 2000 + i * 20, y: 3000, ..touch(500) }, t, &mut o); t += Duration::from_millis(6); }
        let b = 3980 - e.shown.x;
        e.release_all(&mut o);
        b
    };
    assert_eq!(behind(&mut e), 0);
    e.set_app(Some(0));
    assert!(behind(&mut e) > 80);
}

/// Follows every virtual device the way the kernel would, and objects to anything that makes no sense.
#[derive(Default)]
struct Kernel { down: std::collections::HashSet<(u8, u16)>, finger: i32, frames: u64 }
impl Kernel {
    fn is_down(&self, d: Device, code: u16) -> bool { self.down.contains(&(d as u8, code)) }
}
impl Output for Kernel {
    fn emit(&mut self, d: Device, events: &[Event]) {
        self.frames += 1;
        assert!(!events.is_empty());
        for (kind, code, v) in events {
            match *kind {
                EV_KEY if *v == 1 => assert!(self.down.insert((d as u8, *code)), "{d:?} {code} pressed twice"),
                EV_KEY => assert!(self.down.remove(&(d as u8, *code)), "{d:?} {code} let go without being pressed"),
                EV_ABS if *code == ABS_MT_ID => { assert_ne!(*v < 0, self.finger < 1, "finger {v} after {}", self.finger); self.finger = *v; }
                EV_ABS => assert!((0..=FINE.max(MAX_X)).contains(v), "{d:?} {code} = {v}"),
                _ => {}
            }
        }
        let tool = self.is_down(Device::Pen, BTN_TOOL_PEN) || self.is_down(Device::Pen, BTN_TOOL_RUBBER);
        assert!(!(self.is_down(Device::Pen, BTN_TOOL_PEN) && self.is_down(Device::Pen, BTN_TOOL_RUBBER)), "two tools at once");
        assert!(tool || ![BTN_TOUCH, BTN_STYLUS, BTN_STYLUS2].iter().any(|b| self.is_down(Device::Pen, *b)), "touching without a pen");
    }
    fn run(&mut self, _: &str) {}
    fn next_monitor(&mut self) {}
    fn switch_cover(&mut self) {}
    fn switch_pen(&mut self) {}
}
#[test]
fn random_input_never_confuses_it() {
    let actions = ["", "ctrl+z", "ctrl", "shift+a", "mouse:left", "mouse:right", "mouse:middle", "eraser", "scroll:up", "pen:precise", "pen:straight", "pen:switch", "dial:switch", "monitor:next", "cover:switch"];
    for seed in 1..=3000u64 {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut random = move |n: u64| { state ^= state << 13; state ^= state >> 7; state ^= state << 17; state % n };
        let pick = |random: &mut dyn FnMut(u64) -> u64| actions[random(actions.len() as u64) as usize].to_string();
        let settings = |random: &mut dyn FnMut(u64) -> u64| {
            let mut c = Config::default();
            for b in &mut c.buttons { *b = pick(random); }
            (c.dial.press, c.dial.clockwise, c.pen.near_tip, c.pen.far) = (pick(random), pick(random), pick(random), pick(random));
            if random(2) == 0 { c.hold.insert("button1".into(), pick(random)); c.hold.insert("dial_press".into(), pick(random)); }
            c.pen.smoothing = random(3) as f64 / 2.0;
            c.touch.hold_ms = random(2) as u32 * 600;
            c
        };
        let mut k = Kernel::default();
        let mut e = Engine::new(settings(&mut random), vec![]);
        let mut decoder = crate::protocol::Decoder::default();
        let mut now = Instant::now();
        let (mut x, mut y) = (9000u16, 5000u16);
        for _ in 0..600 {
            now += Duration::from_millis([1, 6, 6, 6, 40, 700][random(6) as usize]);
            match random(24) {
                0 => e.set_finger(random(2) == 0, &mut k),
                1 => e.set_paused(random(2) == 0, &mut k),
                2 if random(4) == 0 => e.set_config(settings(&mut random), &mut k),
                3 if random(4) == 0 => e.release_all(&mut k),
                4..=7 => {
                    let r = [4, u8::from(random(6) == 0), u8::from(random(6) == 0), random(2) as u8, (random(256) & random(256)) as u8, 0, 0, 0];
                    if let Some(crate::protocol::Report::Pad(p)) = decoder.decode(&r) { e.pad(p, now, &mut k); }
                }
                8 | 9 => e.tick(now, &mut k),
                _ => {
                    (x, y) = ((x.wrapping_add(random(400) as u16)) % 18000, (y.wrapping_add(random(300) as u16)) % 10300);
                    let flags = [0x10, 0x10, 0x11, 0x11, 0x11, 0x11, 0x00, 0x13, 0x30, 0x31][random(10) as usize];
                    let p = if flags & 2 != 0 { 0x1fff } else if flags & 1 != 0 { random(3000) as u16 } else { 0 };
                    let ([xl, xh], [yl, yh], [pl, ph]) = (x.to_le_bytes(), y.to_le_bytes(), p.to_le_bytes());
                    if let Some(crate::protocol::Report::Pen(p)) = decoder.decode(&[1, flags, xl, xh, yl, yh, pl, ph, 0, 0]) { e.pen(p, now, &mut k); }
                }
            }
        }
        e.release_all(&mut k);
        assert!(k.down.is_empty() && k.finger < 1, "seed {seed} leaves {:?} and finger {}", k.down, k.finger);
        assert!(k.frames > 50);
    }
}
