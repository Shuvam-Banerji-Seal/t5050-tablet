//! Settings, stored in `~/.config/t5050/config.toml`.
mod control;
mod paths;
#[cfg(test)]
mod tests;

pub use control::Control;
pub use paths::{config_path, presses_path, socket_path};

use crate::{action::Action, curve::{self, Point}};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::Path};
use crate::protocol::{HEIGHT_MM, WIDTH_MM};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Top to bottom.
    pub buttons: [String; 8],
    /// What `button1` to `button8` and `dial_press` do when held down instead of pressed.
    pub hold: BTreeMap<String, String>,
    pub dial: Dial,
    pub pen: PenConfig,
    pub pressure: Pressure,
    pub touch: Touch,
    pub area: Area,
    pub screen: Screen,
    pub device: Device,
    /// Shortcuts that differ in some apps. The first match counts.
    pub apps: Vec<AppShortcuts>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dial {
    pub press: String,
    pub clockwise: String,
    pub counterclockwise: String,
    /// Used after switching the dial.
    pub second_clockwise: String,
    pub second_counterclockwise: String,
    /// How many steps one click of the dial scrolls.
    pub scroll_steps: i32,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppShortcuts {
    /// Window class, matched like `touch.drawing_apps`.
    pub app: String,
    /// `button1` to `button8`, `dial_press` and so on. What is missing stays as it is everywhere.
    pub shortcuts: BTreeMap<String, String>,
    /// Steadying in this app, if it differs from `pen.smoothing`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PenConfig {
    pub near_tip: String,
    pub far: String,
    /// 0 is off, 1 is the steadiest.
    pub smoothing: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pressure {
    /// Learn the hardest press from use instead of taking `hardest`.
    pub auto: bool,
    pub lightest: i32,
    pub hardest: i32,
    /// Points of the curve, from `[0, y]` to `[1, y]`. See `curve`.
    pub curve: Vec<Point>,
    /// Version 1.0's setting. Read once and turned into a curve.
    #[serde(skip_serializing)]
    pub softness: Option<f64>,
}
/// When the pen acts like a finger on a phone instead of drawing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TouchMode {
    /// Everywhere except in drawing apps. Needs a desktop that says which app is in front.
    #[default]
    Auto,
    Never,
    Always,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Touch {
    pub mode: TouchMode,
    /// Window classes where the pen draws. `*` at the end matches any ending,
    /// and `title:` looks for text in the window title instead.
    pub drawing_apps: Vec<String>,
    /// Holding the pen still for this many milliseconds right-clicks. 0 turns it off.
    pub hold_ms: u32,
}
impl Touch {
    /// Whether the pen should draw in this window.
    pub fn draws_in(&self, class: &str, title: &str) -> bool {
        self.drawing_apps.iter().any(|a| matches_window(a, class, title))
    }
}
fn matches_window(pattern: &str, class: &str, title: &str) -> bool {
    let (p, class, title) = (pattern.trim().to_lowercase(), class.to_lowercase(), title.to_lowercase());
    if let Some(text) = p.strip_prefix("title:") { return !text.trim().is_empty() && title.contains(text.trim()); }
    match p.strip_suffix('*') { Some(start) => !start.is_empty() && class.starts_with(start), None => !p.is_empty() && class == p }
}
/// Part of the tablet to use, in millimetres from its top left corner.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Area { pub x: f64, pub y: f64, pub width: f64, pub height: f64, /** Degrees clockwise the tablet is turned. */ pub rotation: u16 }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Screen {
    /// `desktop` leaves it to the desktop's own settings. On Hyprland it can
    /// also be `focused`, `all`, or a monitor name.
    pub output: String,
    /// Show a short message when a button switches the dial, the pen or what the tablet covers.
    pub notices: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Device {
    /// Also drive tablets with the same USB ID but a different firmware layout.
    pub allow_unknown_firmware: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            buttons: ["ctrl+z", "ctrl+shift+z", "b", "e", "space", "ctrl", "shift", "ctrl+s"].map(String::from),
            hold: BTreeMap::new(), dial: Dial::default(), pen: PenConfig::default(), pressure: Pressure::default(), touch: Touch::default(),
            area: Area::default(), screen: Screen::default(), device: Device::default(), apps: vec![],
        }
    }
}
impl Default for Dial {
    fn default() -> Self { 
        Dial { press: "dial:switch".into(), clockwise: "ctrl+equal".into(), counterclockwise: "ctrl+minus".into(), second_clockwise: "scroll:down".into(), second_counterclockwise: "scroll:up".into(), scroll_steps: 1 }
    }
}
impl Default for PenConfig {
    fn default() -> Self { PenConfig { near_tip: "mouse:middle".into(), far: "mouse:right".into(), smoothing: 0.0 } }
}
impl Default for Pressure {
    fn default() -> Self { Pressure { auto: true, lightest: 0, hardest: crate::protocol::MAX_PRESSURE, curve: curve::straight(), softness: None } }
}
impl Default for Touch {
    fn default() -> Self {
        let apps = ["krita", "org.kde.krita", "gimp*", "org.gimp.*", "inkscape", "org.inkscape.*", "xournalpp", "com.github.xournalpp.*", "com.github.flxzt.rnote",
            "blender*", "org.blender.*", "mypaint", "org.mypaint.*", "drawpile", "net.drawpile.*", "openboard", "org.kde.kolourpaint", "pinta", "com.github.pintaproject.*",
            "opentoonz", "aseprite", "io.github.shuvam_banerji_seal.t5050tablet", "title:excalidraw", "title:tldraw", "title:photopea"];
        Touch { mode: TouchMode::Auto, drawing_apps: apps.map(String::from).to_vec(), hold_ms: 600 }
    }
}
impl Default for Area {
    fn default() -> Self { Area { x: 0.0, y: 0.0, width: WIDTH_MM, height: HEIGHT_MM, rotation: 0 } }
}
impl Default for Screen {
    fn default() -> Self { Screen { output: "desktop".into(), notices: true } }
}

