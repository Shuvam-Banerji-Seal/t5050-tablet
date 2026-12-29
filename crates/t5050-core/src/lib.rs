//! What the driver and the settings app share: the tablet's report format, the
//! settings, and the logic that turns reports into input events.
pub mod action;
pub mod config;
pub mod curve;
pub mod engine;
pub mod ipc;
pub mod protocol;

pub const PEN_NAME: &str = "T5050 Pen";
pub const FINGER_NAME: &str = "T5050 Finger";
pub const UDEV_RULES: &str = include_str!("../../../data/70-t5050-tablet.rules");
