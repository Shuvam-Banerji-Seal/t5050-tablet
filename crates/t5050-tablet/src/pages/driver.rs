//! Keeping the driver running, and moving settings around.
use crate::{setup, state::App};
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use std::{cell::Cell, path::Path, rc::Rc};
use t5050_core::{config::Config, ipc::{Cover, Problem}};

pub fn build(app: &Rc<App>) -> gtk::Widget {
    let page = adw::PreferencesPage::new();
    page.add(&running(app));
    page.add(&help(app));
    page.add(&settings(app));
    page.upcast()
}

fn button(label: &str) -> gtk::Button { gtk::Button::builder().label(label).valign(gtk::Align::Center).build() }

fn running(app: &Rc<App>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title("Driver").build();
    let state = adw::ActionRow::builder().title("Driver").build();
    let restart = button("Restart");
    let stop = button("Stop");
    state.add_suffix(&stop);
    state.add_suffix(&restart);
    let login = adw::SwitchRow::builder().title("Start when I log in").subtitle("Works after every restart of the computer").sensitive(false).build();
    let again = adw::SwitchRow::builder().title("Start again by itself").subtitle("Right away if it stops, and within half a minute if it freezes").sensitive(false).build();
    for r in [state.upcast_ref::<gtk::Widget>(), login.upcast_ref(), again.upcast_ref()] { group.add(r); }

    app.on_status(glib::clone!(#[weak] state, #[weak] restart, #[weak] stop, move |app| {
        let s = app.status();
        let doing = if s.finger { "The pen taps and scrolls" } else { "The pen draws" };
        let covers = match s.cover { Cover::Usual => "", Cover::Window => ", over one window", Cover::Everything => ", over all monitors" };
        let (title, detail) = match (app.online(), s.problem) {
            (false, _) => ("Not running", "The tablet's buttons don't work, and the pen is only a basic one".to_string()),
            (_, None) => ("Running", format!("The tablet is connected. {doing}{covers}.")),
            (_, Some(Problem::NotPluggedIn)) => ("Running", "Waiting for the tablet".into()),
            (_, Some(_)) => ("Running, with a problem", s.detail.clone()),
        };
        state.set_title(title);
        state.set_subtitle(&glib::markup_escape_text(&if s.version.is_empty() { detail } else { format!("{detail} Version {}.", s.version.trim_end_matches('.')) }));
        restart.set_label(if app.online() { "Restart" } else { "Start" });
        stop.set_visible(app.online());
    }));
    for (b, work, sorry) in [(&restart, setup::restart as fn() -> bool, "The driver could not be started."), (&stop, setup::stop, "The driver could not be stopped.")] {
        b.connect_clicked(glib::clone!(#[strong] app, move |b| {
            b.set_sensitive(false);
            glib::spawn_future_local(glib::clone!(#[strong] app, #[weak] b, async move {
                if !gio::spawn_blocking(work).await.unwrap_or(false) { app.toast(sorry); }
                b.set_sensitive(true);
            }));
        }));
    }
    // The switches show what systemd says, and only then can they be used.
    glib::spawn_future_local(glib::clone!(#[strong] app, #[weak] login, #[weak] again, async move {
        let Ok(Some((starts, restarts))) = gio::spawn_blocking(setup::service_state).await else {
            for r in [&login, &again] { r.set_subtitle("The driver's service isn't installed"); }
            return;
        };
        login.set_active(starts);
        again.set_active(restarts);
        for (row, work) in [(&login, setup::set_login as fn(bool) -> bool), (&again, setup::set_restart)] {
            row.set_sensitive(true);
            let busy = Rc::new(Cell::new(false));
            row.connect_active_notify(glib::clone!(#[strong] app, move |r| {
                if busy.get() { return; }
                let on = r.is_active();
                glib::spawn_future_local(glib::clone!(#[strong] app, #[strong] busy, #[weak] r, async move {
                    if gio::spawn_blocking(move || work(on)).await.unwrap_or(false) { return; }
                    app.toast("That could not be changed.");
                    busy.set(true);
                    r.set_active(!on);
                    busy.set(false);
                }));
            }));
        }
    }));
    group
}

