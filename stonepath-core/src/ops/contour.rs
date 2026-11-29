//! 2D Contour: run the tool along a profile, offset by the tool radius on
//! the chosen side, stepping down in Z.
//!
//! Closed profiles Inside / Outside / On, open profiles On. Circles are cut
//! as exact arcs; offset polygons are arc-fitted. Profiles are ordered inner
//! before outer, nearest first. Tabs raise the deeper passes.

use super::{OpCtx, OpError, resolve_heights, z_levels};
use crate::geom::{
    Join, P2, Path2, bbox, fit_polyline, fit_ring, offset, point_in_ring, signed_area, tol,
};
use crate::link::{CutLoop, Linker, TabCut, order_points};
use crate::model::{
    ContourOp, ContourSide, CutDirection, Profile, Ramp, Shape, TabPlacement, TabShape, Tabs,
};
use crate::toolpath::Toolpath;

pub fn contour(
    ctx: &OpCtx,
    op: &ContourOp,
    warnings: &mut Vec<String>,
) -> Result<Toolpath, OpError> {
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
    if c.geometry_refs.is_empty() {
        return Err(OpError::Invalid("no geometry selected".into()));
    }
    if !matches!(c.linking.ramp, Ramp::Plunge) {
        warnings.push("ramp entry is used by 2D Pocket only; this contour plunges".into());
    }
    let h = resolve_heights(&c.heights, ctx.setup)?;
    let floor = h.bottom + c.passes.stock_to_leave_floor;
    if floor >= h.top {
        return Err(OpError::Invalid("floor stock leaves nothing to cut".into()));
    }
    let zs = z_levels(h.top, floor, c.passes.max_stepdown, op.multiple_depths)?;
    let z_final = *zs.last().unwrap();
    let tabs = match &op.tabs {
        Some(t) => Some(check_tabs(t, floor, h.top, tool.diameter)?),
        None => None,
    };

    let p = &c.passes;
    let (fp, fs) = if op.side == ContourSide::On {
        (0, 0.0)
    } else {
        (p.finishing_passes, p.finishing_stepover)
    };
    if fp > 0 && fs <= 0.0 {
        return Err(OpError::Invalid("finishing stepover must be > 0".into()));
    }
    let base = tool.radius() + p.stock_to_leave_wall;
    let climb = p.direction == CutDirection::Climb;

    // Per profile: roughing loops, then finishing loops (outermost last).
    struct Job {
        rough: Vec<CutLoop>,
        finish: Vec<Vec<CutLoop>>,
        depth: usize,
    }
    let mut jobs = Vec::new();
    for &id in &c.geometry_refs {
        let prof = ctx.project.profile(id).ok_or(OpError::UnknownProfile(id))?;
        let mut l = |d: f64| -> Result<Vec<CutLoop>, OpError> {
            let mut v = loops(prof, op.side, d, climb, warnings)?;
            if let Some(spec) = &tabs {
                for cl in &mut v {
                    cl.tabs = Some(place_tabs(&cl.path, spec, id)?);
                }
            }
            Ok(v)
        };
        let rough = l(base + fp as f64 * fs)?;
        let finish = (0..fp)
            .rev()
            .map(|k| l(base + k as f64 * fs))
            .collect::<Result<_, _>>()?;
        let depth = nesting_depth(prof, ctx.project, &c.geometry_refs);
        jobs.push(Job {
            rough,
            finish,
            depth,
        });
    }

    // Inner profiles before the ones around them, nearest first within a level.
    let start = ctx.setup.stock.min_corner.xy();
    let mut order = Vec::new();
    let max_depth = jobs.iter().map(|j| j.depth).max().unwrap_or(0);
    for d in (0..=max_depth).rev() {
        let ids: Vec<usize> = (0..jobs.len()).filter(|&i| jobs[i].depth == d).collect();
        let pts: Vec<P2> = ids.iter().map(|&i| jobs[i].rough[0].path.start).collect();
        let from = order
            .last()
            .map_or(start, |&i: &usize| jobs[i].rough[0].path.start);
        order.extend(order_points(&pts, from).into_iter().map(|k| ids[k]));
    }

    let mut linker = Linker::new(h, &tool.feeds, &c.linking, tool.radius());
    for &i in &order {
        let job = &jobs[i];
        for &z in &zs {
            for l in &job.rough {
                linker.cut(l, z, warnings);
            }
        }
        for set in &job.finish {
            for l in set {
                linker.cut(l, z_final, warnings);
            }
        }
    }

    Ok(Toolpath {
        tool_id: tool.id,
        rpm: tool.feeds.rpm,
        op_name: c.name.clone(),
        heights: h,
        moves: linker.finish(),
    })
}

