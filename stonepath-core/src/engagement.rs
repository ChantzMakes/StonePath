//! Radial engagement of a toolpath, measured on exact geometry.
//!
//! The load of a piece of path is the area of material it removes divided
//! by its length: for a straight cut that is the radial engagement (the
//! stepover); a full-width slot has load = tool diameter. Material is a 2D
//! region (the pocket) at each depth; what earlier moves at the same depth
//! swept is gone. Entry moves (ramps, and a helix's flat turns and its move
//! back to the center) are swept but not reported as samples. A vertical
//! plunge sweeps nothing, so plunging into material shows up as load on
//! the move after it.

use crate::geom::{BoolOp, P2, Ring, bbox, boolean, flatten_arc, rect, region_area, sweep, tol};
use crate::toolpath::{MoveKind, Seg, Toolpath};

#[derive(Clone, Debug, PartialEq)]
pub struct LoadSample {
    /// Depth of the cut.
    pub z: f64,
    /// End of the piece of path.
    pub at: P2,
    /// Material removed per unit length, mm.
    pub load: f64,
    /// Part of an entry (helix or ramp): full width is expected there.
    pub entry: bool,
}

/// Material left at the current depth, kept in square tiles so each cut
/// only touches small polygons.
struct Tiles {
    size: f64,
    lo: P2,
    nx: usize,
    tiles: Vec<Vec<Ring>>,
}

impl Tiles {
    fn new(material: &[Ring], size: f64) -> Tiles {
        let Some(bb) = bbox(material) else {
            return Tiles {
                size,
                lo: P2::new(0.0, 0.0),
                nx: 0,
                tiles: Vec::new(),
            };
        };
        let nx = ((bb.max.x - bb.min.x) / size).ceil().max(1.0) as usize;
        let ny = ((bb.max.y - bb.min.y) / size).ceil().max(1.0) as usize;
        let mut tiles = Vec::with_capacity(nx * ny);
        for j in 0..ny {
            for i in 0..nx {
                let (x, y) = (bb.min.x + i as f64 * size, bb.min.y + j as f64 * size);
                tiles.push(boolean(
                    BoolOp::Intersection,
                    material,
                    &[rect(x, y, size, size)],
                ));
            }
        }
        Tiles {
            size,
            lo: bb.min,
            nx,
            tiles,
        }
    }

    /// Remove the swept `rings` (inside `lo`..`hi`); returns the area of
    /// material they took.
    fn cut(&mut self, rings: &[Ring], lo: P2, hi: P2) -> f64 {
        if self.nx == 0 {
            return 0.0;
        }
        let ny = self.tiles.len() / self.nx;
        let span = |a: f64, b: f64, o: f64, n: usize| {
            let i0 = (((a - o) / self.size).floor().max(0.0) as usize).min(n - 1);
            let i1 = (((b - o) / self.size).floor().max(0.0) as usize).min(n - 1);
            (i0, i1)
        };
        let (i0, i1) = span(lo.x, hi.x, self.lo.x, self.nx);
        let (j0, j1) = span(lo.y, hi.y, self.lo.y, ny);
        let mut removed = 0.0;
        for j in j0..=j1 {
            for i in i0..=i1 {
                let t = &mut self.tiles[j * self.nx + i];
                if t.is_empty() {
                    continue;
                }
                removed += region_area(&boolean(BoolOp::Intersection, t, rings));
                *t = boolean(BoolOp::Difference, t, rings);
            }
        }
        removed
    }
}

/// Loads of `tp` for a tool of radius `r` clearing `material`, measured over
/// pieces of path about `window` long.
pub fn engagement(tp: &Toolpath, r: f64, material: &[Ring], window: f64) -> Vec<LoadSample> {
    let mut out = Vec::new();
    let mut level: Option<f64> = None;
    let tile = (4.0 * r).max(10.0);
    let mut left: Option<Tiles> = None;
    let mut entry_center: Option<P2> = None;
    let Some(first) = tp.moves.first() else {
        return out;
    };
    let mut from = first.seg.end();
    for m in &tp.moves {
        let to = m.seg.end();
        let start = from;
        from = to;
        if !m.kind.is_cutting() {
            continue;
        }
        let flat = (start.z - to.z).abs() < 1e-9;
        // A new depth starts with fresh material.
        let z = to.z;
        if level.is_none_or(|l| (l - z).abs() > 1e-9) && (flat || m.kind == MoveKind::Ramp) {
            if level.is_none_or(|l| z < l - 1e-9) {
                left = Some(Tiles::new(material, tile));
            }
            level = Some(z);
        }
        let mut pts = vec![start.xy()];
        match m.seg {
            Seg::Arc { center, cw, .. } => {
                flatten_arc(start.xy(), to.xy(), center, cw, tol::CHORD_TOL, &mut pts)
            }
            Seg::Line { .. } => pts.push(to.xy()),
            Seg::Dwell { .. } => continue,
        }
        let entry = match (m.kind, m.seg) {
            (MoveKind::Ramp, Seg::Arc { center, .. }) => {
                entry_center = Some(center);
                true
            }
            (MoveKind::Ramp | MoveKind::Plunge, _) => true,
            (_, Seg::Arc { center, .. }) if entry_center.is_some_and(|c| c.dist(center) < 1e-9) => {
                true
            }
            (_, Seg::Line { to }) if entry_center.is_some_and(|c| c.dist(to.xy()) < 1e-9) => {
                entry_center = None;
                true
            }
            _ => {
                entry_center = None;
                false
            }
        };
        if pts.windows(2).all(|w| w[0].dist(w[1]) < 1e-12) {
            continue;
        }
        let Some(left) = left.as_mut() else {
            continue;
        };
        for piece in split(&pts, window) {
            let len: f64 = piece.windows(2).map(|w| w[0].dist(w[1])).sum();
            let rings = sweep(std::slice::from_ref(&piece), r);
            let (lo, hi) = bounds(&piece, r);
            let removed = left.cut(&rings, lo, hi);
            if !entry && len > 1e-9 {
                out.push(LoadSample {
                    z,
                    at: *piece.last().unwrap(),
                    load: removed / len,
                    entry,
                });
            }
        }
    }
    out
}

