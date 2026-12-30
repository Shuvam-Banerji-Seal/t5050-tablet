//! What every page shares: the settings, the driver's live status, and the link to the driver.
use adw::prelude::*;
use gtk::glib;
use std::{cell::{Cell, RefCell}, io::{ErrorKind, Read, Write}, os::unix::net::UnixStream, rc::Rc, time::Duration};
use t5050_core::{action::Action, config::{self, Config, Control}, ipc::{Command, Status}};

type Listener = Box<dyn Fn(&App)>;

pub struct App {
    config: RefCell<Config>,
    status: RefCell<Status>,
    link: RefCell<Option<Link>>,
    paused: Cell<bool>,
    /// Whose shortcuts are being changed: an entry of `config.apps`, or everywhere.
    editing: Cell<Option<usize>>,
    unsaved: Cell<bool>,
    save_timer: RefCell<Option<glib::SourceId>>,
    on_status: RefCell<Vec<Listener>>,
    on_config: RefCell<Vec<Listener>>,
    toasts: adw::ToastOverlay,
}
struct Link { stream: UnixStream, buf: Vec<u8> }

impl App {
    pub fn new(toasts: adw::ToastOverlay) -> Rc<App> {
        let (config, error) = match Config::load(&config::config_path()) { Ok(c) => (c, None), Err(e) => (Config::default(), Some(e)) };
        let app = Rc::new(App {
            config: RefCell::new(config), status: RefCell::default(), link: RefCell::default(), paused: Cell::default(), editing: Cell::default(), unsaved: Cell::default(),
            save_timer: RefCell::default(), on_status: RefCell::default(), on_config: RefCell::default(), toasts,
        });
        if let Some(e) = error { app.toast(&format!("The settings file has a mistake, so these are the defaults. {e}")); }
        app
    }
    pub fn start(self: &Rc<Self>) {
        let app = Rc::downgrade(self);
        let mut wait = 0;
        glib::timeout_add_local(Duration::from_millis(16), move || {
            let Some(app) = app.upgrade() else { return glib::ControlFlow::Break };
            if app.online() { app.read(); } else if wait == 0 { app.connect(); }
            wait = if app.online() { 0 } else { (wait + 1) % 40 };
            glib::ControlFlow::Continue
        });
        self.tell_status();
    }

    pub fn config(&self) -> Config { self.config.borrow().clone() }
    /// Replaces all settings, such as with ones from a file.
    pub fn replace(self: &Rc<Self>, config: Config) { self.editing.set(None); self.edit(|c| *c = config); self.flush(); }
    pub fn status(&self) -> Status { self.status.borrow().clone() }
    pub fn online(&self) -> bool { self.link.borrow().is_some() }
    pub fn toast(&self, text: &str) { self.toasts.add_toast(adw::Toast::builder().title(glib::markup_escape_text(text)).build()); }

    pub fn toast_with(&self, text: &str, button: &str, pressed: impl Fn() + 'static) {
        let t = adw::Toast::builder().title(glib::markup_escape_text(text)).button_label(button).build();
        t.connect_button_clicked(move |_| pressed());
        self.toasts.add_toast(t);
    }

