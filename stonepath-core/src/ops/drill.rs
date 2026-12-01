//! Drill: holes at the centers of selected circles.
//!
//! Cycles are expanded into moves (GRBL has no canned cycles):
//! - Simple: one plunge to depth.
//! - Peck: plunge `q` deeper each time, retracting fully to the feed height
//!   in between; the plunge back down runs at plunge feed (rapids never go
//!   below the feed height).
//! - Chip break: plunge `q` deeper each time with a short `retract` in
//!   between.

use super::{HeightBasis, OpCtx, OpError, resolve_heights_with};
use crate::geom::tol;
use crate::link::{Linker, order_points};
use crate::model::{DrillCycle, DrillOp, Shape};
use crate::toolpath::{MoveKind, ResolvedHeights, Seg, Toolpath};

const EPS: f64 = tol::POINT_EQ_TOL;

pub fn drill(ctx: &OpCtx, op: &DrillOp, warnings: &mut Vec<String>) -> Result<Toolpath, OpError> {
    let c = &op.common;
    let tool = ctx
        .project
        .tool(c.tool_id)
        .ok_or(OpError::UnknownTool(c.tool_id))?;
    if c.geometry_refs.is_empty() && c.model_refs.is_empty() {
        return Err(OpError::Invalid("no geometry selected".into()));
    }
    let step = match op.cycle {
        DrillCycle::Simple => None,
        DrillCycle::Peck { q } | DrillCycle::ChipBreak { q, .. } if q > 0.0 => Some(q),
        _ => return Err(OpError::Invalid("peck depth q must be > 0".into())),
    };
    if let DrillCycle::ChipBreak { retract, .. } = op.cycle
        && (retract.is_nan() || retract <= 0.0)
    {
        return Err(OpError::Invalid("chip-break retract must be > 0".into()));
    }
    if op.dwell.is_nan() || op.dwell < 0.0 {
        return Err(OpError::Invalid("dwell must be ≥ 0 seconds".into()));
    }
    if op.canned_cycles {
        warnings.push(
            "canned cycles are not emitted (GRBL has no G81/G83); the cycle is expanded into moves"
                .into(),
        );
    }

    let mut holes = Vec::new();
    let mut hole_heights = Vec::new();
    let mut not_circles = 0;
    let mut mismatched = 0;
    for prof in &super::selection::selected(ctx, c)? {
        let Shape::Circle { center, radius } = prof.shape else {
            not_circles += 1;
            continue;
        };
        let dia = radius * 2.0;
        if let Some(f) = &op.diameter_filter
            && !(dia >= f.min - EPS && dia <= f.max + EPS)
        {
            continue;
        }
        if (dia - tool.diameter).abs() > tol::DIAMETER_MATCH_TOL {
            mismatched += 1;
        }
        holes.push(center);
        // A hole from a model has its own top and bottom (HoleTop / HoleBottom).
        hole_heights.push(resolve_heights_with(
            &c.heights,
            ctx.setup,
            &HeightBasis::of(prof),
        )?);
    }
    if not_circles > 0 {
        warnings.push(format!(
            "{not_circles} selected profile(s) are not circles and were skipped"
        ));
    }
    if mismatched > 0 {
        warnings.push(format!(
            "{mismatched} hole(s) differ in diameter from the {:.3} mm tool",
            tool.diameter
        ));
    }
    if holes.is_empty() {
        return Err(OpError::Invalid(
            "no circles to drill (check the selection and diameter filter)".into(),
        ));
    }

    // Travel heights clear every hole: the highest of each, the lowest bottom.
    let h = hole_heights
        .iter()
        .skip(1)
        .fold(hole_heights[0], |a, b| ResolvedHeights {
            clearance: a.clearance.max(b.clearance),
            retract: a.retract.max(b.retract),
            feed: a.feed.max(b.feed),
            top: a.top.max(b.top),
            bottom: a.bottom.min(b.bottom),
        });
    let mut linker = Linker::new(h, &tool.feeds, &c.linking, tool.radius());
    let start = ctx.setup.stock.min_corner.xy();
    for i in order_points(&holes, start) {
        let p = holes[i];
        let hh = hole_heights[i];
        let depths = peck_depths(hh.top, hh.bottom, step);
        linker.travel(p);
        for (k, &d) in depths.iter().enumerate() {
            linker.cut_seg(MoveKind::Plunge, Seg::Line { to: p.with_z(d) });
            if k + 1 == depths.len() {
                break;
            }
            let up = match op.cycle {
                DrillCycle::ChipBreak { retract, .. } => (d + retract).min(hh.feed),
                _ => hh.feed,
            };
            linker.push(MoveKind::Retract, Seg::Line { to: p.with_z(up) }, None);
        }
        if op.dwell > 0.0 {
            let at = p.with_z(hh.bottom);
            linker.push(MoveKind::Dwell, Seg::Dwell { at, secs: op.dwell }, None);
        }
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

/// Depths of successive plunges, ending exactly at `bottom`.
fn peck_depths(top: f64, bottom: f64, q: Option<f64>) -> Vec<f64> {
    let Some(q) = q else { return vec![bottom] };
    let mut v = Vec::new();
    let mut z = top - q;
    while z > bottom + EPS {
        v.push(z);
        z -= q;
    }
    v.push(bottom);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::P2;
    use crate::model::*;
    use crate::ops::OpCtx;
    use crate::testutil::*;

    fn drill_op(cycle: DrillCycle) -> DrillOp {
        let mut common = common(vec![2], 0.0);
        common.name = "drill".into();
        common.heights.bottom = HeightRef::new(HeightFrom::ModelTop, -5.0);
        DrillOp {
            common,
            diameter_filter: None,
            cycle,
            dwell: 0.0,
            canned_cycles: false,
        }
    }

    fn run(op: &DrillOp, p: &Project) -> Result<(Toolpath, Vec<String>), OpError> {
        let ctx = OpCtx {
            project: p,
            setup: &p.setups[0],
        };
        let mut w = Vec::new();
        drill(&ctx, op, &mut w).map(|t| (t, w))
    }

    fn plunge_depths(tp: &Toolpath) -> Vec<f64> {
        tp.moves
            .iter()
            .filter(|m| m.kind == MoveKind::Plunge)
            .map(|m| m.seg.end().z)
            .collect()
    }

    #[test]
    fn peck_depths_split_evenly_and_end_at_bottom() {
        assert_eq!(peck_depths(0.0, -5.0, None), vec![-5.0]);
        assert_eq!(peck_depths(0.0, -5.0, Some(2.0)), vec![-2.0, -4.0, -5.0]);
        assert_eq!(peck_depths(0.0, -4.0, Some(2.0)), vec![-2.0, -4.0]);
    }

    #[test]
    fn simple_peck_and_chip_break() {
        let p = plate_project(vec![]);
        let (tp, w) = run(&drill_op(DrillCycle::Simple), &p).unwrap();
        assert!(
            w.iter().any(|m| m.contains("differ")),
            "Ø10 hole, Ø6 tool: {w:?}"
        );
        assert_eq!(plunge_depths(&tp), vec![-5.0]);

        let (tp, _) = run(&drill_op(DrillCycle::Peck { q: 2.0 }), &p).unwrap();
        assert_eq!(plunge_depths(&tp), vec![-2.0, -4.0, -5.0]);
        let retracts: Vec<f64> = tp
            .moves
            .iter()
            .filter(|m| m.kind == MoveKind::Retract)
            .map(|m| m.seg.end().z)
            .collect();
        assert_eq!(
            retracts,
            vec![2.0, 2.0, 10.0],
            "full retract to feed height"
        );

        let (tp, _) = run(
            &drill_op(DrillCycle::ChipBreak {
                q: 2.0,
                retract: 0.5,
            }),
            &p,
        )
        .unwrap();
        let retracts: Vec<f64> = tp
            .moves
            .iter()
            .filter(|m| m.kind == MoveKind::Retract)
            .map(|m| m.seg.end().z)
            .collect();
        assert_eq!(retracts, vec![-1.5, -3.5, 10.0]);
    }

    #[test]
    fn dwell_filter_and_validation() {
        let mut p = plate_project(vec![]);
        let mut op = drill_op(DrillCycle::Simple);
        op.dwell = 0.5;
        op.canned_cycles = true;
        let (tp, w) = run(&op, &p).unwrap();
        assert!(w.iter().any(|m| m.contains("canned")));
        let d = tp.moves.iter().find(|m| m.kind == MoveKind::Dwell).unwrap();
        assert_eq!(
            d.seg,
            Seg::Dwell {
                at: P2::new(25.0, 15.0).with_z(-5.0),
                secs: 0.5
            }
        );

        op.diameter_filter = Some(DiameterRange { min: 1.0, max: 5.0 });
        assert!(run(&op, &p).is_err(), "the Ø10 circle is filtered out");
        op.diameter_filter = None;
        op.common.geometry_refs = vec![1, 2];
        let (_, w) = run(&op, &p).unwrap();
        assert!(w.iter().any(|m| m.contains("not circles")));

        p.setups[0].operations = vec![Operation::Drill(op)];
        let g = crate::generate(&p, 0).unwrap();
        assert!(!crate::validate::has_errors(&g.issues), "{:?}", g.issues);
        assert!(g.gcode.unwrap().contains("G4 P0.5\n"));
    }

    #[test]
    fn holes_are_visited_nearest_first() {
        let mut p = plate_project(vec![]);
        let pts = [(40.0, 25.0), (5.0, 5.0), (40.0, 5.0), (5.0, 25.0)];
        for (i, &(x, y)) in pts.iter().enumerate() {
            p.geometry.push(Profile {
                source: Default::default(),
                z: 0.0,
                hole: None,
                id: 10 + i as u32,
                layer: String::new(),
                shape: Shape::Circle {
                    center: P2::new(x, y),
                    radius: 3.0,
                },
            });
        }
        let mut op = drill_op(DrillCycle::Simple);
        op.common.geometry_refs = vec![10, 11, 12, 13];
        let (tp, _) = run(&op, &p).unwrap();
        let visits: Vec<P2> = tp
            .moves
            .iter()
            .filter(|m| m.kind == MoveKind::Plunge)
            .map(|m| m.seg.end().xy())
            .collect();
        // From the stock corner (-5, -5): around the rectangle, not across it.
        assert_eq!(visits[0], P2::new(5.0, 5.0));
        let total: f64 = visits.windows(2).map(|w| w[0].dist(w[1])).sum();
        assert!((total - 75.0).abs() < 1e-9, "{visits:?}");
    }
}
