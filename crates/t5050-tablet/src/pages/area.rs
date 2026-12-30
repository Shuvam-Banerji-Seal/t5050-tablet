//! Which part of the tablet covers which screen.
use crate::{art::{Look, Tablet}, state::{App, drawing, ink}};
use adw::prelude::*;
use gtk::{gdk, glib};
use std::{cell::{Cell, RefCell}, rc::Rc};
use t5050_core::{config::Area, protocol::{HEIGHT_MM, MAX_X, MAX_Y, WIDTH_MM}};

const TURNS: [(u16, &str); 4] = [(0, "Not turned"), (180, "Upside down, for left-handed use"), (90, "A quarter turn clockwise"), (270, "A quarter turn counter-clockwise")];

fn picture(w: f64, h: f64) -> Tablet { Tablet::fit(20.0, 14.0, w - 40.0, h - 40.0) }

fn monitors() -> Vec<gdk::Monitor> {
    gdk::Display::default().map(|d| d.monitors().iter::<gdk::Monitor>().flatten().collect()).unwrap_or_default()
}

/// The largest centred area with the same shape as a `w` by `h` screen.
fn fit(w: f64, h: f64, rotation: u16) -> Area {
    let ratio = if rotation % 180 == 90 { h / w } else { w / h };
    let width = WIDTH_MM.min(HEIGHT_MM * ratio);
    let height = width / ratio;
    Area { x: (WIDTH_MM - width) / 2.0, y: (HEIGHT_MM - height) / 2.0, width, height, rotation }
}

