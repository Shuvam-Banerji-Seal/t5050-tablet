//! The pressure curve: a smooth line through a few points the user can move.
//!
//! Both axes run from 0 to 1. Across is how hard the pen is pressed, up is the
//! pressure that apps receive. The first and last points sit on the left and
//! right edges and only move up and down.
pub type Point = [f64; 2];
pub const MAX_POINTS: usize = 10;
/// Points keep at least this far apart sideways.
pub const GAP: f64 = 0.02;

pub const PRESETS: [(&str, &[Point]); 4] = [
    ("Straight", &[[0.0, 0.0], [1.0, 1.0]]),
    ("Soft", &[[0.0, 0.0], [0.3, 0.58], [1.0, 1.0]]),
    ("Firm", &[[0.0, 0.0], [0.62, 0.3], [1.0, 1.0]]),
    ("S-shaped", &[[0.0, 0.0], [0.25, 0.09], [0.75, 0.91], [1.0, 1.0]]),
];
pub fn straight() -> Vec<Point> { PRESETS[0].1.to_vec() }

/// The nearest thing to version 1.0's softness setting, which ran from -1 to 1.
pub fn from_softness(softness: f64) -> Vec<Point> {
    let power = 2f64.powf(-1.5 * softness.clamp(-1.0, 1.0));
    [0.0, 0.08, 0.25, 0.5, 0.75, 1.0f64].map(|x| [x, x.powf(power)]).to_vec()
}

/// Makes any list of points usable: in order, spaced out, and never going down.
pub fn tidy(points: &mut Vec<Point>) {
    points.retain(|p| p.iter().all(|v| v.is_finite()));
    points.iter_mut().flatten().for_each(|v| *v = v.clamp(0.0, 1.0));
    points.sort_by(|a, b| a[0].total_cmp(&b[0]));
    if points.len() < 2 { *points = straight(); return; }
    let last = points.len() - 1;
    (points[0][0], points[last][0]) = (0.0, 1.0);
    let mut kept: Vec<Point> = vec![points[0]];
    for p in &points[1..last] {
        if kept.len() < MAX_POINTS - 1 && p[0] - kept[kept.len() - 1][0] >= GAP - 1e-9 && 1.0 - p[0] >= GAP - 1e-9 { kept.push(*p); }
    }
    kept.push(points[last]);
    for i in 1..kept.len() { kept[i][1] = kept[i][1].max(kept[i - 1][1]); }
    *points = kept;
}

/// Moves a point as far as its neighbours allow.
pub fn move_point(points: &mut [Point], i: usize, to: Point) {
    let last = points.len() - 1;
    let x = if i == 0 { 0.0 } else if i == last { 1.0 } else {
        let (lo, hi) = (points[i - 1][0] + GAP, points[i + 1][0] - GAP);
        if lo > hi { points[i][0] } else { to[0].clamp(lo, hi) }
    };
    let lo = if i == 0 { 0.0 } else { points[i - 1][1] };
    let hi = if i == last { 1.0 } else { points[i + 1][1] };
    points[i] = [x, to[1].clamp(lo, hi)];
}

/// Adds a point and tells where it went, unless there is no room for it.
pub fn add_point(points: &mut Vec<Point>, at: Point) -> Option<usize> {
    if points.len() >= MAX_POINTS { return None; }
    let i = points.iter().position(|p| p[0] > at[0])?;
    if i == 0 || at[0] - points[i - 1][0] < GAP || points[i][0] - at[0] < GAP { return None; }
    points.insert(i, at);
    move_point(points, i, at);
    Some(i)
}

/// The height of the line at `x`. A monotone cubic: smooth, passes through every
/// point, and never overshoots between them, so pressing harder never gives less.
pub fn value(points: &[Point], x: f64) -> f64 {
    let n = points.len();
    if n < 2 { return x; }
    let x = x.clamp(0.0, 1.0);
    let i = points[1..n - 1].iter().take_while(|p| p[0] <= x).count();
    let slope = |k: usize| (points[k + 1][1] - points[k][1]) / (points[k + 1][0] - points[k][0]);
    // Fritsch and Butland's rule for the slope at each point.
    let tangent = |k: usize| {
        if k == 0 || k == n - 1 {
            // At the ends, aim for the neighbour without leaving the box.
            let (s, other) = if k == 0 { (slope(0), 1) } else { (slope(n - 2), n - 2) };
            if n == 2 { return s; }
            let inner = if other == 0 || other == n - 1 { s } else { mean(slope(other - 1), slope(other), points, other) };
            return ((3.0 * s - inner) / 2.0).clamp(0.0, 3.0 * s);
        }
        mean(slope(k - 1), slope(k), points, k)
    };
    let ([x0, y0], [x1, y1]) = (points[i], points[i + 1]);
    let h = x1 - x0;
    let t = (x - x0) / h;
    let (t2, t3) = (t * t, t * t * t);
    let y = (2.0 * t3 - 3.0 * t2 + 1.0) * y0 + (t3 - 2.0 * t2 + t) * h * tangent(i) + (3.0 * t2 - 2.0 * t3) * y1 + (t3 - t2) * h * tangent(i + 1);
    y.clamp(y0, y1.max(y0))
}

