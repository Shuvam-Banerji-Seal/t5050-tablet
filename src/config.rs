//! Settings, stored in `~/.config/t5050/config.toml`.
use crate::action::Action;
use serde::{Deserialize, Serialize};
use std::{env, fs, io, path::{Path, PathBuf}};
use crate::protocol::{HEIGHT_MM, WIDTH_MM};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Control { Button(u8), DialPress, DialClockwise, DialCounter, PenNearTip, PenFar }

impl Control {
    pub const PAD: [Control; 11] = [
        Control::Button(0), Control::Button(1), Control::Button(2), Control::Button(3),
        Control::DialCounter, Control::DialPress, Control::DialClockwise,
        Control::Button(4), Control::Button(5), Control::Button(6), Control::Button(7),
    ];
    pub fn title(self) -> String {
        match self {
            Control::Button(i) => format!("Button {}", i + 1),
            Control::DialPress => "Dial, pressed".into(),
            Control::DialClockwise => "Dial, turned clockwise".into(),
            Control::DialCounter => "Dial, turned counter-clockwise".into(),
            Control::PenNearTip => "Pen button nearest the tip".into(),
            Control::PenFar => "Pen button further up".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Top to bottom.
    pub buttons: [String; 8],
    pub dial: Dial,
    pub pen: PenConfig,
    pub pressure: Pressure,
    pub area: Area,
    pub screen: Screen,
    pub device: Device,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dial { pub press: String, pub clockwise: String, pub counterclockwise: String }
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
    /// -1 is firm, 0 is linear, 1 is soft.
    pub softness: f64,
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
            dial: Dial::default(), pen: PenConfig::default(), pressure: Pressure::default(),
            area: Area::default(), screen: Screen::default(), device: Device::default(),
        }
    }
}
impl Default for Dial {
    fn default() -> Self { Dial { press: "ctrl+0".into(), clockwise: "ctrl+equal".into(), counterclockwise: "ctrl+minus".into() } }
}
impl Default for PenConfig {
    fn default() -> Self { PenConfig { near_tip: "mouse:middle".into(), far: "mouse:right".into(), smoothing: 0.0 } }
}
impl Default for Pressure {
    fn default() -> Self { Pressure { auto: true, lightest: 0, hardest: crate::protocol::MAX_PRESSURE, softness: 0.0 } }
}
impl Default for Area {
    fn default() -> Self { Area { x: 0.0, y: 0.0, width: WIDTH_MM, height: HEIGHT_MM, rotation: 0 } }
}
impl Default for Screen {
    fn default() -> Self { Screen { output: "desktop".into() } }
}

impl Config {
    pub fn text(&self, c: Control) -> &str {
        match c {
            Control::Button(i) => &self.buttons[usize::from(i)],
            Control::DialPress => &self.dial.press,
            Control::DialClockwise => &self.dial.clockwise,
            Control::DialCounter => &self.dial.counterclockwise,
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
            Control::PenNearTip => &mut self.pen.near_tip,
            Control::PenFar => &mut self.pen.far,
        };
        *slot = action.to_string();
    }
    /// The action for a control. Text that can't be read counts as nothing.
    pub fn action(&self, c: Control) -> Action { Action::parse(self.text(c)).unwrap_or_default() }

    /// Reads the file. A missing file gives the defaults.
    pub fn load(path: &Path) -> Result<Config, String> {
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Config::default()),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let mut c: Config = toml::from_str(&text).map_err(|e| format!("{}: {}", path.display(), e.message()))?;
        c.sanitise();
        for control in Control::PAD.into_iter().chain([Control::PenNearTip, Control::PenFar]) {
            Action::parse(c.text(control)).map_err(|e| format!("{}: {e}", control.title()))?;
        }
        if !c.screen.output.chars().all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c)) {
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
        fix(&mut self.pressure.softness, -1.0, 1.0, 0.0);
        let p = &mut self.pressure;
        p.lightest = p.lightest.clamp(0, 4000);
        p.hardest = p.hardest.clamp(p.lightest + 50, crate::protocol::MAX_PRESSURE);
    }
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(fallback))
}
pub fn config_path() -> PathBuf { xdg("XDG_CONFIG_HOME", ".config").join("t5050/config.toml") }
pub fn peak_path() -> PathBuf { xdg("XDG_STATE_HOME", ".local/state").join("t5050/hardest-press") }
pub fn socket_path() -> PathBuf {
    env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(env::temp_dir).join("t5050.sock")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tmp(name: &str) -> PathBuf { env::temp_dir().join(format!("t5050-test-{}-{name}.toml", std::process::id())) }

    #[test]
    fn saves_and_loads() {
        let p = tmp("round");
        let mut c = Config::default();
        c.set(Control::Button(7), &Action::parse("super+alt+t").unwrap());
        c.area.rotation = 180;
        c.save(&p).unwrap();
        assert_eq!(Config::load(&p).unwrap(), c);
        fs::remove_file(p).unwrap();
    }
    #[test]
    fn missing_file_and_partial_file() {
        assert_eq!(Config::load(&tmp("none")).unwrap(), Config::default());
        let p = tmp("partial");
        fs::write(&p, "[pen]\nnear_tip = \"eraser\"\n").unwrap();
        let c = Config::load(&p).unwrap();
        assert_eq!((c.action(Control::PenNearTip), c.action(Control::PenFar)), (Action::Eraser, Config::default().action(Control::PenFar)));
        fs::remove_file(p).unwrap();
    }
    #[test]
    fn bad_input_is_reported_or_clamped() {
        let p = tmp("bad");
        fs::write(&p, "[dial]\npress = \"ctrl+wat\"\n").unwrap();
        assert!(Config::load(&p).unwrap_err().contains("wat"));
        fs::write(&p, "[screen]\noutput = \"DP-1\\\" })\"\n").unwrap();
        assert!(Config::load(&p).unwrap_err().contains("monitor"));
        fs::write(&p, "[area]\nwidth = 9000\nx = 50\nrotation = 45\n[pressure]\nlightest = -5\nhardest = 0\nsoftness = nan\n").unwrap();
        let c = Config::load(&p).unwrap();
        assert_eq!((c.area.width, c.area.x, c.area.rotation), (WIDTH_MM, 0.0, 0));
        assert_eq!((c.pressure.lightest, c.pressure.hardest, c.pressure.softness), (0, 50, 0.0));
        fs::remove_file(p).unwrap();
    }
}
