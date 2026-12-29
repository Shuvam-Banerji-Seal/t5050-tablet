//! Shared code for the T5050 driver (`t5050d`) and its settings app.
pub mod action;
pub mod config;
pub mod engine;
pub mod ipc;
pub mod protocol;
pub mod uinput;

pub const PEN_NAME: &str = "T5050 Pen";
pub const UDEV_RULES: &str = include_str!("../data/70-t5050-tablet.rules");
