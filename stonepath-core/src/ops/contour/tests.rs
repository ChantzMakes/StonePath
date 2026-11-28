use super::*;
use crate::model::{ContourSide, CutDirection, Operation};
use crate::ops::OpCtx;
use crate::testutil::*;
use crate::toolpath::{MoveKind, Seg};

fn run(op: ContourOp) -> Result<(Toolpath, Vec<String>), OpError> {
    let p = plate_project(vec![]);
    let ctx = OpCtx {
        project: &p,
        setup: &p.setups[0],
    };
    let mut w = Vec::new();
    contour(&ctx, &op, &mut w).map(|t| (t, w))
}

fn dist_to_plate(p: P2) -> f64 {
    let dx = (0.0 - p.x).max(p.x - 50.0).max(0.0);
    let dy = (0.0 - p.y).max(p.y - 30.0).max(0.0);
    dx.hypot(dy)
}

fn feed_moves(tp: &Toolpath) -> Vec<(usize, &crate::toolpath::Move)> {
    tp.moves
        .iter()
        .enumerate()
        .filter(|(_, m)| m.kind == MoveKind::Feed)
        .collect()
}

#[test]
fn outside_rectangle_is_tool_radius_away_at_each_depth() {
    let (tp, w) = run(contour_op(vec![1], ContourSide::Outside, 2.0)).unwrap();
    assert!(w.is_empty(), "{w:?}");
    let mut zs: Vec<f64> = feed_moves(&tp).iter().map(|(_, m)| m.seg.end().z).collect();
    zs.dedup();
    assert_eq!(zs, vec![-2.0, -4.0, -6.0]);
    for (_, m) in feed_moves(&tp) {
        let d = dist_to_plate(m.seg.end().xy());
        assert!(
            (d - 3.0).abs() < 1e-3,
            "feed point {:?} is {d} from plate",
            m.seg.end()
        );
    }
    // Lead moves never come closer than the tool radius either.
    for m in tp
        .moves
        .iter()
        .filter(|m| matches!(m.kind, MoveKind::LeadIn | MoveKind::LeadOut))
    {
        assert!(dist_to_plate(m.seg.end().xy()) >= 3.0 - 1e-3);
    }
}

#[test]
fn outside_climb_runs_clockwise_and_conventional_ccw() {
    let area = |tp: &Toolpath| {
        // Shoelace over the first pass's feed points.
        let pts: Vec<P2> = feed_moves(tp)
            .iter()
            .filter(|(_, m)| m.seg.end().z == -2.0)
            .map(|(_, m)| m.seg.end().xy())
            .collect();
        signed_area(&pts)
    };
    let (climb, _) = run(contour_op(vec![1], ContourSide::Outside, 0.0)).unwrap();
    assert!(area(&climb) < 0.0);
    let mut op = contour_op(vec![1], ContourSide::Outside, 0.0);
    op.common.passes.direction = CutDirection::Conventional;
    let (conv, _) = run(op).unwrap();
    assert!(area(&conv) > 0.0);
}

#[test]
fn inside_circle_is_exact_ccw_arcs() {
    let (tp, _) = run(contour_op(vec![2], ContourSide::Inside, 1.0)).unwrap();
    let feeds = feed_moves(&tp);
    assert_eq!(feeds.len(), 6, "two half arcs × three depths");
    for (_, m) in feeds {
        let Seg::Arc { to, center, cw } = m.seg else {
            panic!("expected arc")
        };
        assert!(!cw, "climb inside = CCW");
        assert_eq!(center, P2::new(25.0, 15.0));
        assert!((to.xy().dist(center) - 2.0).abs() < 1e-12);
    }
}

#[test]
fn inside_lead_is_clamped_to_fit_small_hole() {
    let (_, w) = run(contour_op(vec![2], ContourSide::Inside, 3.0)).unwrap();
    assert!(w.iter().any(|m| m.contains("reduced")), "{w:?}");
}

#[test]
fn tool_too_big_for_hole_is_an_error() {
    let mut p = plate_project(vec![]);
    p.tools[0].diameter = 12.0;
    let ctx = OpCtx {
        project: &p,
        setup: &p.setups[0],
    };
    let err = contour(
        &ctx,
        &contour_op(vec![2], ContourSide::Inside, 0.0),
        &mut vec![],
    )
    .unwrap_err();
    assert!(matches!(err, OpError::Invalid(m) if m.contains("does not fit")));
}

#[test]
fn finishing_pass_runs_once_at_final_depth() {
    let mut op = contour_op(vec![2], ContourSide::Inside, 0.0);
    op.common.passes.finishing_passes = 1;
    op.common.passes.finishing_stepover = 0.5;
    let (tp, _) = run(op).unwrap();
    let radii: Vec<(f64, f64)> = feed_moves(&tp)
        .iter()
        .map(|(_, m)| {
            let Seg::Arc { to, center, .. } = m.seg else {
                panic!()
            };
            (to.z, (to.xy().dist(center) * 1000.0).round() / 1000.0)
        })
        .collect();
    // Roughing at r = 5 - 3 - 0.5 = 1.5 for three levels, finishing at r = 2.
    assert_eq!(
        radii,
        vec![
            (-2.0, 1.5),
            (-2.0, 1.5),
            (-4.0, 1.5),
            (-4.0, 1.5),
            (-6.0, 1.5),
            (-6.0, 1.5),
            (-6.0, 2.0),
            (-6.0, 2.0)
        ]
    );
}

#[test]
fn open_profile_rules() {
    let err = run(contour_op(vec![3], ContourSide::Outside, 0.0)).unwrap_err();
    assert!(matches!(err, OpError::Invalid(_)));
    let err = run(contour_op(vec![3], ContourSide::Left, 0.0)).unwrap_err();
    assert!(matches!(err, OpError::Unsupported(_)));
    let (tp, _) = run(contour_op(vec![3], ContourSide::On, 0.0)).unwrap();
    assert_eq!(feed_moves(&tp).len(), 3);
}

#[test]
fn starts_at_clearance_and_ends_at_clearance() {
    let (tp, _) = run(contour_op(vec![1, 2], ContourSide::Outside, 2.0)).unwrap();
    let first = tp.moves.first().unwrap();
    assert_eq!(first.kind, MoveKind::Rapid);
    assert_eq!(first.seg.end().z, 10.0);
    assert_eq!(tp.moves.last().unwrap().seg.end().z, 10.0);
}

#[test]
fn whole_pipeline_validates_clean() {
    let p = plate_project(vec![
        Operation::Contour2D(contour_op(vec![2], ContourSide::Inside, 1.0)),
        Operation::Contour2D(contour_op(vec![1], ContourSide::Outside, 2.0)),
    ]);
    let g = crate::generate(&p, 0).unwrap();
    assert!(g.issues.is_empty(), "{:?}", g.issues);
    assert!(g.gcode.is_some());
}
