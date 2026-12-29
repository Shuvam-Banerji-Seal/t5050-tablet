//! Driver service for the Cyberwolf T5050.
//!
//! Reads the tablet's raw reports, mutes the kernel's incomplete version of
//! the device, and re-emits a corrected pen, keyboard and mouse. When it stops,
//! the kernel's own pen takes over again.
use std::{
    env, fs, io::{self, ErrorKind, Read, Write},
    os::{fd::{AsRawFd, RawFd}, unix::{fs::OpenOptionsExt, net::{UnixListener, UnixStream}}},
    path::{Path, PathBuf}, process::{self, Stdio},
    sync::atomic::{AtomicBool, Ordering}, time::{Duration, Instant},
};
use t5050::{
    config::{self, Config}, engine::{self, Engine, Event, Output, PEAK_START},
    ipc::{Command, Problem, Status}, protocol::{DESCRIPTOR, Decoder, PRODUCT, Report, VENDOR}, uinput::Device,
};

const HELP: &str = "t5050d: driver for the Cyberwolf T5050 graphics tablet

Usage: t5050d [option]
  (no option)     run the driver
  --check-config  check the config file and exit
  --dump          print the tablet's raw reports, for bug reports
  --version       print the version
  --help          print this help

Settings: ~/.config/t5050/config.toml
";
/// The app gets at most this many live updates.
const UPDATE_EVERY: Duration = Duration::from_millis(16);

static STOP: AtomicBool = AtomicBool::new(false);
static RELOAD: AtomicBool = AtomicBool::new(false);
extern "C" fn on_signal(sig: libc::c_int) {
    if sig == libc::SIGHUP { RELOAD.store(true, Ordering::Relaxed) } else { STOP.store(true, Ordering::Relaxed) }
}

/// Where decoded input goes.
struct Virtual { devices: Option<[Device; 3]>, failed: Option<io::Error> }
impl Virtual {
    fn new() -> io::Result<Self> {
        let devices = if env::var_os("T5050_DRY_RUN").is_some() { None } else { Some([Device::pen()?, Device::keyboard()?, Device::mouse()?]) };
        Ok(Virtual { devices, failed: None })
    }
}
impl Output for Virtual {
    fn emit(&mut self, device: engine::Device, events: &[Event]) {
        let Some(d) = &mut self.devices else { return };
        if let Err(e) = d[device as usize].send(events) { self.failed = Some(e); }
    }
    fn run(&mut self, command: &str) {
        match process::Command::new("sh").args(["-c", command]).stdin(Stdio::null()).spawn() {
            // Wait for it elsewhere, so that it doesn't linger as a zombie.
            Ok(mut child) => { std::thread::spawn(move || child.wait()); }
            Err(e) => eprintln!("could not run “{command}”: {e}"),
        }
    }
}

struct Tablet { raw: fs::File, _muted: Vec<fs::File>, out: Virtual, decoder: Decoder }

struct Found { raw: PathBuf, events: Vec<PathBuf>, known: bool }

fn find() -> Option<Found> {
    if let Some(p) = env::var_os("T5050_DEVICE") {
        return Some(Found { raw: p.into(), events: vec![], known: true });
    }
    let id = format!(":{VENDOR:08X}:{PRODUCT:08X}");
    for entry in fs::read_dir("/sys/class/hidraw").ok()?.flatten() {
        let device = entry.path().join("device");
        if !fs::read_to_string(device.join("uevent")).is_ok_and(|u| u.to_uppercase().contains(&id)) { continue; }
        let mut events = vec![];
        for input in fs::read_dir(device.join("input")).into_iter().flatten().flatten() {
            for e in fs::read_dir(input.path()).into_iter().flatten().flatten() {
                if e.file_name().to_string_lossy().starts_with("event") { events.push(Path::new("/dev/input").join(e.file_name())); }
            }
        }
        let known = fs::read(device.join("report_descriptor")).is_ok_and(|d| d == DESCRIPTOR);
        return Some(Found { raw: Path::new("/dev").join(entry.file_name()), events, known });
    }
    None
}

fn open(path: &Path) -> Result<fs::File, (Problem, String)> {
    fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(path).map_err(|e| {
        let kind = if e.kind() == ErrorKind::PermissionDenied { Problem::NoAccess } else { Problem::Other };
        (kind, format!("{}: {e}", path.display()))
    })
}

fn connect(allow_unknown: bool) -> Result<Tablet, (Problem, String)> {
    let found = find().ok_or((Problem::NotPluggedIn, String::new()))?;
    if !found.known && !allow_unknown {
        return Err((Problem::UnknownFirmware, format!("{} has the T5050's USB ID but a different report layout", found.raw.display())));
    }
    let raw = open(&found.raw)?;
    let events = found.events.iter().map(|p| open(p)).collect::<Result<Vec<_>, _>>()?;
    let out = Virtual::new().map_err(|e| {
        (if e.kind() == ErrorKind::PermissionDenied { Problem::NoAccess } else { Problem::Other }, format!("/dev/uinput: {e}"))
    })?;
    for f in &events {
        const EVIOCGRAB: libc::c_ulong = 1 << 30 | 4 << 16 | (b'E' as libc::c_ulong) << 8 | 0x90;
        // SAFETY: EVIOCGRAB takes a plain integer. The grab ends when the file closes.
        if unsafe { libc::ioctl(f.as_raw_fd(), EVIOCGRAB, 1 as libc::c_int) } < 0 {
            return Err((Problem::Other, format!("another program is holding the tablet: {}", io::Error::last_os_error())));
        }
    }
    Ok(Tablet { raw, _muted: events, out, decoder: Decoder::default() })
}

