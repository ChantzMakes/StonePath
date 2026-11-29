//! 2D Chamfer: a V-bit or chamfer mill runs along the top edges of closed
//! profiles so each edge gets a chamfer `chamfer_width` wide (measured
//! horizontally). Holes (profiles inside an odd number of others in the
//! drawing) are chamfered from inside, everything else from outside.
//!
//! With half angle α, tip radius t and extra depth e (`tip_offset`):
//! - the chamfer drops dv = W / tan α at the edge;
//! - the tip runs at top − dv − e, so the tip clears the chamfer's bottom;
//! - the tool center sits d = t + e·tan α off the edge (on the free side),
//!   which puts the cone exactly through the edge at top − dv and through
//!   the surface W in from the edge.
//!
//! The depth is measured below the op's top height (the bottom height is not
//! used).

use super::contour::loops;
use super::engrave::cone_of;
use super::shared::{heights_with_depth, is_hole, need_geometry, tool_for};
use super::{OpCtx, OpError, resolve_heights};
use crate::geom::tol;
use crate::link::{Linker, order_points};
use crate::model::{ChamferOp, ContourSide, CutDirection, Shape};
use crate::toolpath::Toolpath;

pub fn chamfer(
    ctx: &OpCtx,
    op: &ChamferOp,
    warnings: &mut Vec<String>,
) -> Result<Toolpath, OpError> {
    let c = &op.common;
    let tool = tool_for(ctx, c)?;
    need_geometry(c)?;
    let (half, tip) = cone_of(&tool.kind).ok_or_else(|| {
        OpError::Invalid(format!(
            "2D chamfer needs a chamfer mill or V-bit; T{} is not one",
            tool.number
        ))
    })?;
    if !(half > 0.0 && half < std::f64::consts::FRAC_PI_2) {
        return Err(OpError::Invalid(format!(
            "T{} has an invalid angle",
            tool.number
        )));
    }
    let w = op.chamfer_width;
    let e = op.tip_offset;
    if w.is_nan() || w <= 0.0 {
        return Err(OpError::Invalid("chamfer width must be > 0".into()));
    }
    if e.is_nan() || e < 0.0 {
        return Err(OpError::Invalid("tip offset must be 0 or more".into()));
    }
    let dv = w / half.tan();
    let reach = tip + (dv + e) * half.tan();
    if reach > tool.radius() + tol::POINT_EQ_TOL {
        return Err(OpError::Invalid(format!(
            "a {w:.3} mm chamfer with {e:.3} mm tip offset needs a cone Ø{:.3}; T{} is Ø{:.3}",
            2.0 * reach,
            tool.number,
            tool.diameter
        )));
    }
    let d = tip + e * half.tan();
    let h = resolve_heights(&heights_with_depth(&c.heights, dv + e), ctx.setup)?;
    let climb = c.passes.direction == CutDirection::Climb;

    let mut cuts = Vec::new();
    for &id in &c.geometry_refs {
        let prof = ctx.project.profile(id).ok_or(OpError::UnknownProfile(id))?;
        if matches!(prof.shape, Shape::Polyline { closed: false, .. }) {
            return Err(OpError::Invalid(format!(
                "profile {id} is open; 2D chamfer needs closed profiles"
            )));
        }
        let side = if is_hole(prof, ctx.project) {
            ContourSide::Inside
        } else {
            ContourSide::Outside
        };
        cuts.extend(loops(prof, side, d, climb, warnings)?);
    }
    let starts: Vec<_> = cuts.iter().map(|l| l.path.start).collect();
    let mut linker = Linker::new(h, &tool.feeds, &c.linking, tool.radius());
    for i in order_points(&starts, ctx.setup.stock.min_corner.xy()) {
        linker.cut(&cuts[i], h.bottom, warnings);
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
