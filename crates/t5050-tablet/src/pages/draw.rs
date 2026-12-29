//! Paper to try the pen on. It draws with what this app receives from the
//! desktop, so if pressure works here, it works in other apps.
use crate::state::{App, ink};
use adw::prelude::*;
use gtk::{cairo, gdk, glib, glib::translate::IntoGlib};
use std::{cell::{Cell, RefCell}, rc::Rc};
use t5050_core::protocol::MAX_PRESSURE;

#[derive(Clone, Default)]
struct Stroke { points: Vec<(f64, f64, f64)>, erase: bool }
#[derive(Default)]
struct Paper { strokes: Vec<Stroke>, undone: Vec<Stroke>, open: bool }

fn segment(cr: &cairo::Context, c: &gdk::RGBA, s: &Stroke, from: usize) {
    cr.set_line_cap(cairo::LineCap::Round);
    cr.set_operator(if s.erase { cairo::Operator::DestOut } else { cairo::Operator::Over });
    ink(cr, c, 1.0);
    for pair in s.points[from.saturating_sub(1)..].windows(2) {
        let ((x, y, _), (x2, y2, p)) = (pair[0], pair[1]);
        cr.set_line_width(if s.erase { 10.0 + 40.0 * p } else { 0.6 + 17.0 * p });
        cr.move_to(x, y);
        cr.line_to(x2, y2);
        let _ = cr.stroke();
    }
}

