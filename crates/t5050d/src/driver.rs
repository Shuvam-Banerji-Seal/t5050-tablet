//! The service itself: reads the tablet, serves the settings app, and keeps going.
use crate::{hyprland::Hyprland, notify, poll, tablet::{Tablet, Virtual, connect, greet}, watch::{Devices, slept}};
use std::{
    fs, io::{self, ErrorKind, Read, Write},
    os::{fd::AsRawFd, unix::net::{UnixListener, UnixStream}},
    sync::atomic::{AtomicBool, Ordering}, time::{Duration, Instant, SystemTime},
};
use t5050_core::{config::{self, Config, Control, TouchMode}, engine::Engine, ipc::{Command, Cover, Problem, Status}, protocol::Report};

/// The app gets at most this many live updates.
const UPDATE_EVERY: Duration = Duration::from_millis(16);
/// How often systemd hears that the driver is alive. The service file allows ten times as long.
const ALIVE_EVERY: Duration = Duration::from_secs(2);

/// Runs until `stop` is set. Settings are read again whenever `reload` is.
pub fn run(stop: &AtomicBool, reload: &AtomicBool) -> io::Result<()> {
    let socket = config::socket_path();
    if UnixStream::connect(&socket).is_ok() {
        return Err(io::Error::new(ErrorKind::AddrInUse, "the driver is already running"));
    }
    let _ = fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket)?;
    listener.set_nonblocking(true)?;

    let (settings, config_error) = match Config::load(&config::config_path()) {
        Ok(c) => (c, None),
        Err(e) => { eprintln!("using default settings: {e}"); (Config::default(), Some(e)) }
    };
    let presses = fs::read_to_string(config::presses_path()).unwrap_or_default().lines().filter_map(|l| l.trim().parse().ok()).collect();
    let engine = Engine::new(settings, presses);
    let mut d = Driver {
        status: Status { version: env!("CARGO_PKG_VERSION").into(), config_error, hardest: engine.hardest(), strokes: engine.strokes().len(), ..Status::default() },
        engine, tablet: None, hyprland: Hyprland::default(), clients: vec![], dirty: false, sent: Instant::now(), announced: false, saved: 0, switched: false, settings_from: settings_time(),
    };
    let devices = Devices::watch();
    let mut asleep = slept();
    let mut checked = Instant::now();
    let mut tried: Option<Instant> = None;
    let mut alive = Instant::now();
    notify("READY=1");

    while !stop.load(Ordering::Relaxed) {
        if reload.swap(false, Ordering::Relaxed) { d.reload(); }
        if alive.elapsed() >= ALIVE_EVERY { notify("WATCHDOG=1"); alive = Instant::now(); }
        if d.tablet.is_none() && tried.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
            d.try_connect();
            tried = Some(Instant::now());
        }
        if checked.elapsed() >= Duration::from_secs(1) {
            checked = Instant::now();
            if d.settings_from != settings_time() { d.reload(); }
            let total = slept();
            if total > asleep + Duration::from_secs(1) { d.woke(); }
            asleep = total;
        }
        if d.tablet.is_some() && d.hyprland.due() {
            let output = d.engine.config().screen.output.clone();
            d.hyprland.connect(&output, d.status.cover);
            d.update_pen();
        }
        d.broadcast();
        let mut fds = vec![listener.as_raw_fd(), d.tablet.as_ref().map_or(-1, |t| t.raw.as_raw_fd()), d.hyprland.events.as_ref().map_or(-1, |s| s.as_raw_fd()),
            if d.tablet.is_none() { devices.as_ref().map_or(-1, Devices::as_raw_fd) } else { -1 }];
        fds.extend(d.clients.iter().map(|c| c.stream.as_raw_fd()));
        let idle = if d.dirty && !d.clients.is_empty() { UPDATE_EVERY } else { Duration::from_secs(1) };
        let ready = poll(&fds, d.engine.next_tick().map_or(idle, |t| t.min(idle)));
        if d.engine.next_tick().is_some() { d.with_output(|e, o| e.tick(Instant::now(), o)); d.requests(); }
        if ready[1] { d.read_tablet(); }
        if ready[2] {
            if d.hyprland.read() { d.hyprland = Hyprland::default(); }
            d.update_pen();
        }
        // Something appeared in /dev, or became readable. Look at once instead of within a second.
        if ready[3] { if let Some(w) = &devices { w.clear(); } tried = None; }
        for i in 0..d.clients.len() { if ready[4 + i] { d.read_client(i); } }
        d.drop_gone_clients();
        if ready[0] && let Ok((stream, _)) = listener.accept() && stream.set_nonblocking(true).is_ok() {
            d.clients.push(Client { stream, buf: vec![], pauses: false, gone: false });
            d.tell(d.clients.len() - 1);
        }
    }
    if let Some(mut t) = d.tablet.take() { d.engine.release_all(&mut t.out); }
    let _ = fs::remove_file(socket);
    Ok(())
}

