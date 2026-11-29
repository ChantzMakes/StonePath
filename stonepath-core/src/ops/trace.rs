//! Trace: the tool center follows the geometry exactly, open or closed,
//! stepping down by `max_stepdown` when it is > 0.

use super::shared::{follow, levels, need_geometry, plain_linking, profile_path, tool_for};
use super::{OpCtx, OpError, resolve_heights};
use crate::link::{Linker, order_points};
use crate::model::TraceOp;
use crate::toolpath::Toolpath;

pub fn trace(ctx: &OpCtx, op: &TraceOp, warnings: &mut Vec<String>) -> Result<Toolpath, OpError> {
    let c = &op.common;
    let tool = tool_for(ctx, c)?;
    need_geometry(c)?;
    let h = resolve_heights(&c.heights, ctx.setup)?;
    let floor = h.bottom + c.passes.stock_to_leave_floor;
    if floor >= h.top {
        return Err(OpError::Invalid("floor stock leaves nothing to cut".into()));
    }
    let zs = levels(h.top, floor, c.passes.max_stepdown)?;
    let linking = plain_linking(&c.linking, "Trace", warnings);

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
