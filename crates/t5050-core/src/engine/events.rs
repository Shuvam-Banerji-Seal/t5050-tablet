//! Linux input events, and where the engine sends them.

pub const EV_KEY: u16 = 1;
pub const EV_REL: u16 = 2;
pub const EV_ABS: u16 = 3;
pub const ABS_X: u16 = 0;
pub const ABS_Y: u16 = 1;
pub const ABS_PRESSURE: u16 = 24;
pub const ABS_MT_SLOT: u16 = 47;
pub const ABS_MT_X: u16 = 53;
pub const ABS_MT_Y: u16 = 54;
pub const ABS_MT_ID: u16 = 57;
pub const REL_X: u16 = 0;
pub const REL_Y: u16 = 1;
pub const REL_HWHEEL: u16 = 6;
pub const REL_WHEEL: u16 = 8;
pub const REL_WHEEL_HI_RES: u16 = 11;
pub const REL_HWHEEL_HI_RES: u16 = 12;
pub const BTN_LEFT: u16 = 272;
pub const BTN_TOOL_PEN: u16 = 320;
pub const BTN_TOOL_RUBBER: u16 = 321;
pub const BTN_TOUCH: u16 = 330;
pub const BTN_STYLUS: u16 = 331;
pub const BTN_STYLUS2: u16 = 332;

pub type Event = (u16, u16, i32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Device {
    Pen,
    Keyboard,
    Mouse,
    /// A mouse that jumps to a position. Its range covers the whole desktop.
    Pointer,
    /// A touchscreen. Its range covers the focused monitor.
    Finger,
}
/// The range of the pointer and the finger, on both axes.
pub const FINE: i32 = 32767;

pub trait Output {
    /// Sends events that belong together, as one frame.
    fn emit(&mut self, device: Device, events: &[Event]);
    fn run(&mut self, command: &str);
    fn next_monitor(&mut self);
    fn switch_cover(&mut self);
    fn switch_pen(&mut self);
}