/// Hyprland maps tablets per device at runtime, and forgets it on every config reload.
#[derive(Default)]
struct Hyprland { events: Option<UnixStream>, tried: Option<Instant> }
impl Hyprland {
    /// The driver usually starts before the desktop, so keep looking for it.
    fn due(&self) -> bool { self.events.is_none() && self.tried.is_none_or(|t| t.elapsed() >= Duration::from_secs(2)) }
    fn apply(&mut self, output: &str) {
        self.events = None;
        self.tried = Some(Instant::now());
        let target = match output { "desktop" | "" => return, "all" => "", "focused" => "current", name => name };
        if !target.chars().all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c)) {
            return; // said so when the settings were loaded
        }
        // Newest instance first: old ones leave their directories behind.
        let base = PathBuf::from(env::var_os("XDG_RUNTIME_DIR").unwrap_or_default()).join("hypr");
        let mut dirs: Vec<_> = fs::read_dir(base).into_iter().flatten().flatten().collect();
        dirs.sort_by_key(|d| std::cmp::Reverse(d.metadata().and_then(|m| m.modified()).ok()));
        let Some((sig, stream)) = dirs.iter().find_map(|d| Some((d.file_name(), UnixStream::connect(d.path().join(".socket2.sock")).ok()?))) else { return };
        let name = t5050::PEN_NAME.to_lowercase().replace(' ', "-");
        let ask = |args: [&str; 2]| process::Command::new("hyprctl").arg("--instance").arg(&sig).args(args).output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "ok");
        // Lua configs first, then the older syntax.
        if !ask(["eval", &format!("hl.device({{ name = \"{name}\", output = \"{target}\" }})")])
            && !ask(["keyword", &format!("device[{name}]:output {target}")]) {
            eprintln!("Hyprland did not accept the monitor setting");
        }
        if stream.set_nonblocking(true).is_ok() { self.events = Some(stream); }
    }
    fn reloaded(&mut self) -> bool {
        let mut buf = [0; 4096];
        match self.events.as_mut().map(|s| s.read(&mut buf)) {
            Some(Ok(0)) => { self.events = None; false }
            Some(Ok(n)) => String::from_utf8_lossy(&buf[..n]).contains("configreloaded>>"),
            Some(Err(e)) if e.kind() != ErrorKind::WouldBlock => { self.events = None; false }
            _ => false,
        }
    }
}

struct Client { stream: UnixStream, buf: Vec<u8>, pauses: bool, gone: bool }

struct Driver {
    engine: Engine, tablet: Option<Tablet>, hyprland: Hyprland, status: Status,
    clients: Vec<Client>, dirty: bool, sent: Instant, saved_peak: i32, announced: bool,
}

