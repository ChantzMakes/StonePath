use super::*;
use crate::geom::{P2, rect};
use crate::model::{HeightFrom, HeightRef, Operation, Profile, Project};
use crate::ops::OpCtx;
use crate::sim::simulate;
use crate::testutil::*;
use crate::toolpath::{MoveKind, Seg};

const HELIX: Ramp = Ramp::Helix {
    dia: 4.0,
    angle: 3.0,
};

fn run(p: &Project, op: &PocketOp) -> Result<(Toolpath, Vec<String>), OpError> {
    let ctx = OpCtx {
        project: p,
        setup: &p.setups[0],
    };
    let mut w = Vec::new();
    pocket(&ctx, op, &mut w).map(|t| (t, w))
}

fn dist_to_rect(q: P2, w: f64, h: f64) -> f64 {
    // Inside: distance to the nearest edge.
    (q.x).min(w - q.x).min(q.y).min(h - q.y)
}

#[test]
fn pocket_with_island_clears_floor_and_spares_island() {
    let op = pocket_op(vec![1, 2], HELIX);
    let p = pocket_project(vec![Operation::Pocket2D(op)]);
    let g = crate::generate(&p, 0).unwrap();
    assert!(g.issues.is_empty(), "{:#?}", g.issues);
    assert!(g.gcode.is_some());

    let hm = simulate(&p.setups[0], &p.tools, &g.toolpaths, 0.1).unwrap();
    let island = P2::new(20.0, 12.0);
    let t = tol::SIM_CHECK_TOL;
    let mut floor_cells = 0;
    for (q, z) in hm.cells() {
        let in_rect = q.x > 0.0 && q.x < 40.0 && q.y > 0.0 && q.y < 24.0;
        let d_island = q.dist(island) - 4.0;
        let corner = (q.x < 3.0 || q.x > 37.0) && (q.y < 3.0 || q.y > 21.0);
        if !in_rect && dist_to_rect(q, 40.0, 24.0) < -t {
            assert_eq!(z, 0.0, "cut outside the pocket at {q:?}");
        } else if d_island < -t {
            assert_eq!(z, 0.0, "cut into the island at {q:?}");
        } else if in_rect && d_island > 0.2 && dist_to_rect(q, 40.0, 24.0) > 0.2 && !corner {
            assert!((z + 4.0).abs() < 1e-9, "floor not reached at {q:?}: {z}");
            floor_cells += 1;
        }
        assert!(z >= -4.0 - 1e-9, "below the floor at {q:?}");
    }
    assert!(floor_cells > 70_000, "{floor_cells}");
}

#[test]
fn helix_entry_ramps_at_the_set_angle() {
    let (tp, w) = run(&pocket_project(vec![]), &pocket_op(vec![1, 2], HELIX)).unwrap();
    assert!(w.is_empty(), "{w:?}");
    let ramps: Vec<_> = tp
        .moves
        .iter()
        .filter(|m| m.kind == MoveKind::Ramp)
        .collect();
    assert!(!ramps.is_empty());
    for m in &ramps {
        let Seg::Arc { to, center, .. } = m.seg else {
            panic!("helix pieces are arcs")
        };
        assert!(
            (to.xy().dist(center) - 2.0).abs() < 1e-9,
            "helix radius = dia/2"
        );
        assert_eq!(m.feed, Some(150.0), "ramp feed");
    }
    // Every level is entered by ramp from the previous level.
    let plunges: Vec<f64> = tp
        .moves
        .iter()
        .filter(|m| m.kind == MoveKind::Plunge)
        .map(|m| m.seg.end().z)
        .collect();
    assert!(
        plunges.iter().all(|&z| z == 0.0 || z == -2.0),
        "{plunges:?}"
    );
}

#[test]
fn narrow_pocket_falls_back_to_zigzag_then_plunge() {
    let mut p = pocket_project(vec![]);
    // 8×20 pocket: the tool-center region is 2 mm wide, too narrow for a
    // Ø1 helix with min_ramp_dia 2.
    p.geometry[0].shape = Shape::Polyline {
        points: rect(0.0, 0.0, 8.0, 20.0),
        closed: true,
    };
    let mut op = pocket_op(vec![1], HELIX);
    op.min_ramp_dia = 2.0;
    let (tp, w) = run(&p, &op).unwrap();
    assert!(w.is_empty(), "{w:?}");
    assert!(
        tp.moves
            .iter()
            .any(|m| m.kind == MoveKind::Ramp && matches!(m.seg, Seg::Line { .. })),
        "zigzag ramp"
    );

    // 7×7: region is a 1×1 square, no ramp fits.
    p.geometry[0].shape = Shape::Polyline {
        points: rect(0.0, 0.0, 7.0, 7.0),
        closed: true,
    };
    let (tp, w) = run(&p, &op).unwrap();
    assert!(w.iter().any(|m| m.contains("plunged")), "{w:?}");
    assert!(tp.moves.iter().all(|m| m.kind != MoveKind::Ramp));
}