struct TabSpec {
    placement: TabPlacement,
    /// Raised length along the tool-center path: tab width + tool diameter.
    path_width: f64,
    top_z: f64,
    triangular: bool,
}

fn check_tabs(t: &Tabs, floor: f64, top: f64, tool_dia: f64) -> Result<TabSpec, OpError> {
    if !(t.width > 0.0 && t.height > 0.0) {
        return Err(OpError::Invalid("tab width and height must be > 0".into()));
    }
    let top_z = floor + t.height;
    if top_z >= top {
        return Err(OpError::Invalid(format!(
            "tab height {:.3} reaches the top of the cut",
            t.height
        )));
    }
    match t.placement {
        TabPlacement::Count { count: 0 } => {
            return Err(OpError::Invalid("tab count must be ≥ 1".into()));
        }
        TabPlacement::Spacing { spacing } if spacing.is_nan() || spacing <= 0.0 => {
            return Err(OpError::Invalid("tab spacing must be > 0".into()));
        }
        _ => {}
    }
    Ok(TabSpec {
        placement: t.placement.clone(),
        path_width: t.width + tool_dia,
        top_z,
        triangular: t.shape == TabShape::Triangular,
    })
}

/// Tabs centered at (i + ½)·L/n along the path, so none sits on the start
/// point where the leads are.
fn place_tabs(path: &Path2, spec: &TabSpec, id: u32) -> Result<TabCut, OpError> {
    let len = path.length();
    let n = match spec.placement {
        TabPlacement::Count { count } => count as usize,
        TabPlacement::Spacing { spacing } => ((len / spacing).round() as usize).max(1),
    };
    let pitch = len / n as f64;
    if spec.path_width >= pitch {
        return Err(OpError::Invalid(format!(
            "profile {id}: {n} tab(s) of {:.3} mm (tab + tool diameter) do not fit along {len:.3} mm",
            spec.path_width
        )));
    }
    let half = spec.path_width * 0.5;
    Ok(TabCut {
        intervals: (0..n)
            .map(|i| {
                let m = (i as f64 + 0.5) * pitch;
                (m - half, m + half)
            })
            .collect(),
        top_z: spec.top_z,
        triangular: spec.triangular,
    })
}

/// How many other selected closed profiles enclose this one.
fn nesting_depth(prof: &Profile, project: &crate::model::Project, refs: &[u32]) -> usize {
    let Some(p) = probe_point(prof) else { return 0 };
    refs.iter()
        .filter(|&&id| id != prof.id)
        .filter_map(|&id| project.profile(id))
        .filter(|o| match &o.shape {
            Shape::Circle { center, radius } => p.dist(*center) < *radius,
            Shape::Polyline {
                points,
                closed: true,
            } => point_in_ring(p, points),
            _ => false,
        })
        .count()
}

fn probe_point(prof: &Profile) -> Option<P2> {
    match &prof.shape {
        Shape::Circle { center, radius } => Some(*center + P2::new(*radius, 0.0)),
        Shape::Polyline { points, .. } => points.first().copied(),
    }
}