pub fn build(app: &Rc<App>) -> gtk::Widget {
    let paper = Rc::new(RefCell::new(Paper::default()));
    // Finished ink, so that long drawings stay quick.
    let sheet: Rc<RefCell<Option<cairo::ImageSurface>>> = Rc::default();
    let erasing = gtk::ToggleButton::builder().icon_name("edit-clear-symbolic").tooltip_text("Eraser (E)").build();

    let area = gtk::DrawingArea::builder().css_classes(["paper"]).hexpand(true).vexpand(true).focusable(true).build();
    area.set_draw_func(glib::clone!(#[strong] paper, #[strong] sheet, move |a, cr, w, h| {
        let k = a.scale_factor();
        let mut sheet = sheet.borrow_mut();
        let size = (w * k, h * k);
        if sheet.as_ref().is_none_or(|s| (s.width(), s.height()) != size) {
            *sheet = cairo::ImageSurface::create(cairo::Format::ARgb32, size.0, size.1).ok();
            if let Some(s) = sheet.as_ref() {
                s.set_device_scale(k.into(), k.into());
                if let Ok(cr) = cairo::Context::new(s) { for st in &paper.borrow().strokes { segment(&cr, &a.color(), st, 0); } }
            }
        }
        if let Some(s) = sheet.as_ref() && cr.set_source_surface(s, 0.0, 0.0).is_ok() { let _ = cr.paint(); }
    }));
    let redraw = Rc::new(glib::clone!(#[strong] sheet, #[weak] area, move || { sheet.replace(None); area.queue_draw(); }));

    let hint = gtk::Label::builder().label("Draw here with the pen").css_classes(["title-2"]).opacity(0.45).can_target(false).halign(gtk::Align::Center).valign(gtk::Align::Center).build();
    let readout = gtk::Label::builder().label("Waiting for the pen").css_classes(["numeric"]).build();
    let level = gtk::LevelBar::builder().width_request(180).valign(gtk::Align::Center).build();
    for n in [gtk::LEVEL_BAR_OFFSET_LOW, gtk::LEVEL_BAR_OFFSET_HIGH, gtk::LEVEL_BAR_OFFSET_FULL] { level.remove_offset_value(Some(n)); }

    let pen = gtk::GestureStylus::new();
    let add = Rc::new(glib::clone!(#[strong] paper, #[strong] sheet, #[weak] area, #[weak] readout, #[weak] level, move |g: &gtk::GestureStylus, x: f64, y: f64| {
        let pressure = g.axis(gdk::AxisUse::Pressure).unwrap_or(0.0);
        let mut p = paper.borrow_mut();
        if !p.open { return; }
        let Some(stroke) = p.strokes.last_mut() else { return };
        let start = stroke.points.len();
        // Points the toolkit merged into this event, so quick curves stay round.
        for t in g.backlog().unwrap_or_default() {
            let ax = t.axes();
            let at = |u: gdk::AxisUse| ax[u.into_glib() as usize];
            stroke.points.push((at(gdk::AxisUse::X), at(gdk::AxisUse::Y), at(gdk::AxisUse::Pressure)));
        }
        stroke.points.push((x, y, pressure));
        if let Some(s) = sheet.borrow().as_ref() && let Ok(cr) = cairo::Context::new(s) { segment(&cr, &area.color(), stroke, start); }
        readout.set_label(&format!("Pressure {:.0}%", pressure * 100.0));
        level.set_value(pressure);
        area.queue_draw();
    }));
    pen.connect_down(glib::clone!(#[strong] paper, #[strong] add, #[weak] erasing, #[weak] hint, #[weak] area, move |g, x, y| {
        // Only the tip draws; the pen's buttons also arrive as "down".
        if !g.current_event_state().contains(gdk::ModifierType::BUTTON1_MASK) && g.axis(gdk::AxisUse::Pressure).unwrap_or(0.0) <= 0.0 { return; }
        hint.set_visible(false);
        area.grab_focus();
        let erase = erasing.is_active() || g.device_tool().is_some_and(|t| t.tool_type() == gdk::DeviceToolType::Eraser);
        let mut p = paper.borrow_mut();
        p.undone.clear();
        p.strokes.push(Stroke { points: vec![], erase });
        p.open = true;
        drop(p);
        add(g, x, y);
    }));
    pen.connect_motion(glib::clone!(#[strong] add, move |g, x, y| add(g, x, y)));
    pen.connect_up(glib::clone!(#[strong] paper, #[weak] level, move |_, _, _| { paper.borrow_mut().open = false; level.set_value(0.0); }));
    area.add_controller(pen);

    // A click from the pen button needs to be visible too.
    let clicked = Rc::new(Cell::new(0u32));
    let clicks = gtk::GestureClick::builder().button(0).build();
    clicks.connect_pressed(glib::clone!(#[weak] readout, #[strong] clicked, move |g, _, _, _| {
        let name = match g.current_button() { 2 => "Middle click", 3 => "Right click", _ => return };
        clicked.set(clicked.get() + 1);
        readout.set_label(name);
    }));
    area.add_controller(clicks);

    let undo = gtk::Button::builder().icon_name("edit-undo-symbolic").tooltip_text("Undo (Ctrl+Z)").build();
    let redo = gtk::Button::builder().icon_name("edit-redo-symbolic").tooltip_text("Redo (Ctrl+Shift+Z)").build();
    let clear = gtk::Button::builder().label("Clear").build();
    let act = Rc::new(glib::clone!(#[strong] paper, #[strong] redraw, #[weak] erasing, move |what: &str| {
        let mut p = paper.borrow_mut();
        match what {
            "undo" => if let Some(s) = p.strokes.pop() { p.undone.push(s) },
            "redo" => if let Some(s) = p.undone.pop() { p.strokes.push(s) },
            "clear" => *p = Paper::default(),
            "brush" => erasing.set_active(false),
            _ => erasing.set_active(true),
        }
        drop(p);
        redraw();
    }));
    for (b, what) in [(&undo, "undo"), (&redo, "redo"), (&clear, "clear")] { b.connect_clicked(glib::clone!(#[strong] act, move |_| act(what))); }
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, state| {
        let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
        act(match (key.to_lower(), ctrl, state.contains(gdk::ModifierType::SHIFT_MASK)) {
            (gdk::Key::z, true, false) => "undo", (gdk::Key::z, true, true) => "redo",
            (gdk::Key::b, false, _) => "brush", (gdk::Key::e, false, _) => "eraser",
            _ => return glib::Propagation::Proceed,
        });
        glib::Propagation::Stop
    });

    let raw = gtk::Label::builder().css_classes(["dim-label", "numeric"]).hexpand(true).xalign(1.0).build();
    app.on_status(glib::clone!(#[weak] raw, move |app| {
        let s = app.status();
        raw.set_label(&if s.pen.near { format!("The tablet reports {} of {MAX_PRESSURE}", s.pen.pressure) } else { String::new() });
    }));
    let bar = gtk::Box::builder().spacing(8).margin_top(8).margin_bottom(8).margin_start(12).margin_end(12).build();
    for w in [undo.upcast_ref::<gtk::Widget>(), redo.upcast_ref(), erasing.upcast_ref(), clear.upcast_ref()] { bar.append(w); }
    let gap = gtk::Separator::builder().orientation(gtk::Orientation::Vertical).margin_start(6).margin_end(6).build();
    for w in [gap.upcast_ref::<gtk::Widget>(), level.upcast_ref(), readout.upcast_ref(), raw.upcast_ref()] { bar.append(w); }
    let overlay = gtk::Overlay::builder().child(&area).build();
    overlay.add_overlay(&hint);
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.append(&overlay);
    page.append(&bar);
    page.add_controller(keys);
    page.upcast()
}