fn bounds(pts: &[P2], r: f64) -> (P2, P2) {
    let mut lo = P2::new(f64::INFINITY, f64::INFINITY);
    let mut hi = P2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in pts {
        lo = P2::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = P2::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    (lo - P2::new(r, r), hi + P2::new(r, r))
}

/// Split a polyline into consecutive pieces about `window` long (sharing
/// end points).
fn split(pts: &[P2], window: f64) -> Vec<Vec<P2>> {
    let total: f64 = pts.windows(2).map(|w| w[0].dist(w[1])).sum();
    let n = ((total / window).round() as usize).max(1);
    let piece = total / n as f64;
    let mut out = Vec::new();
    let mut cur = vec![pts[0]];
    let mut acc = 0.0;
    for w in pts.windows(2) {
        let (mut a, b) = (w[0], w[1]);
        let mut seg = a.dist(b);
        while acc + seg >= piece - 1e-12 && out.len() + 1 < n {
            let t = (piece - acc) / seg;
            let q = a + (b - a) * t;
            cur.push(q);
            out.push(std::mem::replace(&mut cur, vec![q]));
            seg -= piece - acc;
            a = q;
            acc = 0.0;
        }
        acc += seg;
        cur.push(b);
    }
    out.push(cur);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toolpath::{Move, ResolvedHeights};

    fn tp(moves: Vec<Move>) -> Toolpath {
        Toolpath {
            tool_id: 1,
            rpm: 1000.0,
            op_id: 0,
            op_name: "t".into(),
            heights: ResolvedHeights {
                clearance: 10.0,
                retract: 5.0,
                feed: 2.0,
                top: 0.0,
                bottom: -1.0,
            },
            moves,
        }
    }

    fn line(x: f64, y: f64, z: f64) -> Move {
        Move {
            kind: MoveKind::Feed,
            seg: Seg::Line {
                to: P2::new(x, y).with_z(z),
            },
            feed: Some(100.0),
        }
    }

    #[test]
    fn slot_then_stepover_loads() {
        let material = vec![rect(0.0, 0.0, 100.0, 100.0)];
        // A slot along y = 50, then a parallel pass 1 mm over.
        let mut moves = vec![Move {
            kind: MoveKind::Rapid,
            seg: Seg::Line {
                to: P2::new(10.0, 50.0).with_z(-1.0),
            },
            feed: None,
        }];
        moves.push(line(60.0, 50.0, -1.0));
        moves.push(line(60.0, 51.0, -1.0));
        moves.push(line(10.0, 51.0, -1.0));
        let s = engagement(&tp(moves), 3.0, &material, 1.0);
        // Middle of the slot: full width.
        let slot: Vec<f64> = s
            .iter()
            .filter(|s| s.at.y == 50.0 && s.at.x > 15.0 && s.at.x < 55.0)
            .map(|s| s.load)
            .collect();
        assert!(slot.iter().all(|l| (l - 6.0).abs() < 0.01), "{slot:?}");
        let pass: Vec<f64> = s
            .iter()
            .filter(|s| s.at.y == 51.0 && s.at.x > 15.0 && s.at.x < 55.0)
            .map(|s| s.load)
            .collect();
        assert!(
            !pass.is_empty() && pass.iter().all(|l| (l - 1.0).abs() < 0.01),
            "{pass:?}"
        );
    }

    #[test]
    fn split_keeps_the_path() {
        let pts = vec![P2::new(0.0, 0.0), P2::new(3.0, 0.0), P2::new(3.0, 2.0)];
        let pieces = split(&pts, 1.0);
        assert_eq!(pieces.len(), 5);
        for w in pieces.windows(2) {
            assert_eq!(w[0].last(), w[1].first());
        }
        assert_eq!(*pieces.last().unwrap().last().unwrap(), P2::new(3.0, 2.0));
    }
}
