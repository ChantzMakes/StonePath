//! 2D Adaptive clearing: pocket clearing at a controlled engagement.
//!
//! - Same area as 2D Pocket (closed profiles, nesting → islands), shrunk by
//!   the wall stock to leave.
//! - The planner ([`plan`]) walks the tool so the material removed per unit
//!   of path (the equivalent radial engagement) stays at `optimal_load`,
//!   with the material on the right for climb milling. New regions are
//!   entered by helix (the only full-width cut). A last pass follows the
//!   walls and islands.
//! - The 2D plan is cut at every depth (`max_stepdown`, or one pass).
//! - `min_cutting_radius` limits how sharply the path turns into the
//!   material; turning away is never limited (that would raise the load).

mod grid;
mod plan;

#[cfg(test)]
mod tests;

use super::pocket::pocket_region;
use super::shared::{levels, need_geometry, tool_for};
use super::{OpCtx, OpError, resolve_heights};
use crate::geom::{Join, fit_polyline, offset, tol};
use crate::link::{Entry, Linker};
use crate::model::{AdaptiveOp, CutDirection, Lead, Ramp, ToolKind};
use crate::toolpath::{MoveKind, Seg, Toolpath};
use plan::{Params, Step};

pub fn adaptive(
    ctx: &OpCtx,
    op: &AdaptiveOp,
    warnings: &mut Vec<String>,
) -> Result<Toolpath, OpError> {
    let c = &op.common;
    let tool = tool_for(ctx, c)?;
    need_geometry(c)?;
    if !matches!(tool.kind, ToolKind::FlatEndmill | ToolKind::BallEndmill) {
        return Err(OpError::Invalid(format!(
            "2D adaptive needs an endmill; T{} is not one",
            tool.number
        )));
    }
    let r = tool.radius();
    let load = op.optimal_load;
    if load.is_nan() || load <= 0.0 || load >= tool.diameter {
        return Err(OpError::Invalid(format!(
            "optimal load must be > 0 and less than the tool diameter ({:.3})",
            tool.diameter
        )));
    }
    if op.min_cutting_radius.is_nan() || op.min_cutting_radius < 0.0 {
        return Err(OpError::Invalid(
            "minimum cutting radius must be 0 or more".into(),
        ));
    }
    let (helix_r, angle) = match c.linking.ramp {
        Ramp::Helix { dia, angle } if dia > 0.0 && angle > 0.0 && angle < 90.0 => {
            (dia * 0.5, angle)
        }
        _ => {
            return Err(OpError::Invalid(
                "2D adaptive enters by helix: set a helix ramp (diameter > 0, angle between 0 and 90°)".into(),
            ));
        }
    };
    let p = &c.passes;
    if p.finishing_passes > 0 {
        warnings.push(
            "2D adaptive does not make finishing passes; it leaves the wall stock (finish with a 2D Contour)".into(),
        );
    }
    if !matches!(c.linking.lead_in, Lead::None) || !matches!(c.linking.lead_out, Lead::None) {
        warnings.push("2D adaptive does not use leads".into());
    }
    let h = resolve_heights(&c.heights, ctx, c)?;
    let floor = h.bottom + p.stock_to_leave_floor;
    if floor >= h.top {
        return Err(OpError::Invalid("floor stock leaves nothing to cut".into()));
    }
    let zs = levels(h.top, floor, p.max_stepdown)?;

    let region = pocket_region(&super::selection::selected(ctx, c)?)?;
    let material = if p.stock_to_leave_wall > 0.0 {
        offset(&region, -p.stock_to_leave_wall, Join::Round)
    } else {
        region
    };
    let centers = offset(&material, -r, Join::Round);
    if centers.is_empty() {
        return Err(OpError::Invalid(
            "the tool does not fit inside the pocket".into(),
        ));
    }
    let climb = p.direction == CutDirection::Climb;
    let plan = plan::plan(
        &material,
        &centers,
        &Params {
            r,
            load,
            min_radius: op.min_cutting_radius,
            climb,
            stay_down: c.linking.stay_down_distance,
            helix_r,
        },
    );
    if plan.no_entry > 0 {
        warnings.push(format!(
            "{} area(s) too narrow for a helix entry were left uncut (smaller tool or helix)",
            plan.no_entry
        ));
    }
    if plan.stopped_early {
        warnings.push("adaptive clearing stopped early (step limit); some material is left".into());
    }
    if plan.left_area > 0.01 * r * r {
        warnings.push(format!(
            "about {:.2} mm² within reach of the tool was left uncut",
            plan.left_area
        ));
    }

    let mut linker = Linker::new(h, &tool.feeds, &c.linking, r);
    let mut z_cleared = h.top;
    for &z in &zs {
        for s in &plan.steps {
            match s {
                Step::Helix { center, radius } => linker.enter(
                    *center,
                    z,
                    z_cleared,
                    &Entry::Helix {
                        radius: *radius,
                        angle,
                        cw: !climb,
                    },
                ),
                Step::Travel(q) => {
                    linker.travel(*q);
                    linker.cut_seg(MoveKind::Plunge, Seg::Line { to: q.with_z(z) });
                }
                Step::Link(q) => linker.feed_to(*q),
                Step::Cut(pts) => linker.feed_path(&fit_polyline(pts, tol::ARC_FIT_TOL), z),
            }
        }
        z_cleared = z;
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