impl Config {
    pub fn text(&self, c: Control) -> &str {
        match c {
            Control::Button(i) => &self.buttons[usize::from(i)],
            Control::DialPress => &self.dial.press,
            Control::DialClockwise => &self.dial.clockwise,
            Control::DialCounter => &self.dial.counterclockwise,
            Control::Dial2Clockwise => &self.dial.second_clockwise,
            Control::Dial2Counter => &self.dial.second_counterclockwise,
            Control::PenNearTip => &self.pen.near_tip,
            Control::PenFar => &self.pen.far,
        }
    }
    pub fn set(&mut self, c: Control, action: &Action) {
        let slot = match c {
            Control::Button(i) => &mut self.buttons[usize::from(i)],
            Control::DialPress => &mut self.dial.press,
            Control::DialClockwise => &mut self.dial.clockwise,
            Control::DialCounter => &mut self.dial.counterclockwise,
            Control::Dial2Clockwise => &mut self.dial.second_clockwise,
            Control::Dial2Counter => &mut self.dial.second_counterclockwise,
            Control::PenNearTip => &mut self.pen.near_tip,
            Control::PenFar => &mut self.pen.far,
        };
        *slot = action.to_string();
    }
    /// The action for a control. Text that can't be read counts as nothing.
    pub fn action(&self, c: Control) -> Action { Action::parse(self.text(c)).unwrap_or_default() }

    /// The app shortcuts that apply to a window, if any.
    pub fn app_for(&self, class: &str, title: &str) -> Option<usize> { self.apps.iter().position(|a| matches_window(&a.app, class, title)) }
    /// The action for a control in one app, and whether the app has its own.
    pub fn action_in(&self, app: Option<usize>, c: Control) -> (Action, bool) {
        match app.and_then(|i| self.apps.get(i)?.shortcuts.get(c.key())) {
            Some(text) => (Action::parse(text).unwrap_or_default(), true),
            None => (self.action(c), false),
        }
    }

