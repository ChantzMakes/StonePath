//! Height-map stock simulation (2.5D): the stock top is a grid of columns,
//! each lowered to the lowest point the tool reaches over it.
//!
//! Tools are solids of revolution described by their tip profile
//! ([`ToolShape`]): flat, ball, and cones (V-bits, chamfer mills, drill
//! points). Heights are exact at the cell centers for horizontal and vertical
//! moves; for moves that change Z and XY together the lowest point is found by
//! a convex search (the swept height is convex along the move). Only the
//! cutting part of the tool is modelled: shank and holder collisions are not.
//!
//! [`SimSession`] replays a program along its [`Timeline`] so a viewer can
//! seek to any time and receive just the cells that changed.

use crate::estimate::{Timeline, lerp3, piece_fraction};
use crate::geom::{P2, P3, flatten_arc, tol};
use crate::model::{Setup, Stock, Tool, ToolKind};
use crate::toolpath::{MoveKind, Seg, Toolpath};
use serde::Serialize;

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum SimError {
    #[error("tool id {0} not found")]
    UnknownTool(u32),
}

/// Tip profile of a tool: height of the cutting surface above the tip at
/// radius `r` from the axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToolShape {
    Flat {
        r: f64,
    },
    Ball {
        r: f64,
    },
    /// Cone with a flat tip of radius `tip`, rising `1 / tan(half angle)`
    /// per mm of radius, up to radius `r`.
    Cone {
        r: f64,
        tip: f64,
        rise: f64,
    },
}

impl ToolShape {
    pub fn of(tool: &Tool) -> Self {
        let r = tool.radius();
        let cone = |angle: f64, tip: f64| ToolShape::Cone {
            r,
            tip: tip.min(r),
            rise: 1.0 / (angle.to_radians() * 0.5).tan(),
        };
        match tool.kind {
            ToolKind::FlatEndmill => ToolShape::Flat { r },
            ToolKind::BallEndmill => ToolShape::Ball { r },
            ToolKind::Drill { point_angle } => cone(point_angle, 0.0),
            ToolKind::Chamfer { angle } => cone(angle, 0.0),
            ToolKind::VBit { angle, tip_dia } => cone(angle, tip_dia * 0.5),
        }
    }

    pub fn radius(&self) -> f64 {
        match *self {
            ToolShape::Flat { r } | ToolShape::Ball { r } | ToolShape::Cone { r, .. } => r,
        }
    }

    /// Height above the tip at radius `d` (`d ≤ radius`).
    pub fn height(&self, d: f64) -> f64 {
        match *self {
            ToolShape::Flat { .. } => 0.0,
            ToolShape::Ball { r } => r - (r * r - d * d).max(0.0).sqrt(),
            ToolShape::Cone { tip, rise, .. } => (d - tip).max(0.0) * rise,
        }
    }
}

/// Rectangle of cells, `i0..i1` × `j0..j1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct CellRect {
    pub i0: usize,
    pub j0: usize,
    pub i1: usize,
    pub j1: usize,
}

impl CellRect {
    fn union(self, o: CellRect) -> CellRect {
        CellRect {
            i0: self.i0.min(o.i0),
            j0: self.j0.min(o.j0),
            i1: self.i1.max(o.i1),
            j1: self.j1.max(o.j1),
        }
    }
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
    dirty: Option<CellRect>,
}

