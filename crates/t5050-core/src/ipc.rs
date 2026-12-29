//! Messages between the driver and the settings app: one JSON object per line
//! over a Unix socket in the user's runtime directory.
use crate::protocol::{Pad, Pen};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    NotPluggedIn,
    /// The tablet is there but udev hasn't given this user access to it.
    NoAccess,
    /// Same USB ID, different report layout.
    UnknownFirmware,
    Other,
}

/// How much of the desktop the pen reaches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cover {
    /// What the settings say.
    #[default]
    Usual,
    Window,
    Everything,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    pub version: String,
    pub problem: Option<Problem>,
    /// Technical detail for `problem`.
    pub detail: String,
    /// Why the config file was rejected, if it was.
    pub config_error: Option<String>,
    pub pen: Pen,
    /// Pressure after the curve, as apps receive it (0 to 8191).
    pub pressure_out: i32,
    pub pad: Pad,
    /// Clockwise steps minus counter-clockwise ones since the driver started.
    pub dial_total: i64,
    /// Whether the pen acts like a finger now, instead of drawing.
    pub finger: bool,
    pub cover: Cover,
    /// Whether the dial is on its second set of actions.
    pub second_dial: bool,
    /// Which entry of the config's `apps` applies now.
    pub app: Option<usize>,
    /// The press that counts as full pressure when it is learned, in raw units.
    pub hardest: i32,
    /// How many strokes that was learned from.
    pub strokes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    /// Re-read the config file.
    Reload,
    /// Forget what was learned about how hard this person presses.
    ForgetPresses,
    /// Report buttons but don't act on them, for as long as this client stays connected.
    Pause,
    Resume,
}
