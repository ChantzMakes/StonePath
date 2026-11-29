//! Queries on regions given as normalized ring sets (outers CCW, holes CW).

use super::{P2, Ring, point_in_ring, signed_area};

/// Distance from `p` to the segment `a`–`b`.
pub fn seg_point_dist(p: P2, a: P2, b: P2) -> f64 {
    p.dist(closest_on_seg(p, a, b))
}

/// Closest point to `p` on the segment `a`–`b`.
pub fn closest_on_seg(p: P2, a: P2, b: P2) -> P2 {
    let d = b - a;
    let l2 = d.dot(d);
    if l2 == 0.0 {
        return a;
    }
    let t = ((p - a).dot(d) / l2).clamp(0.0, 1.0);
    a + d * t
}

/// Iterate a ring's edges (including the implicit closing edge).
pub fn ring_edges(r: &[P2]) -> impl Iterator<Item = (P2, P2)> + '_ {
    (0..r.len()).map(move |i| (r[i], r[(i + 1) % r.len()]))
}

/// Inside test using the non-zero rule over normalized rings.
pub fn point_in_region(p: P2, region: &[Ring]) -> bool {
    let w: i32 = region
        .iter()
        .filter(|r| point_in_ring(p, r))
        .map(|r| if signed_area(r) > 0.0 { 1 } else { -1 })
        .sum();
    w > 0
}

/// Distance from `p` to the nearest ring edge.
pub fn dist_to_rings(p: P2, rings: &[Ring]) -> f64 {
    rings
        .iter()
        .flat_map(|r| ring_edges(r))
        .map(|(a, b)| seg_point_dist(p, a, b))
        .fold(f64::INFINITY, f64::min)
}

/// True if the segments properly cross (touching endpoints and collinear
/// overlaps do not count).
fn crosses(a: P2, b: P2, c: P2, d: P2, eps: f64) -> bool {
    let o = |p: P2, q: P2, r: P2| (q - p).cross(r - p);
    let (d1, d2) = (o(a, b, c), o(a, b, d));
    let (d3, d4) = (o(c, d, a), o(c, d, b));
    ((d1 > eps && d2 < -eps) || (d1 < -eps && d2 > eps))
        && ((d3 > eps && d4 < -eps) || (d3 < -eps && d4 > eps))
}

/// True if the segment `a`–`b` stays inside the region. Endpoints may lie
/// on the boundary.
pub fn segment_in_region(a: P2, b: P2, region: &[Ring]) -> bool {
    // Scale-aware epsilon for the orientation tests (area units).
    let eps = 1e-9 * (1.0 + a.dist(b));
    if region
        .iter()
        .flat_map(|r| ring_edges(r))
        .any(|(c, d)| crosses(a, b, c, d, eps))
    {
        return false;
    }
    // No crossings: the segment is wholly inside or wholly outside, unless it
    // runs through a vertex; sample a few interior points.
    [0.25, 0.5, 0.75]
        .iter()
        .all(|&t| point_in_region(a + (b - a) * t, region))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::rect;

    fn square_with_hole() -> Vec<Ring> {
        let mut hole = rect(4.0, 4.0, 2.0, 2.0);
        hole.reverse();
        vec![rect(0.0, 0.0, 10.0, 10.0), hole]
    }

    #[test]
    fn region_membership_and_distance() {
        let r = square_with_hole();
        assert!(point_in_region(P2::new(1.0, 1.0), &r));
        assert!(!point_in_region(P2::new(5.0, 5.0), &r));
        assert!(!point_in_region(P2::new(11.0, 5.0), &r));
        assert!((dist_to_rings(P2::new(2.0, 5.0), &r) - 2.0).abs() < 1e-12);
        assert!(
            (seg_point_dist(P2::new(0.0, 1.0), P2::default(), P2::new(2.0, 0.0)) - 1.0).abs()
                < 1e-12
        );
    }

    #[test]
    fn segments_against_island() {
        let r = square_with_hole();
        assert!(segment_in_region(P2::new(1.0, 1.0), P2::new(9.0, 1.0), &r));
        assert!(!segment_in_region(P2::new(1.0, 5.0), P2::new(9.0, 5.0), &r));
        // Along the outer boundary from vertex to vertex is fine.
        assert!(segment_in_region(P2::new(0.0, 0.0), P2::new(10.0, 0.0), &r));
        assert!(!segment_in_region(
            P2::new(1.0, 1.0),
            P2::new(12.0, 1.0),
            &r
        ));
    }
}
