//! The adaptive clearing planner: a 2D plan for one level, replayed at every
//! depth by the operation.
//!
//! Material is a raster of cells (cut once a cell center comes within the
//! tool radius of the path). The tool walks in short steps; before each step
//! the turn angle is chosen by bisection so the *load* at the new position —
//! material removed per unit of path length, i.e. the equivalent radial
//! engagement — equals the target, keeping the material on the right (climb)
//! or left (conventional). When a walk runs out of material, the next one
//! starts from cleared space next to what is left — found near the tool
//! first, else by a distance transform over the region — moved back along
//! the material front to where it begins. A region the tool cannot reach
//! through cleared space gets a helix entry, the only place where the tool
//! cuts full width.

use super::grid::{CUT, EdgeIndex, Grid, NONE, UNCUT};
use crate::geom::{P2, Ring, bbox, signed_area};
use std::f64::consts::PI;

pub(super) struct Params {
    pub r: f64,
    /// Target load (optimal load), mm.
    pub load: f64,
    /// Tightest turn toward the material, as a path radius (0 = any).
    pub min_radius: f64,
    pub climb: bool,
    /// Stay at depth for links up to this long through cleared space.
    pub stay_down: f64,
    /// Largest helix entry radius (tool-center path).
    pub helix_r: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Step {
    /// Helix entry into uncut material around `center`; ends at the center.
    Helix { center: P2, radius: f64 },
    /// Retract, rapid over `p`, and plunge into space already cleared at
    /// this depth.
    Travel(P2),
    /// Feed straight to `p` at depth through cleared space.
    Link(P2),
    /// Feed along the points, starting at the current position.
    Cut(Vec<P2>),
}

#[derive(Debug, Default)]
pub(super) struct Plan {
    pub steps: Vec<Step>,
    /// Highest load the planner measured outside entries, mm.
    pub max_load: f64,
    /// Area within the tool's reach that could not be cleared, mm².
    pub left_area: f64,
    /// Regions the helix did not fit into.
    pub no_entry: usize,
    pub stopped_early: bool,
}

/// Turn angle search: coarse step, then bisection.
const SCAN: f64 = PI / 18.0;
const BISECT: usize = 12;

struct Planner<'a> {
    p: &'a Params,
    grid: Grid,
    /// Tool-center region, exact.
    b: EdgeIndex,
    /// Tool-center region, rasterized.
    inb: Vec<bool>,
    /// Distance from each cell to the outside of the tool-center region.
    room: Vec<f64>,
    blocked: Vec<bool>,
    step: f64,
    target: f64,
    /// Below this load a step counts as idle.
    idle_load: f64,
    side: f64,
    steps: Vec<Step>,
    pos: Option<P2>,
    max_load: f64,
    budget: usize,
    walls_done: Vec<usize>,
    /// The tool-center region's rings, oriented for the cut direction.
    rings: Vec<Ring>,
}

/// Plan clearing of `material` with tool centers inside `centers` (the
/// material shrunk by the tool radius).
pub(super) fn plan(material: &[Ring], centers: &[Ring], p: &Params) -> Plan {
    let Some(bb) = bbox(material) else {
        return Plan::default();
    };
    let area: f64 = material.iter().map(|r| signed_area(r)).sum();
    // Fine enough that raster error is a small fraction of the load.
    let pad = 2.0 * p.r;
    let (w, hgt) = (
        bb.max.x - bb.min.x + 2.0 * pad,
        bb.max.y - bb.min.y + 2.0 * pad,
    );
    let h = (p.load / 20.0)
        .min(p.r / 30.0)
        .max((w * hgt / MAX_CELLS).sqrt());
    let (x0, y0) = (bb.min.x - pad, bb.min.y - pad);
    let mut grid = Grid::new(x0, y0, x0 + w, y0 + hgt, h);
    let band = (4.0 * h).max(hgt / 4096.0);
    grid.fill(&EdgeIndex::new(material, y0, y0 + hgt, band), UNCUT);
    let b = EdgeIndex::new(centers, y0, y0 + hgt, band);
    let mut inb_grid = Grid::new(x0, y0, x0 + w, y0 + hgt, h);
    inb_grid.fill(&b, 1);
    let inb: Vec<bool> = inb_grid.c.iter().map(|&c| c == 1).collect();
    let room = grid.distance_to(|k| !inb[k]);
    // Material no tool position reaches (corners) is never cut: leave it
    // out, or the load would count it.
    let reach = grid.distance_to(|k| inb[k]);
    for (c, d) in grid.c.iter_mut().zip(&reach) {
        if *c == UNCUT && *d > p.r {
            *c = NONE;
        }
    }
    let step = (p.r / 6.0).max(2.0 * h);
    let n = grid.c.len();
    let mut pl = Planner {
        p,
        grid,
        b,
        inb,
        room,
        blocked: vec![false; n],
        step,
        // Leave room for the raster's error in measuring the load.
        target: p.load - 1.5 * h,
        idle_load: h,
        side: if p.climb { 1.0 } else { -1.0 },
        steps: Vec::new(),
        pos: None,
        max_load: 0.0,
        budget: 50 * (area / (step * p.load)).ceil() as usize + 20_000,
        walls_done: Vec::new(),
        rings: centers
            .iter()
            .map(|r| {
                let mut r = r.clone();
                if !p.climb {
                    r.reverse();
                }
                r
            })
            .collect(),
    };
    let mut out = Plan::default();
    pl.clear(&mut out);
    pl.walls();
    out.left_area = pl.left_area();
    out.max_load = pl.max_load;
    out.steps = pl.steps;
    out
}

