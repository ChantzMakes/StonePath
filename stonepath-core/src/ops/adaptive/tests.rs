use super::plan::{Params, Plan, Step, plan};
use crate::geom::{BoolOp, Join, P2, Ring, boolean, offset, point_in_region, rect};

fn params(load: f64) -> Params {
    Params {
        r: 3.0,
        load,
        min_radius: 0.0,
        climb: true,
        stay_down: 20.0,
        helix_r: 2.0,
    }
}

fn run(material: &[Ring], p: &Params) -> Plan {
    let centers = offset(material, -p.r, Join::Round);
    plan(material, &centers, p)
}

fn assert_clean(pl: &Plan, load: f64) {
    assert!(
        matches!(pl.steps[0], Step::Helix { .. }),
        "{:?}",
        pl.steps.first()
    );
    assert!(pl.max_load <= load, "max load {}", pl.max_load);
    assert!(pl.left_area < 0.1, "left {}", pl.left_area);
    assert!(!pl.stopped_early);
    assert_eq!(pl.no_entry, 0);
}

/// Every point the tool center visits.
fn centers_visited(pl: &Plan) -> Vec<P2> {
    let mut out = Vec::new();
    for s in &pl.steps {
        match s {
            Step::Helix { center, .. } => out.push(*center),
            Step::Travel(p) | Step::Link(p) => out.push(*p),
            Step::Cut(v) => out.extend(v),
        }
    }
    out
}

#[test]
fn plans_a_rectangle_within_the_load() {
    let pl = run(&[rect(0.0, 0.0, 40.0, 30.0)], &params(1.0));
    assert_clean(&pl, 1.0);
    // Long passes, not a crumble of short ones.
    let cuts = pl
        .steps
        .iter()
        .filter(|s| matches!(s, Step::Cut(_)))
        .count();
    assert!(cuts < 200, "{cuts} passes");
}

#[test]
fn clears_around_an_island() {
    let island = rect(15.0, 10.0, 8.0, 8.0);
    let material = boolean(
        BoolOp::Difference,
        &[rect(0.0, 0.0, 40.0, 30.0)],
        std::slice::from_ref(&island),
    );
    let p = params(1.2);
    let pl = run(&material, &p);
    assert_clean(&pl, 1.2);
    // The tool never touches the island.
    let keep_out = offset(&[island], p.r - 0.01, Join::Round);
    for c in centers_visited(&pl) {
        assert!(!point_in_region(c, &keep_out), "{c:?}");
    }
}

#[test]
fn conventional_milling_also_holds_the_load() {
    let p = Params {
        climb: false,
        ..params(1.0)
    };
    let pl = run(&[rect(0.0, 0.0, 30.0, 24.0)], &p);
    assert_clean(&pl, 1.0);
}

#[test]
fn reports_a_region_too_narrow_for_the_helix() {
    // 7.2 wide for a 6 mm tool: tool centers have 0.6 of room, too little
    // for a helix.
    let pl = run(&[rect(0.0, 0.0, 7.2, 30.0)], &params(1.0));
    assert!(pl.no_entry > 0);
    assert!(!pl.steps.iter().any(|s| matches!(s, Step::Helix { .. })));
}

#[test]
fn min_cutting_radius_limits_turns_into_the_material() {
    let p = Params {
        min_radius: 4.0,
        ..params(1.0)
    };
    let pl = run(&[rect(0.0, 0.0, 30.0, 24.0)], &p);
    assert_clean(&pl, 1.0);
    // Inside passes, consecutive steps never turn right (into the
    // material, climb) faster than the radius allows.
    let step = 0.5;
    let max_turn = step / 4.0 + 1e-6;
    for s in &pl.steps {
        let Step::Cut(v) = s else { continue };
        for w in v.windows(3) {
            let (a, b) = (w[1] - w[0], w[2] - w[1]);
            if a.len() < step * 0.9
                || b.len() < step * 0.9
                || (a.len() - step).abs() > 1e-6
                || (b.len() - step).abs() > 1e-6
            {
                continue;
            }
            let turn = a.perp().dot(b).atan2(a.dot(b));
            assert!(turn >= -max_turn, "turn {turn} at {:?}", w[1]);
        }
    }
}

