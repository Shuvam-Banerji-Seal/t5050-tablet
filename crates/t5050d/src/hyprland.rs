//! Keeping up with Hyprland: which window is in front, where the monitors are,
//! and which of them the pen covers.
use serde_json::Value;
use std::{env, ffi::OsString, fs, io::{ErrorKind, Read}, os::unix::net::UnixStream, path::PathBuf, process, time::{Duration, Instant}};
use t5050_core::{config::is_monitor_name, engine::{Mapping, Rect}};

/// `hyprctl` for one running Hyprland.
struct Hyprctl(OsString);
impl Hyprctl {
    /// Finds the newest running instance. Old ones leave their directories behind.
    fn find() -> Option<(Hyprctl, UnixStream)> {
        let base = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?).join("hypr");
        let mut dirs: Vec<_> = fs::read_dir(base).ok()?.flatten().collect();
        dirs.sort_by_key(|d| std::cmp::Reverse(d.metadata().and_then(|m| m.modified()).ok()));
        dirs.iter().find_map(|d| Some((Hyprctl(d.file_name()), UnixStream::connect(d.path().join(".socket2.sock")).ok()?)))
    }
    fn ask(&self, args: &[&str]) -> Option<String> {
        let o = process::Command::new("hyprctl").arg("--instance").arg(&self.0).args(args).output().ok()?;
        Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
    }
    fn json(&self, args: &[&str]) -> Value { self.ask(args).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
    /// Tries the Lua form first, then the one for older versions.
    fn either(&self, lua: &str, older: [&str; 2]) -> bool {
        self.ask(&["eval", lua]).as_deref() == Some("ok") || self.ask(&older).as_deref() == Some("ok")
    }
    fn map_pen(&self, target: &str) -> bool {
        let name = t5050_core::PEN_NAME.to_lowercase().replace(' ', "-");
        self.either(&format!("hl.device({{ name = \"{name}\", output = \"{target}\" }})"), ["keyword", &format!("device[{name}]:output {target}")])
    }
    fn monitors(&self) -> Vec<Monitor> {
        let all = self.json(&["monitors", "-j"]);
        let mut all: Vec<_> = all.as_array().into_iter().flatten().filter(|m| m["mirrorOf"].as_str().is_none_or(|o| o == "none")).filter_map(Monitor::read).collect();
        all.sort_by(|a, b| (a.area.x, a.area.y).partial_cmp(&(b.area.x, b.area.y)).unwrap_or(std::cmp::Ordering::Equal));
        all
    }
}

#[derive(Clone, Debug)]
struct Monitor { name: String, area: Rect, focused: bool }
impl Monitor {
    fn read(m: &Value) -> Option<Monitor> {
        let name = m["name"].as_str().filter(|n| is_monitor_name(n))?.to_string();
        let scale = m["scale"].as_f64().filter(|s| *s > 0.0).unwrap_or(1.0);
        let (mut w, mut h) = (m["width"].as_f64()? / scale, m["height"].as_f64()? / scale);
        if m["transform"].as_i64().unwrap_or(0) % 2 == 1 { (w, h) = (h, w); }
        Some(Monitor { name, area: Rect { x: m["x"].as_f64()?, y: m["y"].as_f64()?, w, h }, focused: m["focused"].as_bool()? })
    }
}

/// What the driver knows about a running Hyprland, kept up to date from its events.
#[derive(Default)]
pub struct Hyprland {
    pub events: Option<UnixStream>, partial: Vec<u8>, tried: Option<Instant>,
    monitors: Vec<Monitor>, looked: Option<Instant>,
    /// Where the pen goes: `current`, a monitor name, or nothing for all of them.
    pen: String,
    /// Class and title of the window in front.
    pub window: Option<(String, String)>,
}

impl Hyprland {
    /// The driver usually starts before the desktop, so keep looking for it.
    pub fn due(&self) -> bool { self.events.is_none() && self.tried.is_none_or(|t| t.elapsed() >= Duration::from_secs(2)) }