    /// Called now and on every driver update.
    pub fn on_status(&self, f: impl Fn(&App) + 'static) { self.on_status.borrow_mut().push(Box::new(f)); }
    /// Called whenever a setting changes.
    pub fn on_config(&self, f: impl Fn(&App) + 'static) { self.on_config.borrow_mut().push(Box::new(f)); }

    pub fn editing(&self) -> Option<usize> { self.editing.get() }
    pub fn set_editing(&self, app: Option<usize>) {
        self.editing.set(app);
        for f in self.on_config.borrow().iter() { f(self); }
    }
    /// What a control does in the app being edited, and whether that is only there.
    pub fn action(&self, c: Control) -> (Action, bool) { self.config.borrow().action_in(self.editing.get(), c) }
    /// The same for holding it down.
    pub fn hold(&self, c: Control) -> (Action, bool) { self.config.borrow().hold_in(self.editing.get(), c) }
    pub fn set_hold(self: &Rc<Self>, c: Control, action: Option<Action>) {
        let app = self.editing.get();
        self.edit(|cfg| match (app.and_then(|i| cfg.apps.get_mut(i)), action) {
            (Some(a), Some(action)) => { a.shortcuts.insert(format!("hold_{}", c.key()), action.to_string()); }
            (Some(a), None) => { a.shortcuts.remove(&format!("hold_{}", c.key())); }
            (None, Some(Action::Nothing) | None) => { cfg.hold.remove(c.key()); }
            (None, Some(action)) => { cfg.hold.insert(c.key().into(), action.to_string()); }
        });
    }
    /// Sets what a control does. `None` puts it back to what it does everywhere.
    pub fn set_action(self: &Rc<Self>, c: Control, action: Option<Action>) {
        let app = self.editing.get();
        self.edit(|cfg| match (app.and_then(|i| cfg.apps.get_mut(i)), action) {
            (Some(a), Some(action)) => { a.shortcuts.insert(c.key().into(), action.to_string()); }
            (Some(a), None) => { a.shortcuts.remove(c.key()); }
            (None, Some(action)) => cfg.set(c, &action),
            (None, None) => {}
        });
    }

    /// Changes settings, then saves and applies them a moment later.
    pub fn edit(self: &Rc<Self>, change: impl FnOnce(&mut Config)) {
        let before = self.config();
        change(&mut self.config.borrow_mut());
        self.config.borrow_mut().sanitise();
        if self.config() == before { return; }
        self.unsaved.set(true);
        for f in self.on_config.borrow().iter() { f(self); }
        if let Some(t) = self.save_timer.take() { t.remove(); }
        let app = self.clone();
        self.save_timer.replace(Some(glib::timeout_add_local_once(Duration::from_millis(250), move || {
            app.save_timer.take();
            app.flush();
        })));
    }
    pub fn flush(&self) {
        if !self.unsaved.replace(false) { return; }
        match self.config.borrow().save(&config::config_path()) {
            Ok(()) => self.send(Command::Reload),
            Err(e) => self.toast(&format!("Settings could not be saved: {e}")),
        }
    }

    pub fn set_paused(&self, paused: bool) {
        if self.paused.replace(paused) != paused { self.send(if paused { Command::Pause } else { Command::Resume }); }
    }
    pub fn paused(&self) -> bool { self.paused.get() }
    pub fn send(&self, c: Command) {
        let failed = match (self.link.borrow_mut().as_mut(), serde_json::to_string(&c)) {
            (Some(l), Ok(s)) => writeln!(l.stream, "{s}").is_err(),
            _ => false,
        };
        if failed { self.lost(); }
    }

    fn connect(&self) {
        let Ok(stream) = UnixStream::connect(config::socket_path()) else { return };
        if stream.set_nonblocking(true).is_err() { return; }
        self.link.replace(Some(Link { stream, buf: vec![] }));
        if self.paused.get() { self.send(Command::Pause); }
    }
    fn lost(&self) {
        self.link.replace(None);
        self.status.replace(Status::default());
        self.tell_status();
    }
    fn read(&self) {
        let mut lines = vec![];
        let mut closed = false;
        if let Some(l) = self.link.borrow_mut().as_mut() {
            let mut buf = [0; 8192];
            loop {
                match l.stream.read(&mut buf) {
                    Ok(0) => { closed = true; break; }
                    Ok(n) => l.buf.extend(&buf[..n]),
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    Err(e) => { closed = e.kind() != ErrorKind::WouldBlock; break; }
                }
            }
            while let Some(end) = l.buf.iter().position(|b| *b == b'\n') { lines.push(l.buf.drain(..=end).collect::<Vec<u8>>()); }
        }
        for line in lines {
            if let Ok(s) = serde_json::from_slice(&line) {
                self.status.replace(s);
                self.tell_status();
            }
        }
        if closed { self.lost(); }
    }
    fn tell_status(&self) { for f in self.on_status.borrow().iter() { f(self); } }
}

/// A drawing area that repaints with `draw`, in the widget's CSS colour.
pub fn drawing(class: &str, draw: impl Fn(&gtk::DrawingArea, &gtk::cairo::Context, f64, f64) + 'static) -> gtk::DrawingArea {
    let a = gtk::DrawingArea::new();
    a.add_css_class(class);
    a.set_draw_func(move |a, cr, w, h| draw(a, cr, f64::from(w), f64::from(h)));
    a
}
pub fn ink(cr: &gtk::cairo::Context, c: &gtk::gdk::RGBA, alpha: f64) {
    cr.set_source_rgba(c.red().into(), c.green().into(), c.blue().into(), alpha);
}
