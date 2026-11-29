//! Height-map stock simulation (2.5D): the stock top is a grid of columns,
//! each lowered to the lowest point the tool reaches over it.
//!
//! M3 scope: flat-bottomed cylinders. Flat endmills are exact (at the cell
//! centers); drills are simulated as flat cylinders of their diameter (the
//! point is not modelled, so a hole shows its full depth across its
//! diameter). Ball, V-bit and chamfer tools arrive with M4.

use crate::geom::{P2, P3, flatten_arc, tol};
use crate::model::{Setup, Stock, Tool, ToolKind};
use crate::toolpath::{Seg, Toolpath};

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum SimError {
    #[error("tool id {0} not found")]
    UnknownTool(u32),
    #[error("{0} tools are not simulated yet")]
    Unsupported(&'static str),
}

#[derive(Clone, Debug)]
pub struct HeightMap {
    /// Min-X, min-Y corner of the grid (the stock corner).
    pub origin: P2,
    /// Cell size, mm.
    pub cell: f64,
    pub nx: usize,
    pub ny: usize,
    /// Untouched stock top.
    pub top: f64,
    z: Vec<f64>,
}

impl HeightMap {
    /// Full-height stock sampled every `cell` mm (cell centers).
    pub fn from_stock(stock: &Stock, cell: f64) -> Self {
        let nx = (stock.size.x / cell).ceil().max(1.0) as usize;
        let ny = (stock.size.y / cell).ceil().max(1.0) as usize;
        Self {
            origin: stock.min_corner.xy(),
            cell,
            nx,
            ny,
            top: stock.top_z(),
            z: vec![stock.top_z(); nx * ny],
        }
    }

    pub fn center(&self, i: usize, j: usize) -> P2 {
        self.origin + P2::new((i as f64 + 0.5) * self.cell, (j as f64 + 0.5) * self.cell)
    }

    /// Height at the cell containing `p`, if `p` is over the stock.
    pub fn at(&self, p: P2) -> Option<f64> {
        let q = (p - self.origin) * (1.0 / self.cell);
        if q.x < 0.0 || q.y < 0.0 {
            return None;
        }
        let (i, j) = (q.x as usize, q.y as usize);
        (i < self.nx && j < self.ny).then(|| self.z[j * self.nx + i])
    }

    /// Every cell center with its height.
    pub fn cells(&self) -> impl Iterator<Item = (P2, f64)> + '_ {
        (0..self.ny).flat_map(move |j| {
            (0..self.nx).map(move |i| (self.center(i, j), self.z[j * self.nx + i]))
        })
    }

    /// Remove what `tp` cuts with `tool`.
    pub fn cut(&mut self, tp: &Toolpath, tool: &Tool) -> Result<(), SimError> {
        match tool.kind {
            ToolKind::FlatEndmill | ToolKind::Drill { .. } => {}
            ToolKind::BallEndmill => return Err(SimError::Unsupported("ball endmill")),
            ToolKind::Chamfer { .. } => return Err(SimError::Unsupported("chamfer")),
            ToolKind::VBit { .. } => return Err(SimError::Unsupported("V-bit")),
        }
        let r = tool.radius();
        let mut pos: Option<P3> = None;
        for m in &tp.moves {
            let to = m.seg.end();
            if let Some(from) = pos {
                match m.seg {
                    Seg::Line { .. } => self.stamp(from, to, r),
                    Seg::Arc { center, cw, .. } => {
                        let mut pts = vec![from.xy()];
                        flatten_arc(from.xy(), to.xy(), center, cw, tol::CHORD_TOL, &mut pts);
                        let n = (pts.len() - 1) as f64;
                        let z = |k: usize| from.z + (to.z - from.z) * k as f64 / n;
                        for k in 1..pts.len() {
                            self.stamp(pts[k - 1].with_z(z(k - 1)), pts[k].with_z(z(k)), r);
                        }
                    }
                    Seg::Dwell { .. } => {}
                }
            }
            pos = Some(to);
        }
        Ok(())
    }

    /// Lower every column a flat cylinder of radius `r` passes over while
    /// moving straight from `a` to `b`.
    fn stamp(&mut self, a: P3, b: P3, r: f64) {
        let (lo, hi) = (a.xy(), b.xy());
        let min = P2::new(lo.x.min(hi.x) - r, lo.y.min(hi.y) - r) - self.origin;
        let max = P2::new(lo.x.max(hi.x) + r, lo.y.max(hi.y) + r) - self.origin;
        let idx = |v: f64, n: usize| ((v / self.cell - 0.5).max(0.0) as usize).min(n);
        let (i0, i1) = (idx(min.x, self.nx), idx(max.x + self.cell, self.nx));
        let (j0, j1) = (idx(min.y, self.ny), idx(max.y + self.cell, self.ny));
        let d = hi - lo;
        let aa = d.dot(d);
        for j in j0..j1 {
            for i in i0..i1 {
                let c = self.center(i, j);
                let f = lo - c;
                let cc = f.dot(f) - r * r;
                let zmin = if aa < 1e-18 {
                    if cc > 0.0 {
                        continue;
                    }
                    a.z.min(b.z)
                } else {
                    // |lo + t·d − c|² ≤ r² for t in [t0, t1]; Z is linear in t,
                    // so its minimum is at an end of that interval.
                    let bb = 2.0 * d.dot(f);
                    let disc = bb * bb - 4.0 * aa * cc;
                    if disc < 0.0 {
                        continue;
                    }
                    let sq = disc.sqrt();
                    let t0 = ((-bb - sq) / (2.0 * aa)).max(0.0);
                    let t1 = ((-bb + sq) / (2.0 * aa)).min(1.0);
                    if t0 > t1 {
                        continue;
                    }
                    let z = |t: f64| a.z + (b.z - a.z) * t;
                    z(t0).min(z(t1))
                };
                let cell = &mut self.z[j * self.nx + i];
                if zmin < *cell {
                    *cell = zmin;
                }
            }
        }
    }
}

