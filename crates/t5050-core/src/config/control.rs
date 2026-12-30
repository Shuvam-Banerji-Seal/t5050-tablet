//! Everything on the tablet and the pen that can be given something to do.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Control {
    Button(u8), DialPress, DialClockwise, DialCounter,
    /// The dial after switching it with `dial:switch`.
    Dial2Clockwise, Dial2Counter,
    PenNearTip, PenFar,
}

impl Control {
    pub const PAD: [Control; 11] = [
        Control::Button(0), Control::Button(1), Control::Button(2), Control::Button(3),
        Control::DialCounter, Control::DialPress, Control::DialClockwise,
        Control::Button(4), Control::Button(5), Control::Button(6), Control::Button(7),
    ];
    pub const ALL: [Control; 15] = [
        Control::Button(0), Control::Button(1), Control::Button(2), Control::Button(3), Control::Button(4), Control::Button(5), Control::Button(6), Control::Button(7),
        Control::DialPress, Control::DialClockwise, Control::DialCounter, Control::Dial2Clockwise, Control::Dial2Counter, Control::PenNearTip, Control::PenFar,
    ];
    /// Whether holding it down can do something other than pressing it.
    pub fn can_hold(self) -> bool { matches!(self, Control::Button(_) | Control::DialPress) }
    /// The name used in the config file for shortcuts of one app, and for `hold`.
    pub fn key(self) -> &'static str {
        match self {
            Control::Button(i) => ["button1", "button2", "button3", "button4", "button5", "button6", "button7", "button8"][usize::from(i)],
            Control::DialPress => "dial_press", Control::DialClockwise => "dial_clockwise", Control::DialCounter => "dial_counterclockwise",
            Control::Dial2Clockwise => "dial2_clockwise", Control::Dial2Counter => "dial2_counterclockwise",
            Control::PenNearTip => "pen_near_tip", Control::PenFar => "pen_far",
        }
    }
    pub fn title(self) -> String {
        match self {
            Control::Button(i) => format!("Button {}", i + 1),
            Control::DialPress => "Dial, pressed".into(),
            Control::DialClockwise => "Dial, turned clockwise".into(),
            Control::DialCounter => "Dial, turned counter-clockwise".into(),
            Control::Dial2Clockwise => "Switched dial, turned clockwise".into(),
            Control::Dial2Counter => "Switched dial, turned counter-clockwise".into(),
            Control::PenNearTip => "Pen button nearest the tip".into(),
            Control::PenFar => "Pen button further up".into(),
        }
    }
}
