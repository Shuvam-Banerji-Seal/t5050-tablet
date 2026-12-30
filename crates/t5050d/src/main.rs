//! Driver service for the Cyberwolf T5050.
//!
//! Reads the tablet's raw reports, mutes the kernel's incomplete version of
//! the device, and re-emits a corrected pen, finger, keyboard and mouse. When
//! it stops, the kernel's own pen takes over again.
mod driver;
mod hyprland;
mod tablet;
mod uinput;
mod watch;

use std::{env, io::{self, Read}, os::{fd::{AsRawFd, RawFd}, linux::net::SocketAddrExt, unix::net::{SocketAddr, UnixDatagram}}, process, sync::atomic::{AtomicBool, Ordering}, time::Duration};
use t5050_core::config::{self, Config};

const HELP: &str = "t5050d: driver for the Cyberwolf T5050 graphics tablet

Usage: t5050d [option]
  (no option)     run the driver
  --check-config  check the config file and exit
  --dump          print the tablet's raw reports, for bug reports
  --version       print the version
  --help          print this help

Settings: ~/.config/t5050/config.toml
";

static STOP: AtomicBool = AtomicBool::new(false);
static RELOAD: AtomicBool = AtomicBool::new(false);
extern "C" fn on_signal(sig: libc::c_int) {
    if sig == libc::SIGHUP { RELOAD.store(true, Ordering::Relaxed) } else { STOP.store(true, Ordering::Relaxed) }
}

fn serve() -> io::Result<()> {
    for sig in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        // SAFETY: the handler only stores to an atomic.
        unsafe { libc::signal(sig, on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t) };
    }
    driver::run(&STOP, &RELOAD)
}

/// Tells systemd how the driver is doing, if systemd started it.
fn notify(state: &str) {
    let Some(path) = env::var_os("NOTIFY_SOCKET") else { return };
    let Ok(socket) = UnixDatagram::unbound() else { return };
    // A name that starts with @ is not a file.
    let _ = match path.as_encoded_bytes().strip_prefix(b"@") {
        Some(name) => SocketAddr::from_abstract_name(name).and_then(|a| socket.send_to_addr(state.as_bytes(), &a)),
        None => socket.send_to(state.as_bytes(), &path),
    };
}

/// Waits until something can be read, and tells which.
fn poll(fds: &[RawFd], timeout: Duration) -> Vec<bool> {
    let mut p: Vec<_> = fds.iter().map(|fd| libc::pollfd { fd: *fd, events: libc::POLLIN, revents: 0 }).collect();
    // SAFETY: the pointer and length describe `p`. An interrupted call leaves revents at zero.
    unsafe { libc::poll(p.as_mut_ptr(), p.len() as libc::nfds_t, timeout.as_millis() as libc::c_int) };
    p.iter().map(|p| p.revents != 0).collect()
}

fn dump() -> io::Result<()> {
    let found = tablet::find().ok_or_else(|| io::Error::other("no tablet found"))?;
    println!("{} (firmware layout {})", found.raw.display(), if found.known { "known" } else { "not known" });
    let mut raw = tablet::open(&found.raw).map_err(|(_, e)| io::Error::other(e))?;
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
        None => serve(),
        Some("--dump") => dump(),
        Some("--check-config") => Config::load(&config::config_path()).map(|_| println!("{}: OK", config::config_path().display())).map_err(io::Error::other),
        Some("--version") => { println!("t5050d {}", env!("CARGO_PKG_VERSION")); Ok(()) }
        Some("--help" | "-h") => { print!("{HELP}"); Ok(()) }
        Some(other) => { eprintln!("unknown option {other}\n\n{HELP}"); process::exit(2) }
    };
    if let Err(e) = result {
        eprintln!("t5050d: {e}");
        // The service file treats 3 as "another copy is running", which needs no restart.
        process::exit(if e.kind() == io::ErrorKind::AddrInUse { 3 } else { 1 });
    }
}