/// The settings app, connected over the socket.
struct Client { stream: UnixStream, buf: Vec<u8>, pauses: bool, gone: bool }

/// Everything the service keeps track of.
struct Driver {
    engine: Engine, tablet: Option<Tablet>, hyprland: Hyprland, status: Status,
    clients: Vec<Client>, dirty: bool, sent: Instant, announced: bool,
    /// `Engine::lessons` when the learned presses were last saved.
    saved: u32,
    /// Set by a button that makes the pen do the opposite of what it would.
    switched: bool,
    /// When the settings file was last changed, as of the last time it was read.
    settings_from: Option<SystemTime>,
}
fn settings_time() -> Option<SystemTime> { fs::metadata(config::config_path()).and_then(|m| m.modified()).ok() }

impl Driver {
    /// The computer was asleep, and the tablet may have lost its power and its mode meanwhile.
    fn woke(&mut self) {
        println!("back from sleep");
        self.with_output(|e, o| e.release_all(o));
        if let Some(t) = &self.tablet && let Err(e) = greet(&t.raw) { eprintln!("the tablet did not take the start-up command, carrying on: {e}"); }
        self.hyprland = Hyprland::default();
    }
    fn problem(&mut self, problem: Option<Problem>, detail: String) {
        if self.announced && (self.status.problem, &self.status.detail) == (problem, &detail) { return; }
        self.announced = true;
        match problem {
            None => { println!("tablet ready"); notify("STATUS=The tablet is connected"); }
            Some(Problem::NotPluggedIn) => { println!("waiting for the tablet"); notify("STATUS=Waiting for the tablet"); }
            Some(p) => { eprintln!("{p:?}: {detail}"); notify(&format!("STATUS={detail}")); }
        }
        (self.status.problem, self.status.detail) = (problem, detail);
        self.dirty = true;
    }
    fn try_connect(&mut self) {
        match connect(self.engine.config().device.allow_unknown_firmware) {
            Ok(t) => {
                self.tablet = Some(t);
                self.problem(None, String::new());
                self.hyprland = Hyprland::default(); // a new pen needs mapping again
            }
            Err((p, d)) => self.problem(Some(p), d),
        }
    }
    fn disconnect(&mut self, why: Option<io::Error>) {
        if let Some(mut t) = self.tablet.take() { self.engine.release_all(&mut t.out); }
        self.status.pen = Default::default();
        self.status.pad = Default::default();
        self.status.pressure_out = 0;
        match why {
            Some(e) if !matches!(e.raw_os_error(), Some(libc::EIO | libc::ENODEV)) => self.problem(Some(Problem::Other), e.to_string()),
            _ => self.problem(Some(Problem::NotPluggedIn), String::new()),
        }
    }
    /// Decides whether the pen draws or acts like a finger, and where it lands.
    fn update_pen(&mut self) {
        let touch = &self.engine.config().touch;
        let usual = match (touch.mode, &self.hyprland.window) {
            (TouchMode::Always, _) => true,
            (TouchMode::Auto, Some(w)) => !touch.draws_in(&w.class, &w.title),
            _ => false,
        };
        let finger = usual != self.switched;
        let app = self.hyprland.window.as_ref().and_then(|w| self.engine.config().app_for(&w.class, &w.title));
        self.engine.set_app(app);
        if self.status.app != app { (self.status.app, self.dirty) = (app, true); }
        self.engine.set_mapping(self.hyprland.mapping());
        self.with_output(|e, o| e.set_finger(finger, o));
    }
    fn read_tablet(&mut self) {
        let mut buf = [0; 64];
        let mut arrived = false;
        loop {
            let Some(t) = &mut self.tablet else { return };
            match t.raw.read(&mut buf) {
                Ok(0) => return self.disconnect(None),
                Ok(n) => {
                    match t.decoder.decode(&buf[..n]) {
                        Some(Report::Pen(p)) => {
                            let left = self.status.pen.near && !p.near;
                            if p.near && !self.status.pen.near { arrived = true; }
                            self.engine.pen(p, Instant::now(), &mut t.out);
                            self.status.finger = self.engine.is_finger();
                            self.status.pen = p;
                            self.status.pressure_out = self.engine.pressure_out;
                            if left && self.engine.lessons() != self.saved {
                                self.saved = self.engine.lessons();
                                save_presses(self.engine.strokes());
                            }
                            (self.status.hardest, self.status.strokes) = (self.engine.hardest(), self.engine.strokes().len());
                        }
                        Some(Report::Pad(p)) => {
                            self.engine.pad(p, Instant::now(), &mut t.out);
                            self.status.dial_total += i64::from(p.dial);
                            self.status.pad = p;
                        }
                        None => continue,
                    }
                    self.dirty = true;
                    if let Some(e) = t.out.failed.take() { return self.disconnect(Some(e)); }
                    if self.requests() { return; }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    if arrived { self.hyprland.look(); self.update_pen(); }
                    return;
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return self.disconnect(Some(e)),
            }
        }
    }
    /// Does what buttons asked for that takes more than this tablet. True if the pen may have moved elsewhere.
    fn requests(&mut self) -> bool {
        let dial = self.engine.second_dial;
        if dial != self.status.second_dial {
            (self.status.second_dial, self.dirty) = (dial, true);
            let turn = if dial { Control::Dial2Clockwise } else { Control::DialClockwise };
            self.notice(&format!("Dial: {}", self.engine.config().action_in(self.status.app, turn).0.label()));
        }
        let Some(out) = self.tablet.as_mut().map(|t| &mut t.out) else { return false };
        let (next, cover, switch) = (std::mem::take(&mut out.next_monitor), std::mem::take(&mut out.switch_cover), std::mem::take(&mut out.switch_pen));
        if !(next || cover || switch) { return false; }
        if next { self.hyprland.next(); self.status.cover = Cover::Usual; }
        if cover {
            self.status.cover = self.hyprland.switch_cover();
            self.notice(if self.status.cover == Cover::Window { "Tablet covers this window" } else { "Tablet covers all monitors" });
        }
        if switch { self.switched = !self.switched; }
        self.update_pen();
        if switch { self.notice(if self.engine.is_finger() { "Pen scrolls" } else { "Pen draws" }); }
        self.dirty = true;
        true
    }
    fn notice(&self, text: &str) { if self.engine.config().screen.notices { self.hyprland.say(text); } }
    fn with_output(&mut self, f: impl FnOnce(&mut Engine, &mut Virtual)) {
        let mut nowhere = Virtual::default();
        f(&mut self.engine, self.tablet.as_mut().map_or(&mut nowhere, |t| &mut t.out));
    }
    fn reload(&mut self) {
        self.settings_from = settings_time();
        match Config::load(&config::config_path()) {
            // Read before, such as when the app says so after the change was already noticed.
            Ok(c) if c == *self.engine.config() => self.status.config_error = None,
            Ok(c) => {
                println!("settings loaded");
                self.status.config_error = None;
                let moved = c.screen.output != self.engine.config().screen.output;
                self.with_output(|e, o| e.set_config(c, o));
                if moved { self.hyprland = Hyprland::default(); }
                self.update_pen();
            }
            Err(e) => { eprintln!("keeping the previous settings: {e}"); self.status.config_error = Some(e); }
        }
        self.dirty = true;
    }
    fn read_client(&mut self, i: usize) {
        let c = &mut self.clients[i];
        let mut buf = [0; 1024];
        match c.stream.read(&mut buf) {
            Ok(n) if n > 0 && c.buf.len() < 4096 => c.buf.extend(&buf[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => return,
            _ => c.gone = true,
        }
        while let Some(end) = self.clients[i].buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.clients[i].buf.drain(..=end).collect();
            match serde_json::from_slice(&line) {
                Ok(Command::Reload) => self.reload(),
                Ok(Command::ForgetPresses) => {
                    self.engine.forget_presses();
                    self.saved = 0;
                    save_presses(&[]);
                    (self.status.hardest, self.status.strokes) = (self.engine.hardest(), 0);
                    self.dirty = true;
                }
                Ok(Command::Pause) => self.clients[i].pauses = true,
                Ok(Command::Resume) => self.clients[i].pauses = false,
                Err(_) => self.clients[i].gone = true,
            }
        }
    }
    fn drop_gone_clients(&mut self) {
        self.clients.retain(|c| !c.gone);
        let paused = self.clients.iter().any(|c| c.pauses);
        self.with_output(|e, o| e.set_paused(paused, o));
    }
    fn broadcast(&mut self) {
        if !self.dirty || self.sent.elapsed() < UPDATE_EVERY { return; }
        (self.dirty, self.sent) = (false, Instant::now());
        for i in 0..self.clients.len() { self.tell(i); }
    }
    fn tell(&mut self, i: usize) {
        let Ok(mut line) = serde_json::to_vec(&self.status) else { return };
        line.push(b'\n');
        let c = &mut self.clients[i];
        match c.stream.write(&line) {
            Ok(n) if n == line.len() => {}
            Err(e) if e.kind() == ErrorKind::WouldBlock => self.dirty = true,
            _ => c.gone = true,
        }
    }
}

fn save_presses(strokes: &[i32]) {
    let path = config::presses_path();
    let text = strokes.iter().map(i32::to_string).collect::<Vec<_>>().join("\n");
    let saved = path.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&path, text));
    if let Err(e) = saved { eprintln!("{}: {e}", path.display()); }
}
