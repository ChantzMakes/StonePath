use super::*;
use crate::model::{ContourSide, CutDirection, Operation, TabPlacement, TabShape, Tabs};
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

fn tabs(shape: TabShape) -> Tabs {
    Tabs {
        placement: TabPlacement::Count { count: 4 },
        width: 4.0,
        height: 2.0,
        shape,
    }
}

/// XY length of feed moves at `z` after the plunge to `after_z`.
fn raised_length(tp: &Toolpath, after_z: f64, z: f64) -> f64 {
    let start = tp
        .moves
        .iter()
        .position(|m| m.kind == MoveKind::Plunge && m.seg.end().z == after_z)
        .unwrap();
    let mut len = 0.0;
    for i in start + 1..tp.moves.len() {
        let (from, m) = (tp.moves[i - 1].seg.end(), &tp.moves[i]);
        if m.kind == MoveKind::Feed && m.seg.end().z == z && from.z == z {
            len += match m.seg {
                Seg::Arc { to, center, cw } => crate::geom::Seg2::Arc {
                    to: to.xy(),
                    center,
                    cw,
                }
                .length(from.xy()),
                _ => from.xy().dist(m.seg.end().xy()),
            };
        }
    }
    len
}

#[test]
fn rectangular_tabs_raise_only_passes_below_tab_top() {
    let mut op = contour_op(vec![1], ContourSide::Outside, 0.0);
    op.tabs = Some(tabs(TabShape::Rectangular));
    let (tp, w) = run(op).unwrap();
    assert!(w.is_empty(), "{w:?}");
    // Tab top = floor (-6) + 2 = -4. Four raised runs of width + D = 10 mm.
    assert!((raised_length(&tp, -6.0, -4.0) - 40.0).abs() < 1e-6);
    // The -4 pass is not below the tab top, so it is a plain loop.
    let down_to_floor = tp
        .moves
        .iter()
        .filter(|m| m.kind == MoveKind::Plunge && m.seg.end().z == -6.0)
        .count();
    assert_eq!(down_to_floor, 1 + 4, "level plunge + one step down per tab");
}

#[test]
fn triangular_tabs_ramp_up_and_down() {
    let mut op = contour_op(vec![1], ContourSide::Outside, 0.0);
    op.tabs = Some(Tabs {
        placement: TabPlacement::Spacing { spacing: 50.0 },
        ..tabs(TabShape::Triangular)
    });
    let (tp, _) = run(op).unwrap();
    // Loop length 2·(56 + 36) + 6π ≈ 202.8 → 4 tabs, each peaking at -4.
    let mut z_prev = 0.0;
    let mut peaks = 0;
    for m in &tp.moves {
        let z = m.seg.end().z;
        if m.kind == MoveKind::Feed && z == -4.0 && z_prev < -4.0 {
            peaks += 1;
        }
        if m.kind == MoveKind::Ramp {
            assert!(z <= z_prev + 1e-12, "ramps only go down");
        }
        z_prev = z;
    }
    assert_eq!(peaks, 4);
    assert!(tp.moves.iter().any(|m| m.kind == MoveKind::Ramp));

    // Four 4 mm tabs (+ Ø6 tool) cannot fit around the Ø4 tool-center loop.
    let mut op = contour_op(vec![2], ContourSide::Inside, 0.0);
    op.tabs = Some(tabs(TabShape::Triangular));
    let err = run(op).unwrap_err();
    assert!(err.to_string().contains("do not fit"), "{err}");
}

#[test]
fn inner_profiles_are_cut_before_outer_ones() {
    let (tp, _) = run(contour_op(vec![1, 2], ContourSide::Outside, 0.0)).unwrap();
    let first = feed_moves(&tp)[0].1.seg.end().xy();
    assert!(
        (first.dist(P2::new(25.0, 15.0)) - 8.0).abs() < 1e-6,
        "hole first: {first:?}"
    );
}

#[test]
fn closed_loop_stays_down_between_levels() {
    let mut op = contour_op(vec![2], ContourSide::Inside, 0.0);
    let retracts = |op: &ContourOp| {
        run(op.clone())
            .unwrap()
            .0
            .moves
            .iter()
            .filter(|m| m.kind == MoveKind::Retract)
            .count()
    };
    assert_eq!(retracts(&op), 3);
    op.common.linking.stay_down_distance = 5.0;
    assert_eq!(retracts(&op), 1);
}
