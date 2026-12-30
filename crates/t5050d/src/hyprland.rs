//! Keeping up with Hyprland: which window is in front, where the monitors are,
//! and which of them the pen covers.
use serde_json::Value;
use std::{env, fs, io::{ErrorKind, Read, Write}, os::unix::net::UnixStream, path::PathBuf, time::{Duration, Instant}};
use t5050_core::{config::is_monitor_name, engine::{Mapping, Rect}, ipc::Cover};

/// One running Hyprland, by the directory of its sockets.
struct Instance(PathBuf);
impl Instance {
    /// Finds the newest running instance. Old ones leave their directories behind.
    fn find() -> Option<(Instance, UnixStream)> {
        let base = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?).join("hypr");
        let mut dirs: Vec<_> = fs::read_dir(base).ok()?.flatten().collect();
        dirs.sort_by_key(|d| std::cmp::Reverse(d.metadata().and_then(|m| m.modified()).ok()));
        dirs.iter().find_map(|d| Some((Instance(d.path()), UnixStream::connect(d.path().join(".socket2.sock")).ok()?)))
    }
    /// Sends what `hyprctl` would. A Hyprland that hangs must not take the pen with it, hence the short limit.
    fn ask(&self, request: &str) -> Option<String> {
        let mut s = UnixStream::connect(self.0.join(".socket.sock")).ok()?;
        s.set_read_timeout(Some(Duration::from_millis(300))).ok()?;
        s.set_write_timeout(Some(Duration::from_millis(300))).ok()?;
        s.write_all(request.as_bytes()).ok()?;
        let mut answer = vec![];
        s.read_to_end(&mut answer).ok()?;
        Some(String::from_utf8_lossy(&answer).trim().to_string())
    }
    fn json(&self, what: &str) -> Value { self.ask(&format!("j/{what}")).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
    fn eval(&self, lua: &str) -> bool { self.ask(&format!("/eval {lua}")).as_deref() == Some("ok") }
    /// Tells Hyprland where the pen goes.
    fn aim(&self, aim: &Aim) -> bool {
        let name = t5050_core::PEN_NAME.to_lowercase().replace(' ', "-");
        let (out, r) = (&aim.output, aim.region.unwrap_or(Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 }));
        let absolute = aim.region.is_some();
        let lua = format!("hl.device({{ name = \"{name}\", output = \"{out}\", region_position = {{ {}, {} }}, region_size = {{ {}, {} }}, absolute_region_position = {absolute} }})", r.x, r.y, r.w, r.h);
        if self.eval(&lua) { return true; }
        // Versions before the Lua config.
        let older = [format!("output {out}"), format!("region_position {} {}", r.x, r.y), format!("region_size {} {}", r.w, r.h), format!("absolute_region_position {absolute}")]
            .map(|v| format!("keyword device[{name}]:{v}")).join(" ; ");
        self.ask(&format!("[[BATCH]]{older}")).is_some_and(|a| !a.is_empty() && a.split_whitespace().all(|w| w == "ok"))
    }
    /// Shows a short message on the screen.
    fn say(&self, text: &str) { self.ask(&format!("/notify -1 1500 0 {text}")); }
    fn window(&self) -> Window {
        let w = self.json("activewindow");
        let pair = |k: &str| Some((w[k][0].as_f64()?, w[k][1].as_f64()?));
        let area = pair("at").zip(pair("size")).filter(|(_, (w, h))| *w >= 1.0 && *h >= 1.0).map(|((x, y), (w, h))| Rect { x, y, w, h });
        Window { class: w["class"].as_str().unwrap_or_default().into(), title: w["title"].as_str().unwrap_or_default().into(), area }
    }
    fn monitors(&self) -> Vec<Monitor> {
        let all = self.json("monitors");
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

/// The window in front.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Window { pub class: String, pub title: String, area: Option<Rect> }

/// Where Hyprland puts the pen: on an output, or on a part of the desktop in pixels.
#[derive(Clone, Debug, PartialEq)]
struct Aim {
    /// `current`, a monitor name, or nothing for all of them.
    output: String,
    region: Option<Rect>,
}

/// What the driver knows about a running Hyprland, kept up to date from its events.
#[derive(Default)]
pub struct Hyprland {
    pub events: Option<UnixStream>, partial: Vec<u8>, tried: Option<Instant>,
    monitors: Vec<Monitor>, looked: Option<Instant>,
    /// The output from the settings, in the form that `Aim` uses.
    usual: String,
    cover: Cover,
    aimed: Option<Aim>,
    pub window: Option<Window>,
}

impl Hyprland {
    /// The driver usually starts before the desktop, so keep looking for it.
    pub fn due(&self) -> bool { self.events.is_none() && self.tried.is_none_or(|t| t.elapsed() >= Duration::from_secs(2)) }

    pub fn connect(&mut self, output: &str, cover: Cover) {
        *self = Hyprland { tried: Some(Instant::now()), cover, ..Hyprland::default() };
        let Some((ctl, stream)) = Instance::find() else { return };
        self.usual = match output {
            "all" => String::new(),
            "focused" => "current".into(),
            "desktop" | "" => ctl.json("getoption input:tablet:output")["str"].as_str().filter(|o| !o.contains("EMPTY")).unwrap_or_default().into(),
            name => name.into(),
        };
        // Without a choice in the settings, Hyprland's own config already has the pen where it belongs.
        if matches!(output, "desktop" | "") { self.aimed = Some(Aim { output: self.usual.clone(), region: None }); }
        self.window = Some(ctl.window());
        self.monitors = ctl.monitors();
        self.looked = Some(Instant::now());
        self.aim(&ctl);
        if stream.set_nonblocking(true).is_ok() { self.events = Some(stream); }
    }
    /// Points the pen at what it should cover now, if that changed.
    fn aim(&mut self, ctl: &Instance) {
        let whole = |output: &str| Aim { output: output.into(), region: None };
        let aim = match (self.cover, self.window.as_ref().and_then(|w| w.area)) {
            (Cover::Usual, _) => whole(&self.usual),
            (Cover::Everything, _) => whole(""),
            (Cover::Window, None) => whole("current"), // nothing is open here
            (Cover::Window, area) => Aim { output: String::new(), region: area },
        };
        if self.aimed.as_ref() == Some(&aim) { return; }
        if !ctl.aim(&aim) { eprintln!("Hyprland did not accept where the pen should go"); }
        self.aimed = Some(aim);
    }
    /// Shows a short message on the screen, if there is a Hyprland to show it.
    pub fn say(&self, text: &str) { if self.events.is_some() && let Some((ctl, _)) = Instance::find() { ctl.say(text); } }
    /// Changes between the focused window and all monitors.
    pub fn switch_cover(&mut self) -> Cover {
        let Some((ctl, _)) = Instance::find() else { eprintln!("covering a window needs Hyprland"); return self.cover };
        self.cover = if self.cover == Cover::Window { Cover::Everything } else { Cover::Window };
        self.window = Some(ctl.window());
        self.monitors = ctl.monitors();
        self.aim(&ctl);
        self.cover
    }
    /// Monitors can change without an event, so look again now and then.
    pub fn look(&mut self) {
        if self.events.is_none() { return; }
        let window = self.cover == Cover::Window;
        let monitors = self.looked.is_none_or(|t| t.elapsed() >= Duration::from_secs(5));
        if !window && !monitors { return; }
        let Some((ctl, _)) = Instance::find() else { return };
        if window { self.window = Some(ctl.window()); self.aim(&ctl); }
        if !monitors { return; }
        self.monitors = ctl.monitors();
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
        let pen = match &self.aimed {
            Some(Aim { region: Some(area), .. }) => part(*area),
            Some(Aim { output, .. }) if output == "current" => focused,
            Some(Aim { output, .. }) if !output.is_empty() => self.monitors.iter().find(|m| m.name == *output).map_or(focused, |m| part(m.area)),
            _ => Rect::ALL,
        };
        Mapping { pen, focused }
    }

    /// Focuses the monitor after the one the pen is on, and takes the pen along. The pen covers a whole monitor again.
    pub fn next(&mut self) {
        let Some((ctl, _)) = Instance::find() else { return eprintln!("switching monitors needs Hyprland") };
        self.monitors = ctl.monitors();
        let own = !matches!(self.usual.as_str(), "" | "current");
        let now = self.monitors.iter().position(|m| if own { m.name == self.usual } else { m.focused }).unwrap_or(0);
        let Some(next) = self.monitors.get((now + 1) % self.monitors.len().max(1)).map(|m| m.name.clone()) else { return };
        if !ctl.eval(&format!("hl.dispatch(hl.dsp.focus({{ monitor = \"{next}\" }}))")) && ctl.ask(&format!("/dispatch focusmonitor {next}")).as_deref() != Some("ok") {
            return eprintln!("Hyprland did not switch to {next}");
        }
        for m in &mut self.monitors { m.focused = m.name == next; }
        // A pen that follows the focus is there already.
        if own { self.usual = next; }
        self.cover = Cover::Usual;
        self.aim(&ctl);
    }

    /// Takes in new events. True means that the config was reloaded, which forgets the pen's monitor.
    pub fn read(&mut self) -> bool {
        let mut buf = [0; 8192];
        match self.events.as_mut().map(|s| s.read(&mut buf)) {
            Some(Ok(n)) if n > 0 => self.partial.extend(&buf[..n]),
            Some(Err(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
            _ => { *self = Hyprland { tried: Some(Instant::now()), cover: self.cover, ..Hyprland::default() }; }
        }
        let (mut reloaded, mut moved) = (false, false);
        while let Some(end) = self.partial.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.partial.drain(..=end).collect();
            let line = String::from_utf8_lossy(&line);
            let Some((event, data)) = line.trim_end().split_once(">>") else { continue };
            match event {
                "configreloaded" => reloaded = true,
                "activewindow" => {
                    let (class, title) = data.split_once(',').unwrap_or((data, ""));
                    let area = self.window.take().and_then(|w| w.area);
                    self.window = Some(Window { class: class.into(), title: title.into(), area });
                    moved = true;
                }
                "openwindow" | "closewindow" | "movewindow" | "fullscreen" | "changefloatingmode" | "workspace" => moved = true,
                "focusedmon" => { let name = data.split(',').next().unwrap_or_default(); for m in &mut self.monitors { m.focused = m.name == name; } }
                "monitoradded" | "monitorremoved" => { self.looked = None; self.look(); }
                _ => {}
            }
        }
        if moved && self.cover == Cover::Window { self.look(); }
        reloaded
    }
}
