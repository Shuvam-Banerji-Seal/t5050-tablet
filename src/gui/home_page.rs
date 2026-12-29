//! The tablet itself: press or click a control to set what it does.
use crate::{action_rows, state::{App, drawing, ink}};
use adw::prelude::*;
use gtk::{glib, pango};
use std::{cell::{Cell, RefCell}, collections::VecDeque, rc::Rc};
use t5050::{action::Action, config::Control, ipc::Status, protocol::{MAX_PRESSURE, MAX_X, MAX_Y}};

pub fn build(app: &Rc<App>) -> gtk::Widget {
    let chosen = Rc::new(Cell::new(Control::Button(0)));
    let editor = adw::Bin::builder().width_request(320).valign(gtk::Align::Start).margin_top(6).build();

    let column = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(9).valign(gtk::Align::Center).build();
    let dial = gtk::Box::builder().css_classes(["dial"]).homogeneous(false).build();
    let mut keys: Vec<(Control, gtk::Button)> = vec![];
    for c in Control::PAD {
        let label = gtk::Label::builder().ellipsize(pango::EllipsizeMode::End).max_width_chars(14).build();
        let b = gtk::Button::builder().child(&label).css_classes(["key"]).tooltip_text(c.title()).build();
        match c {
            Control::Button(_) => { b.set_width_request(172); column.append(&b); }
            _ => {
                if c == Control::DialCounter { column.append(&dial); }
                b.set_hexpand(true);
                dial.append(&b);
            }
        }
        keys.push((c, b));
    }
    let keys = Rc::new(keys);

    let show = Rc::new(glib::clone!(#[strong] app, #[strong] chosen, #[strong] keys, #[weak] editor, move |c: Control, rebuild: bool| {
        chosen.set(c);
        let cfg = app.config();
        for (k, b) in keys.iter() {
            let action = cfg.action(*k);
            let empty = action == Action::Nothing;
            if let Some(l) = b.child().and_downcast::<gtk::Label>() {
                l.set_label(&match (k, empty) {
                    (Control::DialCounter | Control::DialClockwise | Control::DialPress, false) => short(&action),
                    (_, false) => action.label(),
                    (_, true) => "Not set".into(),
                });
            }
            b.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", k.title(), action.label()))]);
            for (class, on) in [("empty", empty), ("chosen", *k == c)] { if on { b.add_css_class(class) } else { b.remove_css_class(class) } }
        }
        if rebuild { editor.set_child(Some(&action_rows::build(&app, c, &c.title(), "Press a button on the tablet to pick it."))); }
    }));
    for (c, b) in keys.iter() {
        let c = *c;
        b.connect_clicked(glib::clone!(#[strong] show, move |_| show(c, true)));
    }
    show(chosen.get(), true);
    app.on_config(glib::clone!(#[strong] show, #[strong] chosen, move |_| show(chosen.get(), false)));

    // Recent pen positions, drawn as ink that fades with age.
    let trail: Rc<RefCell<VecDeque<(f64, f64, f64)>>> = Rc::default();
    let surface = drawing("surface", glib::clone!(#[strong] trail, move |a, cr, w, h| {
        let c = a.color();
        ink(cr, &c, 0.16);
        let step = w / 20.0;
        for i in 1..20 { for j in 1..(h / step) as i32 + 1 {
            cr.arc(f64::from(i) * step, f64::from(j) * step, 1.0, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
        } }
        cr.set_line_cap(gtk::cairo::LineCap::Round);
        let t = trail.borrow();
        for (i, (p, q)) in t.iter().zip(t.iter().skip(1)).enumerate() {
            if p.0 < 0.0 || q.0 < 0.0 { continue; }
            ink(cr, &c, (i + 1) as f64 / t.len() as f64 * if q.2 > 0.0 { 1.0 } else { 0.35 });
            cr.set_line_width(1.0 + q.2 * 11.0);
            cr.move_to(p.0 * w, p.1 * h);
            cr.line_to(q.0 * w, q.1 * h);
            let _ = cr.stroke();
        }
    }));
    surface.set_hexpand(true);
    surface.set_vexpand(true);
    let frame = gtk::AspectFrame::builder().ratio(1.667).obey_child(false).child(&surface).hexpand(true).build();
    let tablet = gtk::Box::builder().css_classes(["tablet"]).spacing(18).valign(gtk::Align::Center).hexpand(true).build();
    tablet.append(&column);
    tablet.append(&frame);

    let before = RefCell::new(Status::default());
    app.on_status(glib::clone!(#[strong] keys, #[strong] show, #[strong] chosen, #[weak] surface, move |app| {
        let s = app.status();
        let old = before.replace(s.clone());
        let turned = (s.dial_total - old.dial_total) * i64::from(old.version == s.version);
        for (c, b) in keys.iter() {
            let is = |s: &Status, turned: i64| match c {
                Control::Button(i) => s.pad.buttons >> i & 1 != 0,
                Control::DialPress => s.pad.dial_pressed,
                Control::DialClockwise => turned > 0,
                Control::DialCounter => turned < 0,
                _ => false,
            };
            let (was, now) = (is(&old, 0), is(&s, turned));
            if now && !was && app.paused() && chosen.get() != *c { show(*c, true); }
            if matches!(c, Control::DialClockwise | Control::DialCounter) {
                // A step is over at once, so leave it lit long enough to see.
                if now {
                    b.add_css_class("lit");
                    glib::timeout_add_local_once(std::time::Duration::from_millis(180), glib::clone!(#[weak] b, move || b.remove_css_class("lit")));
                }
            } else if now { b.add_css_class("lit") } else { b.remove_css_class("lit") }
        }
        if s.pen != old.pen {
            let mut t = trail.borrow_mut();
            t.push_back(if s.pen.near {
                (f64::from(s.pen.x) / f64::from(MAX_X), f64::from(s.pen.y) / f64::from(MAX_Y), f64::from(s.pressure_out) / f64::from(MAX_PRESSURE))
            } else { (-1.0, -1.0, 0.0) });
            if t.len() > 300 { t.pop_front(); }
            surface.queue_draw();
        }
    }));

    let page = gtk::Box::builder().spacing(28).margin_top(24).margin_bottom(24).margin_start(24).margin_end(24).build();
    page.append(&tablet);
    page.append(&gtk::ScrolledWindow::builder().child(&editor).hscrollbar_policy(gtk::PolicyType::Never).width_request(330).build());
    page.upcast()
}

/// The dial's three labels share one row.
fn short(a: &Action) -> String {
    match a {
        Action::Scroll(d) => format!("{d:?}"),
        Action::Run(_) => "Run".into(),
        a => a.label().replace(" click", ""),
    }
}
