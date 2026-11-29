//! The only module that talks to Clipper2. Everything else uses [`offset`] and
//! [`boolean`] on mm-space [`Ring`]s.

use super::{P2, Ring, signed_area, tol};
use clipper2_rust as c2;

/// Corner treatment when offsetting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    /// True arcs at convex corners (what a round tool produces).
    Round,
    /// Sharp corners, limited by [`tol::MITER_LIMIT`].
    Miter,
    /// Corners squared off at distance delta.
    Square,
}

/// Boolean operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoolOp {
    Union,
    Difference,
    Intersection,
    Xor,
}

fn to_c2(rings: &[Ring]) -> c2::Paths64 {
    rings
        .iter()
        .map(|r| {
            r.iter()
                .map(|p| c2::Point64::new(tol::to_clipper(p.x), tol::to_clipper(p.y)))
                .collect()
        })
        .collect()
}

/// Convert back to mm and normalize: outers CCW, holes CW (Clipper2 already
/// produces this for positive-fill results; we assert it in tests), drop
/// degenerate rings.
fn from_c2(paths: c2::Paths64) -> Vec<Ring> {
    paths
        .into_iter()
        .filter(|p| p.len() >= 3)
        .map(|p| {
            p.into_iter()
                .map(|q| P2::new(tol::from_clipper(q.x), tol::from_clipper(q.y)))
                .collect::<Ring>()
        })
        .filter(|r| signed_area(r) != 0.0)
        .collect()
}

/// Offset closed rings by `delta` mm (positive = grow outward from material,
/// negative = shrink). Input rings must use the normalized orientation
/// (outer CCW, holes CW). Output uses the same orientation.
pub fn offset(rings: &[Ring], delta: f64, join: Join) -> Vec<Ring> {
    let jt = match join {
        Join::Round => c2::JoinType::Round,
        Join::Miter => c2::JoinType::Miter,
        Join::Square => c2::JoinType::Square,
    };
    let out = c2::inflate_paths_64(
        &to_c2(rings),
        delta * tol::CLIPPER_SCALE,
        jt,
        c2::EndType::Polygon,
        tol::MITER_LIMIT,
        tol::CHORD_TOL * tol::CLIPPER_SCALE,
    );
    from_c2(out)
}

/// Area swept by a disk of radius `r` moving along each open polyline
/// (round ends and joins), as normalized rings. A single-point polyline
/// sweeps a disk.
pub fn sweep(polylines: &[Vec<P2>], r: f64) -> Vec<Ring> {
    let paths: c2::Paths64 = polylines
        .iter()
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut q: c2::Path64 = p
                .iter()
                .map(|p| c2::Point64::new(tol::to_clipper(p.x), tol::to_clipper(p.y)))
                .collect();
            if q.len() == 1 {
                // Clipper needs two points to make a round-ended stroke.
                let mut b = q[0];
                b.x += 1;
                q.push(b);
            }
            q
        })
        .collect();
    let out = c2::inflate_paths_64(
        &paths,
        r * tol::CLIPPER_SCALE,
        c2::JoinType::Round,
        c2::EndType::Round,
        tol::MITER_LIMIT,
        tol::CHORD_TOL * tol::CLIPPER_SCALE,
    );
    from_c2(out)
}

