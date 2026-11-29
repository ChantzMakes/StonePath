//! 2D Pocket: clear the area inside the selected closed profiles (profiles
//! nested inside others are islands), level by level.
//!
//! - Tool-center region = pocket shrunk by tool radius + wall stock (+ the
//!   finishing allowance). Roughing rings are inward offsets of it every
//!   `stepover`.
//! - Rings form a tree (a ring and the rings inside it); each level is cut
//!   deepest rings first, working outward, with straight feed connections
//!   between rings. Sibling branches are separate entries.
//! - Entry by helix (shrunk down to `min_ramp_dia` to fit), else zigzag,
//!   else plunge with a warning.
//! - Finishing passes run along the walls and islands at final depth.

use super::{OpCtx, OpError, resolve_heights, z_levels};
use crate::geom::{
    BoolOp, Join, P2, Path2, Ring, bbox, boolean, closest_on_seg, dist_to_rings, fit_ring, offset,
    point_in_region, point_in_ring, ring_edges, segment_in_region, signed_area, tol,
};
use crate::link::{CutLoop, Entry, Linker, order_points};
use crate::model::{CutDirection, Operation, PocketOp, Project, Ramp, Shape};
use crate::toolpath::Toolpath;

const EPS: f64 = tol::POINT_EQ_TOL;

pub fn pocket(ctx: &OpCtx, op: &PocketOp, warnings: &mut Vec<String>) -> Result<Toolpath, OpError> {
    let c = &op.common;
    let tool = ctx
        .project
        .tool(c.tool_id)
        .ok_or(OpError::UnknownTool(c.tool_id))?;
    if tool.diameter <= 0.0 {
        return Err(OpError::Invalid(format!(
            "tool {} has no diameter",
            tool.number
        )));
    }
    let p = &c.passes;
    if !(p.stepover > 0.0 && p.stepover <= tool.diameter) {
        return Err(OpError::Invalid(format!(
            "stepover must be > 0 and at most the tool diameter ({:.3})",
            tool.diameter
        )));
    }
    if p.finishing_passes > 0 && p.finishing_stepover <= 0.0 {
        return Err(OpError::Invalid("finishing stepover must be > 0".into()));
    }
    check_ramp(&c.linking.ramp)?;
    if op.smoothing {
        warnings.push("smoothing is not implemented yet; rings are cut as offset".into());
    }
    let h = resolve_heights(&c.heights, ctx.setup)?;
    let floor = h.bottom + p.stock_to_leave_floor;
    if floor >= h.top {
        return Err(OpError::Invalid("floor stock leaves nothing to cut".into()));
    }
    let zs = z_levels(h.top, floor, p.max_stepdown, true)?;
    let z_final = *zs.last().unwrap();

    let region = pocket_region(ctx.project, &c.geometry_refs)?;
    let wall = tool.radius() + p.stock_to_leave_wall;
    let finish_allow = p.finishing_passes as f64 * p.finishing_stepover;
    let mut level0 = offset(&region, -(wall + finish_allow), Join::Round);
    if level0.is_empty() {
        return Err(OpError::Invalid(
            "the tool does not fit inside the pocket".into(),
        ));
    }
    if op.rest_machining {
        let rest = rest_material(ctx, op, &region, floor, warnings);
        // Tool centers that reach into leftover material (not just touch
        // it), within this op's own tool-center region.
        let reach = offset(&rest, tool.radius() - tol::REST_MIN_WIDTH, Join::Round);
        level0 = boolean(BoolOp::Intersection, &level0, &reach);
        if level0.is_empty() {
            warnings
                .push("rest machining: earlier pockets left nothing this tool can reach".into());
        }
    }
    let climb = p.direction == CutDirection::Climb;

    // One tree of rings per connected tool-center region.
    let trees: Vec<Tree> = components(level0)
        .into_iter()
        .map(|comp| Tree::build(comp, p.stepover))
        .collect();
    let start = ctx.setup.stock.min_corner.xy();
    let entry_pts: Vec<P2> = trees
        .iter()
        .map(|t| t.first_entry_point(p.stepover))
        .collect();

    let mut cutter = Cutter {
        linker: Linker::new(h, &tool.feeds, &c.linking, tool.radius()),
        ramp: &c.linking.ramp,
        min_ramp_dia: op.min_ramp_dia,
        stepover: p.stepover,
        climb,
        start,
        plunge_fallbacks: 0,
    };
    for i in order_points(&entry_pts, start) {
        let mut z_cleared = h.top;
        for &z in &zs {
            cutter.level(&trees[i], z, z_cleared);
            z_cleared = z;
        }
    }

    // Finishing: walls and islands at final depth, outermost allowance last.
    for k in (0..p.finishing_passes).rev() {
        let rings = offset(
            &region,
            -(wall + k as f64 * p.finishing_stepover),
            Join::Round,
        );
        let loops = finishing_loops(&rings, climb);
        let pts: Vec<P2> = loops.iter().map(|l| l.path.start).collect();
        let from = cutter.linker.pos().map_or(start, |q| q.xy());
        for i in order_points(&pts, from) {
            cutter.linker.cut(&loops[i], z_final, warnings);
        }
    }

    if cutter.plunge_fallbacks > 0 {
        warnings.push(format!(
            "ramp did not fit at {} entr{}; plunged instead",
            cutter.plunge_fallbacks,
            if cutter.plunge_fallbacks == 1 {
                "y"
            } else {
                "ies"
            }
        ));
    }
    Ok(Toolpath {
        tool_id: tool.id,
        rpm: tool.feeds.rpm,
        op_id: c.id,
        op_name: c.name.clone(),
        heights: h,
        moves: cutter.linker.finish(),
    })
}

