//! 2D Contour: run the tool along a profile, offset by the tool radius on
//! the chosen side, stepping down in Z.
//!
//! M1 scope: closed profiles Inside / Outside / On, open profiles On.
//! Circles are cut as exact arcs. Tabs and ramps arrive in M3.

use super::{OpCtx, OpError, resolve_heights, z_levels};
use crate::geom::{Join, P2, Path2, bbox, offset, signed_area};
use crate::link::{CutLoop, Linker};
use crate::model::{ContourOp, ContourSide, CutDirection, Profile, Shape};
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
    if op.tabs.is_some() {
        warnings.push("tabs are not implemented yet; cutting without tabs".into());
    }
    let h = resolve_heights(&c.heights, ctx.setup)?;
    let floor = h.bottom + c.passes.stock_to_leave_floor;
    if floor >= h.top {
        return Err(OpError::Invalid("floor stock leaves nothing to cut".into()));
    }
    let zs = z_levels(h.top, floor, c.passes.max_stepdown, op.multiple_depths)?;
    let z_final = *zs.last().unwrap();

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

    let mut linker = Linker::new(h, &tool.feeds, &c.linking);
    for &id in &c.geometry_refs {
        let prof = ctx.project.profile(id).ok_or(OpError::UnknownProfile(id))?;
        let rough = loops(prof, op.side, base + fp as f64 * fs, climb, warnings)?;
        for &z in &zs {
            for l in &rough {
                linker.cut(l, z, warnings);
            }
        }
        for k in (0..fp).rev() {
            for l in &loops(prof, op.side, base + k as f64 * fs, climb, warnings)? {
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
                path: Path2::from_polyline(points),
                free_left: true,
                max_lead: None,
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
                .map(|r| Path2::from_ring(&start_at_longest_edge(r)))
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