/// Boolean of two ring sets using the non-zero fill rule (correct for
/// normalized orientation).
pub fn boolean(op: BoolOp, subject: &[Ring], clip: &[Ring]) -> Vec<Ring> {
    let ct = match op {
        BoolOp::Union => c2::ClipType::Union,
        BoolOp::Difference => c2::ClipType::Difference,
        BoolOp::Intersection => c2::ClipType::Intersection,
        BoolOp::Xor => c2::ClipType::Xor,
    };
    let out = c2::boolean_op_64(ct, c2::FillRule::NonZero, &to_c2(subject), &to_c2(clip));
    from_c2(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{bbox, rect};
    use std::f64::consts::PI;

    fn total_area(rings: &[Ring]) -> f64 {
        rings.iter().map(|r| signed_area(r)).sum()
    }

    /// Distance from point to the axis-aligned square [0,20]².
    fn dist_to_square(p: P2) -> f64 {
        let dx = (0.0 - p.x).max(p.x - 20.0).max(0.0);
        let dy = (0.0 - p.y).max(p.y - 20.0).max(0.0);
        dx.hypot(dy)
    }

    #[test]
    fn offset_square_outward_gives_rounded_rect() {
        // Plan §4 known answer: 20×20 square, +3 → 26×26 with r=3 corners.
        let sq = rect(0.0, 0.0, 20.0, 20.0);
        let out = offset(&[sq], 3.0, Join::Round);
        assert_eq!(out.len(), 1);
        let r = &out[0];
        assert!(signed_area(r) > 0.0, "outer must stay CCW");

        let bb = bbox([r]).unwrap();
        let eps = 1e-3;
        assert!((bb.min.x + 3.0).abs() < eps && (bb.min.y + 3.0).abs() < eps);
        assert!((bb.max.x - 23.0).abs() < eps && (bb.max.y - 23.0).abs() < eps);

        // Every vertex lies on the offset curve: exactly 3 mm from the square
        // (vertices of a chord-approximated arc sit on the arc).
        for p in r {
            let d = dist_to_square(*p);
            assert!((d - 3.0).abs() < 1e-3, "vertex {p:?} is {d} from square");
        }

        // Area of exact shape = 400 + 4·20·3 + π·3². Inscribed chords lose at
        // most chord_tol × arc length.
        let exact = 400.0 + 240.0 + PI * 9.0;
        let a = signed_area(r);
        assert!(a <= exact + 1e-3);
        assert!(
            exact - a < tol::CHORD_TOL * 2.0 * PI * 3.0,
            "area {a} vs {exact}"
        );
    }

    #[test]
    fn offset_square_inward_keeps_sharp_corners() {
        let sq = rect(0.0, 0.0, 20.0, 20.0);
        let out = offset(&[sq], -3.0, Join::Round);
        assert_eq!(out.len(), 1);
        assert!((signed_area(&out[0]) - 196.0).abs() < 1e-6);
        let bb = bbox([&out[0]]).unwrap();
        assert!((bb.min.x - 3.0).abs() < 1e-6 && (bb.max.x - 17.0).abs() < 1e-6);
    }

    #[test]
    fn offset_past_collapse_is_empty() {
        let sq = rect(0.0, 0.0, 4.0, 4.0);
        assert!(offset(&[sq], -2.5, Join::Round).is_empty());
    }

    #[test]
    fn offset_ring_with_hole_shrinks_material() {
        // 50×30 plate with a 10×10 square hole; growing the region by 1 grows
        // the outer and shrinks the hole.
        let outer = rect(0.0, 0.0, 50.0, 30.0);
        let mut hole = rect(20.0, 10.0, 10.0, 10.0);
        hole.reverse();
        let out = offset(&[outer, hole], 1.0, Join::Miter);
        assert_eq!(out.len(), 2);
        let holes: Vec<_> = out.iter().filter(|r| signed_area(r) < 0.0).collect();
        assert_eq!(holes.len(), 1);
        assert!((signed_area(holes[0]) + 64.0).abs() < 1e-6, "hole 8×8");
        assert!((total_area(&out) - (52.0 * 32.0 - 64.0)).abs() < 1e-6);
    }

    #[test]
    fn sweep_of_segment_is_a_stadium() {
        let s = sweep(&[vec![P2::new(0.0, 0.0), P2::new(10.0, 0.0)]], 2.0);
        assert_eq!(s.len(), 1);
        let exact = 10.0 * 4.0 + PI * 4.0;
        let a = total_area(&s);
        assert!(a <= exact + 1e-3 && exact - a < 0.05, "{a} vs {exact}");
        let disk = sweep(&[vec![P2::new(1.0, 1.0)]], 1.0);
        assert!((total_area(&disk) - PI).abs() < 0.02);
    }

    #[test]
    fn union_of_overlapping_squares() {
        let a = rect(0.0, 0.0, 10.0, 10.0);
        let b = rect(5.0, 5.0, 10.0, 10.0);
        let u = boolean(BoolOp::Union, &[a], &[b]);
        assert_eq!(u.len(), 1);
        assert!((total_area(&u) - 175.0).abs() < 1e-6);
    }

    #[test]
    fn intersection_and_xor() {
        let a = rect(0.0, 0.0, 10.0, 10.0);
        let b = rect(5.0, 5.0, 10.0, 10.0);
        let i = boolean(
            BoolOp::Intersection,
            std::slice::from_ref(&a),
            std::slice::from_ref(&b),
        );
        assert!((total_area(&i) - 25.0).abs() < 1e-6);
        let x = boolean(BoolOp::Xor, &[a], &[b]);
        assert!((total_area(&x) - 150.0).abs() < 1e-6);
    }

    #[test]
    fn difference_creates_cw_hole() {
        let a = rect(0.0, 0.0, 10.0, 10.0);
        let b = rect(3.0, 3.0, 4.0, 4.0);
        let d = boolean(BoolOp::Difference, &[a], &[b]);
        assert_eq!(d.len(), 2);
        let (outers, holes): (Vec<_>, Vec<_>) = d.iter().partition(|r| signed_area(r) > 0.0);
        assert_eq!(outers.len(), 1);
        assert_eq!(holes.len(), 1);
        assert!((signed_area(holes[0]) + 16.0).abs() < 1e-6);
        assert!((total_area(&d) - 84.0).abs() < 1e-6);
    }
}