/// Material of `region` that the enabled pockets before `op` in the setup
/// have not cleared down to `floor` (or all of `region` if none did).
fn rest_material(
    ctx: &OpCtx,
    op: &PocketOp,
    region: &[Ring],
    floor: f64,
    warnings: &mut Vec<String>,
) -> Vec<Ring> {
    let mut cleared: Vec<Ring> = Vec::new();
    let mut used = 0;
    let earlier = ctx.setup.operations.iter().take_while(|o| match o {
        Operation::Pocket2D(p) => !std::ptr::eq(p, op),
        _ => true,
    });
    for o in earlier {
        let Operation::Pocket2D(prev) = o else {
            continue;
        };
        let pc = &prev.common;
        if !pc.enabled {
            continue;
        }
        let (Some(t), Ok(hp), Ok(reg)) = (
            ctx.project.tool(pc.tool_id),
            resolve_heights(&pc.heights, ctx.setup),
            pocket_region(ctx.project, &pc.geometry_refs),
        ) else {
            continue;
        };
        if hp.bottom + pc.passes.stock_to_leave_floor > floor + EPS {
            continue;
        }
        let centers = offset(
            &reg,
            -(t.radius() + pc.passes.stock_to_leave_wall),
            Join::Round,
        );
        let swept = offset(&centers, t.radius(), Join::Round);
        cleared = boolean(BoolOp::Union, &cleared, &swept);
        used += 1;
    }
    if used == 0 {
        warnings.push(
            "rest machining: no earlier pocket in this setup reaches this depth; clearing the whole pocket"
                .into(),
        );
        return region.to_vec();
    }
    let left = boolean(BoolOp::Difference, region, &cleared);
    let w = tol::REST_MIN_WIDTH;
    offset(&offset(&left, -w, Join::Round), w, Join::Round)
}

fn check_ramp(r: &Ramp) -> Result<(), OpError> {
    let bad_angle = |a: f64| !(a > 0.0 && a < 90.0);
    match *r {
        Ramp::Plunge => Ok(()),
        Ramp::Helix { dia, angle } if dia > 0.0 && !bad_angle(angle) => Ok(()),
        Ramp::Zigzag { angle, len } if len > 0.0 && !bad_angle(angle) => Ok(()),
        _ => Err(OpError::Invalid(
            "ramp needs a size > 0 and an angle between 0 and 90 degrees".into(),
        )),
    }
}