#[test]
fn stay_down_between_levels_only_through_cleared_material() {
    let p = pocket_project(vec![]);
    let retracts = |op: &PocketOp| {
        run(&p, op)
            .unwrap()
            .0
            .moves
            .iter()
            .filter(|m| m.kind == MoveKind::Retract)
            .count()
    };
    let mut op = pocket_op(vec![1], HELIX);
    assert_eq!(
        retracts(&op),
        2,
        "one between the two levels, one at the end"
    );
    op.common.linking.stay_down_distance = 100.0;
    assert_eq!(retracts(&op), 1, "stays down between levels");
}

#[test]
fn finishing_pass_runs_last_at_the_wall() {
    let mut op = pocket_op(vec![1], HELIX);
    op.common.passes.finishing_passes = 1;
    op.common.passes.finishing_stepover = 0.5;
    let (tp, _) = run(&pocket_project(vec![]), &op).unwrap();
    let cut: Vec<_> = tp
        .moves
        .iter()
        .filter(|m| m.kind.is_cutting())
        .map(|m| m.seg.end())
        .collect();
    let first_at_wall = cut
        .iter()
        .position(|q| dist_to_rect(q.xy(), 40.0, 24.0) < 3.0 + 1e-6)
        .expect("finishing reaches tool radius from the wall");
    for q in &cut[..first_at_wall] {
        assert!(
            dist_to_rect(q.xy(), 40.0, 24.0) > 3.5 - 1e-6,
            "roughing leaves 0.5 mm"
        );
    }
    for q in &cut[first_at_wall..] {
        assert_eq!(q.z, -4.0, "finishing at final depth");
        assert!(dist_to_rect(q.xy(), 40.0, 24.0) > 3.0 - 1e-6);
    }
}

#[test]
fn nested_profiles_alternate_pocket_and_island() {
    // Square in island in pocket: the innermost square is cut again.
    let mut p = pocket_project(vec![]);
    p.geometry[1].shape = Shape::Circle {
        center: P2::new(20.0, 12.0),
        radius: 10.0,
    };
    p.geometry.push(Profile {
        source: Default::default(),
        z: 0.0,
        hole: None,
        id: 3,
        layer: String::new(),
        shape: Shape::Polyline {
            points: rect(16.0, 8.0, 8.0, 8.0),
            closed: true,
        },
    });
    let region = pocket_region(&[1, 2, 3].map(|i| p.profile(i).unwrap().clone())).unwrap();
    let a = crate::geom::region_area(&region);
    let exact = 40.0 * 24.0 - std::f64::consts::PI * 100.0 + 64.0;
    assert!((a - exact).abs() < 0.1, "{a} vs {exact}");
    assert!(point_in_region(P2::new(20.0, 12.0), &region));
    assert!(!point_in_region(P2::new(20.0, 20.0), &region));
}

#[test]
fn bad_inputs_are_errors() {
    let p = plate_project(vec![]);
    // Profile 3 of the plate project is an open line.
    assert!(matches!(
        run(&p, &pocket_op(vec![3], HELIX)),
        Err(OpError::Invalid(m)) if m.contains("open")
    ));
    let mut op = pocket_op(vec![1], HELIX);
    op.common.passes.stepover = 7.0;
    assert!(run(&p, &op).is_err());
    op.common.passes.stepover = 0.0;
    assert!(run(&p, &op).is_err());
    let mut op = pocket_op(vec![2], HELIX);
    op.common.heights.bottom = HeightRef::new(HeightFrom::ModelTop, -1.0);
    let mut small = p.clone();
    small.tools[0].diameter = 12.0;
    assert!(
        run(&small, &op)
            .unwrap_err()
            .to_string()
            .contains("does not fit")
    );
    let mut op = pocket_op(
        vec![1],
        Ramp::Helix {
            dia: 4.0,
            angle: 0.0,
        },
    );
    op.common.passes.stepover = 2.0;
    assert!(run(&p, &op).is_err(), "zero ramp angle");
}
