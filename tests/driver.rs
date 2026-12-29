//! Runs the real driver against a pipe that plays the tablet's part.
use std::{fs, io::{BufRead, BufReader, Write}, os::unix::net::UnixStream, path::PathBuf, process::{Child, Command, Stdio}, thread::sleep, time::{Duration, Instant}};
use t5050::ipc::Status;

struct Rig { dir: PathBuf, child: Child, tablet: fs::File, lines: BufReader<UnixStream>, stream: UnixStream }

impl Rig {
    fn new(name: &str, config: &str) -> Rig { Rig::with(name, config, |_| {}) }
    fn with(name: &str, config: &str, prepare: impl FnOnce(&std::path::Path)) -> Rig {
        let dir = std::env::temp_dir().join(format!("t5050-{}-{name}", std::process::id()));
        fs::create_dir_all(dir.join("t5050")).unwrap();
        fs::write(dir.join("t5050/config.toml"), config).unwrap();
        prepare(&dir);
        let path = format!("{}:{}", dir.display(), std::env::var("PATH").unwrap());
        let fifo = dir.join("tablet");
        assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
        // Read and write, so that opening does not wait for the driver.
        let tablet = fs::OpenOptions::new().read(true).write(true).open(&fifo).unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_t5050d"))
            .env("T5050_DEVICE", &fifo).env("T5050_DRY_RUN", "1").env("PATH", path).env("XDG_RUNTIME_DIR", &dir).env("XDG_CONFIG_HOME", &dir).env("XDG_STATE_HOME", &dir)
            .stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let start = Instant::now();
        let stream = loop {
            if let Ok(s) = UnixStream::connect(dir.join("t5050.sock")) { break s; }
            assert!(start.elapsed() < Duration::from_secs(5), "driver did not start");
            sleep(Duration::from_millis(10));
        };
        stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        Rig { dir, child, tablet, lines: BufReader::new(stream.try_clone().unwrap()), stream }
    }
    fn report(&mut self, hex: &str) {
        let bytes: Vec<u8> = hex.split(' ').map(|b| u8::from_str_radix(b, 16).unwrap()).collect();
        self.tablet.write_all(&bytes).unwrap();
        sleep(Duration::from_millis(25)); // a pipe would glue reports together
    }
    fn until(&mut self, what: &str, ok: impl Fn(&Status) -> bool) -> Status {
        for _ in 0..200 {
            let mut line = String::new();
            self.lines.read_line(&mut line).unwrap_or_else(|e| panic!("waiting for {what}: {e}"));
            let s: Status = serde_json::from_str(&line).unwrap();
            if ok(&s) { return s; }
        }
        panic!("never saw {what}");
    }
    fn command(&mut self, json: &str) { writeln!(self.stream, "{json}").unwrap(); }
}
impl Drop for Rig {
    fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); let _ = fs::remove_dir_all(&self.dir); }
}