fn help(app: &Rc<App>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title("If something is wrong").build();
    let access = adw::ActionRow::builder().title("Repair access to the tablet").subtitle("Installs the rule that lets your account read it. Asks for an administrator password.").build();
    let repair = button("Repair");
    repair.connect_clicked(glib::clone!(#[strong] app, move |b| {
        b.set_sensitive(false);
        glib::spawn_future_local(glib::clone!(#[strong] app, #[weak] b, async move {
            let ok = gio::spawn_blocking(setup::allow_access).await.unwrap_or(false);
            app.toast(if ok { "Done. If the tablet still doesn't work, unplug it and plug it back in." } else { "The rule was not installed." });
            b.set_sensitive(true);
        }));
    }));
    access.add_suffix(&repair);
    let report = adw::ActionRow::builder().title("Report for a bug").subtitle("Copies the version, your settings and the driver's last messages").build();
    let copy = button("Copy");
    copy.connect_clicked(glib::clone!(#[strong] app, move |b| {
        glib::spawn_future_local(glib::clone!(#[strong] app, #[weak] b, async move {
            let text = gio::spawn_blocking(setup::report).await.unwrap_or_default();
            b.clipboard().set_content(Some(&gdk::ContentProvider::for_value(&text.to_value()))).map_or_else(|_| app.toast("The report could not be copied."), |()| app.toast("Copied. Read it before you share it."));
        }));
    }));
    report.add_suffix(&copy);
    let notices = adw::SwitchRow::builder().title("Messages on the screen").subtitle("When a button switches the dial, the pen or what the tablet covers. Needs Hyprland.").active(app.config().screen.notices).build();
    notices.connect_active_notify(glib::clone!(#[strong] app, move |r| { let on = r.is_active(); app.edit(|c| c.screen.notices = on); }));
    for r in [access.upcast_ref::<gtk::Widget>(), report.upcast_ref(), notices.upcast_ref()] { group.add(r); }
    group
}

fn settings(app: &Rc<App>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title("Settings").build();
    let row = adw::ActionRow::builder().title("Keep a copy").subtitle("To go back to later, or to use on another computer").build();
    let (save, load) = (button("Save…"), button("Load…"));
    row.add_suffix(&save);
    row.add_suffix(&load);
    group.add(&row);
    let window = |b: &gtk::Button| b.root().and_downcast::<gtk::Window>();
    save.connect_clicked(glib::clone!(#[strong] app, move |b| {
        let dialog = gtk::FileDialog::builder().title("Save settings").initial_name("t5050-settings.toml").build();
        dialog.save(window(b).as_ref(), gio::Cancellable::NONE, glib::clone!(#[strong] app, move |file| {
            let Some(path) = file.ok().and_then(|f| f.path()) else { return };
            match app.config().save(&path) { Ok(()) => app.toast("Settings saved"), Err(e) => app.toast(&format!("Settings could not be saved: {e}")) }
        }));
    }));
    load.connect_clicked(glib::clone!(#[strong] app, move |b| {
        let dialog = gtk::FileDialog::builder().title("Load settings").build();
        dialog.open(window(b).as_ref(), gio::Cancellable::NONE, glib::clone!(#[strong] app, move |file| if let Some(path) = file.ok().and_then(|f| f.path()) { load_from(&app, &path) }));
    }));
    group
}

fn load_from(app: &Rc<App>, path: &Path) {
    match Config::load(path) {
        Ok(new) => {
            let before = app.config();
            app.replace(new);
            let undo = app.clone();
            app.toast_with("Settings loaded. Open the app again to see them all.", "Undo", move || undo.replace(before.clone()));
        }
        Err(e) => app.toast(&format!("These settings were not loaded. {e}")),
    }
}
