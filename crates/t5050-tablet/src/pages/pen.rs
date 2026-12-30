//! The pen: its buttons, tapping and scrolling, pressure, and steadying.
use crate::{action_rows, apps, art::{self, FAR, NEAR, Pen}, callouts::Callouts, curve_editor, state::{App, drawing}};
use adw::prelude::*;
use gtk::glib;
use std::{cell::{Cell, RefCell}, rc::Rc};
use t5050_core::{action::Action, config::{Control, TouchMode}, ipc::Command, protocol::MAX_PRESSURE};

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

const MODES: [(TouchMode, &str); 3] = [(TouchMode::Auto, "Except in drawing apps"), (TouchMode::Always, "Everywhere"), (TouchMode::Never, "Never, it always draws")];

fn pen_in(w: f64, h: f64) -> Pen {
    let length = (w - 110.0).min(620.0);
    Pen { tip: ((w - length) / 2.0, h * 0.60), angle: -0.07, length, lift: 0.0, near_lit: false, far_lit: false, near_chosen: false, far_chosen: false }
}

pub fn build(app: &Rc<App>) -> gtk::Widget {
    let page = adw::PreferencesPage::new();
    page.add(&buttons(app));
    page.add(&touch(app));
    page.add(&curve_editor::build(app));
    page.add(&pressure(app));
    page.add(&steady(app));
    page.upcast()
}