/// The area to clear: selected closed profiles, where a profile inside an
/// odd number of others is an island. Normalized rings.
pub fn pocket_region(project: &Project, refs: &[u32]) -> Result<Vec<Ring>, OpError> {
    if refs.is_empty() {
        return Err(OpError::Invalid("no geometry selected".into()));
    }
    let mut rings: Vec<Ring> = Vec::new();
    for &id in refs {
        let prof = project.profile(id).ok_or(OpError::UnknownProfile(id))?;
        let mut ring = match &prof.shape {
            Shape::Circle { center, radius } => {
                let mut pts = Path2::circle(*center, *radius, 0.0, false).flatten(tol::CHORD_TOL);
                pts.pop();
                pts
            }
            Shape::Polyline {
                points,
                closed: true,
            } => points.clone(),
            Shape::Polyline { closed: false, .. } => {
                return Err(OpError::Invalid(format!(
                    "profile {id} is open; pockets need closed profiles"
                )));
            }
        };
        if signed_area(&ring) < 0.0 {
            ring.reverse();
        }
        rings.push(ring);
    }
    let oriented: Vec<Ring> = (0..rings.len())
        .map(|i| {
            let depth = (0..rings.len())
                .filter(|&j| j != i && point_in_ring(rings[i][0], &rings[j]))
                .count();
            let mut r = rings[i].clone();
            if depth % 2 == 1 {
                r.reverse();
            }
            r
        })
        .collect();
    Ok(boolean(BoolOp::Union, &oriented, &[]))
}

/// Group normalized rings into regions: each outer with the holes directly
/// inside it.
fn components(rings: Vec<Ring>) -> Vec<Vec<Ring>> {
    let (outers, holes): (Vec<Ring>, Vec<Ring>) =
        rings.into_iter().partition(|r| signed_area(r) > 0.0);
    let mut comps: Vec<Vec<Ring>> = outers.into_iter().map(|o| vec![o]).collect();
    for h in holes {
        let best = comps
            .iter()
            .enumerate()
            .filter(|(_, c)| point_in_ring(h[0], &c[0]))
            .min_by(|a, b| signed_area(&a.1[0]).total_cmp(&signed_area(&b.1[0])))
            .map(|(i, _)| i);
        if let Some(i) = best {
            comps[i].push(h);
        }
    }
    comps
}

struct Node {
    rings: Vec<Ring>,
    children: Vec<usize>,
}

/// Offset rings of one tool-center region; node 0 is the region itself.
struct Tree {
    region: Vec<Ring>,
    nodes: Vec<Node>,
}

impl Tree {
    fn build(region: Vec<Ring>, stepover: f64) -> Tree {
        let mut nodes = vec![Node {
            rings: region.clone(),
            children: Vec::new(),
        }];
        let mut prev: Vec<usize> = vec![0];
        let mut k = 1;
        loop {
            let level = offset(&region, -(k as f64) * stepover, Join::Round);
            if level.is_empty() {
                break;
            }
            let mut cur = Vec::new();
            for comp in components(level) {
                let probe = comp[0][0];
                let parent = prev
                    .iter()
                    .copied()
                    .find(|&n| point_in_region(probe, &nodes[n].rings))
                    .unwrap_or(prev[0]);
                nodes.push(Node {
                    rings: comp,
                    children: Vec::new(),
                });
                let id = nodes.len() - 1;
                nodes[parent].children.push(id);
                cur.push(id);
            }
            prev = cur;
            k += 1;
        }
        Tree { region, nodes }
    }

    /// Where the first level of this tree is entered (its first leaf), used
    /// to order regions.
    fn first_entry_point(&self, stepover: f64) -> P2 {
        let mut n = 0;
        while let Some(&c) = self.nodes[n].children.first() {
            n = c;
        }
        self.entry_point(n, stepover)
    }

    /// Point of node `n`'s area with the most room to ramp: its ring
    /// vertices and those of slightly smaller offsets of it, farthest from
    /// the region boundary.
    fn entry_point(&self, n: usize, stepover: f64) -> P2 {
        let rings = &self.nodes[n].rings;
        let mut cands: Vec<P2> = rings.iter().flatten().copied().collect();
        for f in [0.5, 0.25] {
            cands.extend(offset(rings, -f * stepover, Join::Round).iter().flatten());
        }
        let mut best = cands[0];
        let mut best_d = -1.0;
        for v in cands {
            let d = dist_to_rings(v, &self.region);
            if d > best_d + EPS && point_in_region(v, &self.region) {
                best = v;
                best_d = d;
            }
        }
        best
    }
}