/// Cell size for a stock: at most [`tol::SIM_MAX_CELLS`] cells, never finer
/// than [`tol::SIM_MIN_CELL`], rounded up to 0.01 mm.
pub fn auto_cell(stock: &Stock) -> f64 {
    let fit = (stock.size.x * stock.size.y / tol::SIM_MAX_CELLS as f64).sqrt();
    ((fit.max(tol::SIM_MIN_CELL) * 100.0).ceil() / 100.0).max(tol::SIM_MIN_CELL)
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
            dirty: None,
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

    /// Height of cell (i, j).
    pub fn get(&self, i: usize, j: usize) -> f64 {
        self.z[j * self.nx + i]
    }

    /// Every cell center with its height.
    pub fn cells(&self) -> impl Iterator<Item = (P2, f64)> + '_ {
        (0..self.ny).flat_map(move |j| {
            (0..self.nx).map(move |i| (self.center(i, j), self.z[j * self.nx + i]))
        })
    }

    /// Cells lowered since the last call.
    pub fn take_dirty(&mut self) -> Option<CellRect> {
        self.dirty.take()
    }

    /// Remove what `tp` cuts with `tool`.
    pub fn cut(&mut self, tp: &Toolpath, tool: &Tool) {
        let shape = ToolShape::of(tool);
        let mut pos: Option<P3> = None;
        for m in &tp.moves {
            let to = m.seg.end();
            if let Some(from) = pos {
                match m.seg {
                    Seg::Line { .. } => self.stamp(from, to, &shape),
                    Seg::Arc { center, cw, .. } => {
                        let mut pts = vec![from.xy()];
                        flatten_arc(from.xy(), to.xy(), center, cw, tol::CHORD_TOL, &mut pts);
                        let n = (pts.len() - 1) as f64;
                        let z = |k: usize| from.z + (to.z - from.z) * k as f64 / n;
                        for k in 1..pts.len() {
                            self.stamp(pts[k - 1].with_z(z(k - 1)), pts[k].with_z(z(k)), &shape);
                        }
                    }
                    Seg::Dwell { .. } => {}
                }
            }
            pos = Some(to);
        }
    }

    /// Lower every column the tool passes over while moving straight from
    /// `a` to `b` (tool tip positions).
    pub fn stamp(&mut self, a: P3, b: P3, shape: &ToolShape) {
        let r = shape.radius();
        // Nothing to do if the tool stays above the stock.
        if a.z.min(b.z) >= self.top {
            return;
        }
        let (lo, hi) = (a.xy(), b.xy());
        let min = P2::new(lo.x.min(hi.x) - r, lo.y.min(hi.y) - r) - self.origin;
        let max = P2::new(lo.x.max(hi.x) + r, lo.y.max(hi.y) + r) - self.origin;
        let idx = |v: f64, n: usize| ((v / self.cell - 0.5).max(0.0) as usize).min(n);
        let (i0, i1) = (idx(min.x, self.nx), idx(max.x + self.cell, self.nx));
        let (j0, j1) = (idx(min.y, self.ny), idx(max.y + self.cell, self.ny));
        let d = hi - lo;
        let aa = d.dot(d);
        let flat_z = (a.z - b.z).abs() <= tol::POINT_EQ_TOL;
        let mut touched: Option<CellRect> = None;
        for j in j0..j1 {
            for i in i0..i1 {
                let c = self.center(i, j);
                let f = lo - c;
                let cc = f.dot(f) - r * r;
                let zmin = if aa < 1e-18 {
                    if cc > 0.0 {
                        continue;
                    }
                    a.z.min(b.z) + shape.height(f.len())
                } else {
                    // |lo + t·d − c| ≤ r for t in [t0, t1].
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
                    let dist = |t: f64| (f + d * t).len();
                    match shape {
                        // Height is 0 everywhere under the tool: Z is linear,
                        // so the lowest point is an end of the interval.
                        ToolShape::Flat { .. } => z(t0).min(z(t1)),
                        // Level move: lowest where the axis passes closest.
                        _ if flat_z => {
                            let tc = (-d.dot(f) / aa).clamp(t0, t1);
                            z(tc) + shape.height(dist(tc).min(r))
                        }
                        _ => {
                            let g = |t: f64| z(t) + shape.height(dist(t).min(r));
                            golden_min(g, t0, t1)
                        }
                    }
                };
                let cell = &mut self.z[j * self.nx + i];
                if zmin < *cell {
                    *cell = zmin;
                    let one = CellRect {
                        i0: i,
                        j0: j,
                        i1: i + 1,
                        j1: j + 1,
                    };
                    touched = Some(touched.map_or(one, |t| t.union(one)));
                }
            }
        }
        if let Some(t) = touched {
            self.dirty = Some(self.dirty.map_or(t, |d| d.union(t)));
        }
    }

    /// Heights of a rectangle of cells, row by row (f32 for transport).
    pub fn patch(&self, r: CellRect) -> Patch {
        let mut z = Vec::with_capacity((r.i1 - r.i0) * (r.j1 - r.j0));
        for j in r.j0..r.j1 {
            z.extend(
                self.z[j * self.nx + r.i0..j * self.nx + r.i1]
                    .iter()
                    .map(|&v| v as f32),
            );
        }
        Patch { rect: r, z }
    }

    /// The whole map as one patch.
    pub fn full_patch(&self) -> Patch {
        self.patch(CellRect {
            i0: 0,
            j0: 0,
            i1: self.nx,
            j1: self.ny,
        })
    }
}