fn mean(a: f64, b: f64, points: &[Point], k: usize) -> f64 {
    if a <= 0.0 || b <= 0.0 { return 0.0; }
    let (h0, h1) = (points[k][0] - points[k - 1][0], points[k + 1][0] - points[k][0]);
    let (w0, w1) = (2.0 * h1 + h0, h1 + 2.0 * h0);
    (w0 + w1) / (w0 / a + w1 / b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(points: &[Point]) {
        for [x, y] in points { assert!((value(points, *x) - y).abs() < 1e-9, "misses {x},{y} of {points:?}"); }
        let mut last = 0.0;
        for i in 0..=2000 {
            let y = value(points, f64::from(i) / 2000.0);
            assert!((0.0..=1.0).contains(&y) && y >= last - 1e-12, "goes down at {i} in {points:?}");
            assert!(y - last < 0.2 || i == 0, "jumps at {i} in {points:?}");
            last = y;
        }
    }
    #[test]
    fn presets_and_awkward_shapes_are_smooth_and_never_go_down() {
        for (_, p) in PRESETS { check(p); }
        check(&[[0.0, 0.0], [0.5, 0.0], [0.52, 1.0], [1.0, 1.0]]);
        check(&[[0.0, 0.3], [0.4, 0.3], [1.0, 0.7]]);
        check(&[[0.0, 0.0], [0.02, 0.9], [0.98, 0.91], [1.0, 1.0]]);
        // Many more, from a small fixed-seed generator.
        let mut seed = 7u64;
        let mut random = || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as f64 / (1u64 << 31) as f64 };
        for _ in 0..500 {
            let mut p: Vec<Point> = (0..2 + (random() * 9.0) as usize).map(|_| [random(), random()]).collect();
            tidy(&mut p);
            let mut last = 0.0;
            for i in 0..=400 { let y = value(&p, f64::from(i) / 400.0); assert!((0.0..=1.0).contains(&y) && y >= last - 1e-12, "{p:?}"); last = y; }
            for [x, y] in &p { assert!((value(&p, *x) - y).abs() < 1e-9); }
        }
    }
    #[test]
    fn straight_is_straight() {
        for x in [0.0, 0.1, 0.5, 0.93, 1.0] { assert!((value(&straight(), x) - x).abs() < 1e-12); }
    }
    #[test]
    fn soft_is_above_and_firm_is_below() {
        for x in [0.1, 0.3, 0.5, 0.8] { assert!(value(PRESETS[1].1, x) > x + 0.05 && value(PRESETS[2].1, x) < x - 0.05, "{x}"); }
    }
    #[test]
    fn old_softness_settings_carry_over() {
        for s in [-1.0, -0.4, 0.0, 0.5, 1.0] {
            let (p, power) = (from_softness(s), 2f64.powf(-1.5 * s));
            check(&p);
            for i in 0..=20 { let x = f64::from(i) / 20.0; assert!((value(&p, x) - x.powf(power)).abs() < 0.05, "{s} at {x}: {} {}", value(&p, x), x.powf(power)); }
        }
    }
    #[test]
    fn tidying() {
        let fix = |mut p: Vec<Point>| { tidy(&mut p); p };
        assert_eq!(fix(vec![]), straight());
        assert_eq!(fix(vec![[f64::NAN, 0.0], [0.5, 0.5]]), straight());
        assert_eq!(fix(vec![[0.9, 2.0], [0.1, -1.0]]), [[0.0, 0.0], [1.0, 1.0]]);
        assert_eq!(fix(vec![[0.0, 0.0], [0.5, 0.6], [0.505, 0.7], [1.0, 0.4]]), [[0.0, 0.0], [0.5, 0.6], [1.0, 0.6]]);
        assert_eq!(fix((0..40).map(|i| [f64::from(i) / 39.0, 0.5]).collect()).len(), MAX_POINTS);
    }
    #[test]
    fn moving_and_adding() {
        let mut p = straight();
        assert_eq!(add_point(&mut p, [0.5, 0.8]), Some(1));
        assert_eq!(add_point(&mut p, [0.51, 0.8]), None);
        move_point(&mut p, 1, [7.0, -3.0]);
        assert_eq!(p[1], [1.0 - GAP, 0.0]);
        move_point(&mut p, 0, [0.4, 0.9]);
        assert_eq!(p[0], [0.0, 0.0]); // can't rise above its neighbour
        move_point(&mut p, 2, [0.4, 0.6]);
        assert_eq!(p[2], [1.0, 0.6]);
        while p.len() < MAX_POINTS { let x = 0.05 * p.len() as f64; add_point(&mut p, [x, 0.0]).unwrap(); }
        assert_eq!(add_point(&mut p, [0.9, 0.5]), None);
    }
}