/// The start search's raster is this many times coarser.
const COARSE: usize = 4;

/// Raster size limit; larger pockets get coarser cells (and a lower
/// effective target, see `target`).
const MAX_CELLS: f64 = 4.0e6;

fn rot(d: P2, a: f64) -> P2 {
    let (s, c) = a.sin_cos();
    d * c + d.perp() * s
}

impl Planner<'_> {
    fn k(&self, i: usize, j: usize) -> usize {
        j * self.grid.nx + i
    }

    /// Load of moving the tool from `p` to `q`: the uncut material the
    /// step sweeps (cells whose center comes within the tool radius of the
    /// segment, and not already within it at `p`) per unit length — the
    /// measure the engagement check uses on the real moves.
    fn step_load(&self, p: P2, q: P2) -> f64 {
        let len = p.dist(q);
        if len < 1e-12 {
            return 0.0;
        }
        let g = &self.grid;
        let r = self.p.r;
        let n = (q - p) * (r / len);
        let n = n.perp();
        // The band swept by the segment's normal: a parallelogram.
        let quad = [p + n, q + n, q - n, p - n];
        let disk = |c: P2, y: f64| {
            let dy = y - c.y;
            (dy.abs() <= r).then(|| {
                let w = (r * r - dy * dy).sqrt();
                (c.x - w, c.x + w)
            })
        };
        let (y0, y1) = (p.y.min(q.y) - r, p.y.max(q.y) + r);
        let j0 = ((y0 - g.y0) / g.h - 0.5).ceil().max(0.0) as usize;
        let j1 = (((y1 - g.y0) / g.h - 0.5).floor().max(0.0) as usize).min(g.ny - 1);
        let mut count = 0usize;
        for j in j0..=j1 {
            let y = g.y0 + (j as f64 + 0.5) * g.h;
            // The capsule's slice of this row (convex: one interval).
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            for c in [p, q] {
                if let Some((a, b)) = disk(c, y) {
                    lo = lo.min(a);
                    hi = hi.max(b);
                }
            }
            for k in 0..4 {
                let (a, b) = (quad[k], quad[(k + 1) % 4]);
                if (a.y - y) * (b.y - y) <= 0.0 && (a.y - b.y).abs() > 1e-15 {
                    let x = a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y);
                    lo = lo.min(x);
                    hi = hi.max(x);
                }
            }
            if lo > hi {
                continue;
            }
            // Minus what the tool already covers at `p`.
            let old = disk(p, y);
            let i_of = |x: f64| (x - g.x0) / g.h - 0.5;
            let i0 = i_of(lo).ceil().max(0.0) as usize;
            let i1 = (i_of(hi).floor().max(-1.0) as isize).min(g.nx as isize - 1);
            let row = j * g.nx;
            let mut i = i0 as isize;
            while i <= i1 {
                let x = g.x0 + (i as f64 + 0.5) * g.h;
                if let Some((a, b)) = old
                    && x >= a
                    && x <= b
                {
                    // Jump past the old disk.
                    i = (i_of(b).floor() as isize + 1).max(i + 1);
                    continue;
                }
                if g.c[row + i as usize] == UNCUT {
                    count += 1;
                }
                i += 1;
            }
        }
        count as f64 * g.h * g.h / len
    }

    /// Load of a step from `p` turned by `th` (+ = away from the material);
    /// infinite outside the tool-center region.
    fn try_turn(&self, p: P2, d: P2, th: f64, side: f64) -> f64 {
        let nd = rot(d, side * th);
        let q = p + nd * self.step;
        if !self.b.contains(q) {
            return f64::INFINITY;
        }
        self.step_load(p, q)
    }

    /// The turn for the next step and its load, or `None` if every
    /// direction is overloaded or outside.
    fn choose(&self, p: P2, d: P2, side: f64) -> Option<(f64, f64)> {
        let t = self.target;
        let g0 = self.try_turn(p, d, 0.0, side);
        if g0 > t {
            // Turn away from the material until the load is acceptable.
            let mut lo = 0.0;
            let mut hi = None;
            for k in 1..=18 {
                let th = k as f64 * SCAN;
                let g = self.try_turn(p, d, th, side);
                if g <= t {
                    hi = Some((th, g));
                    break;
                }
                lo = th;
            }
            let (mut hi, mut gh) = hi?;
            for _ in 0..BISECT {
                let m = 0.5 * (lo + hi);
                let g = self.try_turn(p, d, m, side);
                if g <= t {
                    (hi, gh) = (m, g);
                } else {
                    lo = m;
                }
            }
            return Some((hi, gh));
        }
        // Turn toward the material as far as the load allows.
        let max_turn = if self.p.min_radius > 0.0 {
            (self.step / self.p.min_radius).min(PI)
        } else {
            PI
        };
        let (mut lo, mut glo) = (0.0, g0);
        let mut best = (0.0, g0);
        let mut k = 1;
        loop {
            let th = -(k as f64 * SCAN).min(max_turn);
            let g = self.try_turn(p, d, th, side);
            if g > t {
                let mut hi = th;
                for _ in 0..BISECT {
                    let m = 0.5 * (lo + hi);
                    let g = self.try_turn(p, d, m, side);
                    if g <= t {
                        (lo, glo) = (m, g);
                    } else {
                        hi = m;
                    }
                }
                return Some((lo, glo));
            }
            if g > best.1 {
                best = (th, g);
            }
            (lo, glo) = (th, g);
            if -th >= max_turn - 1e-12 {
                break;
            }
            k += 1;
        }
        // Under the target all the way round: follow the most material.
        if best.1 >= self.idle_load || g0.is_finite() {
            return Some(if best.1 >= self.idle_load {
                best
            } else {
                (0.0, g0)
            });
        }
        // Straight ahead leaves the region and nothing is left to cut: turn
        // away until inside.
        (1..=18)
            .map(|k| k as f64 * SCAN)
            .map(|th| (th, self.try_turn(p, d, th, side)))
            .find(|(_, g)| g.is_finite())
    }

    /// Walk from `p` along `d`, cutting; returns the points and whether any
    /// material was removed.
    fn walk(&mut self, start: P2, d0: P2) -> (Vec<P2>, bool) {
        let mut pts = vec![start];
        let (mut p, mut d) = (start, d0);
        // Last point whose step removed anything (later ones are dropped).
        let mut last_cut = 0;
        let mut productive = false;
        let mut idle = 0.0;
        let mut hopped = false;
        while self.budget > 0 {
            self.budget -= 1;
            let Some((th, load)) = self.choose(p, d, self.side) else {
                break;
            };
            let nd = rot(d, self.side * th);
            let q = p + nd * self.step;
            let removed = self.grid.cut_capsule(p, q, self.p.r);
            pts.push(q);
            (p, d) = (q, nd);
            if removed > 0 {
                last_cut = pts.len() - 1;
            }
            if removed > 0 && load >= self.idle_load {
                productive = true;
                hopped = false;
                idle = 0.0;
                self.max_load = self.max_load.max(load);
                continue;
            }
            idle += self.step;
            if idle > 2.0 * self.step {
                // Material ran out of sight: feed across cleared space to the
                // nearest material left, once per productive stretch.
                if hopped {
                    break;
                }
                let Some((q, nd)) = self.hop(p) else {
                    break;
                };
                pts.push(q);
                (p, d) = (q, nd);
                hopped = true;
                idle = 0.0;
            }
        }
        pts.truncate(last_cut + 1);
        (pts, productive)
    }

    /// A point next to the nearest uncut material within a few tool radii,
    /// reachable in a straight line without cutting, and the direction to
    /// go on from there.
    fn hop(&self, p: P2) -> Option<(P2, P2)> {
        let (r, h) = (self.p.r, self.grid.h);
        let reach = 3.0 * r;
        let g = &self.grid;
        let lo = g.cell(P2::new((p.x - reach).max(g.x0), (p.y - reach).max(g.y0)))?;
        let top = P2::new(
            g.x0 + (g.nx as f64 - 0.5) * h,
            g.y0 + (g.ny as f64 - 0.5) * h,
        );
        let hi = g.cell(P2::new((p.x + reach).min(top.x), (p.y + reach).min(top.y)))?;
        let mut best: Option<(f64, P2)> = None;
        for j in lo.1..=hi.1 {
            for i in lo.0..=hi.0 {
                if g.c[self.k(i, j)] != UNCUT {
                    continue;
                }
                let m = g.center(i, j);
                let dm = m.dist(p);
                if dm <= reach && best.is_none_or(|(bd, _)| dm < bd) {
                    best = Some((dm, m));
                }
            }
        }
        let (dm, m) = best?;
        if dm <= r + 2.0 * h {
            return None;
        }
        let q = m + (p - m).normalized() * (r + 2.0 * h);
        if !self.b.contains(q) || !self.clear_way(p, q) {
            return None;
        }
        let toward = (m - q).normalized();
        Some((q, rot(toward, self.side * PI / 2.0)))
    }

    /// True if feeding from `a` to `b` cuts no material.
    fn clear_way(&self, a: P2, b: P2) -> bool {
        let g = &self.grid;
        let r = self.p.r;
        let (lo, hi) = (
            P2::new(a.x.min(b.x) - r, a.y.min(b.y) - r),
            P2::new(a.x.max(b.x) + r, a.y.max(b.y) + r),
        );
        let i0 = ((lo.x - g.x0) / g.h).floor().max(0.0) as usize;
        let j0 = ((lo.y - g.y0) / g.h).floor().max(0.0) as usize;
        let i1 = (((hi.x - g.x0) / g.h).floor().max(0.0) as usize).min(g.nx - 1);
        let j1 = (((hi.y - g.y0) / g.h).floor().max(0.0) as usize).min(g.ny - 1);
        let ab = b - a;
        let len2 = ab.dot(ab).max(1e-18);
        for j in j0..=j1 {
            for i in i0..=i1 {
                if g.c[self.k(i, j)] != UNCUT {
                    continue;
                }
                let q = g.center(i, j);
                let t = ((q - a).dot(ab) / len2).clamp(0.0, 1.0);
                if q.dist(a + ab * t) <= r {
                    return false;
                }
            }
        }
        true
    }

    /// Clear everything reachable.
    fn clear(&mut self, out: &mut Plan) {
        let (r, h) = (self.p.r, self.grid.h);
        let mut since_check = 0;
        loop {
            if self.budget == 0 {
                out.stopped_early = true;
                return;
            }
            // Usually the next material is close by: start next to it.
            if let Some(from) = self.pos
                && let Some((start, d, m)) = self.local_start(from)
            {
                if !self.go_and_walk(start, d) {
                    self.block(m, r * 0.5);
                }
                since_check += 1;
                if since_check >= 16 {
                    since_check = 0;
                    if self.walls_can_finish() {
                        return;
                    }
                }
                continue;
            }
            if self.walls_can_finish() {
                return;
            }
            // Otherwise search the whole region (on a coarser raster) for a
            // free tool center next to material.
            match self.far_start() {
                Some((start, d)) => {
                    if !self.go_and_walk(start, d) {
                        self.block(start, r * 0.5);
                    }
                }
                None => {
                    // No way in from cleared space: a new region, or done.
                    let dist = self.grid.distance_to(|k| self.grid.c[k] == UNCUT);
                    let busy = (0..dist.len())
                        .any(|k| self.inb[k] && !self.blocked[k] && dist[k] <= r + h);
                    if !busy {
                        return;
                    }
                    if !self.enter(&dist) {
                        out.no_entry += 1;
                    }
                }
            }
        }
    }

    /// A free tool center (clear of material, not blocked) just beyond the
    /// tool radius from material, nearest the tool, and the direction to
    /// walk from it. Searched on a raster `COARSE` times coarser, then
    /// checked on the fine one.
    fn far_start(&self) -> Option<(P2, P2)> {
        let (r, g) = (self.p.r, &self.grid);
        let f = COARSE;
        let ch = g.h * f as f64;
        let top = (g.x0 + g.nx as f64 * g.h, g.y0 + g.ny as f64 * g.h);
        let cg = Grid::new(g.x0, g.y0, top.0, top.1, ch);
        // A coarse cell holds material if any of its fine cells does.
        let mut uncut = vec![false; cg.nx * cg.ny];
        for j in 0..g.ny {
            for i in 0..g.nx {
                if g.c[self.k(i, j)] == UNCUT {
                    uncut[(j / f) * cg.nx + i / f] = true;
                }
            }
        }
        let dist = cg.distance_to(|k| uncut[k]);
        let here = self.pos;
        let mut cands: Vec<(f64, P2)> = Vec::new();
        for j in 0..cg.ny {
            for i in 0..cg.nx {
                let dk = dist[j * cg.nx + i];
                if dk > r + 1.5 * ch && dk <= r + 4.0 * ch {
                    let c = cg.center(i, j);
                    cands.push((here.map_or(0.0, |p| p.dist(c)), c));
                }
            }
        }
        cands.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, c) in cands {
            let Some((i, j)) = g.cell(c) else { continue };
            let k = self.k(i, j);
            if !self.inb[k] || self.blocked[k] || !self.b.contains(c) || !self.clear_way(c, c) {
                continue;
            }
            let Some(m) = self.nearest_uncut(c, r + 5.0 * ch, false, |_| false) else {
                continue;
            };
            let d = rot((m - c).normalized(), self.side * PI / 2.0);
            return Some((c, d));
        }
        None
    }

    /// A free tool position next to the nearest material left near `from`
    /// (not blocked), the direction to walk from it, and that material.
    fn local_start(&self, from: P2) -> Option<(P2, P2, P2)> {
        let (r, h) = (self.p.r, self.grid.h);
        let mut tried: Vec<P2> = Vec::new();
        for _ in 0..8 {
            // Material inside the tool-center region: what is left between
            // it and the walls is the wall pass's.
            let m = self.nearest_uncut(from, 4.0 * r, true, |q| {
                tried.iter().any(|t| t.dist(q) < 4.0 * h)
            })?;
            tried.push(m);
            let away = from - m;
            if away.len() < 1e-9 {
                continue;
            }
            let q = m + away.normalized() * (r + 2.0 * h);
            if self.b.contains(q) && self.clear_way(q, q) {
                let d = rot((m - q).normalized(), self.side * PI / 2.0);
                return Some((q, d, m));
            }
        }
        None
    }

    /// Nearest uncut, unblocked cell center within `max` of `p` that `skip`
    /// does not exclude (only inside the tool-center region if `interior`),
    /// searching outward ring by ring.
    fn nearest_uncut(
        &self,
        p: P2,
        max: f64,
        interior: bool,
        skip: impl Fn(P2) -> bool,
    ) -> Option<P2> {
        let g = &self.grid;
        let (ci, cj) = g.cell(p)?;
        let kmax = (max / g.h).ceil() as isize + 1;
        let mut best: Option<(f64, P2)> = None;
        for ring in 0..=kmax {
            // Cells on this ring are at least (ring − 1)·h away.
            if let Some((bd, _)) = best
                && (ring as f64 - 1.0) * g.h > bd
            {
                break;
            }
            let mut visit = |i: isize, j: isize| {
                if i < 0 || j < 0 || i as usize >= g.nx || j as usize >= g.ny {
                    return;
                }
                let (i, j) = (i as usize, j as usize);
                let k = self.k(i, j);
                if g.c[k] != UNCUT || self.blocked[k] || (interior && !self.inb[k]) {
                    return;
                }
                let q = g.center(i, j);
                let d = q.dist(p);
                if d <= max && best.is_none_or(|(bd, _)| d < bd) && !skip(q) {
                    best = Some((d, q));
                }
            };
            let (ci, cj) = (ci as isize, cj as isize);
            if ring == 0 {
                visit(ci, cj);
                continue;
            }
            for t in -ring..=ring {
                visit(ci + t, cj - ring);
                visit(ci + t, cj + ring);
            }
            for t in -ring + 1..ring {
                visit(ci - ring, cj + t);
                visit(ci + ring, cj + t);
            }
        }
        best.map(|(_, q)| q)
    }

    /// Move to `start` and walk from there; false if the walk was not
    /// productive (it is still emitted if it removed anything).
    fn go_and_walk(&mut self, start: P2, d: P2) -> bool {
        let (start, d) = self.upstream(start, d);
        // Decide the link before the walk changes the material.
        let link = self.link_step(start);
        let (pts, productive) = self.walk(start, d);
        if pts.len() > 1 {
            self.steps.extend(link);
            self.pos = pts.last().copied();
            self.steps.push(Step::Cut(pts));
        }
        productive
    }

    /// Where the material front through `start` begins: trace it backward
    /// (without cutting) to where the load runs out, so the pass takes the
    /// whole front instead of the tail of it.
    fn upstream(&self, start: P2, d: P2) -> (P2, P2) {
        let back = -self.side;
        let (mut p, mut bd) = (start, -d);
        let mut at = (start, d);
        // A closed front (around an island) is traced once at most.
        let max = (2.0 * PI * (self.p.r + self.p.load) / self.step) as usize + 400;
        for n in 0..max {
            let Some((th, load)) = self.choose(p, bd, back) else {
                break;
            };
            if load < self.idle_load {
                break;
            }
            bd = rot(bd, back * th);
            p = p + bd * self.step;
            if n > 4 && p.dist(start) < self.step {
                break;
            }
            at = (p, -bd);
        }
        // The front's start touches material: back off along the way in
        // until the tool is clear, so getting there (a plunge, or a link)
        // cuts nothing.
        let (mut s, dd) = at;
        let n = (2.0 * self.p.r / self.step).ceil() as usize;
        for _ in 0..n {
            if self.clear_way(s, s) {
                return (s, dd);
            }
            let q = s - dd * self.step;
            if !self.b.contains(q) {
                break;
            }
            s = q;
        }
        if self.clear_way(s, s) {
            (s, dd)
        } else {
            (start, d)
        }
    }

    /// True once all material left within reach lies along the walls and
    /// the final wall pass can take it within the target load.
    fn walls_can_finish(&self) -> bool {
        let r = self.p.r;
        let h = self.grid.h;
        // Material inside the tool-center region, farther than the tool
        // radius from its edge, is out of the wall pass's reach.
        let interior = (0..self.grid.c.len())
            .any(|k| self.grid.c[k] == UNCUT && self.inb[k] && self.room[k] > r - h);
        if interior {
            return false;
        }
        for ring in &self.rings {
            for i in 0..ring.len() {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                let len = a.dist(b);
                if len < 1e-12 {
                    continue;
                }
                let n = (len / self.step).ceil() as usize;
                for k in 1..=n {
                    let from = a + (b - a) * ((k - 1) as f64 / n as f64);
                    let q = a + (b - a) * (k as f64 / n as f64);
                    if self.step_load(from, q) > self.target {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// How to get to `to` at depth from where the tool is: feed across if
    /// close and the way cuts nothing, else travel over.
    fn link_step(&self, to: P2) -> Option<Step> {
        let Some(from) = self.pos else {
            return Some(Step::Travel(to));
        };
        let len = from.dist(to);
        if len < 1e-9 {
            return None;
        }
        let inside = || {
            let n = (len / self.grid.h).ceil() as usize;
            (0..=n).all(|s| self.b.contains(from + (to - from) * (s as f64 / n as f64)))
        };
        Some(
            if len <= self.p.stay_down && inside() && self.clear_way(from, to) {
                Step::Link(to)
            } else {
                Step::Travel(to)
            },
        )
    }

    /// Helix entry where the most room is among material nothing reaches
    /// yet; false (and that area blocked) if the helix does not fit.
    fn enter(&mut self, dist: &[f64]) -> bool {
        let (r, h) = (self.p.r, self.grid.h);
        let mut best: Option<(f64, usize)> = None;
        for k in 0..self.grid.c.len() {
            if self.inb[k]
                && !self.blocked[k]
                && dist[k] <= r + h
                && best.is_none_or(|(rm, _)| self.room[k] > rm)
            {
                best = Some((self.room[k], k));
            }
        }
        let Some((room, k)) = best else {
            return true;
        };
        let e = self.grid.center(k % self.grid.nx, k / self.grid.nx);
        // Material next to cleared space that no walk could take (a corner
        // the turn limit keeps the tool out of) is not a new region: leave
        // it (it is reported as left uncut).
        if self.near_cut(e, r + 3.0 * h) {
            self.block(e, r);
            return true;
        }
        let rh = self.p.helix_r.min(room - h);
        if rh < 2.0 * self.step {
            self.block(e, r);
            return false;
        }
        self.grid.cut_capsule(e, e, rh + r);
        let start = e + P2::new(rh, 0.0);
        // Climb: counter-clockwise, material outside on the right.
        let d = P2::new(0.0, self.side);
        self.steps.push(Step::Helix {
            center: e,
            radius: rh,
        });
        self.steps.push(Step::Link(start));
        self.pos = Some(start);
        let (pts, _) = self.walk(start, d);
        if pts.len() > 1 {
            self.pos = pts.last().copied();
            self.steps.push(Step::Cut(pts));
        }
        true
    }

    /// True if any cleared cell lies within `radius` of `c`.
    fn near_cut(&self, c: P2, radius: f64) -> bool {
        let g = &self.grid;
        let (Some((i0, j0)), Some((i1, j1))) = (
            g.cell(P2::new((c.x - radius).max(g.x0), (c.y - radius).max(g.y0))),
            g.cell(P2::new(
                (c.x + radius).min(g.x0 + (g.nx as f64 - 0.5) * g.h),
                (c.y + radius).min(g.y0 + (g.ny as f64 - 0.5) * g.h),
            )),
        ) else {
            return false;
        };
        (j0..=j1).any(|j| {
            (i0..=i1).any(|i| g.c[self.k(i, j)] == CUT && g.center(i, j).dist(c) <= radius)
        })
    }

    fn block(&mut self, c: P2, radius: f64) {
        let g = &self.grid;
        let (lo, hi) = (c - P2::new(radius, radius), c + P2::new(radius, radius));
        let (Some((i0, j0)), Some((i1, j1))) = (
            g.cell(P2::new(lo.x.max(g.x0), lo.y.max(g.y0))),
            g.cell(P2::new(
                hi.x.min(g.x0 + (g.nx as f64 - 0.5) * g.h),
                hi.y.min(g.y0 + (g.ny as f64 - 0.5) * g.h),
            )),
        ) else {
            return;
        };
        for j in j0..=j1 {
            for i in i0..=i1 {
                if g.center(i, j).dist(c) <= radius.max(g.h) {
                    let k = self.k(i, j);
                    self.blocked[k] = true;
                }
            }
        }
    }

    /// A last pass along the walls and islands (the edge of the tool-center
    /// region), cleaning up what the raster left.
    fn walls(&mut self) {
        for _ in 0..self.rings.len() {
            let here = self.pos.unwrap_or(P2::new(self.grid.x0, self.grid.y0));
            // Nearest ring not yet cut, from its nearest vertex.
            let Some((ri, vi)) = self
                .rings
                .iter()
                .enumerate()
                .filter(|(i, _)| !self.walls_done.contains(i))
                .flat_map(|(i, ring)| ring.iter().enumerate().map(move |(v, q)| (i, v, *q)))
                .min_by(|a, b| here.dist(a.2).total_cmp(&here.dist(b.2)))
                .map(|(i, v, _)| (i, v))
            else {
                return;
            };
            self.walls_done.push(ri);
            let ring = &self.rings[ri];
            let pts: Vec<P2> = (0..=ring.len())
                .map(|k| ring[(vi + k) % ring.len()])
                .collect();
            if let Some(l) = self.link_step(pts[0]) {
                self.steps.push(l);
            }
            for w in pts.windows(2) {
                self.grid.cut_capsule(w[0], w[1], self.p.r);
            }
            self.pos = pts.last().copied();
            self.steps.push(Step::Cut(pts));
        }
    }

    /// Material within the tool's reach still uncut, mm².
    fn left_area(&self) -> f64 {
        let reach = self.grid.distance_to(|k| self.inb[k]);
        let cell = self.grid.h * self.grid.h;
        (0..self.grid.c.len())
            .filter(|&k| self.grid.c[k] == UNCUT && reach[k] <= self.p.r - self.grid.h)
            .count() as f64
            * cell
    }
}