/// Minimum of a convex function on [a, b] (golden-section search).
fn golden_min(g: impl Fn(f64) -> f64, mut a: f64, mut b: f64) -> f64 {
    const R: f64 = 0.618_033_988_749_895;
    let ends = g(a).min(g(b));
    let mut c = b - R * (b - a);
    let mut d = a + R * (b - a);
    let (mut gc, mut gd) = (g(c), g(d));
    for _ in 0..48 {
        if b - a < 1e-9 {
            break;
        }
        if gc < gd {
            b = d;
            d = c;
            gd = gc;
            c = b - R * (b - a);
            gc = g(c);
        } else {
            a = c;
            c = d;
            gc = gd;
            d = a + R * (b - a);
            gd = g(d);
        }
    }
    ends.min(gc).min(gd)
}

/// Cell heights of a rectangle, row by row.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Patch {
    pub rect: CellRect,
    pub z: Vec<f32>,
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
        hm.cut(tp, tool);
    }
    Ok(hm)
}

/// State of the playback at one time.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Frame {
    pub t: f64,
    /// Tool tip position (model coordinates).
    pub pos: P3,
    /// Index of the running toolpath.
    pub path: usize,
    pub tool_id: u32,
    pub kind: MoveKind,
    /// Cells that changed since the previous frame (everything after a seek
    /// backwards).
    pub patch: Option<Patch>,
}

/// Replays a program on a height map, seekable in time.
pub struct SimSession {
    initial: HeightMap,
    hm: HeightMap,
    timeline: Timeline,
    shapes: Vec<ToolShape>,
    tool_ids: Vec<u32>,
    /// Pieces before `done` are fully applied; piece `done` up to `partial`.
    done: usize,
    partial: f64,
    t: f64,
}

impl SimSession {
    /// `timeline` must be in model coordinates (see [`crate::estimate`]).
    pub fn new(
        setup: &Setup,
        tools: &[Tool],
        paths: &[Toolpath],
        timeline: Timeline,
        cell: f64,
    ) -> Result<Self, SimError> {
        let mut shapes = Vec::with_capacity(paths.len());
        for tp in paths {
            let t = tools
                .iter()
                .find(|t| t.id == tp.tool_id)
                .ok_or(SimError::UnknownTool(tp.tool_id))?;
            shapes.push(ToolShape::of(t));
        }
        let hm = HeightMap::from_stock(&setup.stock, cell);
        Ok(Self {
            initial: hm.clone(),
            hm,
            timeline,
            shapes,
            tool_ids: paths.iter().map(|t| t.tool_id).collect(),
            done: 0,
            partial: 0.0,
            t: 0.0,
        })
    }

    pub fn duration(&self) -> f64 {
        self.timeline.duration()
    }

    pub fn map(&self) -> &HeightMap {
        &self.hm
    }

    pub fn timeline(&self) -> &Timeline {
        &self.timeline
    }