impl Driver {
    fn problem(&mut self, problem: Option<Problem>, detail: String) {
        if self.announced && (self.status.problem, &self.status.detail) == (problem, &detail) { return; }
        self.announced = true;
        match problem {
            None => println!("tablet ready"),
            Some(Problem::NotPluggedIn) => println!("waiting for the tablet"),
            Some(p) => eprintln!("{p:?}: {detail}"),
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
    fn read_tablet(&mut self) {
        let Some(t) = &mut self.tablet else { return };
        let mut buf = [0; 64];
        loop {
            match t.raw.read(&mut buf) {
                Ok(0) => return self.disconnect(None),
                Ok(n) => {
                    match t.decoder.decode(&buf[..n]) {
                        Some(Report::Pen(p)) => {
                            let left = self.status.pen.near && !p.near;
                            self.engine.pen(p, &mut t.out);
                            self.status.pen = p;
                            self.status.pressure_out = self.engine.pressure_out;
                            self.status.peak = self.engine.peak();
                            if left && self.engine.peak() != self.saved_peak { self.saved_peak = save_peak(self.engine.peak()); }
                        }
                        Some(Report::Pad(p)) => {
                            self.engine.pad(p, &mut t.out);
                            self.status.dial_total += i64::from(p.dial);
                            self.status.pad = p;
                        }
                        None => continue,
                    }
                    self.dirty = true;
                    if let Some(e) = t.out.failed.take() { return self.disconnect(Some(e)); }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => return,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return self.disconnect(Some(e)),
            }
        }
    }
    fn with_output(&mut self, f: impl FnOnce(&mut Engine, &mut Virtual)) {
        let mut nowhere = Virtual { devices: None, failed: None };
        f(&mut self.engine, self.tablet.as_mut().map_or(&mut nowhere, |t| &mut t.out));
    }
    fn reload(&mut self) {
        match Config::load(&config::config_path()) {
            Ok(c) => {
                println!("settings loaded");
                self.status.config_error = None;
                let output = c.screen.output.clone();
                self.with_output(|e, o| e.set_config(c, o));
                if self.tablet.is_some() { self.hyprland.apply(&output); }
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
                Ok(Command::ForgetPeak) => {
                    self.engine.forget_peak();
                    self.saved_peak = save_peak(PEAK_START);
                    self.status.peak = PEAK_START;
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

fn save_peak(value: i32) -> i32 {
    let path = config::peak_path();
    let saved = path.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&path, value.to_string()));
    if let Err(e) = saved { eprintln!("{}: {e}", path.display()); }
    value
}

fn poll(fds: &[RawFd], timeout: Duration) -> Vec<bool> {
    let mut p: Vec<_> = fds.iter().map(|fd| libc::pollfd { fd: *fd, events: libc::POLLIN, revents: 0 }).collect();
    // SAFETY: the pointer and length describe `p`. An interrupted call leaves revents at zero.
    unsafe { libc::poll(p.as_mut_ptr(), p.len() as libc::nfds_t, timeout.as_millis() as libc::c_int) };
    p.iter().map(|p| p.revents != 0).collect()
}

fn run() -> io::Result<()> {
    for sig in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        // SAFETY: the handler only stores to an atomic.
        unsafe { libc::signal(sig, on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t) };
    }

    let socket = config::socket_path();
    if UnixStream::connect(&socket).is_ok() {
        eprintln!("the driver is already running");
        process::exit(3);
    }
    let _ = fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket)?;
    listener.set_nonblocking(true)?;

    let (settings, config_error) = match Config::load(&config::config_path()) {
        Ok(c) => (c, None),
        Err(e) => { eprintln!("using default settings: {e}"); (Config::default(), Some(e)) }
    };
    let peak = fs::read_to_string(config::peak_path()).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(PEAK_START);
    let engine = Engine::new(settings, peak);
    let mut d = Driver {
        status: Status { version: env!("CARGO_PKG_VERSION").into(), config_error, peak: engine.peak(), ..Status::default() },
        saved_peak: engine.peak(), engine, tablet: None, hyprland: Hyprland::default(), clients: vec![], dirty: false, sent: Instant::now(), announced: false,
    };
    let mut tried: Option<Instant> = None;

    while !STOP.load(Ordering::Relaxed) {
        if RELOAD.swap(false, Ordering::Relaxed) { d.reload(); }
        if d.tablet.is_none() && tried.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
            d.try_connect();
            tried = Some(Instant::now());
        }
        if d.tablet.is_some() && d.hyprland.due() {
            let output = d.engine.config().screen.output.clone();
            d.hyprland.apply(&output);
        }
        d.broadcast();
        let mut fds = vec![listener.as_raw_fd(), d.tablet.as_ref().map_or(-1, |t| t.raw.as_raw_fd()), d.hyprland.events.as_ref().map_or(-1, |s| s.as_raw_fd())];
        fds.extend(d.clients.iter().map(|c| c.stream.as_raw_fd()));
        let ready = poll(&fds, if d.dirty && !d.clients.is_empty() { UPDATE_EVERY } else { Duration::from_secs(1) });
        if ready[1] { d.read_tablet(); }
        if ready[2] && d.hyprland.reloaded() {
            let output = d.engine.config().screen.output.clone();
            d.hyprland.apply(&output);
        }
        for i in 0..d.clients.len() { if ready[3 + i] { d.read_client(i); } }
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

fn dump() -> io::Result<()> {
    let found = find().ok_or_else(|| io::Error::other("no tablet found"))?;
    println!("{} (firmware layout {})", found.raw.display(), if found.known { "known" } else { "not known" });
    let mut raw = open(&found.raw).map_err(|(_, e)| io::Error::other(e))?;
    let mut buf = [0; 64];
    loop {
        if !poll(&[raw.as_raw_fd()], Duration::from_secs(1))[0] { continue; }
        let n = raw.read(&mut buf)?;
        if n == 0 { return Ok(()); }
        println!("{}", buf[..n].iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" "));
    }
}

fn main() {
    let result = match env::args().nth(1).as_deref() {
        None => run(),
        Some("--dump") => dump(),
        Some("--check-config") => Config::load(&config::config_path()).map(|_| println!("{}: OK", config::config_path().display())).map_err(io::Error::other),
        Some("--version") => { println!("t5050d {}", env!("CARGO_PKG_VERSION")); Ok(()) }
        Some("--help" | "-h") => { print!("{HELP}"); Ok(()) }
        Some(other) => { eprintln!("unknown option {other}\n\n{HELP}"); process::exit(2) }
    };
    if let Err(e) = result { eprintln!("t5050d: {e}"); process::exit(1); }
}
