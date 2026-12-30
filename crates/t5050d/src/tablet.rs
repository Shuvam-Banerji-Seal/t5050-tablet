//! Finding the tablet, taking it over, and the virtual devices that replace it.
use crate::uinput::Device;
use std::{env, fs, io::{self, ErrorKind}, os::{fd::AsRawFd, unix::fs::OpenOptionsExt}, path::{Path, PathBuf}, process::{self, Stdio}};
use t5050_core::{engine::{self, Event, Output}, ipc::Problem, protocol::{DESCRIPTOR, Decoder, PRODUCT, VENDOR}};

/// Where decoded input goes.
#[derive(Default)]
pub struct Virtual {
    devices: Option<[Device; 5]>,
    pub failed: Option<io::Error>,
    /// Requests that need more than this tablet, for the driver to pick up.
    pub next_monitor: bool,
    pub switch_cover: bool,
    pub switch_pen: bool,
}
impl Virtual {
    fn new() -> io::Result<Self> {
        let devices = if env::var_os("T5050_DRY_RUN").is_some() { None } else { Some([Device::pen()?, Device::keyboard()?, Device::mouse()?, Device::pointer()?, Device::finger()?]) };
        Ok(Virtual { devices, ..Virtual::default() })
    }
}
impl Output for Virtual {
    fn emit(&mut self, device: engine::Device, events: &[Event]) {
        let Some(d) = &mut self.devices else { return };
        if let Err(e) = d[device as usize].send(events) { self.failed = Some(e); }
    }
    fn run(&mut self, command: &str) {
        match process::Command::new("sh").args(["-c", command]).env_remove("NOTIFY_SOCKET").env_remove("WATCHDOG_USEC").env_remove("WATCHDOG_PID").stdin(Stdio::null()).spawn() {
            // Wait for it elsewhere, so that it doesn't linger as a zombie.
            Ok(mut child) => { std::thread::spawn(move || child.wait()); }
            Err(e) => eprintln!("could not run “{command}”: {e}"),
        }
    }
    fn next_monitor(&mut self) { self.next_monitor = true; }
    fn switch_cover(&mut self) { self.switch_cover = true; }
    fn switch_pen(&mut self) { self.switch_pen = true; }
}

/// A connected tablet. Closing it gives the kernel's own version back.
pub struct Tablet { pub raw: fs::File, pub out: Virtual, pub decoder: Decoder, _muted: Vec<fs::File> }

pub struct Found { pub raw: PathBuf, pub known: bool, events: Vec<PathBuf> }

pub fn find() -> Option<Found> {
    if let Some(p) = env::var_os("T5050_DEVICE") {
        return Some(Found { raw: p.into(), events: vec![], known: true });
    }
    let id = format!(":{VENDOR:08X}:{PRODUCT:08X}");
    let mut other = None;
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
        let found = Found { raw: Path::new("/dev").join(entry.file_name()), events, known };
        // Another tablet with the same ID may be plugged in as well.
        if known { return Some(found); }
        other = Some(found);
    }
    other
}

pub fn open(path: &Path) -> Result<fs::File, (Problem, String)> {
    fs::OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK).open(path).map_err(|e| {
        let kind = if e.kind() == ErrorKind::PermissionDenied { Problem::NoAccess } else { Problem::Other };
        (kind, format!("{}: {e}", path.display()))
    })
}

/// What the maker's own driver sends to a tablet with this ID as soon as it connects.
pub fn greet(raw: &fs::File) -> io::Result<()> {
    if env::var_os("T5050_DEVICE").is_some() { return Ok(()); }
    let mut report = [2u8, 0x10, 1];
    const HIDIOCSFEATURE_3: libc::c_ulong = 3 << 30 | 3 << 16 | (b'H' as libc::c_ulong) << 8 | 6;
    // SAFETY: the request carries the length of `report`, which outlives the call.
    if unsafe { libc::ioctl(raw.as_raw_fd(), HIDIOCSFEATURE_3, report.as_mut_ptr()) } < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

pub fn connect(allow_unknown: bool) -> Result<Tablet, (Problem, String)> {
    let found = find().ok_or((Problem::NotPluggedIn, String::new()))?;
    if !found.known && !allow_unknown {
        return Err((Problem::UnknownFirmware, format!("{} has the T5050's USB ID but a different report layout", found.raw.display())));
    }
    let raw = open(&found.raw)?;
    if found.known && let Err(e) = greet(&raw) { eprintln!("the tablet did not take the start-up command, carrying on: {e}"); }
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