    /// Advance (or rewind) to time `t`.
    pub fn seek(&mut self, t: f64) -> Frame {
        let t = t.clamp(0.0, self.duration());
        let mut full = false;
        if t < self.t {
            self.hm = self.initial.clone();
            self.done = 0;
            self.partial = 0.0;
            full = true;
        }
        self.t = t;
        let Some(k) = self.timeline.piece_at(t) else {
            return Frame {
                t,
                pos: P3::new(0.0, 0.0, self.hm.top),
                path: 0,
                tool_id: 0,
                kind: MoveKind::Rapid,
                patch: full.then(|| self.hm.full_patch()),
            };
        };
        let f = piece_fraction(&self.timeline.pieces[k], t);
        while self.done < k {
            self.apply(self.done, self.partial, 1.0);
            self.done += 1;
            self.partial = 0.0;
        }
        if f > self.partial {
            self.apply(k, self.partial, f);
            self.partial = f;
        }
        let p = self.timeline.pieces[k];
        let dirty = self.hm.take_dirty();
        Frame {
            t,
            pos: lerp3(p.from, p.to, f),
            path: p.path,
            tool_id: self.tool_ids.get(p.path).copied().unwrap_or(0),
            kind: p.kind,
            patch: if full {
                Some(self.hm.full_patch())
            } else {
                dirty.map(|r| self.hm.patch(r))
            },
        }
    }

    fn apply(&mut self, k: usize, f0: f64, f1: f64) {
        let p = self.timeline.pieces[k];
        if p.mv.is_none() || p.kind == MoveKind::Dwell || f1 <= f0 {
            return;
        }
        let shape = self.shapes[p.path];
        self.hm
            .stamp(lerp3(p.from, p.to, f0), lerp3(p.from, p.to, f1), &shape);
    }
}

// ------------------------------------------- stock against the model ----
// M2 redesign step 4: after simulating, compare what is left with the
// model. Leftover is stock still above the model; a gouge is a cut below it.

/// Stock against the model, cell by cell (same grid as the height map).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Comparison {
    pub nx: usize,
    pub ny: usize,
    /// Simulated height minus model height per cell, row by row: above
    /// zero is leftover, below zero a gouge. Within
    /// [`tol::SIM_CHECK_TOL`] it is 0.
    pub delta: Vec<f32>,
    pub leftover_cells: usize,
    pub gouge_cells: usize,
    /// Largest leftover and deepest gouge, mm (0 when none).
    pub max_leftover: f64,
    pub max_gouge: f64,
}

/// Compare a simulated stock with the model's top surface `model_top`,
/// sampled at the same cell centres (row by row). Cells where the model
/// is absent (`None`) are compared with the stock bottom: anything left
/// there is leftover, and nothing there can be a gouge.
pub fn compare(hm: &HeightMap, model_top: &[Option<f64>], stock_bottom: f64) -> Comparison {
    assert_eq!(
        model_top.len(),
        hm.nx * hm.ny,
        "model grid must match the map"
    );
    let mut c = Comparison {
        nx: hm.nx,
        ny: hm.ny,
        delta: Vec::with_capacity(model_top.len()),
        leftover_cells: 0,
        gouge_cells: 0,
        max_leftover: 0.0,
        max_gouge: 0.0,
    };
    for (k, m) in model_top.iter().enumerate() {
        let z = hm.z[k];
        let d = match m {
            Some(m) => z - m,
            None => (z - stock_bottom).max(0.0),
        };
        let d = if d.abs() <= tol::SIM_CHECK_TOL {
            0.0
        } else {
            d
        };
        if d > 0.0 {
            c.leftover_cells += 1;
            c.max_leftover = c.max_leftover.max(d);
        } else if d < 0.0 {
            c.gouge_cells += 1;
            c.max_gouge = c.max_gouge.max(-d);
        }
        c.delta.push(d as f32);
    }
    c
}

#[cfg(test)]
mod tests;
