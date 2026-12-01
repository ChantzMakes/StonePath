//! Bore / circular: holes larger than the tool, cut by helical interpolation
//! at the wall.
//!
//! Per hole (selected circles, nearest first): helix down at `pitch` per
//! turn at the roughing radius, one flat turn at the floor, then optionally
//! a finishing turn at the final radius. When the helix leaves no core
//! (radius ≤ tool radius) the tool moves to the hole center before
//! retracting; otherwise it retracts at the wall and a warning reports the
//! core left standing.
//!
//! The helix runs at the cutting feed: its engagement per turn is the pitch,
//! which must not exceed the flute length.

use super::shared::{need_geometry, tool_for};
use super::{HeightBasis, OpCtx, OpError, resolve_heights_with};
use crate::geom::{P2, tol};
use crate::link::{Entry, Linker, order_points};
use crate::model::{BoreOp, CutDirection, Shape};
use crate::toolpath::{MoveKind, ResolvedHeights, Seg, Toolpath};
use std::f64::consts::PI;

const EPS: f64 = tol::POINT_EQ_TOL;

pub fn bore(ctx: &OpCtx, op: &BoreOp, warnings: &mut Vec<String>) -> Result<Toolpath, OpError> {
    let c = &op.common;
    let tool = tool_for(ctx, c)?;
    need_geometry(c)?;
    let p = &c.passes;
    if op.pitch.is_nan() || op.pitch <= 0.0 {
        return Err(OpError::Invalid("pitch must be > 0".into()));
    }
    if op.pitch > tool.flute_length + EPS {
        return Err(OpError::Invalid(format!(
            "pitch {:.3} exceeds the flute length {:.3} of T{}",
            op.pitch, tool.flute_length, tool.number
        )));
    }
    let fin = if op.finishing_pass {
        if p.finishing_stepover.is_nan() || p.finishing_stepover <= 0.0 {
            return Err(OpError::Invalid("finishing stepover must be > 0".into()));
        }
        p.finishing_stepover
    } else {
        0.0
    };
    let cw = p.direction == CutDirection::Conventional;
    if !matches!(c.linking.ramp, crate::model::Ramp::Plunge) {
        warnings.push("bore enters by its own helix; the ramp setting is not used".into());
    }

    struct Hole {
        id: u32,
        center: P2,
        r_final: f64,
        r_rough: f64,
        heights: ResolvedHeights,
        floor: f64,
    }
    let mut holes = Vec::new();
    for prof in &super::selection::selected(ctx, c)? {
        let id = prof.id;
        let Shape::Circle { center, radius } = prof.shape else {
            return Err(OpError::Invalid(format!(
                "profile {id} is not a circle; bore needs circles"
            )));
        };
        let r_final = radius - tool.radius() - p.stock_to_leave_wall;
        let r_rough = r_final - fin;
        if r_rough <= EPS {
            return Err(OpError::Invalid(format!(
                "hole {id} (Ø{:.3}) is too small to bore with T{} Ø{:.3}; use Drill",
                radius * 2.0,
                tool.number,
                tool.diameter
            )));
        }
        // A hole from a model has its own top and bottom (HoleTop / HoleBottom).
        let heights = resolve_heights_with(&c.heights, ctx.setup, &HeightBasis::of(prof))?;
        let floor = heights.bottom + p.stock_to_leave_floor;
        if floor >= heights.top {
            return Err(OpError::Invalid("floor stock leaves nothing to cut".into()));
        }
        holes.push(Hole {
            id,
            center,
            r_final,
            r_rough,
            heights,
            floor,
        });
    }
    let Some(first) = holes.first() else {
        return Err(OpError::Invalid("no geometry selected".into()));
    };
    // Travel heights clear every hole.
    let h = holes
        .iter()
        .skip(1)
        .fold(first.heights, |a, o| ResolvedHeights {
            clearance: a.clearance.max(o.heights.clearance),
            retract: a.retract.max(o.heights.retract),
            feed: a.feed.max(o.heights.feed),
            top: a.top.max(o.heights.top),
            bottom: a.bottom.min(o.heights.bottom),
        });

    let mut cores = Vec::new();
    let mut linker = Linker::new(h, &tool.feeds, &c.linking, tool.radius());
    let starts: Vec<P2> = holes.iter().map(|o| o.center).collect();
    for i in order_points(&starts, ctx.setup.stock.min_corner.xy()) {
        let o = &holes[i];
        let at = |r: f64, a: f64| o.center + P2::from_angle(a) * r;
        let arc = |l: &mut Linker, to: P2, z: f64| {
            l.cut_seg(
                MoveKind::Feed,
                Seg::Arc {
                    to: to.with_z(z),
                    center: o.center,
                    cw,
                },
            )
        };
        let start = at(o.r_rough, 0.0);
        let (top, floor) = (o.heights.top, o.floor);
        linker.enter(start, top, top, &Entry::Plunge);
        // Half turns from the top down to the floor.
        let turns = ((top - floor) / op.pitch - 1e-9).ceil().max(1.0) as usize;
        let n = 2 * turns;
        for k in 1..=n {
            let z = top + (floor - top) * k as f64 / n as f64;
            arc(&mut linker, at(o.r_rough, PI * (k % 2) as f64), z);
        }
        // Flat turn to clean the floor.
        arc(&mut linker, at(o.r_rough, PI), floor);
        arc(&mut linker, start, floor);
        let mut r_end = o.r_rough;
        if fin > 0.0 {
            let out = at(o.r_final, 0.0);
            linker.feed_to(out);
            arc(&mut linker, at(o.r_final, PI), floor);
            arc(&mut linker, out, floor);
            r_end = o.r_final;
        }
        if o.r_rough <= tool.radius() + EPS {
            linker.feed_to(o.center);
        } else {
            // Stepping in would cut the core; retract at the wall.
            let back = at(r_end - fin, 0.0);
            if fin > 0.0 {
                linker.feed_to(back);
            }
            cores.push((o.id, 2.0 * (o.r_rough - tool.radius())));
        }
    }
    if !cores.is_empty() {
        let list: Vec<String> = cores
            .iter()
            .map(|(id, d)| format!("#{id} Ø{d:.3}"))
            .collect();
        warnings.push(format!(
            "hole too large for one ring: a core is left standing in {} (pocket it, or use a larger tool)",
            list.join(", ")
        ));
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
