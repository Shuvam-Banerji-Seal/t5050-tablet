//! The tablet itself: press or click a control to set what it does.
use crate::{action_rows, apps, art::{self, Look, Pen, Tablet}, callouts::Callouts, state::{App, drawing}};
use adw::prelude::*;
use gtk::{cairo, glib};
use std::{cell::{Cell, RefCell}, collections::VecDeque, rc::Rc};
use t5050_core::{config::{AppShortcuts, Control}, ipc::Status, protocol::{MAX_PRESSURE, MAX_X, MAX_Y}};

/// Room for the labels, left of the tablet.
const LABELS: f64 = 190.0;
const GAP: f64 = 30.0;

fn tablet_in(w: f64, h: f64) -> Tablet { Tablet::fit(LABELS + GAP, 14.0, w - LABELS - GAP - 16.0, h - 40.0) }
fn is_second(c: Control) -> bool { matches!(c, Control::Dial2Clockwise | Control::Dial2Counter) }
fn is_dial(c: Control) -> bool { is_second(c) || matches!(c, Control::DialPress | Control::DialClockwise | Control::DialCounter) }
/// Where a control is on the tablet, for its label and the line to it.
fn spot(t: &Tablet, c: Control) -> (f64, f64) {
    let (cx, cy, r) = t.dial();
    match c {
        Control::Button(i) => { let (x, y, _, h) = t.key(i); (x, y + h / 2.0) }
        Control::DialCounter | Control::Dial2Counter => (cx - 0.72 * r, cy - 0.70 * r),
        Control::DialClockwise | Control::Dial2Clockwise => (cx - 0.72 * r, cy + 0.70 * r),
        _ => (cx - 0.46 * r, cy),
    }
}
fn at_point(t: &Tablet, second: bool, x: f64, y: f64) -> Option<Control> {
    for i in 0..8 { let (kx, ky, kw, kh) = t.key(i); if x >= kx && x < kx + kw && y >= ky && y < ky + kh { return Some(Control::Button(i)); } }
    let (cx, cy, r) = t.dial();
    match (x - cx).hypot(y - cy) {
        d if d <= r * 0.5 => Some(Control::DialPress),
        d if d <= r * 1.1 => Some(match (y < cy, second) { (true, false) => Control::DialCounter, (false, false) => Control::DialClockwise, (true, true) => Control::Dial2Counter, (false, true) => Control::Dial2Clockwise }),
        _ => None,
    }
}

/// Where the pen is drawn: place on the active area from 0 to 1, and height.
#[derive(Clone, Copy, PartialEq)]
struct Pose { x: f64, y: f64, lift: f64 }
const RESTING: Pose = Pose { x: 0.63, y: 0.80, lift: 0.0 };

/// Everything the picture needs that changes.
struct Scene { chosen: Cell<Control>, second: Cell<bool>, turned: Cell<i64>, pose: Cell<Pose>, trail: RefCell<VecDeque<(f64, f64, f64)>>, body: RefCell<Option<Painted>> }
/// The tablet's body, kept because it never changes. The size is width, height and scale.
struct Painted { surface: cairo::ImageSurface, size: (i32, i32, i32) }

