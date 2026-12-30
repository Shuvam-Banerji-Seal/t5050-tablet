//! A picture with buttons around it that name its parts.
use adw::prelude::*;
use gtk::{gdk, glib, pango};
use std::rc::Rc;
use t5050_core::{action::Action, config::Control};

/// Where a control's label goes, given the size of the picture.
type Place = Rc<dyn Fn(Control, f64, f64) -> (f64, f64, f64, f64)>;

pub struct Callouts { pub widget: gtk::Overlay, buttons: Vec<(Control, gtk::Button, gtk::Label)> }

impl Callouts {
    pub fn new(picture: &gtk::DrawingArea, controls: &[Control], align: f32, place: impl Fn(Control, f64, f64) -> (f64, f64, f64, f64) + 'static) -> Callouts {
        let widget = gtk::Overlay::builder().child(picture).build();
        let place: Place = Rc::new(place);
        let mut buttons = vec![];
        for c in controls {
            let label = gtk::Label::builder().ellipsize(pango::EllipsizeMode::End).xalign(align).build();
            let b = gtk::Button::builder().child(&label).css_classes(["callout"]).tooltip_text(c.title()).build();
            widget.add_overlay(&b);
            buttons.push((*c, b, label));
        }
        let all: Vec<_> = buttons.iter().map(|(c, b, _)| (*c, b.downgrade())).collect();
        widget.connect_get_child_position(move |o, child| {
            let (c, _) = all.iter().find(|(_, b)| b.upgrade().is_some_and(|b| b.upcast_ref::<gtk::Widget>() == child))?;
            let (x, y, w, h) = place(*c, f64::from(o.width()), f64::from(o.height()));
            let least = child.measure(gtk::Orientation::Vertical, -1).0;
            let h = h.max(f64::from(least));
            // As wide as its text needs, on the side that faces the picture.
            let wide = f64::from(child.measure(gtk::Orientation::Horizontal, -1).1).min(w);
            Some(gdk::Rectangle::new((x + (w - wide) * f64::from(align)) as i32, (y - h / 2.0) as i32, wide.ceil() as i32, h as i32))
        });
        Callouts { widget, buttons }
    }
    pub fn connect_clicked(&self, f: impl Fn(Control) + 'static) {
        let f = Rc::new(f);
        for (c, b, _) in &self.buttons { let c = *c; b.connect_clicked(glib::clone!(#[strong] f, move |_| f(c))); }
    }
    /// Shows what each control does, and what holding it does after a slash. Those that
    /// differ in the chosen app are marked.
    pub fn label(&self, action: impl Fn(Control) -> (Action, bool), hold: impl Fn(Control) -> Action, chosen: Control) {
        for (c, b, l) in &self.buttons {
            let (a, own) = action(*c);
            let held = hold(*c);
            let mut what = if a == Action::Nothing { "Not set".into() } else { a.label() };
            if held != Action::Nothing {
                what = format!("{what} / {}", held.label());
                b.set_tooltip_text(Some(&format!("{}. Pressed: {}. Held: {}.", c.title(), a.label(), held.label())));
            } else { b.set_tooltip_text(Some(&c.title())); }
            l.set_label(&match c {
                Control::DialCounter | Control::Dial2Counter => format!("↺  {what}"),
                Control::DialClockwise | Control::Dial2Clockwise => format!("↻  {what}"),
                _ => what,
            });
            b.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", c.title(), a.label()))]);
            for (class, on) in [("empty", a == Action::Nothing), ("own", own), ("chosen", *c == chosen)] { toggle(b, class, on); }
        }
    }
    pub fn light(&self, c: Control, on: bool) { if let Some((_, b, _)) = self.buttons.iter().find(|b| b.0 == c) { toggle(b, "lit", on); } }
    /// Lights a control up for a moment, for things that are over at once.
    pub fn flash(&self, c: Control) {
        let Some((_, b, _)) = self.buttons.iter().find(|b| b.0 == c) else { return };
        b.add_css_class("lit");
        glib::timeout_add_local_once(std::time::Duration::from_millis(180), glib::clone!(#[weak] b, move || b.remove_css_class("lit")));
    }
    pub fn show_only(&self, visible: impl Fn(Control) -> bool) { for (c, b, _) in &self.buttons { b.set_visible(visible(*c)); } }
}
fn toggle(w: &impl IsA<gtk::Widget>, class: &str, on: bool) { if on { w.add_css_class(class) } else { w.remove_css_class(class) } }
