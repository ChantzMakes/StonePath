//! 2D paths made of lines and true arcs, plus arc helpers.

use super::{P2, tol};
use std::f64::consts::{PI, TAU};

/// One 2D segment ending at `to` (its start is the previous segment's end).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg2 {
    Line { to: P2 },
    Arc { to: P2, center: P2, cw: bool },
}

impl Seg2 {
    pub fn end(&self) -> P2 {
        match *self {
            Seg2::Line { to } | Seg2::Arc { to, .. } => to,
        }
    }

    /// Unit tangent (direction of travel) at the segment's start.
    pub fn start_tangent(&self, from: P2) -> P2 {
        match *self {
            Seg2::Line { to } => (to - from).normalized(),
            Seg2::Arc { center, cw, .. } => arc_tangent(from, center, cw),
        }
    }

    /// Unit tangent (direction of travel) at the segment's end.
    pub fn end_tangent(&self, from: P2) -> P2 {
        match *self {
            Seg2::Line { to } => (to - from).normalized(),
            Seg2::Arc { to, center, cw } => arc_tangent(to, center, cw),
        }
    }

    pub fn length(&self, from: P2) -> f64 {
        match *self {
            Seg2::Line { to } => from.dist(to),
            Seg2::Arc { to, center, cw } => arc_sweep(from, to, center, cw) * from.dist(center),
        }
    }
}

/// Unit tangent of an arc around `center` at point `p`.
pub fn arc_tangent(p: P2, center: P2, cw: bool) -> P2 {
    let t = (p - center).perp().normalized();
    if cw { -t } else { t }
}

/// Swept angle (radians, in (0, 2π]) going from `from` to `to` around
/// `center`. Coincident endpoints mean a full circle.
pub fn arc_sweep(from: P2, to: P2, center: P2, cw: bool) -> f64 {
    let a0 = (from - center).angle();
    let a1 = (to - center).angle();
    let mut d = if cw { a0 - a1 } else { a1 - a0 };
    while d <= 0.0 {
        d += TAU;
    }
    while d > TAU {
        d -= TAU;
    }
    if from.dist(to) < tol::POINT_EQ_TOL {
        TAU
    } else {
        d
    }
}

/// Number of chords needed so a polyline stays within `chord_tol` of an arc.
pub fn arc_chord_count(radius: f64, sweep: f64, chord_tol: f64) -> usize {
    if radius <= chord_tol {
        return 1.max((sweep / (PI / 2.0)).ceil() as usize);
    }
    let max_step = 2.0 * (1.0 - chord_tol / radius).acos();
    ((sweep / max_step).ceil() as usize).max(1)
}

/// Append the flattened points of an arc (excluding `from`, including `to`).
pub fn flatten_arc(from: P2, to: P2, center: P2, cw: bool, chord_tol: f64, out: &mut Vec<P2>) {
    let r = from.dist(center);
    let sweep = arc_sweep(from, to, center, cw);
    let n = arc_chord_count(r, sweep, chord_tol);
    let a0 = (from - center).angle();
    let dir = if cw { -1.0 } else { 1.0 };
    for i in 1..n {
        let a = a0 + dir * sweep * (i as f64) / (n as f64);
        out.push(center + P2::from_angle(a) * r);
    }
    out.push(to);
}

/// A chain of segments. Closed when `end() == start`.
#[derive(Clone, Debug, PartialEq)]
pub struct Path2 {
    pub start: P2,
    pub segs: Vec<Seg2>,
}

impl Path2 {
    /// Closed path through the ring's points, returning to `ring[0]`.
    pub fn from_ring(ring: &[P2]) -> Path2 {
        let mut segs: Vec<Seg2> = ring[1..].iter().map(|&to| Seg2::Line { to }).collect();
        segs.push(Seg2::Line { to: ring[0] });
        Path2 {
            start: ring[0],
            segs,
        }
    }

    /// Open path through the points.
    pub fn from_polyline(pts: &[P2]) -> Path2 {
        Path2 {
            start: pts[0],
            segs: pts[1..].iter().map(|&to| Seg2::Line { to }).collect(),
        }
    }

    /// Full circle as two half arcs, starting at angle `start_angle`.
    pub fn circle(center: P2, radius: f64, start_angle: f64, cw: bool) -> Path2 {
        let s = center + P2::from_angle(start_angle) * radius;
        let m = center + P2::from_angle(start_angle + PI) * radius;
        Path2 {
            start: s,
            segs: vec![
                Seg2::Arc { to: m, center, cw },
                Seg2::Arc { to: s, center, cw },
            ],
        }
    }