#[test]
fn reports_live_input() {
    let mut r = Rig::new("live", "");
    r.until("ready", |s| s.problem.is_none() && !s.version.is_empty());
    r.report("01 11 1d 18 68 11 f4 01 00 00");
    let s = r.until("touch", |s| s.pen.tip);
    assert_eq!((s.pen.x, s.pen.pressure), (0x181d, 500));
    assert_eq!(s.pressure_out, 4096); // 500 of the initial 1000
    r.report("04 00 00 00 05 00 00 00");
    r.until("buttons 1 and 3", |s| s.pad.buttons == 5);
    r.report("04 10 00 00 00 00 00 00");
    r.until("dial", |s| s.dial_total == -1);
}
#[test]
fn reloads_and_keeps_good_settings_when_the_file_is_bad() {
    let mut r = Rig::new("reload", "");
    r.until("ready", |s| s.problem.is_none());
    fs::write(r.dir.join("t5050/config.toml"), "[pressure]\nauto = false\nhardest = 1000\nlightest = 0\n").unwrap();
    r.command("\"reload\"");
    r.report("01 11 1d 18 68 11 e8 03 00 00");
    assert_eq!(r.until("touch", |s| s.pen.tip).pressure_out, 8191);
    r.report("01 10 1d 18 68 11 00 00 00 00");
    fs::write(r.dir.join("t5050/config.toml"), "[dial]\npress = \"ctrl+wat\"\n").unwrap();
    r.command("\"reload\"");
    assert!(r.until("an error", |s| s.config_error.is_some()).config_error.unwrap().contains("wat"));
    r.report("01 11 1d 18 68 11 e8 03 00 00");
    assert_eq!(r.until("touch", |s| s.pen.tip).pressure_out, 8191);
}
#[test]
fn learns_and_forgets_the_hardest_press() {
    let mut r = Rig::new("peak", "");
    r.until("ready", |s| s.peak == 1000);
    for _ in 0..3 { r.report("01 11 1d 18 68 11 00 08 00 00"); }
    r.until("peak", |s| s.peak == 2048);
    r.report("01 00 1d 18 68 11 00 00 00 00");
    r.until("pen away", |s| !s.pen.near);
    assert_eq!(fs::read_to_string(r.dir.join("t5050/hardest-press")).unwrap(), "2048");
    r.command("\"forget_peak\"");
    r.until("forgotten", |s| s.peak == 1000);
}
#[test]
fn runs_commands_unless_paused() {
    let mut r = Rig::new("run", "");
    let mark = r.dir.join("ran");
    fs::write(r.dir.join("t5050/config.toml"), format!("[dial]\npress = \"run:echo x >> {}\"\n", mark.display())).unwrap();
    r.command("\"reload\"");
    r.command("\"pause\"");
    sleep(Duration::from_millis(60));
    let press = |r: &mut Rig| { r.report("04 00 00 01 00 00 00 00"); r.report("04 00 00 00 00 00 00 00"); sleep(Duration::from_millis(150)); };
    press(&mut r);
    assert!(!mark.exists(), "ran while paused");
    r.command("\"resume\"");
    sleep(Duration::from_millis(60));
    press(&mut r);
    assert_eq!(fs::read_to_string(&mark).unwrap(), "x\n");
}
#[test]
fn tells_hyprland_the_monitor_once_it_starts_and_after_reloads() {
    use std::os::unix::{fs::PermissionsExt, net::UnixListener};
    let mut r = Rig::with("hypr", "[screen]\noutput = \"focused\"\n", |dir| {
        // Stands in for hyprctl: notes its arguments and accepts them.
        fs::write(dir.join("hyprctl"), format!("#!/bin/sh\necho \"$*\" >> {}/asked\necho ok\n", dir.display())).unwrap();
        fs::set_permissions(dir.join("hyprctl"), fs::Permissions::from_mode(0o755)).unwrap();
    });
    r.until("ready", |s| s.problem.is_none());
    sleep(Duration::from_millis(100));
    fs::create_dir_all(r.dir.join("hypr/sig")).unwrap();
    let events = UnixListener::bind(r.dir.join("hypr/sig/.socket2.sock")).unwrap();
    let asked = |n: usize| {
        let start = Instant::now();
        loop {
            let lines: Vec<String> = fs::read_to_string(r.dir.join("asked")).unwrap_or_default().lines().map(String::from).collect();
            if lines.len() >= n { return lines; }
            assert!(start.elapsed() < Duration::from_secs(3), "asked {lines:?}");
            sleep(Duration::from_millis(10));
        }
    };
    // One line only: a second would mean that the answer was not understood.
    assert_eq!(asked(1), ["--instance sig eval hl.device({ name = \"t5050-pen\", output = \"current\" })"]);
    let (mut hyprland, _) = events.accept().unwrap();
    sleep(Duration::from_millis(100));
    assert_eq!(asked(1).len(), 1);
    hyprland.write_all(b"workspace>>2\nconfigreloaded>>\n").unwrap();
    assert_eq!(asked(2).len(), 2);
}
#[test]
fn a_second_copy_refuses_to_start() {
    let r = Rig::new("twice", "");
    let status = Command::new(env!("CARGO_BIN_EXE_t5050d")).env("T5050_DRY_RUN", "1").env("XDG_RUNTIME_DIR", &r.dir).stderr(Stdio::null()).status().unwrap();
    assert_eq!(status.code(), Some(3));
}
#[test]
fn stops_cleanly() {
    let mut r = Rig::new("stop", "");
    // SAFETY: signals our own child.
    unsafe { libc::kill(r.child.id() as i32, libc::SIGTERM) };
    let start = Instant::now();
    while r.child.try_wait().unwrap().is_none() { assert!(start.elapsed() < Duration::from_secs(3)); sleep(Duration::from_millis(10)); }
    assert!(!r.dir.join("t5050.sock").exists());
}
