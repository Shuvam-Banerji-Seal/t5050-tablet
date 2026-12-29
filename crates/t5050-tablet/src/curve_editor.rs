//! The pressure curve as a line you can bend.
use crate::state::{App, drawing, ink};
use adw::prelude::*;
use gtk::{cairo, gdk, glib};
use std::{cell::Cell, f64::consts::TAU, rc::Rc};
use t5050_core::{curve::{self, Point}, protocol::MAX_PRESSURE};

const EDGE: f64 = 14.0;
const BELOW: f64 = 30.0;
/// How close to a point a click has to be, in pixels.
const REACH: f64 = 18.0;

fn to_screen(p: Point, w: f64, h: f64) -> (f64, f64) { (EDGE + p[0] * (w - 2.0 * EDGE), h - BELOW - p[1] * (h - BELOW - EDGE)) }
fn from_screen(x: f64, y: f64, w: f64, h: f64) -> Point { [(x - EDGE) / (w - 2.0 * EDGE), (h - BELOW - y) / (h - BELOW - EDGE)] }
fn near(points: &[Point], x: f64, y: f64, w: f64, h: f64) -> Option<usize> {
    let far = |p: &Point| { let (px, py) = to_screen(*p, w, h); (px - x).hypot(py - y) };
    points.iter().enumerate().map(|(i, p)| (i, far(p))).filter(|(_, d)| *d <= REACH).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
}