struct Cutter<'a> {
    linker: Linker<'a>,
    ramp: &'a Ramp,
    min_ramp_dia: f64,
    stepover: f64,
    climb: bool,
    start: P2,
    plunge_fallbacks: usize,
}

struct Level<'t> {
    tree: &'t Tree,
    z: f64,
    z_cleared: f64,
    /// The next cut starts a new branch and must ramp in.
    need_entry: bool,
}

impl Cutter<'_> {
    fn here(&self) -> P2 {
        self.linker.pos().map_or(self.start, |p| p.xy())
    }

    fn level(&mut self, tree: &Tree, z: f64, z_cleared: f64) {
        let mut lv = Level {
            tree,
            z,
            z_cleared,
            need_entry: true,
        };
        self.visit(&mut lv, 0);
    }

    /// Cut a node's subtree: children first (nearest first), then its rings.
    fn visit(&mut self, lv: &mut Level, n: usize) {
        let tree = lv.tree;
        let mut kids = tree.nodes[n].children.clone();
        let mut first = true;
        while !kids.is_empty() {
            let here = self.here();
            let k = nearest(&kids, |&c| ring_set_dist(here, &tree.nodes[c].rings));
            let c = kids.remove(k);
            if !first {
                // Between sibling branches lies uncut material: new entry.
                lv.need_entry = true;
            }
            self.visit(lv, c);
            first = false;
        }
        if lv.need_entry {
            // Ramp in at the roomiest point of this (leaf) node, then cut its
            // rings starting with the nearest.
            let e = tree.entry_point(n, self.stepover);
            let entry = self.entry_at(e, &tree.region);
            self.linker.enter(e, lv.z, lv.z_cleared, &entry);
            lv.need_entry = false;
        }
        let mut rings: Vec<&Ring> = tree.nodes[n].rings.iter().collect();
        while !rings.is_empty() {
            let here = self.here();
            let k = nearest(&rings, |r| ring_set_dist(here, std::slice::from_ref(*r)));
            let r = rings.remove(k);
            self.cut_ring(lv, r);
        }
    }

    fn cut_ring(&mut self, lv: &mut Level, ring: &Ring) {
        let mut ring = ring.clone();
        if !self.climb {
            ring.reverse();
        }
        let region = &lv.tree.region;
        let p = nearest_on_ring(&ring, self.here());
        if self.here().dist(p) < tol::POINT_EQ_TOL {
            // Already there (entered at a ring vertex); a zero-length
            // segment on the boundary would fail the region test.
        } else if segment_in_region(self.here(), p, region) {
            self.linker.feed_to(p);
        } else {
            let e = self.entry_at(p, region);
            self.linker.enter(p, lv.z, lv.z_cleared, &e);
        }
        let path = fit_ring(&rotate_to(&ring, p), tol::ARC_FIT_TOL);
        self.linker.feed_path(&path, lv.z);
    }

    /// Ramp that fits at `p` inside the tool-center region.
    fn entry_at(&mut self, p: P2, region: &[Ring]) -> Entry {
        let min_r = (self.min_ramp_dia * 0.5).max(EPS);
        let zigzag_len = match *self.ramp {
            Ramp::Plunge => return Entry::Plunge,
            Ramp::Helix { dia, angle } => {
                let room = if point_in_region(p, region) {
                    dist_to_rings(p, region)
                } else {
                    0.0
                };
                let r = (dia * 0.5).min(room * (1.0 - 1e-6));
                if r >= min_r - EPS {
                    return Entry::Helix {
                        radius: r,
                        angle,
                        cw: !self.climb,
                    };
                }
                (dia, angle)
            }
            Ramp::Zigzag { angle, len } => (len, angle),
        };
        let (len, angle) = zigzag_len;
        if let Some(e) = zigzag_fit(p, region, len, 2.0 * min_r, angle) {
            return e;
        }
        self.plunge_fallbacks += 1;
        Entry::Plunge
    }
}

