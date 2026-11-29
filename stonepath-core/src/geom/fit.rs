//! Arc fitting: turn flattened polylines (e.g. offset results) back into
//! lines and true arcs, so posts can emit G2/G3 instead of many short G1s.

use super::{P2, Path2, Seg2, region::seg_point_dist, tol};
use std::f64::consts::PI;

/// Fewest polyline segments an arc must replace.
const MIN_ARC_SEGS: usize = 3;

/// Circle through three points; `None` if (nearly) collinear.
fn circle3(a: P2, b: P2, c: P2) -> Option<(P2, f64)> {
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    if d.abs() < 1e-12 {
        return None;
    }
    let (a2, b2, c2) = (a.dot(a), b.dot(b), c.dot(c));
    let ux = (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d;
    let uy = (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d;
    let center = P2::new(ux, uy);
    Some((center, center.dist(a)))
}

fn fits_line(pts: &[P2], i: usize, j: usize, tol: f64) -> bool {
    (i + 1..j).all(|k| seg_point_dist(pts[k], pts[i], pts[j]) <= tol)
}

/// Arc from `pts[i]` to `pts[j]` through the middle point, if every point and
/// every chord midpoint is within `tol` of it and the points run
/// monotonically around it (sweep ≤ π).
fn fit_arc(pts: &[P2], i: usize, j: usize, tol: f64) -> Option<Seg2> {
    let m = (i + j) / 2;
    let (c, r) = circle3(pts[i], pts[m], pts[j])?;
    if r > tol::ARC_FIT_MAX_RADIUS {
        return None;
    }
    let cw = (pts[m] - pts[i]).cross(pts[j] - pts[m]) < 0.0;
    let sign = if cw { -1.0 } else { 1.0 };
    let mut sweep = 0.0;
    for k in i..j {
        let (p, q) = (pts[k], pts[k + 1]);
        if (p.dist(c) - r).abs() > tol || ((p + q) * 0.5).dist(c) < r - tol {
            return None;
        }
        let step = sign * (p - c).cross(q - c);
        if step <= 0.0 {
            return None;
        }
        sweep += ((p - c).dot(q - c) / (r * r)).clamp(-1.0, 1.0).acos();
    }
    (sweep <= PI + 1e-9).then_some(Seg2::Arc {
        to: pts[j],
        center: c,
        cw,
    })
}

/// Fit lines and arcs to an open polyline within `tol`. For a closed ring,
/// pass its points with the first point repeated at the end.
pub fn fit_polyline(pts: &[P2], tol: f64) -> Path2 {
    let n = pts.len();
    let mut segs = Vec::new();
    let mut i = 0;
    while i + 1 < n {
        let mut jl = i + 1;
        while jl + 1 < n && fits_line(pts, i, jl + 1, tol) {
            jl += 1;
        }
        let mut arc = None;
        let mut ja = i + MIN_ARC_SEGS;
        while ja < n {
            match fit_arc(pts, i, ja, tol) {
                Some(s) => {
                    arc = Some((ja, s));
                    ja += 1;
                }
                None => break,
            }
        }
        match arc {
            Some((j, s)) if j > jl => {
                segs.push(s);
                i = j;
            }
            _ => {
                segs.push(Seg2::Line { to: pts[jl] });
                i = jl;
            }
        }
    }
    Path2 {
        start: pts[0],
        segs,
    }
}

/// Closed ring (closing edge implicit) as a fitted closed path starting at
/// `ring[0]`.
pub fn fit_ring(ring: &[P2], tol: f64) -> Path2 {
    let mut pts = ring.to_vec();
    pts.push(ring[0]);
    fit_polyline(&pts, tol)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{Join, flatten_arc, offset, rect, signed_area};

    /// Max distance from any point of the original polyline to the path.
    fn max_dev(pts: &[P2], path: &Path2) -> f64 {
        let mut flat = vec![path.start];
        for (k, s) in path.segs.iter().enumerate() {
            match *s {
                Seg2::Line { to } => flat.push(to),
                Seg2::Arc { to, center, cw } => {
                    flatten_arc(path.seg_start(k), to, center, cw, 1e-4, &mut flat)
                }
            }
        }
        pts.iter()
            .map(|&p| {
                flat.windows(2)
                    .map(|w| seg_point_dist(p, w[0], w[1]))
                    .fold(f64::INFINITY, f64::min)
            })
            .fold(0.0, f64::max)
    }

    #[test]
    fn offset_square_corners_become_four_arcs() {
        let r = &offset(&[rect(0.0, 0.0, 20.0, 20.0)], 3.0, Join::Round)[0];
        let p = fit_ring(r, tol::ARC_FIT_TOL);
        assert!(p.is_closed());
        let arcs: Vec<_> = p
            .segs
            .iter()
            .filter_map(|s| match s {
                Seg2::Arc { center, cw, .. } => Some((*center, *cw)),
                _ => None,
            })
            .collect();
        assert_eq!(arcs.len(), 4, "{:#?}", p.segs);
        for (c, cw) in arcs {
            assert!(!cw);
            let corner = [(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0)]
                .iter()
                .map(|&(x, y)| c.dist(P2::new(x, y)))
                .fold(f64::INFINITY, f64::min);
            assert!(corner < 1e-3, "arc center {c:?} should be a square corner");
        }
        assert!(p.segs.len() <= 9, "{} segments", p.segs.len());
        assert!(max_dev(r, &p) <= tol::ARC_FIT_TOL);
        assert!((p.signed_area() - signed_area(r)).abs() < 0.05);
    }

    #[test]
    fn flattened_circle_fits_back_to_arcs() {
        let c = P2::new(3.0, -2.0);
        let s = c + P2::new(7.0, 0.0);
        let mut pts = vec![s];
        flatten_arc(s, s, c, false, tol::CHORD_TOL, &mut pts);
        let p = fit_polyline(&pts, tol::ARC_FIT_TOL);
        assert!(p.segs.len() <= 3, "{} segments", p.segs.len());
        for s in &p.segs {
            let Seg2::Arc { center, .. } = s else {
                panic!("expected arcs only")
            };
            assert!(center.dist(c) < 1e-3);
        }
        assert!(max_dev(&pts, &p) <= tol::ARC_FIT_TOL);
    }

    #[test]
    fn zigzag_stays_lines() {
        let pts = [
            P2::new(0.0, 0.0),
            P2::new(1.0, 1.0),
            P2::new(2.0, 0.0),
            P2::new(3.0, 1.0),
            P2::new(4.0, 0.0),
        ];
        let p = fit_polyline(&pts, tol::ARC_FIT_TOL);
        assert_eq!(p.segs.len(), 4);
        assert!(p.segs.iter().all(|s| matches!(s, Seg2::Line { .. })));
        let collinear = [P2::new(0.0, 0.0), P2::new(1.0, 0.0), P2::new(5.0, 0.0)];
        assert_eq!(fit_polyline(&collinear, tol::ARC_FIT_TOL).segs.len(), 1);
    }
}