/// The pen itself, with what its two buttons do.
fn buttons(app: &Rc<App>) -> adw::PreferencesGroup {
    let chosen = Rc::new(Cell::new(Control::PenNearTip));
    let picture = drawing("scene", glib::clone!(#[strong] app, #[strong] chosen, move |a, cr, w, h| {
        let (s, accent) = (app.status(), a.color());
        let pen = Pen { near_lit: s.pen.near_tip_button, far_lit: s.pen.far_button, near_chosen: chosen.get() == Control::PenNearTip, far_chosen: chosen.get() == Control::PenFar, ..pen_in(w, h) };
        // The tip glows with pressure.
        let p = f64::from(s.pressure_out) / f64::from(MAX_PRESSURE);
        if p > 0.0 { art::glow(cr, pen.tip, 16.0 + 26.0 * p, &accent, 0.35 + 0.5 * p); }
        cr.set_line_width(1.0);
        for (c, part) in [(Control::PenNearTip, NEAR), (Control::PenFar, FAR)] {
            let (x, y) = pen.along((part.0 + part.1) / 2.0);
            if c == chosen.get() { art::set(cr, &accent, 1.0); } else { cr.set_source_rgba(0.55, 0.56, 0.58, 0.75); }
            cr.move_to(x, y);
            cr.line_to(x, label_y(c, h));
            let _ = cr.stroke();
        }
        pen.draw(cr, &accent, None);
    }));
    picture.set_content_height(190);
    let callouts = Rc::new(Callouts::new(&picture, &[Control::PenNearTip, Control::PenFar], 0.5, |c, w, h| {
        let part = if c == Control::PenNearTip { NEAR } else { FAR };
        let (x, _) = pen_in(w, h).along((part.0 + part.1) / 2.0);
        let y = label_y(c, h);
        ((x - 90.0).max(0.0), y + if c == Control::PenNearTip { 14.0 } else { -14.0 }, 180.0, 28.0)
    }));
    let group = adw::PreferencesGroup::builder().title("Pen buttons").build();
    group.add(&callouts.widget);
    let editor = adw::Bin::new();
    group.add(&editor);
    let show = Rc::new(glib::clone!(#[strong] app, #[strong] chosen, #[strong] callouts, #[weak] editor, #[weak] picture, move |c: Control, rebuild: bool| {
        chosen.set(c);
        callouts.label(|c| app.action(c), |_| Action::Nothing, c);
        picture.queue_draw();
        if !rebuild { return; }
        let whose = app.editing().and_then(|i| app.config().apps.get(i).map(|a| format!("In {}. Choose “Everywhere” on the Buttons page to change it for all apps.", a.app)));
        editor.set_child(Some(&action_rows::build(&app, c, false, &c.title(), whose.as_deref().unwrap_or(""))));
    }));
    show(Control::PenNearTip, true);
    callouts.connect_clicked(glib::clone!(#[strong] show, move |c| show(c, true)));
    let editing = Cell::new(app.editing());
    app.on_config(glib::clone!(#[strong] show, #[strong] chosen, move |app| { let changed = editing.replace(app.editing()) != app.editing(); show(chosen.get(), changed); }));
    let before = Cell::new((false, false));
    app.on_status(glib::clone!(#[weak] picture, move |app| {
        let p = app.status().pen;
        let now = (p.near_tip_button, p.far_button);
        if before.replace(now) != now { callouts.light(Control::PenNearTip, now.0); callouts.light(Control::PenFar, now.1); }
        picture.queue_draw();
    }));
    group
}
fn label_y(c: Control, h: f64) -> f64 { if c == Control::PenNearTip { h - 30.0 } else { 30.0 } }

/// When the pen works like a finger on a phone.
fn touch(app: &Rc<App>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title("Tap and scroll")
        .description("Outside drawing apps, the pen can work like a finger on a phone: tap to click, drag to scroll, and hold still to right-click. To select text, hold the button nearest the tip while dragging.").build();
    let now = app.config().touch.mode;
    let mode = adw::ComboRow::builder().title("Use the pen like a finger").model(&gtk::StringList::new(&MODES.map(|m| m.1))).selected(MODES.iter().position(|m| m.0 == now).unwrap_or(0) as u32).build();
    if !apps::on_hyprland() { mode.set_subtitle("Only Hyprland tells the driver which app is in front. Elsewhere, “Except in drawing apps” always draws."); }
    mode.connect_selected_notify(glib::clone!(#[strong] app, move |r| { let m = MODES[r.selected() as usize].0; app.edit(|c| c.touch.mode = m); }));
    group.add(&mode);
    let still = adw::SpinRow::with_range(0.0, 3000.0, 50.0);
    still.set_title("Right-click after holding still, milliseconds");
    still.set_subtitle("0 turns it off");
    still.set_value(app.config().touch.hold_ms.into());
    still.connect_value_notify(glib::clone!(#[strong] app, move |r| { let v = r.value() as u32; app.edit(|c| c.touch.hold_ms = v); }));
    group.add(&still);
    let list = adw::ExpanderRow::builder().title("Drawing apps").subtitle("The pen always draws in these").build();
    let rows: Rc<RefCell<Vec<adw::ActionRow>>> = Rc::default();
    let shown: Rc<RefCell<Vec<String>>> = Rc::default();
    let fill = Rc::new(glib::clone!(#[weak] list, #[weak] mode, move |app: &Rc<App>| {
        list.set_visible(MODES[mode.selected() as usize].0 == TouchMode::Auto);
        let names = app.config().touch.drawing_apps;
        if *shown.borrow() == names { return; }
        for r in rows.borrow_mut().drain(..) { list.remove(&r); }
        for (i, name) in names.iter().enumerate() {
            let title = name.strip_prefix("title:").map_or_else(|| name.clone(), |t| format!("Windows titled “{}”", t.trim()));
            let row = adw::ActionRow::builder().title(glib::markup_escape_text(&title)).build();
            let remove = gtk::Button::builder().icon_name("user-trash-symbolic").tooltip_text(format!("Remove {name}")).css_classes(["flat"]).valign(gtk::Align::Center).build();
            remove.connect_clicked(glib::clone!(#[strong] app, move |_| app.edit(|c| { if i < c.touch.drawing_apps.len() { c.touch.drawing_apps.remove(i); } })));
            row.add_suffix(&remove);
            list.add_row(&row);
            rows.borrow_mut().push(row);
        }
        shown.replace(names);
    }));
    list.add_suffix(&apps::picker("Add app", glib::clone!(#[strong] app, move |name| app.edit(|c| if !c.touch.drawing_apps.contains(&name) { c.touch.drawing_apps.push(name) }))));
    fill(app);
    let weak = Rc::downgrade(app);
    app.on_config(move |_| if let Some(app) = weak.upgrade() { fill(&app) });
    group.add(&list);
    group
}

fn pressure(app: &Rc<App>) -> adw::PreferencesGroup {
    let cfg = app.config().pressure;
    let group = adw::PreferencesGroup::new();
    let auto = adw::SwitchRow::builder().title("Learn how hard I press").active(cfg.auto).build();
    let forget = gtk::Button::builder().label("Start over").valign(gtk::Align::Center).build();
    auto.add_suffix(&forget);
    let measure = adw::ActionRow::builder().title("Hardest press").build();
    let measure_button = gtk::Button::builder().label("Measure").valign(gtk::Align::Center).build();
    measure.add_suffix(&measure_button);
    let (light, light_scale) = slider("Ignore touches lighter than", "Raise this if the pen marks before you mean it to", 0.0, 400.0, 5.0, f64::from(cfg.lightest), None);
    light_scale.set_draw_value(true);
    for r in [auto.upcast_ref::<gtk::Widget>(), measure.upcast_ref(), light.upcast_ref()] { group.add(r); }

    let refresh = Rc::new(glib::clone!(#[weak] auto, #[weak] forget, #[weak] measure, move |app: &App| {
        let (p, s) = (app.config().pressure, app.status());
        auto.set_subtitle(&match (p.auto, s.strokes) {
            (false, _) => "Uses the value below instead".into(),
            (true, 0) => "Draw a few strokes to teach it".to_string(),
            (true, n) => format!("Your usual strokes reach half pressure, going by the last {n}. Full pressure is at {} of {MAX_PRESSURE}.", s.hardest),
        });
        forget.set_visible(p.auto && s.strokes > 0);
        measure.set_visible(!p.auto);
        measure.set_subtitle(&format!("{} of {MAX_PRESSURE}", p.hardest));
    }));
    refresh(app);
    app.on_config(glib::clone!(#[strong] refresh, move |a| refresh(a)));
    app.on_status(move |a| refresh(a));
    light_scale.connect_value_changed(glib::clone!(#[strong] app, move |s| { let v = s.value() as i32; app.edit(|c| c.pressure.lightest = v); }));
    auto.connect_active_notify(glib::clone!(#[strong] app, move |r| {
        let (on, hardest) = (r.is_active(), app.status().hardest);
        app.edit(|c| { c.pressure.auto = on; if !on && hardest > 0 { c.pressure.hardest = hardest; } });
    }));
    forget.connect_clicked(glib::clone!(#[strong] app, move |_| app.send(Command::ForgetPresses)));
    measure_button.connect_clicked(glib::clone!(#[strong] app, move |b| measure_dialog(&app, b)));
    group
}

fn steady(app: &Rc<App>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::new();
    let (row, scale) = slider("Steady my hand", "", 0.0, 1.0, 0.05, app.config().smoothing_in(app.editing()), Some(("Off", "Most")));
    let everywhere = gtk::Button::builder().label("Same as everywhere").valign(gtk::Align::Center).build();
    row.add_prefix(&everywhere);
    // While shortcuts for one app are being changed, this belongs to that app as well.
    let busy = Rc::new(Cell::new(false));
    let refresh = Rc::new(glib::clone!(#[weak] row, #[weak] scale, #[weak] everywhere, #[strong] busy, move |app: &App| {
        let cfg = app.config();
        let one = app.editing().and_then(|i| cfg.apps.get(i));
        row.set_subtitle(&glib::markup_escape_text(&match one {
            Some(a) => format!("In {} only. Choose “Everywhere” on the Buttons page to change it for all apps.", a.app),
            None => "Takes the trembling out of your lines. They follow a little behind the pen and catch up when you pause or lift it.".into(),
        }));
        everywhere.set_visible(one.is_some_and(|a| a.smoothing.is_some()));
        busy.set(true);
        scale.set_value(cfg.smoothing_in(app.editing()));
        busy.set(false);
    }));
    refresh(app);
    app.on_config(move |a| refresh(a));
    scale.connect_value_changed(glib::clone!(#[strong] app, move |s| {
        if busy.get() { return; }
        let (v, one) = (s.value(), app.editing());
        app.edit(|c| match one.and_then(|i| c.apps.get_mut(i)) { Some(a) => a.smoothing = Some(v), None => c.pen.smoothing = v });
    }));
    everywhere.connect_clicked(glib::clone!(#[strong] app, move |_| { let one = app.editing(); app.edit(|c| if let Some(a) = one.and_then(|i| c.apps.get_mut(i)) { a.smoothing = None }); }));
    group.add(&row);
    group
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