/// A straight zigzag leg from `p` inside the region: along the nearest
/// boundary edge first, then the compass directions, halving the length down
/// to `min_len`.
fn zigzag_fit(p: P2, region: &[Ring], len: f64, min_len: f64, angle: f64) -> Option<Entry> {
    let (a, b) = region.iter().flat_map(|r| ring_edges(r)).min_by(|e, f| {
        crate::geom::seg_point_dist(p, e.0, e.1)
            .total_cmp(&crate::geom::seg_point_dist(p, f.0, f.1))
    })?;
    let t = (b - a).normalized();
    let mut dirs = vec![t, -t];
    for k in 0..8 {
        dirs.push(P2::from_angle(k as f64 * std::f64::consts::FRAC_PI_4));
    }
    let mut l = len;
    while l >= min_len - EPS {
        for &d in &dirs {
            let q = p + d * l;
            if point_in_region(q, region) && segment_in_region(p, q, region) {
                return Some(Entry::Zigzag {
                    dir: d,
                    len: l,
                    angle,
                });
            }
        }
        l *= 0.5;
    }
    None
}

fn nearest<T>(items: &[T], dist: impl Fn(&T) -> f64) -> usize {
    let mut best = 0;
    for k in 1..items.len() {
        if dist(&items[k]) < dist(&items[best]) {
            best = k;
        }
    }
    best
}

fn ring_set_dist(p: P2, rings: &[Ring]) -> f64 {
    dist_to_rings(p, rings)
}

fn nearest_on_ring(ring: &Ring, p: P2) -> P2 {
    ring_edges(ring)
        .map(|(a, b)| closest_on_seg(p, a, b))
        .fold((ring[0], f64::INFINITY), |best, q| {
            let d = q.dist(p);
            if d < best.1 { (q, d) } else { best }
        })
        .0
}

/// The ring's points starting at `p`, which lies on the ring (inserted if it
/// is not a vertex).
fn rotate_to(ring: &Ring, p: P2) -> Ring {
    let n = ring.len();
    if let Some(i) = ring.iter().position(|q| q.dist(p) <= EPS) {
        return (0..n).map(|k| ring[(i + k) % n]).collect();
    }
    let i = (0..n)
        .min_by(|&a, &b| {
            let da = crate::geom::seg_point_dist(p, ring[a], ring[(a + 1) % n]);
            let db = crate::geom::seg_point_dist(p, ring[b], ring[(b + 1) % n]);
            da.total_cmp(&db)
        })
        .unwrap();
    let mut out = vec![p];
    out.extend((1..=n).map(|k| ring[(i + k) % n]));
    out
}

/// Wall/island loops for one finishing offset. Climb keeps the normalized
/// orientation (outer CCW, islands CW): material is on the right.
fn finishing_loops(rings: &[Ring], climb: bool) -> Vec<CutLoop> {
    rings
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let mut ring = start_mid_longest(r);
            if !climb {
                ring.reverse();
            }
            let path = fit_ring(&ring, tol::ARC_FIT_TOL);
            let others: Vec<Ring> = rings
                .iter()
                .enumerate()
                .filter(|&(j, _)| j != i)
                .map(|(_, r)| r.clone())
                .collect();
            let mut max = 0.4 * dist_to_rings(path.start, &others);
            if signed_area(r) > 0.0 {
                let b = bbox([r]).unwrap();
                max = max.min(0.25 * b.width().min(b.height()));
            }
            CutLoop {
                path,
                free_left: climb,
                max_lead: Some(max),
                tabs: None,
            }
        })
        .collect()
}

/// Ring rotated to start at the middle of its longest edge.
fn start_mid_longest(ring: &[P2]) -> Ring {
    let n = ring.len();
    let best = (0..n)
        .max_by(|&a, &b| {
            let la = ring[a].dist(ring[(a + 1) % n]);
            let lb = ring[b].dist(ring[(b + 1) % n]);
            // Earliest index wins ties, for stable output.
            la.total_cmp(&lb).then(b.cmp(&a))
        })
        .unwrap();
    let mid = (ring[best] + ring[(best + 1) % n]) * 0.5;
    let mut out = vec![mid];
    out.extend((1..=n).map(|k| ring[(best + k) % n]));
    out
}

#[cfg(test)]
mod tests;