    pub fn connect(&mut self, output: &str) {
        *self = Hyprland { tried: Some(Instant::now()), ..Hyprland::default() };
        let Some((ctl, stream)) = Hyprctl::find() else { return };
        self.pen = match output {
            "all" => String::new(),
            "focused" => "current".into(),
            "desktop" | "" => ctl.json(&["getoption", "input:tablet:output", "-j"])["str"].as_str().filter(|o| !o.contains("EMPTY")).unwrap_or_default().into(),
            name => name.into(),
        };
        if !matches!(output, "desktop" | "") && !ctl.map_pen(&self.pen) { eprintln!("Hyprland did not accept the monitor setting"); }
        let w = ctl.json(&["activewindow", "-j"]);
        self.window = Some((w["class"].as_str().unwrap_or_default().into(), w["title"].as_str().unwrap_or_default().into()));
        self.monitors = ctl.monitors();
        self.looked = Some(Instant::now());
        if stream.set_nonblocking(true).is_ok() { self.events = Some(stream); }
    }
    /// Monitors can change without an event, so look again now and then.
    pub fn look(&mut self) {
        if self.events.is_none() || self.looked.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) { return; }
        if let Some((ctl, _)) = Hyprctl::find() { self.monitors = ctl.monitors(); }
        self.looked = Some(Instant::now());
    }
    pub fn mapping(&self) -> Mapping {
        let Some(first) = self.monitors.first() else { return Mapping::default() };
        let (mut left, mut top, mut right, mut bottom) = (first.area.x, first.area.y, first.area.x, first.area.y);
        for a in self.monitors.iter().map(|m| m.area) {
            (left, top, right, bottom) = (left.min(a.x), top.min(a.y), right.max(a.x + a.w), bottom.max(a.y + a.h));
        }
        let (w, h) = (right - left, bottom - top);
        let part = |a: Rect| Rect { x: (a.x - left) / w, y: (a.y - top) / h, w: a.w / w, h: a.h / h };
        let focused = self.monitors.iter().find(|m| m.focused).map_or(Rect::ALL, |m| part(m.area));
        let pen = match self.pen.as_str() {
            "" => Rect::ALL,
            "current" => focused,
            name => self.monitors.iter().find(|m| m.name == name).map_or(focused, |m| part(m.area)),
        };
        Mapping { pen, focused }
    }

    /// Focuses the monitor after the one the pen is on, and takes the pen along.
    pub fn next(&mut self) {
        let Some((ctl, _)) = Hyprctl::find() else { return eprintln!("switching monitors needs Hyprland") };
        self.monitors = ctl.monitors();
        let own = !matches!(self.pen.as_str(), "" | "current");
        let now = self.monitors.iter().position(|m| if own { m.name == self.pen } else { m.focused }).unwrap_or(0);
        let Some(next) = self.monitors.get((now + 1) % self.monitors.len().max(1)).map(|m| m.name.clone()) else { return };
        if !ctl.either(&format!("hl.dispatch(hl.dsp.focus({{ monitor = \"{next}\" }}))"), ["dispatch", &format!("focusmonitor {next}")]) {
            return eprintln!("Hyprland did not switch to {next}");
        }
        for m in &mut self.monitors { m.focused = m.name == next; }
        // A pen that follows the focus is there already.
        if own && ctl.map_pen(&next) { self.pen = next; }
    }

    /// Takes in new events. True means that the config was reloaded, which forgets the pen's monitor.
    pub fn read(&mut self) -> bool {
        let mut buf = [0; 8192];
        match self.events.as_mut().map(|s| s.read(&mut buf)) {
            Some(Ok(n)) if n > 0 => self.partial.extend(&buf[..n]),
            Some(Err(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
            _ => { *self = Hyprland { tried: Some(Instant::now()), ..Hyprland::default() }; }
        }
        let mut reloaded = false;
        while let Some(end) = self.partial.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.partial.drain(..=end).collect();
            let line = String::from_utf8_lossy(&line);
            let Some((event, data)) = line.trim_end().split_once(">>") else { continue };
            match event {
                "configreloaded" => reloaded = true,
                "activewindow" => { let (class, title) = data.split_once(',').unwrap_or((data, "")); self.window = Some((class.into(), title.into())); }
                "focusedmon" => { let name = data.split(',').next().unwrap_or_default(); for m in &mut self.monitors { m.focused = m.name == name; } }
                "monitoradded" | "monitorremoved" => { self.looked = None; self.look(); }
                _ => {}
            }
        }
        reloaded
    }
}