// --- The operation, from the M6 fixture with one thing changed. ---

mod op {
    use crate::model::*;
    use crate::ops::{OpCtx, OpError, generate_op};
    use crate::project_from_json;
    use crate::toolpath::{MoveKind, Seg, Toolpath};

    fn fixture() -> Project {
        project_from_json(include_str!(
            "../../../tests/fixtures/m6_adaptive.stonepath.json"
        ))
        .unwrap()
    }

    fn adaptive(p: &mut Project) -> &mut AdaptiveOp {
        match &mut p.setups[0].operations[0] {
            Operation::Adaptive2D(o) => o,
            _ => unreachable!(),
        }
    }

    fn run(p: &Project) -> (Result<Toolpath, OpError>, Vec<String>) {
        let ctx = OpCtx {
            project: p,
            setup: &p.setups[0],
        };
        let mut w = Vec::new();
        let r = generate_op(&ctx, &p.setups[0].operations[0], &mut w);
        (r, w)
    }

    fn err(p: &Project) -> String {
        run(p).0.unwrap_err().to_string()
    }

    #[test]
    fn needs_a_helix_ramp() {
        let mut p = fixture();
        adaptive(&mut p).common.linking.ramp = Ramp::Plunge;
        assert!(err(&p).contains("helix"), "{}", err(&p));
        adaptive(&mut p).common.linking.ramp = Ramp::Zigzag {
            len: 10.0,
            angle: 3.0,
        };
        assert!(err(&p).contains("helix"));
        adaptive(&mut p).common.linking.ramp = Ramp::Helix {
            dia: 0.0,
            angle: 3.0,
        };
        assert!(err(&p).contains("helix"));
    }

    #[test]
    fn load_must_be_under_the_tool_diameter() {
        let mut p = fixture();
        adaptive(&mut p).optimal_load = 6.0;
        assert!(err(&p).contains("optimal load"), "{}", err(&p));
        adaptive(&mut p).optimal_load = 0.0;
        assert!(err(&p).contains("optimal load"));
        adaptive(&mut p).optimal_load = 1.2;
        adaptive(&mut p).min_cutting_radius = -1.0;
        assert!(err(&p).contains("minimum cutting radius"));
    }

    #[test]
    fn needs_an_endmill() {
        let mut p = fixture();
        p.tools[0].kind = ToolKind::VBit {
            angle: 90.0,
            tip_dia: 0.2,
        };
        assert!(err(&p).contains("endmill"), "{}", err(&p));
    }

    #[test]
    fn warns_about_finishing_passes_and_leads() {
        let mut p = fixture();
        adaptive(&mut p).common.passes.finishing_passes = 1;
        adaptive(&mut p).common.linking.lead_in = Lead::Arc {
            radius: 2.0,
            sweep: 90.0,
        };
        let (r, w) = run(&p);
        r.unwrap();
        assert!(w.iter().any(|w| w.contains("finishing")), "{w:?}");
        assert!(w.iter().any(|w| w.contains("leads")), "{w:?}");
    }

    #[test]
    fn replays_the_plan_at_every_depth() {
        let p = fixture();
        let (r, w) = run(&p);
        assert!(w.is_empty(), "{w:?}");
        let tp = r.unwrap();
        let feeds_at = |z: f64| {
            tp.moves
                .iter()
                .filter(|m| m.kind == MoveKind::Feed && matches!(m.seg, Seg::Line { to } | Seg::Arc { to, .. } if (to.z - z).abs() < 1e-9))
                .count()
        };
        let (a, b) = (feeds_at(-3.0), feeds_at(-6.0));
        assert!(a > 100, "{a}");
        // The same plan; level 1 also feeds over to level 2's entry.
        assert!(a.abs_diff(b) <= 1, "{a} vs {b}");
        // Each level starts with a helix (ramp arcs) and nothing goes
        // below the floor.
        let ramps = tp.moves.iter().filter(|m| m.kind == MoveKind::Ramp).count();
        assert!(ramps >= 2);
        assert!(tp.moves.iter().all(|m| m.seg.end().z >= -6.0 - 1e-9));
    }
}
