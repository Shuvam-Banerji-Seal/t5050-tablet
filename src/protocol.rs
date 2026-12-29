//! The tablet's raw USB reports.
//!
//! ```text
//! Report 1, pen:      01 flags Xlo Xhi Ylo Yhi Plo Phi tiltX tiltY
//!   flags: 01 tip   02 far button   10 in range   20 near-tip button
//! Report 4, controls: 04 ccw cw dial-press buttons 00 00 00
//! ```
//!
//! Three firmware quirks are handled here. The near-tip button is declared as
//! padding, so the kernel drops it. The controls use a vendor page, so the
//! kernel drops those as well. And the far button reports a touch at full
//! pressure even while the pen is in the air.
use serde::{Deserialize, Serialize};

pub const VENDOR: u16 = 0x0ed1;
pub const PRODUCT: u16 = 0x7821;
pub const MAX_X: i32 = 17920;
pub const MAX_Y: i32 = 10240;
pub const MAX_PRESSURE: i32 = 8191;
pub const WIDTH_MM: f64 = 254.0;
pub const HEIGHT_MM: f64 = 152.4;
/// HID report descriptor of the firmware this was written against. Other
/// tablets, including pen displays, share the USB ID but not this layout.
pub const DESCRIPTOR: &[u8] = include_bytes!("../data/t5050.rdesc");

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pen {
    pub near: bool,
    pub tip: bool,
    pub near_tip_button: bool,
    pub far_button: bool,
    pub x: i32,
    pub y: i32,
    pub pressure: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pad {
    /// Bit 0 is the top button.
    pub buttons: u8,
    pub dial_pressed: bool,
    /// 1 for a clockwise step, -1 for a counter-clockwise one.
    pub dial: i8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Report {
    Pen(Pen),
    Pad(Pad),
}

#[derive(Default)]
pub struct Decoder {
    last: Pen,
}

impl Decoder {
    pub fn decode(&mut self, r: &[u8]) -> Option<Report> {
        match r {
            [1, flags, xl, xh, yl, yh, pl, ph, ..] => {
                let near = flags & 0x10 != 0;
                if !near {
                    self.last = Pen { x: self.last.x, y: self.last.y, ..Pen::default() };
                    return Some(Report::Pen(self.last));
                }
                let mut pen = Pen {
                    near,
                    tip: flags & 0x01 != 0,
                    near_tip_button: flags & 0x20 != 0,
                    far_button: flags & 0x02 != 0,
                    x: i32::from(u16::from_le_bytes([*xl, *xh])).min(MAX_X),
                    y: i32::from(u16::from_le_bytes([*yl, *yh])).min(MAX_Y),
                    pressure: i32::from(u16::from_le_bytes([*pl, *ph])).min(MAX_PRESSURE),
                };
                if pen.far_button && pen.pressure == MAX_PRESSURE {
                    // Not a real touch: keep whatever the tip was doing before.
                    pen.tip = self.last.tip;
                    pen.pressure = self.last.pressure;
                }
                if !pen.tip {
                    pen.pressure = 0;
                }
                self.last = pen;
                Some(Report::Pen(pen))
            }
            [4, ccw, cw, press, buttons, ..] => Some(Report::Pad(Pad {
                buttons: *buttons,
                dial_pressed: press & 1 != 0,
                dial: if *cw != 0 { 1 } else if *ccw != 0 { -1 } else { 0 },
            })),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split(' ').map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }
    fn pen(d: &mut Decoder, s: &str) -> Pen {
        match d.decode(&hex(s)) { Some(Report::Pen(p)) => p, other => panic!("{other:?}") }
    }
    fn pad(s: &str) -> Pad {
        match Decoder::default().decode(&hex(s)) { Some(Report::Pad(p)) => p, other => panic!("{other:?}") }
    }

    // The byte strings below were recorded from a real T5050.
    #[test]
    fn hovering_pen() {
        let p = pen(&mut Decoder::default(), "01 10 1d 18 68 11 00 00 00 00");
        assert_eq!(p, Pen { near: true, x: 0x181d, y: 0x1168, ..Pen::default() });
    }
    #[test]
    fn far_button_in_the_air_is_not_a_touch() {
        let mut d = Decoder::default();
        pen(&mut d, "01 10 b4 07 77 13 00 00 00 00");
        let p = pen(&mut d, "01 13 b4 07 77 13 ff 1f 00 00");
        assert!(p.far_button && !p.tip);
        assert_eq!(p.pressure, 0);
    }
    #[test]
    fn far_button_during_a_stroke_keeps_the_pressure() {
        let mut d = Decoder::default();
        pen(&mut d, "01 11 b4 07 77 13 00 02 00 00");
        let p = pen(&mut d, "01 13 b4 07 77 13 ff 1f 00 00");
        assert!(p.far_button && p.tip);
        assert_eq!(p.pressure, 0x200);
    }
    #[test]
    fn full_pressure_without_the_button_is_real() {
        assert_eq!(pen(&mut Decoder::default(), "01 11 b4 07 77 13 ff 1f 00 00").pressure, MAX_PRESSURE);
    }
    #[test]
    fn near_tip_button() {
        assert!(pen(&mut Decoder::default(), "01 30 40 07 d3 13 00 00 00 00").near_tip_button);
    }
    #[test]
    fn leaving_range_clears_everything() {
        let mut d = Decoder::default();
        pen(&mut d, "01 31 40 07 d3 13 00 02 00 00");
        assert_eq!(pen(&mut d, "01 00 39 07 f2 13 00 00 00 00"), Pen { x: 0x740, y: 0x13d3, ..Pen::default() });
    }
    #[test]
    fn controls() {
        for i in 0..8 {
            assert_eq!(pad(&format!("04 00 00 00 {:02x} 00 00 00", 1 << i)).buttons, 1 << i);
        }
        assert_eq!(pad("04 00 01 00 00 00 00 00").dial, 1);
        assert_eq!(pad("04 10 00 00 00 00 00 00").dial, -1);
        assert!(pad("04 00 00 01 00 00 00 00").dial_pressed);
    }
    #[test]
    fn junk_is_ignored() {
        for r in ["01 10", "04 00", "09 00 00 00 00 00 00 00 00 00"] {
            assert_eq!(Decoder::default().decode(&hex(r)), None);
        }
        assert_eq!(Decoder::default().decode(&[]), None);
    }
}