pub fn build(app: &Rc<App>) -> gtk::Widget {
    let scene = Rc::new(Scene { chosen: Cell::new(Control::Button(0)), second: Cell::default(), turned: Cell::default(), pose: Cell::new(RESTING), trail: RefCell::default(), body: RefCell::default() });
    let picture = drawing("scene", glib::clone!(#[strong] app, #[strong] scene, move |a, cr, w, h| paint(&app, &scene, a, cr, w, h)));
    picture.set_content_height(430);
    let callouts = Rc::new(Callouts::new(&picture, &Control::ALL[..13], 1.0, |c, w, h| {
        let t = tablet_in(w, h);
        let (_, cy, r) = t.dial();
        let y = match c {
            Control::DialCounter | Control::Dial2Counter => cy - 0.80 * r,
            Control::DialClockwise | Control::Dial2Clockwise => cy + 0.80 * r,
            _ => spot(&t, c).1,
        };
        (t.x - LABELS - GAP + 4.0, y, LABELS, (t.key(0).3 - 4.0).min(30.0))
    }));

    let editor = adw::Bin::new();
    let show = Rc::new(glib::clone!(#[strong] app, #[strong] scene, #[strong] callouts, #[weak] editor, #[weak] picture, move |c: Control, rebuild: bool| {
        scene.chosen.set(c);
        if is_dial(c) && c != Control::DialPress { scene.second.set(is_second(c)); }
        let second = scene.second.get();
        callouts.show_only(|c| !matches!(c, Control::DialClockwise | Control::DialCounter) && !is_second(c) || is_dial(c) && c != Control::DialPress && is_second(c) == second);
        callouts.label(|c| app.action(c), |c| app.hold(c).0, c);
        picture.queue_draw();
        if !rebuild { return; }
        let hint = if is_dial(c) && c != Control::DialPress { "The dial has two sets of actions. Set its button to “Switch the dial” to change between them." } else { "Press a button on the tablet, or click one above, to pick it." };
        let groups = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(24).build();
        groups.append(&action_rows::build(&app, c, false, &c.title(), hint));
        if c.can_hold() { groups.append(&action_rows::build(&app, c, true, "When held down", "Something else to do when it is held for a third of a second. With this set, the first action waits until you let go.")); }
        else { groups.append(&scroll_speed(&app)); }
        editor.set_child(Some(&groups));
    }));
    callouts.connect_clicked(glib::clone!(#[strong] show, move |c| show(c, true)));
    let click = gtk::GestureClick::new();
    click.connect_pressed(glib::clone!(#[strong] show, #[strong] scene, #[weak] picture, move |_, _, x, y| {
        if let Some(c) = at_point(&tablet_in(f64::from(picture.width()), f64::from(picture.height())), scene.second.get(), x, y) { show(c, true); }
    }));
    picture.add_controller(click);

    // Whose shortcuts these are, and which set of the dial is shown.
    let bar = gtk::Box::builder().spacing(8).halign(gtk::Align::Center).build();
    let whose = gtk::DropDown::from_strings(&["Everywhere"]);
    let remove = gtk::Button::builder().icon_name("user-trash-symbolic").tooltip_text("Remove this app's shortcuts").css_classes(["flat"]).build();
    let other_dial = gtk::Button::builder().label("Show the dial's other set").css_classes(["flat"]).build();
    let refill = Rc::new(glib::clone!(#[strong] app, #[weak] whose, #[weak] remove, move || {
        let names: Vec<String> = std::iter::once("Everywhere".into()).chain(app.config().apps.iter().map(|a| format!("In {}", a.app))).collect();
        let chosen = app.editing().map_or(0, |i| i as u32 + 1);
        whose.set_model(Some(&gtk::StringList::new(&names.iter().map(String::as_str).collect::<Vec<_>>())));
        whose.set_selected(chosen);
        remove.set_visible(chosen > 0);
    }));
    let add = apps::picker("Add app", glib::clone!(#[strong] app, #[strong] refill, #[strong] show, #[strong] scene, move |name| {
        let known = app.config().apps.iter().position(|a| a.app.eq_ignore_ascii_case(&name));
        let i = known.unwrap_or_else(|| { app.edit(|c| c.apps.push(AppShortcuts { app: name, ..AppShortcuts::default() })); app.config().apps.len() - 1 });
        app.set_editing(Some(i));
        refill();
        show(scene.chosen.get(), true);
    }));
    refill();
    whose.connect_selected_notify(glib::clone!(#[strong] app, #[strong] show, #[strong] scene, #[weak] remove, move |d| {
        let i = d.selected();
        let to = if i == gtk::INVALID_LIST_POSITION { return } else { (i as usize).checked_sub(1) };
        if to == app.editing() { return; }
        app.set_editing(to);
        remove.set_visible(to.is_some());
        show(scene.chosen.get(), true);
    }));
    remove.connect_clicked(glib::clone!(#[strong] app, #[strong] refill, #[strong] show, #[strong] scene, move |_| {
        let Some(i) = app.editing() else { return };
        let old = app.config().apps[i].clone();
        let name = old.app.clone();
        app.set_editing(None);
        app.edit(|c| { c.apps.remove(i); });
        refill();
        show(scene.chosen.get(), true);
        app.toast_with(&format!("Removed the shortcuts for {name}"), "Undo", glib::clone!(#[strong] app, #[strong] refill, move || {
            app.edit(|c| c.apps.insert(i.min(c.apps.len()), old.clone()));
            refill();
        }));
    }));
    other_dial.connect_clicked(glib::clone!(#[strong] show, #[strong] scene, move |_| show(if scene.second.get() { Control::DialClockwise } else { Control::Dial2Clockwise }, true)));
    bar.append(&gtk::Label::new(Some("Shortcuts")));
    for w in [whose.upcast_ref::<gtk::Widget>(), remove.upcast_ref(), add.upcast_ref(), other_dial.upcast_ref()] { bar.append(w); }
    if !apps::on_hyprland() { for w in [whose.upcast_ref::<gtk::Widget>(), add.upcast_ref()] { w.set_sensitive(false); w.set_tooltip_text(Some("Shortcuts for single apps need Hyprland, which tells the driver which window is in front")); } }

    show(scene.chosen.get(), true);
    app.on_config(glib::clone!(#[strong] show, #[strong] scene, move |_| show(scene.chosen.get(), false)));
    let before = RefCell::new(Status::default());
    app.on_status(glib::clone!(#[weak] picture, #[strong] callouts, move |app| {
        let s = app.status();
        let old = before.replace(s.clone());
        live(app, &scene, &callouts, &*show, &picture, &old, &s);
    }));

    let below = adw::Clamp::builder().maximum_size(620).child(&editor).build();
    let page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(14).margin_top(18).margin_bottom(24).margin_start(18).margin_end(18).build();
    page.append(&bar);
    page.append(&callouts.widget);
    page.append(&below);
    gtk::ScrolledWindow::builder().child(&page).hscrollbar_policy(gtk::PolicyType::Never).build().upcast()
}

fn scroll_speed(app: &Rc<App>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::new();
    let row = adw::SpinRow::with_range(1.0, 20.0, 1.0);
    row.set_title("Scroll speed");
    row.set_subtitle("Steps for each click of the dial, when it scrolls");
    row.set_value(app.config().dial.scroll_steps.into());
    row.connect_value_notify(glib::clone!(#[strong] app, move |r| { let v = r.value() as i32; app.edit(|c| c.dial.scroll_steps = v); }));
    group.add(&row);
    group
}

/// Shows what the tablet is doing. While this page is in front, pressing a control picks it.
fn live(app: &App, scene: &Rc<Scene>, callouts: &Callouts, show: &dyn Fn(Control, bool), picture: &gtk::DrawingArea, old: &Status, s: &Status) {
    if s == old { return; }
    if s.second_dial != old.second_dial { scene.second.set(s.second_dial); show(scene.chosen.get(), false); }
    let pick = |c: Control| if app.paused() && scene.chosen.get() != c { show(c, true) };
    for i in 0..8 {
        let on = |s: &Status| s.pad.buttons >> i & 1 != 0;
        if on(s) != on(old) { callouts.light(Control::Button(i), on(s)); if on(s) { pick(Control::Button(i)); } }
    }
    if s.pad.dial_pressed != old.pad.dial_pressed { callouts.light(Control::DialPress, s.pad.dial_pressed); if s.pad.dial_pressed { pick(Control::DialPress); } }
    let turned = if old.version == s.version { s.dial_total - old.dial_total } else { 0 };
    if turned != 0 {
        scene.turned.set(scene.turned.get() + turned);
        let c = match (turned > 0, scene.second.get()) { (true, false) => Control::DialClockwise, (false, false) => Control::DialCounter, (true, true) => Control::Dial2Clockwise, (false, true) => Control::Dial2Counter };
        callouts.flash(c);
        pick(c);
    }
    if s.pen != old.pen {
        let (x, y) = (f64::from(s.pen.x) / f64::from(MAX_X), f64::from(s.pen.y) / f64::from(MAX_Y));
        let mut t = scene.trail.borrow_mut();
        t.push_back(if s.pen.near { (x, y, f64::from(s.pressure_out) / f64::from(MAX_PRESSURE)) } else { (-1.0, -1.0, 0.0) });
        if t.len() > 300 { t.pop_front(); }
        if s.pen.near { scene.pose.set(Pose { x, y, lift: if s.pen.tip { 0.0 } else { 10.0 } }); }
        else if old.pen.near { settle(scene, picture); }
    }
    picture.queue_draw();
}

/// Lays the pen back down once it leaves the tablet.
fn settle(scene: &Rc<Scene>, picture: &gtk::DrawingArea) {
    if !picture.settings().is_gtk_enable_animations() { scene.pose.set(RESTING); return; }
    let from = Cell::new(scene.pose.get());
    picture.add_tick_callback(glib::clone!(#[strong] scene, move |p, _| {
        let now = scene.pose.get();
        if now != from.get() { return glib::ControlFlow::Break; } // the pen is back
        let ease = |a: f64, b: f64| a + (b - a) * 0.16;
        let next = Pose { x: ease(now.x, RESTING.x), y: ease(now.y, RESTING.y), lift: ease(now.lift, RESTING.lift) };
        let done = (next.x - RESTING.x).hypot(next.y - RESTING.y) < 0.002;
        let next = if done { RESTING } else { next };
        scene.pose.set(next);
        from.set(next);
        p.queue_draw();
        if done { glib::ControlFlow::Break } else { glib::ControlFlow::Continue }
    }));
}

fn paint(app: &App, scene: &Scene, a: &gtk::DrawingArea, cr: &cairo::Context, w: f64, h: f64) {
    let (accent, s, t) = (a.color(), app.status(), tablet_in(w, h));
    // The body never changes, so it is painted once per size.
    let size = (w as i32, h as i32, a.scale_factor());
    let mut cached = scene.body.borrow_mut();
    if cached.as_ref().is_none_or(|c| c.size != size) {
        *cached = cairo::ImageSurface::create(cairo::Format::ARgb32, size.0 * size.2, size.1 * size.2).ok().map(|surface| {
            surface.set_device_scale(size.2.into(), size.2.into());
            if let Ok(cr) = cairo::Context::new(&surface) { t.draw_body(&cr); }
            Painted { surface, size }
        });
    }
    if let Some(p) = cached.as_ref() && cr.set_source_surface(&p.surface, 0.0, 0.0).is_ok() { let _ = cr.paint(); }
    let chosen = scene.chosen.get();
    t.draw_controls(cr, Look {
        lit: s.pad.buttons, dial_lit: s.pad.dial_pressed, dial_angle: scene.turned.get() as f64 * std::f64::consts::TAU / 24.0,
        chosen_key: if let Control::Button(i) = chosen { Some(i) } else { None }, chosen_dial: is_dial(chosen),
    }, &accent);

    // Lines from the labels to the controls.
    let second = scene.second.get();
    cr.set_line_width(1.0);
    for c in Control::ALL.into_iter().take(13).filter(|c| !is_dial(*c) || *c == Control::DialPress || is_second(*c) == second) {
        let (x, y) = spot(&t, c);
        let from = (t.x - GAP + 6.0, match c { Control::Button(_) | Control::DialPress => y, _ => { let (_, cy, r) = t.dial(); cy + if y < cy { -0.80 * r } else { 0.80 * r } } });
        if c == chosen { art::set(cr, &accent, 1.0); } else { cr.set_source_rgba(0.55, 0.56, 0.58, 0.75); }
        cr.move_to(from.0, from.1);
        cr.line_to(x - 3.0, y);
        let _ = cr.stroke();
        cr.arc(x - 1.0, y, 2.2, 0.0, std::f64::consts::TAU);
        let _ = cr.fill();
    }

    let (ax, ay, aw, ah) = t.active();
    let trail = scene.trail.borrow();
    cr.set_line_cap(cairo::LineCap::Round);
    for (i, (p, q)) in trail.iter().zip(trail.iter().skip(1)).enumerate() {
        if p.0 < 0.0 || q.0 < 0.0 { continue; }
        let age = (i + 1) as f64 / trail.len() as f64;
        // Blended by hand, because see-through segments would show where they overlap.
        let k = age * if q.2 > 0.0 { 0.95 } else { 0.22 };
        cr.set_source_rgb(0.217 + (0.90 - 0.217) * k, 0.226 + (0.94 - 0.226) * k, 0.235 + (0.98 - 0.235) * k);
        cr.set_line_width(1.0 + q.2 * 10.0);
        cr.move_to(ax + p.0 * aw, ay + p.1 * ah);
        cr.line_to(ax + q.0 * aw, ay + q.1 * ah);
        let _ = cr.stroke();
    }
    let pose = scene.pose.get();
    Pen { tip: (ax + pose.x * aw, ay + pose.y * ah), angle: -0.93, length: 0.46 * t.w, lift: pose.lift, near_lit: s.pen.near_tip_button, far_lit: s.pen.far_button, near_chosen: false, far_chosen: false }.draw(cr, &accent, Some(&t));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clicking_where_a_control_is_picks_it() {
        let t = tablet_in(1000.0, 430.0);
        for i in 0..8 { let (x, y, w, h) = t.key(i); assert_eq!(at_point(&t, false, x + w / 2.0, y + h / 2.0), Some(Control::Button(i))); }
        let (x, y, r) = t.dial();
        assert_eq!(at_point(&t, false, x, y), Some(Control::DialPress));
        assert_eq!(at_point(&t, true, x, y - 0.8 * r), Some(Control::Dial2Counter));
        assert_eq!(at_point(&t, false, x, y + 0.8 * r), Some(Control::DialClockwise));
        assert_eq!(at_point(&t, false, x + 300.0, y), None);
    }
}
