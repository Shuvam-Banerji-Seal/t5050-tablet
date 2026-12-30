//! What a button does, written in the config file as short text:
//! `ctrl+z`, `scroll:up`, `mouse:middle`, `eraser`, `monitor:next`,
//! `cover:switch`, `pen:switch`, `dial:switch`,
//! `pen:precise`, `pen:straight`, `run:krita`, or empty.
use std::fmt;

/// Key names and their Linux input codes. Letters, digits and F-keys are
/// handled in `key_code`.
const NAMED: &[(&str, u16)] = &[
    ("ctrl", 29), ("shift", 42), ("alt", 56), ("super", 125), ("altgr", 100),
    ("esc", 1), ("minus", 12), ("equal", 13), ("backspace", 14), ("tab", 15),
    ("leftbrace", 26), ("rightbrace", 27), ("enter", 28), ("semicolon", 39),
    ("apostrophe", 40), ("grave", 41), ("backslash", 43), ("comma", 51), ("dot", 52),
    ("slash", 53), ("space", 57), ("capslock", 58), ("print", 99), ("home", 102),
    ("up", 103), ("pageup", 104), ("left", 105), ("right", 106), ("end", 107),
    ("down", 108), ("pagedown", 109), ("insert", 110), ("delete", 111),
    ("mute", 113), ("volumedown", 114), ("volumeup", 115), ("playpause", 164),
    ("nextsong", 163), ("previoussong", 165), ("kpplus", 78), ("kpminus", 74),
];
const ROWS: &[(&str, u16)] = &[("1234567890", 2), ("qwertyuiop", 16), ("asdfghjkl", 30), ("zxcvbnm", 44)];

pub fn key_code(name: &str) -> Option<u16> {
    if let Some((_, c)) = NAMED.iter().find(|(n, _)| *n == name) {
        return Some(*c);
    }
    if name.len() == 1 {
        return ROWS.iter().find_map(|(row, first)| row.find(name).map(|i| first + i as u16));
    }
    match name.strip_prefix('f')?.parse::<u16>().ok()? {
        n @ 1..=10 => Some(58 + n),
        n @ 11..=12 => Some(76 + n),
        n @ 13..=24 => Some(170 + n),
        _ => None,
    }
}

pub fn key_name(code: u16) -> Option<String> {
    // Right-hand modifiers count as the left-hand ones when recording.
    let code = match code { 97 => 29, 54 => 42, 126 => 125, 96 => 28, c => c };
    if let Some((n, _)) = NAMED.iter().find(|(_, c)| *c == code) {
        return Some((*n).into());
    }
    ROWS.iter()
        .find_map(|(row, first)| row.chars().nth(usize::from(code.checked_sub(*first)?)).map(String::from))
        .or_else(|| (1..=24).map(|n| format!("f{n}")).find(|n| key_code(n) == Some(code)))
}

pub fn all_key_codes() -> Vec<u16> {
    (1..=255).filter(|c| key_name(*c).as_deref().and_then(key_code) == Some(*c)).collect()
}

pub const MODIFIERS: &[u16] = &[29, 42, 56, 125, 100];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction { Up, Down, Left, Right }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click { Left, Right, Middle, Back, Forward }

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Action {
    #[default]
    Nothing,
    Keys(Vec<u16>),
    Scroll(Direction),
    Mouse(Click),
    /// Turns the pen into an eraser while held. Only for pen buttons.
    Eraser,
    /// Moves the focus and the pen to the next monitor. Needs Hyprland.
    NextMonitor,
    /// Stretches the tablet over just the focused window, then over all monitors. Needs Hyprland.
    SwitchCover,
    /// Makes the pen draw where it would scroll, or the other way round, until pressed again.
    SwitchPen,
    /// Slows the pen down for detail while held.
    Precise,
    /// Keeps the line straight while held: across, up, or halfway between.
    Straight,
    /// Changes the dial between its two sets of actions, such as zooming and scrolling.
    SwitchDial,
    Run(String),
}

impl Action {
    pub fn parse(text: &str) -> Result<Action, String> {
        let text = text.trim();
        if let Some(cmd) = text.strip_prefix("run:") {
            let cmd = cmd.trim();
            return if cmd.is_empty() { Err("no command after run:".into()) } else { Ok(Action::Run(cmd.into())) };
        }
        let lower = text.to_lowercase();
        Ok(match lower.as_str() {
            "" => Action::Nothing,
            "eraser" => Action::Eraser,
            "monitor:next" => Action::NextMonitor,
            "cover:switch" => Action::SwitchCover,
            "pen:switch" => Action::SwitchPen,
            "dial:switch" => Action::SwitchDial,
            "pen:precise" => Action::Precise,
            "pen:straight" => Action::Straight,
            "scroll:up" => Action::Scroll(Direction::Up),
            "scroll:down" => Action::Scroll(Direction::Down),
            "scroll:left" => Action::Scroll(Direction::Left),
            "scroll:right" => Action::Scroll(Direction::Right),
            "mouse:left" => Action::Mouse(Click::Left),
            "mouse:right" => Action::Mouse(Click::Right),
            "mouse:middle" => Action::Mouse(Click::Middle),
            "mouse:back" => Action::Mouse(Click::Back),
            "mouse:forward" => Action::Mouse(Click::Forward),
            keys => {
                let mut codes = Vec::new();
                for part in keys.split('+').map(str::trim) {
                    let code = key_code(part).ok_or_else(|| format!("unknown key “{part}”"))?;
                    if !codes.contains(&code) { codes.push(code); }
                }
                Action::Keys(codes)
            }
        })
    }