    /// How much the hand is steadied in one app.
    pub fn smoothing_in(&self, app: Option<usize>) -> f64 { app.and_then(|i| self.apps.get(i)?.smoothing).unwrap_or(self.pen.smoothing) }
    /// What holding a control down does in one app, and whether the app has its own.
    pub fn hold_in(&self, app: Option<usize>, c: Control) -> (Action, bool) {
        if !c.can_hold() { return (Action::Nothing, false); }
        let own = app.and_then(|i| self.apps.get(i)?.shortcuts.get(&format!("hold_{}", c.key())));
        let text = own.or_else(|| self.hold.get(c.key())).map_or("", String::as_str);
        (Action::parse(text).unwrap_or_default(), own.is_some())
    }

    /// Reads the file. A missing file gives the defaults.
    pub fn load(path: &Path) -> Result<Config, String> {
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Config::default()),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let mut c: Config = toml::from_str(&text).map_err(|e| format!("{}: {}", path.display(), e.message()))?;
        c.sanitise();
        for control in Control::ALL { Action::parse(c.text(control)).map_err(|e| format!("{}: {e}", control.title()))?; }
        for (key, text) in &c.hold {
            if !Control::ALL.iter().any(|c| c.can_hold() && c.key() == key) { return Err(format!("hold: there is no button called “{key}”")); }
            Action::parse(text).map_err(|e| format!("hold, {key}: {e}"))?;
        }
        for a in &c.apps { for (key, text) in &a.shortcuts {
            if !Control::ALL.iter().any(|c| c.key() == key || c.can_hold() && key.strip_prefix("hold_") == Some(c.key())) { return Err(format!("{}: there is no control called “{key}”", a.app)); }
            Action::parse(text).map_err(|e| format!("{}, {key}: {e}", a.app))?;
        } }
        if !is_monitor_name(&c.screen.output) {
            return Err(format!("screen output: “{}” is not a monitor name", c.screen.output));
        }
        Ok(c)
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() { fs::create_dir_all(dir)?; }
        let tmp = path.with_extension("toml.new");
        fs::write(&tmp, toml::to_string_pretty(self).map_err(io::Error::other)?)?;
        fs::rename(tmp, path)
    }
    /// Pulls hand-edited numbers back into their valid ranges.
    pub fn sanitise(&mut self) {
        let fix = |v: &mut f64, lo: f64, hi: f64, fallback: f64| *v = if v.is_finite() { v.clamp(lo, hi) } else { fallback };
        let a = &mut self.area;
        fix(&mut a.width, 10.0, WIDTH_MM, WIDTH_MM);
        fix(&mut a.height, 10.0, HEIGHT_MM, HEIGHT_MM);
        fix(&mut a.x, 0.0, WIDTH_MM - a.width, 0.0);
        fix(&mut a.y, 0.0, HEIGHT_MM - a.height, 0.0);
        if !matches!(a.rotation, 0 | 90 | 180 | 270) { a.rotation = 0; }
        fix(&mut self.pen.smoothing, 0.0, 1.0, 0.0);
        for a in &mut self.apps { if let Some(s) = &mut a.smoothing { fix(s, 0.0, 1.0, 0.0); } }
        self.dial.scroll_steps = self.dial.scroll_steps.clamp(1, 20);
        if self.touch.hold_ms != 0 { self.touch.hold_ms = self.touch.hold_ms.clamp(200, 3000); }
        let p = &mut self.pressure;
        if let Some(s) = p.softness.take().filter(|s| s.is_finite() && *s != 0.0) && p.curve == curve::straight() { p.curve = curve::from_softness(s); }
        curve::tidy(&mut p.curve);
        p.lightest = p.lightest.clamp(0, 4000);
        p.hardest = p.hardest.clamp(p.lightest + 50, crate::protocol::MAX_PRESSURE);
    }
}

/// Whether the text is safe to hand to Hyprland as a monitor name.
pub fn is_monitor_name(s: &str) -> bool { s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c)) }
