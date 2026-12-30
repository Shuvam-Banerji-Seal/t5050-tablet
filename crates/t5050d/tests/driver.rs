//! Runs the real driver against a pipe that plays the tablet's part.
use std::{fs, io::{BufRead, BufReader, Read, Write}, os::unix::net::{UnixListener, UnixStream}, path::PathBuf, process::{Child, Command, Stdio}, thread::sleep, time::{Duration, Instant}};
use t5050_core::ipc::{Cover, Status};

struct Rig { dir: PathBuf, child: Child, tablet: fs::File, lines: BufReader<UnixStream>, stream: UnixStream }

impl Rig {
    fn new(name: &str, config: &str) -> Rig { Rig::with(name, config, |_| {}) }
    fn with(name: &str, config: &str, prepare: impl FnOnce(&std::path::Path)) -> Rig {
        let dir = std::env::temp_dir().join(format!("t5050-{}-{name}", std::process::id()));
        fs::create_dir_all(dir.join("t5050")).unwrap();
        fs::write(dir.join("t5050/config.toml"), config).unwrap();
        prepare(&dir);
        let fifo = dir.join("tablet");
        assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
        // Read and write, so that opening does not wait for the driver.
        let tablet = fs::OpenOptions::new().read(true).write(true).open(&fifo).unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_t5050d"))
            .env("T5050_DEVICE", &fifo).env("T5050_DRY_RUN", "1").env("XDG_RUNTIME_DIR", &dir).env("XDG_CONFIG_HOME", &dir).env("XDG_STATE_HOME", &dir)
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
/// How the driver asks for the pen to cover an output.
fn aim(output: &str) -> String {
    format!("eval hl.device({{ name = \"t5050-pen\", output = \"{output}\", region_position = {{ 0, 0 }}, region_size = {{ 0, 0 }}, absolute_region_position = false }})")
}
fn aim_at(x: i32, y: i32, w: i32, h: i32) -> String {
    format!("eval hl.device({{ name = \"t5050-pen\", output = \"\", region_position = {{ {x}, {y} }}, region_size = {{ {w}, {h} }}, absolute_region_position = true }})")
}
/// Stands in for Hyprland: answers questions from files, and notes and accepts everything else.
/// Gives back the socket for its events.
fn fake_hyprland(dir: &std::path::Path, monitors: &str, window: &str) -> UnixListener {
    let sockets = dir.join("hypr/sig");
    fs::create_dir_all(&sockets).unwrap();
    fs::write(dir.join("monitors"), monitors).unwrap();
    fs::write(dir.join("window"), window).unwrap();
    let requests = UnixListener::bind(sockets.join(".socket.sock")).unwrap();
    let dir = dir.to_path_buf();
    std::thread::spawn(move || for stream in requests.incoming() {
        let mut stream = stream.unwrap();
        let mut buf = [0; 4096];
        let n = stream.read(&mut buf).unwrap();
        let request = String::from_utf8_lossy(&buf[..n]).to_string();
        let answer = match request.as_str() {
            "j/monitors" => fs::read_to_string(dir.join("monitors")).unwrap(),
            "j/activewindow" => fs::read_to_string(dir.join("window")).unwrap(),
            r if r.starts_with("j/") => "{}".into(),
            r if r.starts_with("/notify") => { let mut f = fs::OpenOptions::new().create(true).append(true).open(dir.join("said")).unwrap(); writeln!(f, "{r}").unwrap(); "ok".into() }
            r => { let mut f = fs::OpenOptions::new().create(true).append(true).open(dir.join("asked")).unwrap(); writeln!(f, "{}", r.trim_start_matches('/')).unwrap(); "ok".into() }
        };
        stream.write_all(answer.as_bytes()).unwrap();
    });
    UnixListener::bind(sockets.join(".socket2.sock")).unwrap()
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
    assert_eq!(s.pressure_out, 5119); // 500 of the initial 800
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
fn learns_and_forgets_how_hard_you_press() {
    let mut r = Rig::new("presses", "");
    r.until("ready", |s| s.problem.is_none() && s.hardest == 800 && s.strokes == 0);
    for _ in 0..13 { r.report("01 11 1d 18 68 11 00 08 00 00"); }
    r.report("01 10 1d 18 68 11 00 00 00 00");
    r.report("01 00 1d 18 68 11 00 00 00 00");
    r.until("one stroke", |s| s.strokes == 1);
    assert_eq!(fs::read_to_string(r.dir.join("t5050/strokes")).unwrap(), "2048");
    r.command("\"forget_presses\"");
    r.until("forgotten", |s| s.strokes == 0);
    assert_eq!(fs::read_to_string(r.dir.join("t5050/strokes")).unwrap(), "");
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
    let mut r = Rig::new("hypr", "[screen]\noutput = \"focused\"\n");
    r.until("ready", |s| s.problem.is_none());
    sleep(Duration::from_millis(100));
    let events = fake_hyprland(&r.dir, "[]", "{}");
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
    assert_eq!(asked(1), [aim("current")]);
    let (mut hyprland, _) = events.accept().unwrap();
    sleep(Duration::from_millis(100));
    assert_eq!(asked(1).len(), 1);
    hyprland.write_all(b"workspace>>2\nconfigreloaded>>\n").unwrap();
    assert_eq!(asked(2).len(), 2);
}
#[test]
fn a_pen_button_moves_the_pen_to_the_next_monitor() {
    // The right-hand monitor comes first in Hyprland's list, and the mirror doesn't count.
    let monitors = r#"[{"name":"DP-1","x":1920,"y":0,"width":1920,"height":1080,"focused":false,"mirrorOf":"none"},{"name":"HDMI-A-1","x":0,"y":0,"width":1920,"height":1080,"focused":false,"mirrorOf":"DP-1"},{"name":"eDP-1","x":0,"y":0,"width":1920,"height":1200,"focused":true,"mirrorOf":"none"}]"#;
    let mut events = None;
    let mut r = Rig::with("next", "[screen]\noutput = \"eDP-1\"\n[pen]\nfar = \"monitor:next\"\n", |dir| {
        events = Some(fake_hyprland(dir, monitors, "{}"));
    });
    r.until("ready", |s| s.problem.is_none());
    for _ in 0..2 {
        r.report("01 10 1d 18 68 11 00 00 00 00");
        r.report("01 13 1d 18 68 11 ff 1f 00 00");
        sleep(Duration::from_millis(120));
    }
    let asked = fs::read_to_string(r.dir.join("asked")).unwrap();
    let map = |m: &str| aim(m) + "\n";
    let focus = |m: &str| format!("eval hl.dispatch(hl.dsp.focus({{ monitor = \"{m}\" }}))\n");
    assert_eq!(asked, [map("eDP-1"), focus("DP-1"), map("DP-1"), focus("eDP-1"), map("eDP-1")].concat());
}
#[test]
fn a_button_switches_between_the_window_and_all_monitors() {
    let mut events = None;
    let mut r = Rig::with("cover", "buttons = [\"cover:switch\", \"monitor:next\", \"\", \"\", \"\", \"\", \"\", \"\"]\n[screen]\noutput = \"focused\"\n", |dir| {
        events = Some(fake_hyprland(dir, r#"[{"name":"DP-1","x":0,"y":0,"width":1920,"height":1080,"focused":true}]"#, r#"{"class":"krita","title":"","at":[100,50],"size":[800,600]}"#));
    });
    r.until("ready", |s| s.problem.is_none());
    let (mut hyprland, _) = events.as_ref().unwrap().accept().unwrap();
    let mut seen = 0;
    let mut next = |r: &Rig, n: usize| {
        sleep(Duration::from_millis(150));
        let all: Vec<String> = fs::read_to_string(r.dir.join("asked")).unwrap().lines().map(String::from).collect();
        assert_eq!(all.len(), seen + n, "{all:?}");
        let new = all[seen..].to_vec();
        seen = all.len();
        new
    };
    let press = |r: &mut Rig, b: u8| { r.report(&format!("04 00 00 00 {b:02x} 00 00 00")); r.report("04 00 00 00 00 00 00 00"); };
    assert_eq!(next(&r, 1), [aim("current")]);
    press(&mut r, 1);
    r.until("the window", |s| s.cover == Cover::Window);
    assert_eq!(next(&r, 1), [aim_at(100, 50, 800, 600)]);
    // It follows the focus, and says nothing when nothing changed.
    fs::write(r.dir.join("window"), r#"{"class":"zen","title":"","at":[0,0],"size":[640,480]}"#).unwrap();
    hyprland.write_all(b"activewindow>>zen,x\n").unwrap();
    assert_eq!(next(&r, 1), [aim_at(0, 0, 640, 480)]);
    hyprland.write_all(b"activewindow>>zen,y\n").unwrap();
    assert!(next(&r, 0).is_empty());
    // A resize sends no event, so the pen's return has to notice it.
    fs::write(r.dir.join("window"), r#"{"class":"zen","title":"","at":[0,0],"size":[700,480]}"#).unwrap();
    r.report("01 10 01 18 68 11 00 00 00 00");
    assert_eq!(next(&r, 1), [aim_at(0, 0, 700, 480)]);
    // An empty workspace has no window to cover.
    fs::write(r.dir.join("window"), "{}").unwrap();
    hyprland.write_all(b"activewindow>>,\n").unwrap();
    assert_eq!(next(&r, 1), [aim("current")]);
    press(&mut r, 1);
    r.until("everything", |s| s.cover == Cover::Everything);
    assert_eq!(next(&r, 1), [aim("")]);
    hyprland.write_all(b"activewindow>>kitty,z\n").unwrap();
    assert!(next(&r, 0).is_empty());
    // It survives a config reload, and moving to a monitor ends it.
    hyprland.write_all(b"configreloaded>>\n").unwrap();
    assert_eq!(next(&r, 1), [aim("")]);
    press(&mut r, 2);
    r.until("as usual", |s| s.cover == Cover::Usual);
    assert_eq!(next(&r, 2)[1], aim("current"));
}
#[test]
fn the_pen_draws_or_scrolls_depending_on_the_window() {
    let mut events = None;
    let mut r = Rig::with("touch", "[dial]\npress = \"pen:switch\"\n", |dir| {
        events = Some(fake_hyprland(dir, "[]", r#"{"class":"zen","title":"Wikipedia"}"#));
    });
    r.until("ready", |s| s.problem.is_none());
    let (mut hyprland, _) = events.as_ref().unwrap().accept().unwrap();
    sleep(Duration::from_millis(100));
    let hover = |r: &mut Rig, x: u8| { r.report(&format!("01 10 {x:02x} 18 68 11 00 00 00 00")); };
    hover(&mut r, 1); hover(&mut r, 2);
    r.until("a finger in a browser", |s| s.pen.near && s.finger);
    // Events can arrive in pieces, and with other ones in between.
    hyprland.write_all(b"workspace>>2\nactivewin").unwrap();
    sleep(Duration::from_millis(30));
    hyprland.write_all(b"dow>>krita,Untitled, 100%\n").unwrap();
    sleep(Duration::from_millis(30));
    hover(&mut r, 3);
    r.until("a pen in Krita", |s| s.pen.near && !s.finger && s.pen.x == 0x1803);
    hyprland.write_all(b"activewindow>>zen,Excalidraw\n").unwrap();
    sleep(Duration::from_millis(30));
    hover(&mut r, 4);
    r.until("a pen on a drawing site", |s| !s.finger && s.pen.x == 0x1804);
    r.report("04 00 00 01 00 00 00 00"); r.report("04 00 00 00 00 00 00 00");
    hover(&mut r, 5);
    r.until("a finger after switching by hand", |s| s.finger && s.pen.x == 0x1805);
}
#[test]
fn says_what_changed_and_holds_do_something_else() {
    let mut events = None;
    let mut r = Rig::with("hold", "[hold]\ndial_press = \"pen:switch\"\n", |dir| { events = Some(fake_hyprland(dir, "[]", r#"{"class":"krita","title":""}"#)); });
    r.until("ready", |s| s.problem.is_none());
    sleep(Duration::from_millis(100));
    r.report("04 00 00 01 00 00 00 00"); r.report("04 00 00 00 00 00 00 00");
    r.until("the dial's other set", |s| s.second_dial);
    // Held, with no further reports from the tablet until it is let go.
    r.report("04 00 00 01 00 00 00 00");
    sleep(Duration::from_millis(500));
    let said = fs::read_to_string(r.dir.join("said")).unwrap();
    assert_eq!(said, "/notify -1 1500 0 Dial: Scroll down\n/notify -1 1500 0 Pen scrolls\n");
    r.report("04 00 00 00 00 00 00 00");
    r.report("01 10 1d 18 68 11 00 00 00 00");
    assert!(r.until("a finger", |s| s.pen.near).finger);
}
#[test]
fn tells_systemd_that_it_is_alive() {
    let dir = std::env::temp_dir().join(format!("t5050-{}-notify", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let systemd = std::os::unix::net::UnixDatagram::bind(dir.join("notify")).unwrap();
    systemd.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_t5050d")).env("NOTIFY_SOCKET", dir.join("notify")).env("T5050_DRY_RUN", "1").env("T5050_DEVICE", dir.join("none"))
        .env("XDG_RUNTIME_DIR", &dir).env("XDG_CONFIG_HOME", &dir).env("XDG_STATE_HOME", &dir).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let mut heard = vec![];
    while !heard.iter().any(|h| h == "WATCHDOG=1") {
        let mut buf = [0; 256];
        let n = systemd.recv(&mut buf).expect("no sign of life");
        heard.push(String::from_utf8_lossy(&buf[..n]).to_string());
    }
    let _ = child.kill(); let _ = child.wait(); let _ = fs::remove_dir_all(&dir);
    assert_eq!(heard[0], "READY=1");
}
#[test]
fn settings_changed_by_hand_apply_by_themselves() {
    let mut r = Rig::new("watch", "");
    r.until("ready", |s| s.problem.is_none());
    fs::write(r.dir.join("t5050/config.toml"), "[pressure]\nauto = false\nhardest = 1000\nlightest = 0\n").unwrap();
    sleep(Duration::from_millis(1300));
    r.report("01 11 1d 18 68 11 e8 03 00 00");
    assert_eq!(r.until("touch", |s| s.pen.tip).pressure_out, 8191);
    fs::write(r.dir.join("t5050/config.toml"), "[dial]\npress = \"wat\"\n").unwrap();
    r.until("a mistake", |s| s.config_error.is_some());
}
#[test]
fn a_tablet_can_come_later() {
    let dir = std::env::temp_dir().join(format!("t5050-{}-later", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_t5050d")).env("T5050_DRY_RUN", "1").env("T5050_DEVICE", dir.join("tablet"))
        .env("XDG_RUNTIME_DIR", &dir).env("XDG_CONFIG_HOME", &dir).env("XDG_STATE_HOME", &dir).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    sleep(Duration::from_millis(300));
    let mut lines = BufReader::new(UnixStream::connect(dir.join("t5050.sock")).unwrap());
    lines.get_ref().set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    let mut next = || { let mut l = String::new(); lines.read_line(&mut l).unwrap(); serde_json::from_str::<Status>(&l).unwrap() };
    assert!(next().problem.is_some());
    assert!(Command::new("mkfifo").arg(dir.join("tablet")).status().unwrap().success());
    while next().problem.is_some() {}
    let _ = child.kill(); let _ = child.wait(); let _ = fs::remove_dir_all(&dir);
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
