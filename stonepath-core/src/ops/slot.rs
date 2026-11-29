//! Slot: full-width slots cut along their center line.
//!
//! A closed profile must be a straight slot as wide as the tool: an obround
//! (round ends), or a rectangle (square ends; the tool leaves round ends,
//! with a warning). Its center line runs between the end centers. Open
//! profiles are taken as center lines themselves. The tool goes back and
//! forth along the line, plunging at the ends, stepping down by
//! `max_stepdown` when it is > 0.

use super::shared::{follow, levels, need_geometry, plain_linking, tool_for};
use super::{OpCtx, OpError, resolve_heights};
use crate::geom::{P2, Path2, fit_polyline, signed_area, tol};
use crate::link::{Linker, order_points};
use crate::model::{Shape, SlotOp};
use crate::toolpath::Toolpath;
use std::f64::consts::PI;

/// How far the measured slot width may differ from the tool diameter, mm.
const WIDTH_TOL: f64 = tol::DIAMETER_MATCH_TOL;
/// Relative area difference accepted when recognizing obround / rectangle.
const SHAPE_TOL: f64 = 0.01;

/// A straight slot recognized from a closed outline.
#[derive(Clone, Debug, PartialEq)]
pub struct SlotShape {
    pub a: P2,
    pub b: P2,
    pub width: f64,
    pub round_ends: bool,
}

/// Recognize a straight slot (obround or rectangle) from a closed outline.
pub fn recognize_slot(points: &[P2]) -> Option<SlotShape> {
    let hull = convex_hull(points);
    if hull.len() < 3 {
        return None;
    }
    // Narrowest direction over the hull's edges.
    let mut best: Option<(f64, P2)> = None;
    for i in 0..hull.len() {
        let e = hull[(i + 1) % hull.len()] - hull[i];
        if e.len() < tol::POINT_EQ_TOL {
            continue;
        }
        let u = e.normalized();
        let v = u.perp();
        let (lo, hi) = extent(&hull, v);
        if best.is_none_or(|(w, _)| hi - lo < w) {
            best = Some((hi - lo, u));
        }
    }
    let (width, u) = best?;
    let v = u.perp();
    let (ulo, uhi) = extent(&hull, u);
    let (vlo, vhi) = extent(&hull, v);
    let len = uhi - ulo;
    if len <= width + tol::POINT_EQ_TOL {
        return None;
    }
    let area = signed_area(points).abs();
    let obround = width * (len - width) + PI * width * width / 4.0;
    let rect = width * len;
    let round_ends = if (area - obround).abs() <= SHAPE_TOL * obround {
        true
    } else if (area - rect).abs() <= SHAPE_TOL * rect {
        false
    } else {
        return None;
    };
    let mid = (vlo + vhi) * 0.5;
    let half = width * 0.5;
    Some(SlotShape {
        a: u * (ulo + half) + v * mid,
        b: u * (uhi - half) + v * mid,
        width,
        round_ends,
    })
}

fn extent(pts: &[P2], d: P2) -> (f64, f64) {
    pts.iter()
        .map(|p| p.dot(d))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        })
}

/// Monotone-chain convex hull, counter-clockwise.
fn convex_hull(points: &[P2]) -> Vec<P2> {
    let mut p: Vec<P2> = points.to_vec();
    p.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    p.dedup_by(|a, b| a.dist(*b) < tol::POINT_EQ_TOL);
    if p.len() < 3 {
        return p;
    }
    let cross = |o: P2, a: P2, b: P2| (a - o).cross(b - o);
    let mut lower: Vec<P2> = Vec::new();
    for &q in &p {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], q) <= 0.0 {
            lower.pop();
        }
        lower.push(q);
    }
    let mut upper: Vec<P2> = Vec::new();
    for &q in p.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], q) <= 0.0 {
            upper.pop();
        }
        upper.push(q);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

pub fn slot(ctx: &OpCtx, op: &SlotOp, warnings: &mut Vec<String>) -> Result<Toolpath, OpError> {
    let c = &op.common;
    let tool = tool_for(ctx, c)?;
    need_geometry(c)?;
    let h = resolve_heights(&c.heights, ctx.setup)?;
    let floor = h.bottom + c.passes.stock_to_leave_floor;
    if floor >= h.top {
        return Err(OpError::Invalid("floor stock leaves nothing to cut".into()));
    }
    let zs = levels(h.top, floor, c.passes.max_stepdown)?;
    let linking = plain_linking(&c.linking, "Slot", warnings);

    let mut lines = Vec::new();
    for &id in &c.geometry_refs {
        let prof = ctx.project.profile(id).ok_or(OpError::UnknownProfile(id))?;
        let path = match &prof.shape {
            Shape::Polyline {
                points,
                closed: false,
            } => fit_polyline(points, tol::ARC_FIT_TOL),
            Shape::Polyline {
                points,
                closed: true,
            } => {
                let s = recognize_slot(points).ok_or_else(|| {
                    OpError::Invalid(format!(
                        "profile {id} is not a straight slot (obround or rectangle)"
                    ))
                })?;
                if (s.width - tool.diameter).abs() > WIDTH_TOL {
                    return Err(OpError::Invalid(format!(
                        "slot {id} is {:.3} wide but T{} is Ø{:.3}; slots must match the tool (use Pocket or Contour for wider ones)",
                        s.width, tool.number, tool.diameter
                    )));
                }
                if !s.round_ends {
                    warnings.push(format!(
                        "slot {id} has square ends; the tool leaves them round (r {:.3})",
                        tool.radius()
                    ));
                }
                Path2::from_polyline(&[s.a, s.b])
            }
            Shape::Circle { .. } => {
                return Err(OpError::Invalid(format!(
                    "profile {id} is a circle; use Drill or Bore for holes"
                )));
            }
        };
        lines.push(path);
    }
    let starts: Vec<P2> = lines.iter().map(|p| p.start).collect();
    let mut linker = Linker::new(h, &tool.feeds, &linking, tool.radius());
    for i in order_points(&starts, ctx.setup.stock.min_corner.xy()) {
        follow(&mut linker, &lines[i], false, &zs);
    }
    Ok(Toolpath {
        tool_id: tool.id,
        rpm: tool.feeds.rpm,
        op_id: c.id,
        op_name: c.name.clone(),
        heights: h,
        moves: linker.finish(),
    })
}