/// Cut loops for one profile at tool-center offset `d` (≥ 0) from the profile.
fn loops(
    prof: &Profile,
    side: ContourSide,
    d: f64,
    climb: bool,
    warnings: &mut Vec<String>,
) -> Result<Vec<CutLoop>, OpError> {
    let id = prof.id;
    let paths: Vec<Path2> = match (&prof.shape, side) {
        (Shape::Polyline { closed: false, .. }, ContourSide::Inside | ContourSide::Outside) => {
            return Err(OpError::Invalid(format!(
                "profile {id} is open; Inside/Outside need a closed profile"
            )));
        }
        (_, ContourSide::Left | ContourSide::Right) => {
            return Err(OpError::Unsupported(
                "Left/Right contour sides (open-profile offsets)".into(),
            ));
        }
        (
            Shape::Polyline {
                points,
                closed: false,
            },
            ContourSide::On,
        ) => {
            // Open chain: cut as drawn; direction setting does not apply.
            return Ok(vec![CutLoop {
                path: fit_polyline(points, tol::ARC_FIT_TOL),
                free_left: true,
                max_lead: None,
                tabs: None,
            }]);
        }
        (Shape::Circle { center, radius }, _) => {
            let r = match side {
                ContourSide::Inside => radius - d,
                ContourSide::Outside => radius + d,
                _ => *radius,
            };
            if r <= crate::geom::tol::POINT_EQ_TOL {
                return Err(OpError::Invalid(format!(
                    "tool does not fit inside circle profile {id} (Ø{:.3})",
                    radius * 2.0
                )));
            }
            vec![Path2::circle(*center, r, 0.0, false)]
        }
        (
            Shape::Polyline {
                points,
                closed: true,
            },
            _,
        ) => {
            let mut ring = points.clone();
            if signed_area(&ring) < 0.0 {
                ring.reverse();
            }
            let rings = match side {
                ContourSide::On => vec![ring],
                ContourSide::Inside => offset(&[ring], -d, Join::Round),
                _ => offset(&[ring], d, Join::Round),
            };
            let (outers, holes): (Vec<_>, Vec<_>) =
                rings.into_iter().partition(|r| signed_area(r) > 0.0);
            if !holes.is_empty() {
                warnings.push(format!(
                    "profile {id}: {} enclosed region(s) of the offset are too narrow for the tool and were skipped",
                    holes.len()
                ));
            }
            if outers.is_empty() {
                return Err(OpError::Invalid(format!(
                    "tool does not fit inside profile {id}"
                )));
            }
            outers
                .iter()
                .map(|r| fit_ring(&start_at_longest_edge(r), tol::ARC_FIT_TOL))
                .collect()
        }
    };

    // Base paths are CCW. Climb: outside CW, inside CCW (material on the right).
    Ok(paths
        .into_iter()
        .map(|p| {
            let want_ccw = match side {
                ContourSide::Outside => !climb,
                _ => climb,
            };
            let path = if want_ccw { p } else { p.reversed() };
            let ccw = path.signed_area() > 0.0;
            let free_left = match side {
                ContourSide::Inside => ccw,
                ContourSide::Outside => !ccw,
                _ => true,
            };
            let max_lead = (side == ContourSide::Inside).then(|| inside_lead_limit(&path));
            CutLoop {
                path,
                free_left,
                max_lead,
                tabs: None,
            }
        })
        .collect())
}

/// Leads inside a loop must stay well clear of the opposite wall.
fn inside_lead_limit(path: &Path2) -> f64 {
    let mut pts = vec![path.start];
    pts.extend(path.segs.iter().map(|s| s.end()));
    // Circles: include the arc extremes via their centers.
    for s in &path.segs {
        if let crate::geom::Seg2::Arc { center, .. } = s {
            let r = path.start.dist(*center);
            pts.extend([
                P2::new(center.x + r, center.y),
                P2::new(center.x - r, center.y),
            ]);
            pts.extend([
                P2::new(center.x, center.y + r),
                P2::new(center.x, center.y - r),
            ]);
        }
    }
    let b = bbox([&pts]).unwrap();
    0.25 * b.width().min(b.height())
}

/// Rotate a ring so it starts at the midpoint of its longest edge (a straight
/// run is the best place for a tangent lead).
fn start_at_longest_edge(ring: &[P2]) -> Vec<P2> {
    let n = ring.len();
    let mut best = 0;
    let mut best_len = -1.0;
    for i in 0..n {
        let l = ring[i].dist(ring[(i + 1) % n]);
        if l > best_len + 1e-9 {
            best = i;
            best_len = l;
        }
    }
    let mid = (ring[best] + ring[(best + 1) % n]) * 0.5;
    let mut out = Vec::with_capacity(n + 1);
    out.push(mid);
    for k in 1..=n {
        out.push(ring[(best + k) % n]);
    }
    out
}

#[cfg(test)]
mod tests;