/// Simulate toolpaths (model coordinates) on the setup's stock.
pub fn simulate(
    setup: &Setup,
    tools: &[Tool],
    paths: &[Toolpath],
    cell: f64,
) -> Result<HeightMap, SimError> {
    let mut hm = HeightMap::from_stock(&setup.stock, cell);
    for tp in paths {
        let tool = tools
            .iter()
            .find(|t| t.id == tp.tool_id)
            .ok_or(SimError::UnknownTool(tp.tool_id))?;
        hm.cut(tp, tool)?;
    }
    Ok(hm)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::tool6;
    use crate::toolpath::{Move, MoveKind, ResolvedHeights};

    fn tp(moves: Vec<Move>) -> Toolpath {
        Toolpath {
            tool_id: 1,
            rpm: 1.0,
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
                to: P3::new(x, y, z),
            },
            feed: Some(1.0),
        }
    }

    fn stock() -> Stock {
        Stock {
            size: P3::new(40.0, 20.0, 10.0),
            min_corner: P3::new(0.0, 0.0, -10.0),
        }
    }

    #[test]
    fn slot_is_tool_width_and_ramp_is_linear() {
        let mut hm = HeightMap::from_stock(&stock(), 0.1);
        hm.cut(
            &tp(vec![
                line(5.0, 10.0, 0.0),
                line(5.0, 10.0, -2.0),
                line(35.0, 10.0, -2.0),
                line(35.0, 10.0, 0.0),
            ]),
            &tool6(),
        )
        .unwrap();
        assert_eq!(hm.at(P2::new(20.0, 10.0)), Some(-2.0));
        assert_eq!(hm.at(P2::new(20.0, 12.9)), Some(-2.0));
        assert_eq!(hm.at(P2::new(20.0, 13.1)), Some(0.0));
        assert_eq!(hm.at(P2::new(1.0, 10.0)), Some(0.0), "round end r = 3");
        assert_eq!(hm.at(P2::new(-1.0, 10.0)), None);

        let mut hm = HeightMap::from_stock(&stock(), 0.1);
        hm.cut(
            &tp(vec![line(10.0, 10.0, 0.0), line(30.0, 10.0, -2.0)]),
            &tool6(),
        )
        .unwrap();
        let z = hm.at(P2::new(20.05, 10.05)).unwrap();
        // Lowest point under the 3 mm radius disk centered at x = 20.05 is
        // where the tool center was at x = 23.05.
        assert!((z - (-2.0 * 13.05 / 20.0)).abs() < 0.02, "{z}");
    }

    #[test]
    fn arcs_cut_a_ring() {
        let mut hm = HeightMap::from_stock(&stock(), 0.1);
        let c = P2::new(20.0, 10.0);
        let arc = |x: f64| Move {
            kind: MoveKind::Feed,
            seg: Seg::Arc {
                to: P3::new(x, 10.0, -1.0),
                center: c,
                cw: false,
            },
            feed: Some(1.0),
        };
        hm.cut(
            &tp(vec![line(26.0, 10.0, -1.0), arc(14.0), arc(26.0)]),
            &tool6(),
        )
        .unwrap();
        assert_eq!(hm.at(P2::new(20.05, 16.05)), Some(-1.0));
        assert_eq!(hm.at(P2::new(20.05, 10.05)), Some(0.0), "center stays");
        let mut ball = tool6();
        ball.kind = ToolKind::BallEndmill;
        assert!(hm.cut(&tp(vec![]), &ball).is_err());
    }
}
