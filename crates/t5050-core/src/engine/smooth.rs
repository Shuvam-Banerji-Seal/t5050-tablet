//! Steadying a shaky hand.
use crate::protocol::{MAX_X, WIDTH_MM};
use std::time::Instant;

/// Steadies the pen: strong when it moves slowly, weak when it moves fast, so
/// that quick strokes don't trail behind. This is the "one euro" filter.
pub(super) struct Smooth { at: (f64, f64), speed: f64, time: Instant }
impl Smooth {
    pub fn new(at: (f64, f64), time: Instant) -> Self { Smooth { at, speed: 0.0, time } }
    pub fn step(&mut self, to: (f64, f64), strength: f64, now: Instant) -> (f64, f64) {
        let dt = now.saturating_duration_since(self.time).as_secs_f64().clamp(0.001, 0.05);
        self.time = now;
        if strength > 0.0 {
            let share = |cutoff: f64| 1.0 / (1.0 + 1.0 / (std::f64::consts::TAU * cutoff * dt));
            let moved = (to.0 - self.at.0).hypot(to.1 - self.at.1) / f64::from(MAX_X) * WIDTH_MM;
            self.speed += (moved / dt - self.speed) * share(5.0);
            let k = share(25.0 * 0.03f64.powf(strength) + 0.07 * self.speed);
            self.at = (self.at.0 + (to.0 - self.at.0) * k, self.at.1 + (to.1 - self.at.1) * k);
        } else {
            self.at = to;
        }
        self.at
    }
}
