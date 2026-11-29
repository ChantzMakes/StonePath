//! Ordering of cut regions / holes: nearest neighbour, then 2-opt.

use crate::geom::P2;

/// Visit order for `pts` starting from `start` (an open path: the tool does
/// not return). Deterministic: ties keep input order.
pub fn order_points(pts: &[P2], start: P2) -> Vec<usize> {
    let mut left: Vec<usize> = (0..pts.len()).collect();
    let mut order = Vec::with_capacity(pts.len());
    let mut cur = start;
    while !left.is_empty() {
        let mut best = 0;
        for k in 1..left.len() {
            if cur.dist(pts[left[k]]) < cur.dist(pts[left[best]]) {
                best = k;
            }
        }
        let i = left.remove(best);
        cur = pts[i];
        order.push(i);
    }
    two_opt(&mut order, pts, start);
    order
}

fn two_opt(order: &mut [usize], pts: &[P2], start: P2) {
    let n = order.len();
    if n < 3 {
        return;
    }
    // Bounded so pathological inputs cannot stall generation.
    for _ in 0..100 * n {
        let mut improved = false;
        for i in 0..n - 1 {
            for j in i + 1..n {
                // Reversing order[i..=j] changes edges (prev, i) and (j, next).
                let prev = if i == 0 { start } else { pts[order[i - 1]] };
                let (bi, bj) = (pts[order[i]], pts[order[j]]);
                let next = order.get(j + 1).map(|&k| pts[k]);
                let before = prev.dist(bi) + next.map_or(0.0, |q| bj.dist(q));
                let after = prev.dist(bj) + next.map_or(0.0, |q| bi.dist(q));
                if after < before - 1e-9 {
                    order[i..=j].reverse();
                    improved = true;
                }
            }
        }
        if !improved {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn length(order: &[usize], pts: &[P2], start: P2) -> f64 {
        let mut cur = start;
        let mut l = 0.0;
        for &i in order {
            l += cur.dist(pts[i]);
            cur = pts[i];
        }
        l
    }

    #[test]
    fn corners_are_visited_around_not_across() {
        let pts = [
            P2::new(10.0, 10.0),
            P2::new(0.0, 0.0),
            P2::new(10.0, 0.0),
            P2::new(0.0, 10.0),
        ];
        let start = P2::new(-1.0, -1.0);
        let o = order_points(&pts, start);
        assert_eq!(o[0], 1);
        assert!((length(&o, &pts, start) - (2f64.sqrt() + 30.0)).abs() < 1e-9);
    }

    #[test]
    fn two_opt_never_loses_to_nearest_neighbour() {
        let pts: Vec<P2> = [(0.0, 0.0), (3.0, 0.1), (1.0, 0.0), (4.0, 0.0), (2.0, 0.1)]
            .iter()
            .map(|&(x, y)| P2::new(x, y))
            .collect();
        let start = P2::new(-1.0, 0.0);
        let o = order_points(&pts, start);
        assert_eq!(o, vec![0, 2, 4, 1, 3]);
        assert!(order_points(&[], start).is_empty());
    }
}