    pub fn end(&self) -> P2 {
        self.segs.last().map_or(self.start, Seg2::end)
    }

    pub fn is_closed(&self) -> bool {
        !self.segs.is_empty() && self.end().dist(self.start) < tol::POINT_EQ_TOL
    }

    /// Start point of segment `i`.
    pub fn seg_start(&self, i: usize) -> P2 {
        if i == 0 {
            self.start
        } else {
            self.segs[i - 1].end()
        }
    }

    pub fn start_tangent(&self) -> P2 {
        self.segs[0].start_tangent(self.start)
    }

    pub fn end_tangent(&self) -> P2 {
        let n = self.segs.len();
        self.segs[n - 1].end_tangent(self.seg_start(n - 1))
    }

    pub fn length(&self) -> f64 {
        (0..self.segs.len())
            .map(|i| self.segs[i].length(self.seg_start(i)))
            .sum()
    }

    /// Same geometry traversed the other way.
    pub fn reversed(&self) -> Path2 {
        let n = self.segs.len();
        let mut segs = Vec::with_capacity(n);
        for i in (0..n).rev() {
            let to = self.seg_start(i);
            segs.push(match self.segs[i] {
                Seg2::Line { .. } => Seg2::Line { to },
                Seg2::Arc { center, cw, .. } => Seg2::Arc {
                    to,
                    center,
                    cw: !cw,
                },
            });
        }
        Path2 {
            start: self.end(),
            segs,
        }
    }

    /// Signed area of a closed path (arcs included). Positive = CCW.
    pub fn signed_area(&self) -> f64 {
        let mut a = 0.0;
        for i in 0..self.segs.len() {
            let p = self.seg_start(i);
            let seg = self.segs[i];
            let q = seg.end();
            a += 0.5 * p.cross(q);
            if let Seg2::Arc { center, cw, .. } = seg {
                // Add the circular segment between chord and arc.
                let r = p.dist(center);
                let th = arc_sweep(p, q, center, cw);
                let seg_area = 0.5 * r * r * (th - th.sin());
                a += if cw { -seg_area } else { seg_area };
            }
        }
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn sweep_quarter_arcs() {
        let c = P2::new(0.0, 0.0);
        let a = P2::new(1.0, 0.0);
        let b = P2::new(0.0, 1.0);
        assert!(near(arc_sweep(a, b, c, false), PI / 2.0));
        assert!(near(arc_sweep(a, b, c, true), 1.5 * PI));
        assert!(near(arc_sweep(a, a, c, false), TAU));
    }

    #[test]
    fn tangents() {
        let c = P2::new(0.0, 0.0);
        let p = P2::new(1.0, 0.0);
        assert_eq!(arc_tangent(p, c, false), P2::new(0.0, 1.0));
        assert_eq!(arc_tangent(p, c, true), P2::new(-0.0, -1.0));
    }

    #[test]
    fn flattened_arc_stays_within_chord_tol() {
        let c = P2::new(2.0, 3.0);
        let r = 5.0;
        let from = c + P2::new(r, 0.0);
        let to = c + P2::new(0.0, r);
        let mut pts = vec![from];
        flatten_arc(from, to, c, false, 0.002, &mut pts);
        assert_eq!(*pts.last().unwrap(), to);
        for w in pts.windows(2) {
            let mid = (w[0] + w[1]) * 0.5;
            let sag = r - mid.dist(c);
            assert!(sag <= 0.002 + 1e-12, "sagitta {sag}");
        }
    }

    #[test]
    fn circle_path_area_and_reverse() {
        let p = Path2::circle(P2::new(1.0, 1.0), 2.0, 0.0, false);
        assert!(p.is_closed());
        assert!(near(p.signed_area(), PI * 4.0));
        assert!(near(p.length(), TAU * 2.0));
        let r = p.reversed();
        assert!(near(r.signed_area(), -PI * 4.0));
        assert_eq!(r.start, p.start);
    }

    #[test]
    fn ring_path_reverse_round_trip() {
        let ring = super::super::rect(0.0, 0.0, 4.0, 2.0);
        let p = Path2::from_ring(&ring);
        assert!(p.is_closed());
        assert!(near(p.signed_area(), 8.0));
        assert_eq!(p.reversed().reversed(), p);
        assert_eq!(p.start_tangent(), P2::new(1.0, 0.0));
        assert_eq!(p.end_tangent(), P2::new(0.0, -1.0));
    }
}
