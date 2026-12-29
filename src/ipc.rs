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
    /// Hardest genuine press seen so far, in raw units.
    pub peak: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    /// Re-read the config file.
    Reload,
    /// Forget the learned hardest press.
    ForgetPeak,
    /// Report buttons but don't act on them, for as long as this client stays connected.
    Pause,
    Resume,
}