pub fn build(app: &Rc<App>) -> gtk::Widget {
    let page = adw::PreferencesPage::new();
    let map = drawing("scene", glib::clone!(#[strong] app, move |a, cr, w, h| {
        let (c, area, s, tablet) = (a.color(), app.config().area, app.status(), picture(w, h));
        tablet.draw_body(cr);
        tablet.draw_controls(cr, Look::default(), &c);
        let (ox, oy, fw, fh) = tablet.active();
        let k = (fw / WIDTH_MM, fh / HEIGHT_MM);
        let (x, y, aw, ah) = (ox + area.x * k.0, oy + area.y * k.1, area.width * k.0, area.height * k.1);
        ink(cr, &c, 0.30);
        cr.rectangle(x, y, aw, ah);
        let _ = cr.fill_preserve();
        ink(cr, &c, 0.9);
        cr.set_line_width(2.0);
        let _ = cr.stroke();
        // A heavy bar marks the edge that becomes the top of the screen.
        cr.set_line_width(6.0);
        let (x2, y2) = (x + aw, y + ah);
        let ((ax, ay), (bx, by)) = match area.rotation { 90 => ((x, y), (x, y2)), 180 => ((x, y2), (x2, y2)), 270 => ((x2, y), (x2, y2)), _ => ((x, y), (x2, y)) };
        cr.move_to(ax, ay); cr.line_to(bx, by);
        let _ = cr.stroke();
        cr.set_source_rgb(0.95, 0.96, 0.97);
        cr.set_font_size(14.0);
        let text = format!("{:.0} × {:.0} mm", area.width, area.height);
        if let Ok(e) = cr.text_extents(&text) { cr.move_to(x + (aw - e.width()) / 2.0, y + (ah + e.height()) / 2.0); let _ = cr.show_text(&text); }
        if s.pen.near {
            cr.arc(ox + f64::from(s.pen.x) / f64::from(MAX_X) * fw, oy + f64::from(s.pen.y) / f64::from(MAX_Y) * fh, 5.0, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
        }
    }));
    map.set_content_height(330);
    let top = adw::PreferencesGroup::builder().title("Tablet area").description("The outlined part covers the whole screen, and its thick edge is the top. Drag to move it.").build();
    top.add(&map);
    page.add(&top);

    let drag = gtk::GestureDrag::new();
    let from = Rc::new(Cell::new((0.0, 0.0)));
    drag.connect_drag_begin(glib::clone!(#[strong] app, #[strong] from, move |_, _, _| { let a = app.config().area; from.set((a.x, a.y)); }));
    drag.connect_drag_update(glib::clone!(#[strong] app, #[weak] map, move |_, dx, dy| {
        let (x, y) = from.get();
        let (_, _, w, h) = picture(f64::from(map.width()), f64::from(map.height())).active();
        let (w, h) = (w.max(1.0), h.max(1.0));
        app.edit(|c| { c.area.x = x + dx / w * WIDTH_MM; c.area.y = y + dy / h * HEIGHT_MM; });
    }));
    map.add_controller(drag);

    let presets = gtk::Box::builder().spacing(12).halign(gtk::Align::Center).build();
    let whole = gtk::Button::builder().label("Use the whole tablet").css_classes(["pill"]).build();
    let shape = gtk::Button::builder().label("Match the screen's shape").css_classes(["pill"]).tooltip_text("Circles stay round instead of being stretched").build();
    let corners = gtk::Button::builder().label("Line up the corners…").css_classes(["pill"]).tooltip_text("Touch the printed marks, so the cursor reaches the screen's edges exactly there").build();
    corners.connect_clicked(glib::clone!(#[strong] app, move |b| line_up(&app, b)));
    presets.append(&corners);
    presets.append(&whole);
    presets.append(&shape);
    let presets_group = adw::PreferencesGroup::new();
    presets_group.add(&presets);
    page.add(&presets_group);

    let sizes = adw::PreferencesGroup::new();
    let spin = |title: &str, lo: f64, hi: f64| {
        let r = adw::SpinRow::with_range(lo, hi, 1.0);
        r.set_title(title);
        sizes.add(&r);
        r
    };
    let width = spin("Width, mm", 10.0, WIDTH_MM.ceil());
    let height = spin("Height, mm", 10.0, HEIGHT_MM.ceil());
    let left = spin("From the left edge, mm", 0.0, WIDTH_MM - 10.0);
    let above = spin("From the top edge, mm", 0.0, HEIGHT_MM - 10.0);
    let a = app.config().area;
    let turn = adw::ComboRow::builder().title("The tablet is").model(&gtk::StringList::new(&TURNS.map(|t| t.1)))
        .selected(TURNS.iter().position(|t| t.0 == a.rotation).unwrap_or(0) as u32).build();
    sizes.add(&turn);
    page.add(&sizes);

    let rows = [width.clone(), height.clone(), left.clone(), above.clone()];
    let busy = Rc::new(Cell::new(false));
    let refresh = Rc::new(glib::clone!(#[strong] rows, #[strong] busy, #[weak] map, #[weak] turn, move |app: &App| {
        let a = app.config().area;
        busy.set(true);
        for (r, v) in rows.iter().zip([a.width, a.height, a.x, a.y]) { if (r.value() - v).abs() >= 0.5 { r.set_value(v); } }
        turn.set_selected(TURNS.iter().position(|t| t.0 == a.rotation).unwrap_or(0) as u32);
        busy.set(false);
        map.queue_draw();
    }));
    refresh(app);
    app.on_config(glib::clone!(#[strong] refresh, move |a| refresh(a)));
    app.on_status(glib::clone!(#[weak] map, move |_| map.queue_draw()));
    for (i, r) in rows.iter().enumerate() {
        r.connect_value_notify(glib::clone!(#[strong] app, #[strong] busy, move |r| {
            if busy.get() { return; }
            let v = r.value();
            app.edit(|c| match i { 0 => c.area.width = v, 1 => c.area.height = v, 2 => c.area.x = v, _ => c.area.y = v });
        }));
    }
    turn.connect_selected_notify(glib::clone!(#[strong] app, #[strong] busy, move |r| {
        if !busy.get() { let t = TURNS[r.selected() as usize].0; app.edit(|c| c.area.rotation = t); }
    }));
    whole.connect_clicked(glib::clone!(#[strong] app, move |_| app.edit(|c| c.area = Area { rotation: c.area.rotation, ..Area::default() })));
    shape.connect_clicked(glib::clone!(#[strong] app, move |b| {
        let all = monitors();
        let named = app.config().screen.output;
        let here = b.native().and_then(|n| n.surface()).and_then(|s| gdk::Display::default()?.monitor_at_surface(&s));
        let Some(m) = all.iter().find(|m| m.connector().as_deref() == Some(&named)).cloned().or(here).or(all.first().cloned()) else { return };
        let g = m.geometry();
        app.edit(|c| c.area = fit(f64::from(g.width()), f64::from(g.height()), c.area.rotation));
    }));

    page.add(&screen_group(app));
    page.upcast()
}

/// The area between two opposite corners, given in raw pen positions. None if they are too close together.
fn between(a: (i32, i32), b: (i32, i32), rotation: u16) -> Option<Area> {
    let mm = |v: i32, max: i32, size: f64| f64::from(v) / f64::from(max) * size;
    let (x1, x2) = (mm(a.0.min(b.0), MAX_X, WIDTH_MM), mm(a.0.max(b.0), MAX_X, WIDTH_MM));
    let (y1, y2) = (mm(a.1.min(b.1), MAX_Y, HEIGHT_MM), mm(a.1.max(b.1), MAX_Y, HEIGHT_MM));
    (x2 - x1 > 60.0 && y2 - y1 > 40.0).then_some(Area { x: x1, y: y1, width: x2 - x1, height: y2 - y1, rotation })
}

/// Asks for a touch on two corner marks and fits the area between them.
fn line_up(app: &Rc<App>, parent: &impl IsA<gtk::Widget>) {
    let dialog = adw::AlertDialog::new(Some("Touch the top left mark"), Some("Hold the pen on the small corner mark printed on the tablet, then lift it."));
    dialog.add_responses(&[("cancel", "Cancel")]);
    let seen: Rc<RefCell<Vec<(i32, i32)>>> = Rc::default();
    let first = Rc::new(Cell::new(None));
    let open = Rc::new(Cell::new(true));
    glib::timeout_add_local(std::time::Duration::from_millis(16), glib::clone!(#[strong] app, #[strong] open, #[weak] dialog, #[upgrade_or] glib::ControlFlow::Break, move || {
        if !open.get() { return glib::ControlFlow::Break; }
        let pen = app.status().pen;
        if pen.tip { seen.borrow_mut().push((pen.x, pen.y)); return glib::ControlFlow::Continue; }
        let mut touch = std::mem::take(&mut *seen.borrow_mut());
        if touch.len() < 8 { return glib::ControlFlow::Continue; } // brushed past it
        // The middle of all positions, which ignores the shake of landing and lifting.
        let middle = touch.len() / 2;
        touch.sort_by_key(|p| p.0);
        let x = touch[middle].0;
        touch.sort_by_key(|p| p.1);
        let point = (x, touch[middle].1);
        let Some(a) = first.get() else {
            first.set(Some(point));
            dialog.set_heading(Some("Touch the bottom right mark"));
            return glib::ControlFlow::Continue;
        };
        match between(a, point, app.config().area.rotation) {
            Some(area) => {
                let before = app.config().area;
                app.edit(|c| c.area = area);
                let undo = app.clone();
                app.toast_with("The corners are lined up", "Undo", move || undo.edit(|c| c.area = before.clone()));
                dialog.close();
                glib::ControlFlow::Break
            }
            None => {
                first.set(None);
                dialog.set_heading(Some("Those were too close together"));
                dialog.set_body("Start again with the top left mark. Hold the pen on it, then lift it.");
                glib::ControlFlow::Continue
            }
        }
    }));
    dialog.choose(Some(parent), gtk::gio::Cancellable::NONE, move |_| open.set(false));
}

fn screen_group(app: &Rc<App>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title("Screen").build();
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
        group.add(&adw::ActionRow::builder().title("Choose the screen in your desktop's settings")
            .subtitle("In GNOME, open Settings, then Wacom Tablet. In KDE Plasma, open System Settings, then Drawing Tablet. Look for “T5050 Pen”.").build());
        return group;
    }
    let mut options = vec![("desktop".to_string(), "Decided by the Hyprland config".to_string()), ("focused".into(), "The focused monitor".into()), ("all".into(), "All monitors together".into())];
    for m in monitors() {
        if let Some(c) = m.connector() { options.push((c.to_string(), format!("{c}, {}", m.model().unwrap_or_default()).trim_end_matches([',', ' ']).to_string())); }
    }
    let now = app.config().screen.output;
    if !options.iter().any(|o| o.0 == now) { options.push((now.clone(), format!("{now}, not connected"))); }
    let names: Vec<&str> = options.iter().map(|o| o.1.as_str()).collect();
    let row = adw::ComboRow::builder().title("The pen covers").model(&gtk::StringList::new(&names)).selected(options.iter().position(|o| o.0 == now).unwrap_or(0) as u32).build();
    row.connect_selected_notify(glib::clone!(#[strong] app, move |r| { let o = options[r.selected() as usize].0.clone(); app.edit(|c| c.screen.output = o); }));
    group.add(&row);
    group
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn corners_give_an_area_in_any_order() {
        let a = between((17920, 10240), (0, 0), 90).unwrap();
        assert_eq!((a.x, a.y, a.width, a.height, a.rotation), (0.0, 0.0, WIDTH_MM, HEIGHT_MM, 90));
        let b = between((200, 100), (17700, 10100), 0).unwrap();
        assert!((b.x - 2.835).abs() < 0.01 && (b.x + b.width - 250.88).abs() < 0.01);
        assert_eq!(between((5000, 5000), (5100, 5100), 0), None);
    }
    #[test]
    fn fitted_areas_match_the_screen_and_stay_on_the_tablet() {
        for (w, h) in [(1920.0, 1080.0), (1920.0, 1200.0), (1080.0, 1920.0), (3440.0, 1440.0)] {
            for r in [0, 90, 180, 270] {
                let a = fit(w, h, r);
                let shown = if r % 180 == 90 { a.height / a.width } else { a.width / a.height };
                assert!((shown - w / h).abs() < 1e-6);
                assert!(a.x >= 0.0 && a.y >= 0.0 && a.x + a.width <= WIDTH_MM + 1e-6 && a.y + a.height <= HEIGHT_MM + 1e-6);
            }
        }
    }
}
