//! Engrave: a V-bit follows the geometry. The depth comes from the wanted
//! width at the surface — depth = (width − tip) / 2 / tan(angle / 2) — or is
//! given directly, and is measured below the op's top height (the bottom
//! height is not used).

use super::shared::{
    follow, heights_with_depth, levels, need_geometry, plain_linking, profile_path, tool_for,
};
use super::{OpCtx, OpError, resolve_heights};
use crate::geom::tol;
use crate::link::{Linker, order_points};
use crate::model::{EngraveOp, EngraveTarget, ToolKind};
use crate::toolpath::Toolpath;

/// Half angle (radians) and tip radius of a cone tool.
pub(super) fn cone_of(kind: &ToolKind) -> Option<(f64, f64)> {
    match *kind {
        ToolKind::VBit { angle, tip_dia } => Some(((angle * 0.5).to_radians(), tip_dia * 0.5)),
        ToolKind::Chamfer { angle } => Some(((angle * 0.5).to_radians(), 0.0)),
        _ => None,
    }
}

pub fn engrave(
    ctx: &OpCtx,
    op: &EngraveOp,
    warnings: &mut Vec<String>,
) -> Result<Toolpath, OpError> {
    let c = &op.common;
    let tool = tool_for(ctx, c)?;
    need_geometry(c)?;
    let (half, tip) = cone_of(&tool.kind).ok_or_else(|| {
        OpError::Invalid(format!(
            "engraving needs a V-bit or chamfer tool; T{} is not one",
            tool.number
        ))
    })?;
    if !(half > 0.0 && half < std::f64::consts::FRAC_PI_2) {
        return Err(OpError::Invalid(format!(
            "T{} has an invalid angle",
            tool.number
        )));
    }
    let depth = match op.target {
        EngraveTarget::Width { width } => {
            if width.is_nan() || width <= 2.0 * tip {
                return Err(OpError::Invalid(format!(
                    "engrave width must be more than the tip width {:.3}",
                    2.0 * tip
                )));
            }
            (width * 0.5 - tip) / half.tan()
        }
        EngraveTarget::Depth { depth } => depth,
    };
    if depth.is_nan() || depth <= 0.0 {
        return Err(OpError::Invalid("engrave depth must be > 0".into()));
    }
    // Deepest the cone reaches before the full diameter.
    let cone_depth = (tool.radius() - tip) / half.tan();
    if depth > cone_depth + tol::POINT_EQ_TOL {
        return Err(OpError::Invalid(format!(
            "depth {depth:.3} is deeper than the V of T{} ({cone_depth:.3}); the cut would be wider than the tool",
            tool.number
        )));
    }
    let h = resolve_heights(&heights_with_depth(&c.heights, depth), ctx.setup)?;
    let zs = levels(h.top, h.bottom, c.passes.max_stepdown)?;
    let linking = plain_linking(&c.linking, "Engrave", warnings);

    let mut paths = Vec::new();
    for &id in &c.geometry_refs {
        paths.push(profile_path(
            ctx.project.profile(id).ok_or(OpError::UnknownProfile(id))?,
        ));
    }
    let starts: Vec<_> = paths.iter().map(|(p, _)| p.start).collect();
    let mut linker = Linker::new(h, &tool.feeds, &linking, tool.radius());
    for i in order_points(&starts, ctx.setup.stock.min_corner.xy()) {
        follow(&mut linker, &paths[i].0, paths[i].1, &zs);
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