    /// Text for people, such as `Ctrl+Z` or `Scroll up`.
    pub fn label(&self) -> String {
        match self {
            Action::Nothing => "Nothing".into(),
            Action::Eraser => "Eraser".into(),
            Action::NextMonitor => "Next monitor".into(),
            Action::SwitchCover => "Window or all".into(),
            Action::SwitchPen => "Draw or scroll".into(),
            Action::SwitchDial => "Switch dial".into(),
            Action::Precise => "Fine detail".into(),
            Action::Straight => "Straight line".into(),
            Action::Scroll(d) => format!("Scroll {}", format!("{d:?}").to_lowercase()),
            Action::Mouse(c) => format!("{c:?} click"),
            Action::Run(cmd) => cmd.clone(),
            Action::Keys(codes) => codes.iter().map(|c| pretty(&key_name(*c).unwrap_or_default())).collect::<Vec<_>>().join("+"),
        }
    }
}

fn pretty(name: &str) -> String {
    match name {
        "minus" => "−".into(), "equal" => "=".into(), "comma" => ",".into(), "dot" => ".".into(),
        "slash" => "/".into(), "backslash" => "\\".into(), "leftbrace" => "[".into(), "rightbrace" => "]".into(),
        "semicolon" => ";".into(), "apostrophe" => "'".into(), "grave" => "`".into(),
        "pageup" => "Page Up".into(), "pagedown" => "Page Down".into(),
        n => { let mut c = n.chars(); c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default() }
    }
}

impl fmt::Display for Action {
    /// The config-file form; `parse` reads it back.
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Action::Nothing => Ok(()),
            Action::Eraser => f.write_str("eraser"),
            Action::NextMonitor => f.write_str("monitor:next"),
            Action::SwitchCover => f.write_str("cover:switch"),
            Action::SwitchPen => f.write_str("pen:switch"),
            Action::SwitchDial => f.write_str("dial:switch"),
            Action::Precise => f.write_str("pen:precise"),
            Action::Straight => f.write_str("pen:straight"),
            Action::Scroll(d) => write!(f, "scroll:{}", format!("{d:?}").to_lowercase()),
            Action::Mouse(c) => write!(f, "mouse:{}", format!("{c:?}").to_lowercase()),
            Action::Run(cmd) => write!(f, "run:{cmd}"),
            Action::Keys(codes) => f.write_str(&codes.iter().filter_map(|c| key_name(*c)).collect::<Vec<_>>().join("+")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_codes() {
        // Values from linux/input-event-codes.h
        for (n, c) in [("a", 30), ("z", 44), ("m", 50), ("p", 25), ("1", 2), ("0", 11), ("f1", 59), ("f10", 68),
                       ("f11", 87), ("f12", 88), ("f13", 183), ("f24", 194), ("space", 57), ("super", 125)] {
            assert_eq!(key_code(n), Some(c), "{n}");
        }
        assert_eq!(key_code("f25"), None);
        assert_eq!(key_code("nope"), None);
    }
    #[test]
    fn every_key_survives_a_round_trip() {
        let codes = all_key_codes();
        assert!(codes.len() > 95, "{}", codes.len());
        for c in codes { assert_eq!(key_code(&key_name(c).unwrap()), Some(c)); }
    }
    #[test]
    fn actions_round_trip() {
        for s in ["", "ctrl+shift+z", "scroll:up", "scroll:left", "mouse:middle", "mouse:forward", "eraser", "monitor:next", "cover:switch", "pen:switch", "dial:switch", "pen:precise", "pen:straight", "run:notify-send Hi There"] {
            assert_eq!(Action::parse(s).unwrap().to_string(), s);
        }
        assert_eq!(Action::parse(" Ctrl + Z ").unwrap().label(), "Ctrl+Z");
        assert_eq!(Action::parse("ctrl+minus").unwrap().label(), "Ctrl+−");
        assert!(Action::parse("ctrl+").is_err() && Action::parse("bogus").is_err() && Action::parse("run:").is_err());
    }
}
