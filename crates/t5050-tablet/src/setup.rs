//! Driver trouble and how to fix it, plus the window's menu actions.
use crate::state::App;
use adw::prelude::*;
use gtk::{gio, glib};
use std::{cell::Cell, io::Write, process::{Command, Stdio}, rc::Rc};
use t5050_core::{UDEV_RULES, config::{Config, config_path}, ipc::Problem};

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

pub fn restart() -> bool { systemctl(&["restart"]) || start_driver() }
pub fn stop() -> bool { systemctl(&["stop"]) }

/// Whether the service starts at login, and whether it starts again by itself. None if there is no service.
pub fn service_state() -> Option<(bool, bool)> {
    let out = Command::new("systemctl").args(["--user", "show", SERVICE, "-p", "LoadState,UnitFileState,Restart"]).output().ok()?;
    let out = String::from_utf8_lossy(&out.stdout).to_string();
    let has = |line: &str| out.lines().any(|l| l == line);
    has("LoadState=loaded").then(|| (has("UnitFileState=enabled"), !has("Restart=no")))
}
pub fn set_login(on: bool) -> bool { systemctl(&[if on { "enable" } else { "disable" }]) }
/// Uses a small file next to the service, so that updates to the service itself still arrive.
pub fn set_restart(on: bool) -> bool {
    let Some(dir) = config_path().parent().and_then(|p| p.parent()).map(|p| p.join("systemd/user/t5050.service.d")) else { return false };
    let file = dir.join("restart.conf");
    let changed = if on { std::fs::remove_file(&file).is_ok() || !file.exists() }
        else { std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&file, "[Service]\nRestart=no\nWatchdogSec=0\n")).is_ok() };
    changed && Command::new("systemctl").args(["--user", "daemon-reload"]).status().is_ok_and(|s| s.success())
}
/// Everything that helps with a bug report. The home folder is left out, because it often has a name in it.
pub fn report() -> String {
    let run = |program: &str, args: &[&str]| Command::new(program).args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    let settings = std::fs::read_to_string(config_path()).unwrap_or_else(|_| "defaults".into());
    let text = format!("T5050 Tablet {}\nDesktop: {}\nKernel: {}\n\nService:\n{}\n\nLast messages:\n{}\n\nSettings:\n{}\n",
        env!("CARGO_PKG_VERSION"), std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(), run("uname", &["-r"]),
        run("systemctl", &["--user", "show", SERVICE, "-p", "ActiveState,NRestarts,StatusText,UnitFileState"]),
        run("journalctl", &["--user", "-u", SERVICE, "-n", "40", "--no-pager", "-o", "short-iso", "--no-hostname"]), settings.trim());
    match std::env::var("HOME") { Ok(home) if home.len() > 1 => text.replace(&home, "~"), _ => text }
}

/// Installs the udev rule after asking for an administrator password.
pub fn allow_access() -> bool {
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
    for a in [&about, &reset] { window.add_action(a); }
}
