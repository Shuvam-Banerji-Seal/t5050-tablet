//! Driver trouble and how to fix it, plus the window's menu actions.
use crate::state::App;
use adw::prelude::*;
use gtk::{gio, glib};
use std::{cell::Cell, io::Write, process::{Command, Stdio}, rc::Rc};
use t5050_core::{UDEV_RULES, config::Config, ipc::Problem};

const SERVICE: &str = "t5050.service";
/// Something a banner button does. Tells whether it worked.
type Fix = Option<fn() -> bool>;
type Notice = (String, Option<&'static str>, Fix);

fn systemctl(args: &[&str]) -> bool {
    Command::new("systemctl").arg("--user").args(args).arg(SERVICE).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

/// Starts the service, or the driver next to this program if there is no service.
fn start_driver() -> bool {
    systemctl(&["enable", "--now"]) || std::env::current_exe().ok()
        .is_some_and(|me| Command::new(me.with_file_name("t5050d")).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok())
}

/// Installs the udev rule after asking for an administrator password.
fn allow_access() -> bool {
    let script = "cat > /etc/udev/rules.d/70-t5050-tablet.rules && udevadm control --reload && udevadm trigger --action=add --subsystem-match=hidraw --subsystem-match=input --subsystem-match=misc && udevadm settle";
    let Ok(mut child) = Command::new("pkexec").args(["sh", "-c", script]).stdin(Stdio::piped()).spawn() else { return false };
    let wrote = child.stdin.take().is_some_and(|mut i| i.write_all(UDEV_RULES.as_bytes()).is_ok());
    child.wait().is_ok_and(|s| s.success()) && wrote
}

pub fn watch(app: &Rc<App>, banner: &adw::Banner) {
    let fix: Rc<Cell<Fix>> = Rc::default();
    app.on_status(glib::clone!(#[weak] banner, #[strong] fix, move |app| {
        let s = app.status();
        let (text, button, f): Notice = match (app.online(), s.problem) {
            (false, _) => ("The driver isn't running, so the tablet's buttons won't work.".into(), Some("Start driver"), Some(start_driver)),
            (_, Some(Problem::NotPluggedIn)) => ("Plug in the tablet to use it. You can still change settings.".into(), None, None),
            (_, Some(Problem::NoAccess)) => ("Your account can't read the tablet yet.".into(), Some("Allow access"), Some(allow_access)),
            (_, Some(Problem::UnknownFirmware)) => ("This tablet shares the T5050's USB ID but works differently, so the driver is leaving it alone.".into(), None, None),
            (_, Some(Problem::Other)) => (format!("The driver hit a problem: {}", s.detail), None, None),
            _ => match s.config_error { Some(e) => (format!("The driver is using older settings, because the file has a mistake. {e}"), None, None), None => (String::new(), None, None) },
        };
        banner.set_title(&glib::markup_escape_text(&text));
        banner.set_button_label(button);
        fix.set(f);
        banner.set_revealed(!text.is_empty());
    }));
    banner.connect_button_clicked(glib::clone!(#[strong] app, move |b| {
        let Some(f) = fix.get() else { return };
        b.set_sensitive(false);
        glib::spawn_future_local(glib::clone!(#[strong] app, #[weak] b, async move {
            if !gio::spawn_blocking(f).await.unwrap_or(false) { app.toast("That didn't work. The README explains how to do it by hand."); }
            b.set_sensitive(true);
        }));
    }));
}

pub fn actions(app: &Rc<App>, window: &adw::ApplicationWindow) {
    let about = gio::SimpleAction::new("about", None);
    about.connect_activate(glib::clone!(#[weak] window, move |_, _| {
        adw::AboutDialog::builder().application_name("T5050 Tablet").application_icon(crate::APP_ID).version(env!("CARGO_PKG_VERSION"))
            .comments("Unofficial Linux driver and settings for the Cyberwolf T5050. Not made or endorsed by Cyberwolf.")
            .website(env!("CARGO_PKG_REPOSITORY")).issue_url(concat!(env!("CARGO_PKG_REPOSITORY"), "/issues")).license_type(gtk::License::MitX11).build().present(Some(&window));
    }));
    let autostart = gio::SimpleAction::new_stateful("autostart", None, &false.to_variant());
    autostart.connect_activate(glib::clone!(#[strong] app, move |a, _| {
        let on = !a.state().and_then(|s| s.get::<bool>()).unwrap_or(false);
        if systemctl(&[if on { "enable" } else { "disable" }]) { a.set_state(&on.to_variant()); } else { app.toast("Could not change this. The driver's service isn't installed."); }
    }));
    glib::spawn_future_local(glib::clone!(#[weak] autostart, async move {
        if gio::spawn_blocking(|| systemctl(&["is-enabled"])).await.unwrap_or(false) { autostart.set_state(&true.to_variant()); }
    }));
    let reset = gio::SimpleAction::new("reset", None);
    reset.connect_activate(glib::clone!(#[strong] app, #[weak] window, move |_, _| {
        let d = adw::AlertDialog::new(Some("Reset all settings?"), Some("Every shortcut, the pressure curve and the tablet area go back to how they started. The window closes so it can start fresh."));
        d.add_responses(&[("cancel", "Cancel"), ("reset", "Reset and close")]);
        d.set_response_appearance("reset", adw::ResponseAppearance::Destructive);
        d.set_close_response("cancel");
        d.choose(Some(&window.clone()), gio::Cancellable::NONE, glib::clone!(#[strong] app, move |answer| {
            if answer == "reset" { app.edit(|c| *c = Config::default()); app.flush(); window.close(); }
        }));
    }));
    for a in [&about, &autostart, &reset] { window.add_action(a); }
}
