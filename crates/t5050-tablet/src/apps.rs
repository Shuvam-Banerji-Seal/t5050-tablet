//! Picking an app by its window class.
use adw::prelude::*;
use gtk::{gio, glib};
use std::rc::Rc;

pub fn on_hyprland() -> bool { std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() }

/// Window classes that are open now, except this app's own.
fn open_windows() -> Vec<String> {
    let out = std::process::Command::new("hyprctl").args(["clients", "-j"]).output();
    let all: serde_json::Value = out.ok().and_then(|o| serde_json::from_slice(&o.stdout).ok()).unwrap_or_default();
    let mut names: Vec<String> = all.as_array().into_iter().flatten().filter_map(|c| c["class"].as_str()).filter(|c| !c.is_empty() && *c != crate::APP_ID).map(String::from).collect();
    names.sort();
    names.dedup();
    names
}

/// A button that offers the open windows, or typing a name.
pub fn picker(label: &str, picked: impl Fn(String) + 'static) -> gtk::MenuButton {
    let picked = Rc::new(picked);
    let list = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).build();
    let popover = gtk::Popover::builder().child(&list).build();
    let button = gtk::MenuButton::builder().label(label).popover(&popover).valign(gtk::Align::Center).build();
    popover.connect_show(move |popover| {
        while let Some(c) = list.first_child() { list.remove(&c); }
        let entry = gtk::Entry::builder().placeholder_text("Window class").width_chars(24).build();
        entry.connect_activate(glib::clone!(#[strong] picked, #[weak] popover, move |e| {
            let name = e.text().trim().to_string();
            if !name.is_empty() { popover.popdown(); picked(name); }
        }));
        list.append(&entry);
        glib::spawn_future_local(glib::clone!(#[weak] list, #[strong] picked, #[weak] popover, async move {
            for name in gio::spawn_blocking(open_windows).await.unwrap_or_default() {
                let b = gtk::Button::builder().label(&name).css_classes(["flat"]).build();
                b.connect_clicked(glib::clone!(#[strong] picked, #[weak] popover, move |_| { popover.popdown(); picked(name.clone()); }));
                list.append(&b);
            }
        }));
    });
    button
}
