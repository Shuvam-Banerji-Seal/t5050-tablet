//! Pressure, pen buttons and steadying.
use crate::{action_rows, state::{App, drawing, ink}};
use adw::prelude::*;
use gtk::glib;
use std::{cell::Cell, rc::Rc};
use t5050::{config::Control, engine::curve, ipc::Command, protocol::MAX_PRESSURE};

fn slider(title: &str, subtitle: &str, lo: f64, hi: f64, step: f64, value: f64, ends: Option<(&str, &str)>) -> (adw::ActionRow, gtk::Scale) {
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, lo, hi, step);
    scale.set_value(value);
    scale.set_hexpand(true);
    scale.set_width_request(240);
    scale.set_valign(gtk::Align::Center);
    scale.update_property(&[gtk::accessible::Property::Label(title)]);
    if let Some((a, b)) = ends {
        scale.add_mark(lo, gtk::PositionType::Bottom, Some(a));
        scale.add_mark(hi, gtk::PositionType::Bottom, Some(b));
    }
    let row = adw::ActionRow::builder().title(title).subtitle(subtitle).build();
    row.add_suffix(&scale);
    (row, scale)
}

pub fn build(app: &Rc<App>) -> gtk::Widget {
    let page = adw::PreferencesPage::new();
    let cfg = app.config();

    let graph = drawing("graph", glib::clone!(#[strong] app, move |a, cr, w, h| {
        let (c, p, s) = (a.color(), app.config().pressure, app.status());
        let hardest = if p.auto { s.peak.max(t5050::engine::PEAK_START) } else { p.hardest };
        let span = f64::from(hardest) * 1.1;
        let (l, b) = (12.0, h - 26.0);
        let at = |raw: f64| (l + raw / span * (w - 2.0 * l), b - f64::from(curve(&p, hardest, raw as i32)) / f64::from(MAX_PRESSURE) * (b - 12.0));
        let grey = gtk::gdk::RGBA::new(0.5, 0.5, 0.5, 1.0);
        ink(cr, &grey, 0.5);
        cr.set_line_width(1.0);
        cr.move_to(l, b); cr.line_to(w - l, b);
        let _ = cr.stroke();
        cr.set_font_size(12.0);
        ink(cr, &grey, 1.0);
        cr.move_to(l, h - 8.0);
        let _ = cr.show_text("Light touch");
        if let Ok(e) = cr.text_extents("Hard press") { cr.move_to(w - l - e.width(), h - 8.0); }
        let _ = cr.show_text("Hard press");
        ink(cr, &c, 1.0);
        cr.set_line_width(3.0);
        cr.set_line_join(gtk::cairo::LineJoin::Round);
        for i in 0..=120 { let (x, y) = at(span * f64::from(i) / 120.0); if i == 0 { cr.move_to(x, y) } else { cr.line_to(x, y) } }
        let _ = cr.stroke();
        if s.pen.tip {
            let (x, y) = at(f64::from(s.pen.pressure).min(span));
            ink(cr, &c, 0.25);
            cr.rectangle(l, y, x - l, b - y);
            let _ = cr.fill();
            ink(cr, &c, 1.0);
            cr.arc(x, y, 8.0, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
        }
    }));
    graph.set_content_height(210);
    let pressure = adw::PreferencesGroup::builder().title("Pressure").description("Press the pen on the tablet to see where you are on the curve.").build();
    pressure.add(&graph);
    page.add(&pressure);

    let tune = adw::PreferencesGroup::new();
    let (feel, feel_scale) = slider("Feel", "Soft gives thick lines with less effort", -1.0, 1.0, 0.05, cfg.pressure.softness, Some(("Firm", "Soft")));
    feel_scale.add_mark(0.0, gtk::PositionType::Bottom, None);
    let auto = adw::SwitchRow::builder().title("Learn my hardest press").active(cfg.pressure.auto).build();
    let forget = gtk::Button::builder().label("Start over").valign(gtk::Align::Center).build();
    auto.add_suffix(&forget);
    let measure = adw::ActionRow::builder().title("Hardest press").build();
    let measure_button = gtk::Button::builder().label("Measure").valign(gtk::Align::Center).build();
    measure.add_suffix(&measure_button);
    let (light, light_scale) = slider("Ignore touches lighter than", "Raise this if the pen marks before you mean it to", 0.0, 400.0, 5.0, f64::from(cfg.pressure.lightest), None);
    light_scale.set_draw_value(true);
    for r in [feel.upcast_ref::<gtk::Widget>(), auto.upcast_ref(), measure.upcast_ref(), light.upcast_ref()] { tune.add(r); }
    page.add(&tune);

    let refresh = Rc::new(glib::clone!(#[weak] graph, #[weak] auto, #[weak] forget, #[weak] measure, move |app: &App| {
        let (p, s) = (app.config().pressure, app.status());
        let known = app.online() && s.peak > t5050::engine::PEAK_START;
        auto.set_subtitle(&if !p.auto { "Uses the value below instead".into() }
            else if known { format!("Hardest so far: {} of {MAX_PRESSURE}. Harder presses raise it.", s.peak) }
            else { "Press firmly a few times to teach it".to_string() });
        forget.set_visible(p.auto && known);
        measure.set_visible(!p.auto);
        measure.set_subtitle(&format!("{} of {MAX_PRESSURE}", p.hardest));
        graph.queue_draw();
    }));
    refresh(app);
    app.on_config(glib::clone!(#[strong] refresh, move |a| refresh(a)));
    app.on_status(move |a| refresh(a));
    feel_scale.connect_value_changed(glib::clone!(#[strong] app, move |s| { let v = s.value(); app.edit(|c| c.pressure.softness = v); }));
    light_scale.connect_value_changed(glib::clone!(#[strong] app, move |s| { let v = s.value() as i32; app.edit(|c| c.pressure.lightest = v); }));
    auto.connect_active_notify(glib::clone!(#[strong] app, move |r| {
        let (on, peak) = (r.is_active(), app.status().peak);
        app.edit(|c| { c.pressure.auto = on; if !on && peak > 0 { c.pressure.hardest = peak; } });
    }));
    forget.connect_clicked(glib::clone!(#[strong] app, move |_| app.send(Command::ForgetPeak)));
    measure_button.connect_clicked(glib::clone!(#[strong] app, move |b| measure_dialog(&app, b)));

    for (c, title, text) in [
        (Control::PenNearTip, "Button nearest the tip", ""),
        (Control::PenFar, "Button further up", ""),
    ] { page.add(&action_rows::build(app, c, title, text)); }

    let steady = adw::PreferencesGroup::new();
    let (row, scale) = slider("Steady my hand", "Smooths wobbles, but the line trails further behind the pen", 0.0, 1.0, 0.05, cfg.pen.smoothing, Some(("Off", "Most")));
    scale.connect_value_changed(glib::clone!(#[strong] app, move |s| { let v = s.value(); app.edit(|c| c.pen.smoothing = v); }));
    steady.add(&row);
    page.add(&steady);
    page.upcast()
}

fn measure_dialog(app: &Rc<App>, parent: &impl IsA<gtk::Widget>) {
    let bar = gtk::ProgressBar::builder().show_text(true).text("Waiting for the pen").build();
    let dialog = adw::AlertDialog::new(Some("Press as hard as you comfortably can"), Some("Hold the pen on the tablet for a second, then lift it. The hardest press becomes full pressure."));
    dialog.set_extra_child(Some(&bar));
    dialog.add_responses(&[("cancel", "Cancel"), ("use", "Use this")]);
    dialog.set_response_appearance("use", adw::ResponseAppearance::Suggested);
    dialog.set_response_enabled("use", false);
    dialog.set_close_response("cancel");
    let most = Rc::new(Cell::new(0));
    let open = Rc::new(Cell::new(true));
    glib::timeout_add_local(std::time::Duration::from_millis(16), glib::clone!(#[strong] app, #[strong] most, #[strong] open, #[weak] bar, #[weak] dialog, #[upgrade_or] glib::ControlFlow::Break, move || {
        let p = app.status().pen.pressure;
        if p > most.get() {
            most.set(p);
            bar.set_fraction(f64::from(p) / f64::from(MAX_PRESSURE));
            bar.set_text(Some(&format!("{p} of {MAX_PRESSURE}")));
            dialog.set_response_enabled("use", p > 100);
        }
        if open.get() { glib::ControlFlow::Continue } else { glib::ControlFlow::Break }
    }));
    dialog.choose(Some(parent), gtk::gio::Cancellable::NONE, glib::clone!(#[strong] app, move |answer| {
        open.set(false);
        if answer == "use" { app.edit(|c| c.pressure.hardest = most.get()); }
    }));
}
