use super::{*, finger::LONG_PRESS};
use crate::{config::{Area, Pressure}, protocol::{MAX_PRESSURE, MAX_X, MAX_Y, WIDTH_MM}};
use std::time::Duration;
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
    assert_eq!(o.pen(), [(EV_ABS, ABS_PRESSURE, 4000), (EV_KEY, BTN_TOUCH, 1)]);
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
    e.pen(down(at(8960, 2048)), t + LONG_PRESS * 2, &mut o);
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
    assert_eq!(e.hardest(), 500);
    // Pressing harder now and then raises it. One jab doesn't.
    stroke(&mut e, &mut o, 7000);
    assert_eq!(e.hardest(), 500);
    for _ in 0..6 { stroke(&mut e, &mut o, 900); }
    assert_eq!(e.hardest(), 1125);
    // A pause at full pressure is not a stroke, and neither is a dot or a spike.
    let before = e.strokes().to_vec();
    for _ in 0..5 { e.pen(touch(3000), Instant::now(), &mut o); }
    e.pen(hover(), Instant::now(), &mut o);
    assert_eq!(e.strokes(), before);
    // It never changes in the middle of a stroke.
    for _ in 0..200 { e.pen(touch(5000), Instant::now(), &mut o); }
    assert_eq!(e.hardest(), 1125);
    let kept = e.strokes().to_vec();
    assert_eq!(Engine::new(Config::default(), kept).hardest(), 1125);
    e.forget_presses();
    assert_eq!(e.hardest(), HARDEST_START);
    assert_eq!(Engine::new(Config::default(), vec![-5, 0, 99999]).hardest(), HARDEST_START);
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
    for p in [press, Pad::default()] { e.pad(p, &mut o); }
    assert!(e.second_dial && o.take().is_empty());
    e.pad(turn(1), &mut o);
    assert_eq!(o.take()[0], (Device::Mouse, (EV_REL, REL_WHEEL, -1)));
    e.pad(turn(-1), &mut o);
    assert_eq!(o.take()[0], (Device::Mouse, (EV_REL, REL_WHEEL, 1)));
    for p in [press, Pad::default()] { e.pad(p, &mut o); }
    e.pad(turn(1), &mut o);
    assert_eq!(o.keys(), [(29, 1), (13, 1), (13, 0), (29, 0)]);
}
#[test]
fn an_apps_own_shortcut_wins_and_ends_as_it_began() {
    let (mut e, mut o) = engine(|c| c.apps = vec![crate::config::AppShortcuts { app: "krita".into(), shortcuts: [("button1".to_string(), "f5".to_string())].into() }]);
    e.set_app(Some(0));
    e.pad(buttons(1), &mut o);
    e.set_app(None);
    e.pad(buttons(0), &mut o);
    assert_eq!(o.keys(), [(63, 1), (63, 0)]);
    e.pad(buttons(1), &mut o);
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
#[test]
fn smoothing_steadies_slow_moves_and_keeps_up_with_fast_ones() {
    // How far the pen trails, in tablet units, after moving at a steady speed.
    let lag = |strength: f64, step: i32| {
        let (mut e, mut o) = engine(|c| c.pen.smoothing = strength);
        let mut t = Instant::now();
        for i in 0..100 { e.pen(Pen { x: 1000 + i * step, ..hover() }, t, &mut o); t += Duration::from_millis(6); }
        f64::from(1000 + 99 * step - e.shown.x)
    };
    assert_eq!(lag(0.0, 100), 0.0);
    // In time instead of distance, a quick stroke trails far less than a slow one.
    assert!(lag(0.8, 100) / 100.0 < lag(0.8, 5) / 5.0 / 2.0, "{} {}", lag(0.8, 100), lag(0.8, 5));
    assert!(lag(1.0, 20) > lag(0.3, 20));
    // Jitter shrinks, and the pen still gets to where it is held.
    let (mut e, mut o) = engine(|c| c.pen.smoothing = 0.8);
    let mut t = Instant::now();
    let mut seen = vec![];
    for i in 0..400 { e.pen(Pen { x: 5000 + if i % 2 == 0 { 12 } else { -12 }, ..hover() }, t, &mut o); t += Duration::from_millis(6); if i > 300 { seen.push(e.shown.x); } }
    assert!(seen.iter().all(|x| (x - 5000).abs() <= 3), "{seen:?}");
}
