//! Steadying a shaky hand.
use crate::protocol::{MAX_X, WIDTH_MM};
use std::{collections::VecDeque, f64::consts::PI, time::Instant};

/// How far back the line looks at full strength: in time, and along the line.
/// It trails the pen by half of whichever is shorter.
const SECONDS: f64 = 0.28;
const MILLIMETRES: f64 = 5.5;

/// A place on the virtual pen's range, with the pressure there.
pub(super) type Point = [f64; 3];
struct Sample { time: Instant, at: Point, /** Length of the steady line when this came in. */ drawn: f64 }

/// Draws the weighted middle of where the pen has just been.
///
/// A tremor swings to both sides several times in that stretch, so it cancels
/// out. The shape of the line survives, because every point is delayed by the
/// same amount instead of being pulled towards the next one. Looking back by
/// distance as well as time keeps quick strokes and small letters intact.
pub(super) struct Smooth { past: VecDeque<Sample>, out: Point, drawn: f64, strength: f64 }

fn mm(a: &Point, b: &Point) -> f64 { (a[0] - b[0]).hypot(a[1] - b[1]) / f64::from(MAX_X) * WIDTH_MM }

impl Smooth {
    pub fn new(at: Point, strength: f64) -> Self { Smooth { past: VecDeque::new(), out: at, drawn: 0.0, strength } }

    pub fn step(&mut self, to: Point, now: Instant) -> Point {
        if self.strength <= 0.0 { self.out = to; return to; }
        self.past.push_front(Sample { time: now, at: to, drawn: self.drawn });
        let reach = self.reach(now);
        self.past.truncate(self.past.iter().take_while(|s| (now - s.time).as_secs_f64() <= SECONDS).count().max(1));
        let next = self.middle(now, reach);
        self.drawn += mm(&next, &self.out);
        self.out = next;
        next
    }
    /// If the pen has stopped, brings the line closer to it. None once it is there.
    pub fn rest(&mut self, now: Instant) -> Option<Point> {
        let last = self.past.front().filter(|s| self.strength > 0.0 && (now - s.time).as_secs_f64() >= 0.007)?.at;
        if !self.is_behind() { return None; }
        Some(self.step(last, now))
    }
    pub fn is_behind(&self) -> bool { self.past.front().is_some_and(|s| mm(&s.at, &self.out) > 0.03) }
    /// The rest of the line, for when the pen lifts, so that it ends where the pen did.
    pub fn finish(&self) -> Vec<Point> {
        let Some(last) = self.past.front().filter(|_| self.strength > 0.0) else { return vec![] };
        let (now, reach) = (last.time, self.reach(last.time));
        let steps = (mm(&self.out, &last.at) / 0.3).ceil().clamp(1.0, 10.0) as u32;
        (1..=steps).map(|i| if i == steps { last.at } else { self.middle(now, reach * (1.0 - f64::from(i) / f64::from(steps))) }).collect()
    }

    /// How many seconds to look back.
    fn reach(&self, now: Instant) -> f64 {
        // A tremor needs a certain time to cancel out, so the middle of the scale already gets most of it.
        let share = self.strength.powf(0.6);
        let (time, length) = (SECONDS * share, MILLIMETRES * share);
        let Some(newest) = self.past.front() else { return time };
        // Measured along the steady line, because a trembling pen covers a lot of
        // ground without getting anywhere, or straight, for sudden starts.
        self.past.iter().find(|s| (self.drawn - s.drawn).max(mm(&newest.at, &s.at)) > length)
            .map_or(time, |s| (now - s.time).as_secs_f64().min(time))
    }
    fn middle(&self, now: Instant, reach: f64) -> Point {
        let (mut sum, mut total) = ([0.0; 3], 0.0);
        for (i, s) in self.past.iter().enumerate() {
            let age = (now - s.time).as_secs_f64();
            if age >= reach { break; }
            // Each sample counts for the time it stands for, with a smooth start and end.
            let span = self.past.get(i + 1).map_or(0.006, |next| (s.time - next.time).as_secs_f64().clamp(0.0005, 0.05));
            let weight = (PI * (age + 0.003).min(reach) / reach.max(0.006)).sin().max(0.0).powi(2) * span;
            for (a, b) in sum.iter_mut().zip(s.at) { *a += b * weight; }
            total += weight;
        }
        if total > 1e-9 { sum.map(|v| v / total) } else { self.past.front().map_or(self.out, |s| s.at) }
    }
}
