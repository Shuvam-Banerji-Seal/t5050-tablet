//! How hard the pen is pressed, and what apps are told.
use crate::{config::Pressure, curve, protocol::MAX_PRESSURE};

/// Without any history, a press this hard counts as full pressure.
pub const HARDEST_START: i32 = 800;
const REMEMBER: usize = 40;

/// Learns how hard this person presses from their recent strokes. It goes by the
/// middle one, so hard presses now and then don't make every other stroke faint.
pub struct Presses {
    pub(super) strokes: Vec<i32>,
    pub(super) hardest: i32,
    /// How many strokes were learned from since the start.
    pub(super) lessons: u32,
    recent: [i32; 3],
    now: i32,
    length: u32,
}
impl Presses {
    pub fn new(mut strokes: Vec<i32>) -> Self {
        strokes.retain(|p| (1..=MAX_PRESSURE).contains(p));
        strokes.drain(..strokes.len().saturating_sub(REMEMBER));
        let mut p = Presses { strokes, hardest: 0, lessons: 0, recent: [0; 3], now: 0, length: 0 };
        p.hardest = p.usual();
        p
    }
    pub(super) fn see(&mut self, raw: i32) {
        self.recent = [self.recent[1], self.recent[2], raw];
        // A value must hold for three reports, which filters out electrical spikes.
        self.now = self.now.max(*self.recent.iter().min().unwrap_or(&0));
        self.length += 1;
    }
    /// The tip lifted. Dots and accidental touches teach nothing.
    pub(super) fn finish(&mut self) {
        if self.length >= 12 && self.now > 40 {
            self.strokes.push(self.now);
            if self.strokes.len() > REMEMBER { self.strokes.remove(0); }
            self.hardest = self.usual();
            self.lessons += 1;
        }
        (self.recent, self.now, self.length) = ([0; 3], 0, 0);
    }
    fn usual(&self) -> i32 {
        // Until there are enough strokes, some that match the starting point fill in.
        let mut all = self.strokes.clone();
        all.resize(all.len().max(8), HARDEST_START / 2);
        all.sort_unstable();
        // A usual stroke peaks at half pressure, which leaves room to press harder.
        // The limit keeps full pressure within reach of an ordinary hand.
        (all[all.len() / 2] * 2).clamp(400, 3500)
    }
}

/// Raw pressure to output pressure. Zero means not touching.
pub fn apply_curve(p: &Pressure, learned: i32, raw: i32) -> i32 {
    let hardest = if p.auto { learned.max(p.lightest + 50) } else { p.hardest };
    if raw <= p.lightest { return 0; }
    let t = (f64::from(raw - p.lightest) / f64::from(hardest - p.lightest)).min(1.0);
    ((curve::value(&p.curve, t) * f64::from(MAX_PRESSURE)).round() as i32).max(1)
}

/// Input libraries ignore a pen until it is pressed to 5% of the scale. From
/// then on it counts as touching down to 1%, and 1% is what apps see as nothing.
pub(super) const WAKE: i32 = MAX_PRESSURE / 20 + 2;
const NOTHING: i32 = MAX_PRESSURE / 100 + 1;

/// The value for the virtual pen that apps receive as `pressure`.
pub(super) fn on_device(pressure: i32) -> i32 {
    if pressure <= 0 { return 0; }
    NOTHING + 1 + (i64::from(pressure) * i64::from(MAX_PRESSURE - NOTHING - 1) / i64::from(MAX_PRESSURE)) as i32
}