pub fn build(app: &Rc<App>) -> adw::PreferencesGroup {
    let chosen: Rc<Cell<Option<usize>>> = Rc::default();
    let graph = drawing("graph", glib::clone!(#[strong] app, #[strong] chosen, move |a, cr, w, h| {
        let (c, p, s) = (a.color(), app.config().pressure, app.status());
        let grey = gdk::RGBA::new(0.5, 0.5, 0.5, 1.0);
        cr.set_line_width(1.0);
        for i in 0..=4 {
            ink(cr, &grey, if i == 0 { 0.5 } else { 0.18 });
            let q = f64::from(i) / 4.0;
            let ((x0, y), (x1, _)) = (to_screen([0.0, q], w, h), to_screen([1.0, q], w, h));
            cr.move_to(x0, y.round() + 0.5); cr.line_to(x1, y.round() + 0.5);
            let ((x, y0), (_, y1)) = (to_screen([q, 0.0], w, h), to_screen([q, 1.0], w, h));
            cr.move_to(x.round() + 0.5, y0); cr.line_to(x.round() + 0.5, y1);
            let _ = cr.stroke();
        }
        cr.set_font_size(12.0);
        ink(cr, &grey, 1.0);
        cr.move_to(EDGE, h - 9.0);
        let _ = cr.show_text("Light touch");
        if let Ok(e) = cr.text_extents("Hardest press") { cr.move_to(w - EDGE - e.width(), h - 9.0); }
        let _ = cr.show_text("Hardest press");
        cr.move_to(EDGE + 8.0, EDGE + 16.0);
        let _ = cr.show_text("Full pressure");

        let hardest = if p.auto { s.hardest.max(p.lightest + 50) } else { p.hardest };
        if s.pen.tip && s.pen.pressure > p.lightest {
            let t = (f64::from(s.pen.pressure - p.lightest) / f64::from((hardest - p.lightest).max(1))).min(1.0);
            let (x, y) = to_screen([t, curve::value(&p.curve, t)], w, h);
            ink(cr, &c, 0.22);
            cr.rectangle(EDGE, y, x - EDGE, h - BELOW - y);
            let _ = cr.fill();
        }
        ink(cr, &c, 1.0);
        cr.set_line_width(3.0);
        cr.set_line_join(cairo::LineJoin::Round);
        let steps = (w / 2.0) as i32;
        for i in 0..=steps {
            let t = f64::from(i) / f64::from(steps);
            let (x, y) = to_screen([t, curve::value(&p.curve, t)], w, h);
            if i == 0 { cr.move_to(x, y) } else { cr.line_to(x, y) }
        }
        let _ = cr.stroke();
        let paper = if adw::StyleManager::default().is_dark() { gdk::RGBA::new(0.14, 0.14, 0.15, 1.0) } else { gdk::RGBA::WHITE };
        for (i, q) in p.curve.iter().enumerate() {
            let (x, y) = to_screen(*q, w, h);
            let picked = chosen.get() == Some(i);
            cr.arc(x, y, if picked { 8.0 } else { 6.0 }, 0.0, TAU);
            ink(cr, if picked { &c } else { &paper }, 1.0);
            let _ = cr.fill_preserve();
            ink(cr, &c, 1.0);
            cr.set_line_width(2.5);
            let _ = cr.stroke();
        }
    }));
    graph.set_content_height(300);
    graph.set_focusable(true);
    graph.update_property(&[gtk::accessible::Property::Label("Pressure curve"),
        gtk::accessible::Property::Description("Page Up and Page Down pick a point, the arrow keys move it, and Delete removes it.")]);
    app.on_config(glib::clone!(#[weak] graph, #[strong] chosen, move |a| {
        if chosen.get().is_some_and(|i| i >= a.config().pressure.curve.len()) { chosen.set(None); }
        graph.queue_draw();
    }));
    app.on_status(glib::clone!(#[weak] graph, move |_| graph.queue_draw()));

    let size = |g: &gtk::DrawingArea| (f64::from(g.width()), f64::from(g.height()));
    let remove = Rc::new(glib::clone!(#[strong] app, #[strong] chosen, move |i: usize| {
        let n = app.config().pressure.curve.len();
        if i == 0 || i + 1 >= n { app.toast("The first and last points can move, but not be removed."); return; }
        chosen.set(None);
        app.edit(|c| { c.pressure.curve.remove(i); });
    }));

    // Pressing picks a point or adds one, and dragging moves it.
    let drag = gtk::GestureDrag::new();
    drag.connect_drag_begin(glib::clone!(#[strong] app, #[strong] chosen, #[weak] graph, move |_, x, y| {
        graph.grab_focus();
        let (w, h) = size(&graph);
        let mut points = app.config().pressure.curve;
        let hit = near(&points, x, y, w, h).or_else(|| {
            if points.len() >= curve::MAX_POINTS { app.toast(&format!("A curve can have {} points at most.", curve::MAX_POINTS)); return None; }
            curve::add_point(&mut points, from_screen(x, y, w, h))
        });
        chosen.set(hit);
        app.edit(|c| c.pressure.curve = points);
        graph.queue_draw();
    }));
    drag.connect_drag_update(glib::clone!(#[strong] app, #[strong] chosen, #[weak] graph, move |g, dx, dy| {
        let (Some(i), Some((x, y))) = (chosen.get(), g.start_point()) else { return };
        // A click that wobbles a little is still a click.
        if dx.hypot(dy) < 3.0 { return; }
        let (w, h) = size(&graph);
        app.edit(|c| if i < c.pressure.curve.len() { curve::move_point(&mut c.pressure.curve, i, from_screen(x + dx, y + dy, w, h)); });
    }));
    graph.add_controller(drag);
    let right = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
    right.connect_pressed(glib::clone!(#[strong] app, #[strong] remove, #[weak] graph, move |_, _, x, y| {
        let (w, h) = size(&graph);
        if let Some(i) = near(&app.config().pressure.curve, x, y, w, h) { remove(i); }
    }));
    graph.add_controller(right);
    let hover = gtk::EventControllerMotion::new();
    hover.connect_motion(glib::clone!(#[strong] app, #[weak] graph, move |_, x, y| {
        let (w, h) = size(&graph);
        graph.set_cursor_from_name(Some(if near(&app.config().pressure.curve, x, y, w, h).is_some() { "grab" } else { "crosshair" }));
    }));
    graph.add_controller(hover);

    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(glib::clone!(#[strong] app, #[strong] chosen, #[strong] remove, #[weak] graph, #[upgrade_or] glib::Propagation::Proceed, move |_, key, _, _| {
        let points = app.config().pressure.curve;
        let step = match key {
            gdk::Key::Page_Down => { chosen.set(Some(chosen.get().map_or(0, |i| (i + 1) % points.len()))); [0.0, 0.0] }
            gdk::Key::Page_Up => { chosen.set(Some(chosen.get().map_or(points.len() - 1, |i| (i + points.len() - 1) % points.len()))); [0.0, 0.0] }
            gdk::Key::Left => [-0.01, 0.0], gdk::Key::Right => [0.01, 0.0], gdk::Key::Up => [0.0, 0.01], gdk::Key::Down => [0.0, -0.01],
            gdk::Key::Delete | gdk::Key::BackSpace => { if let Some(i) = chosen.get() { remove(i); } return glib::Propagation::Stop; }
            _ => return glib::Propagation::Proceed,
        };
        let Some(i) = chosen.get() else { return glib::Propagation::Proceed };
        app.edit(|c| curve::move_point(&mut c.pressure.curve, i, [points[i][0] + step[0], points[i][1] + step[1]]));
        graph.queue_draw();
        glib::Propagation::Stop
    }));
    graph.add_controller(keys);

    let presets = gtk::Box::builder().spacing(8).halign(gtk::Align::Center).margin_top(6).build();
    for (name, points) in curve::PRESETS {
        let b = gtk::Button::with_label(name);
        b.connect_clicked(glib::clone!(#[strong] app, #[strong] chosen, move |_| {
            let before = app.config().pressure.curve;
            if before == points { return; }
            chosen.set(None);
            app.edit(|c| c.pressure.curve = points.to_vec());
            // Only a hand-made curve is worth getting back.
            if !curve::PRESETS.iter().any(|p| p.1 == before) {
                let undo = app.clone();
                app.toast_with(&format!("Curve changed to {}", name.to_lowercase()), "Undo", move || undo.edit(|c| c.pressure.curve = before.clone()));
            }
        }));
        presets.append(&b);
    }
    let group = adw::PreferencesGroup::builder().title("Pressure curve")
        .description(format!("Click to add a point, drag to bend the line, right-click a point to remove it. Press the pen on the tablet to see where you are. Apps receive 0 to {MAX_PRESSURE}.")).build();
    group.add(&graph);
    group.add(&presets);
    group
}
