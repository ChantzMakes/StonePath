//! Unit tests for the M5 operations (Bore, Slot, Trace, Engrave, 2D Chamfer,
//! rest machining), each starting from its fixture with one thing changed.

use super::slot::recognize_slot;
use super::{OpCtx, OpError, generate_op};
use crate::geom::{P2, P3};
use crate::model::*;
use crate::toolpath::{MoveKind, Seg, Toolpath};
use crate::{generate, project_from_json};
use std::f64::consts::PI;

fn fixture(name: &str) -> Project {
    let json = match name {
        "bore" => include_str!("../../tests/fixtures/m5_bore.stonepath.json"),
        "slot" => include_str!("../../tests/fixtures/m5_slot.stonepath.json"),
        "trace" => include_str!("../../tests/fixtures/m5_trace.stonepath.json"),
        "engrave" => include_str!("../../tests/fixtures/m5_engrave.stonepath.json"),
        "chamfer" => include_str!("../../tests/fixtures/m5_chamfer.stonepath.json"),
        "rest" => include_str!("../../tests/fixtures/m5_rest.stonepath.json"),
        _ => unreachable!(),
    };
    project_from_json(json).unwrap()
}

fn op_mut(p: &mut Project, i: usize) -> &mut Operation {
    &mut p.setups[0].operations[i]
}

fn common_mut(op: &mut Operation) -> &mut OpCommon {
    match op {
        Operation::Bore(o) => &mut o.common,
        Operation::Slot(o) => &mut o.common,
        Operation::Trace(o) => &mut o.common,
        Operation::Engrave(o) => &mut o.common,
        Operation::Chamfer2D(o) => &mut o.common,
        Operation::Pocket2D(o) => &mut o.common,
        _ => unreachable!(),
    }
}

fn tool_mut(p: &mut Project, id: u32) -> &mut Tool {
    p.tools.iter_mut().find(|t| t.id == id).unwrap()
}

fn run(p: &Project, i: usize) -> (Result<Toolpath, OpError>, Vec<String>) {
    let ctx = OpCtx {
        project: p,
        setup: &p.setups[0],
    };
    let mut w = Vec::new();
    let r = generate_op(&ctx, &p.setups[0].operations[i], &mut w);
    (r, w)
}

fn ok(p: &Project, i: usize) -> (Toolpath, Vec<String>) {
    let (r, w) = run(p, i);
    (r.unwrap(), w)
}

fn err(p: &Project, i: usize) -> String {
    run(p, i).0.unwrap_err().to_string()
}

/// Start point of every move, paired with the move.
fn with_starts(tp: &Toolpath) -> Vec<(P3, &crate::toolpath::Move)> {
    let Some(first) = tp.moves.first() else {
        return Vec::new();
    };
    let mut from = first.seg.end();
    tp.moves
        .iter()
        .map(|m| {
            let s = from;
            from = m.seg.end();
            (s, m)
        })
        .collect()
}

fn feed_moves(tp: &Toolpath) -> impl Iterator<Item = (P3, &crate::toolpath::Move)> {
    with_starts(tp)
        .into_iter()
        .filter(|(_, m)| !m.kind.is_rapid())
}

const EPS: f64 = 1e-9;

// ------------------------------------------------------------------ slot ----

fn obround(a: P2, b: P2, w: f64, n: usize) -> Vec<P2> {
    let u = (b - a).normalized();
    let v = u.perp();
    let r = w * 0.5;
    let base = v.y.atan2(v.x);
    let mut pts = Vec::new();
    // End b: from +v around through +u to −v; end a: −v through −u to +v.
    for (c, start) in [(b, base), (a, base + PI)] {
        for i in 0..=n {
            let t = start - PI * (i as f64) / (n as f64);
            pts.push(c + P2::new(t.cos(), t.sin()) * r);
        }
    }
    pts
}

#[test]
fn recognizes_obround_and_rectangle_slots_at_any_angle() {
    let (a, b) = (P2::new(1.0, 2.0), P2::new(21.0, 12.0));
    let s = recognize_slot(&obround(a, b, 6.0, 64)).unwrap();
    assert!(s.round_ends);
    assert!((s.width - 6.0).abs() < 1e-3, "{}", s.width);
    let ends_match = |s: &super::slot::SlotShape| {
        (s.a.dist(a) < 1e-3 && s.b.dist(b) < 1e-3) || (s.a.dist(b) < 1e-3 && s.b.dist(a) < 1e-3)
    };
    assert!(ends_match(&s), "{s:?}");

    // 26 × 6 rectangle, rotated 30°: center line inset by half the width.
    let (c, s30) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
    let rot = |x: f64, y: f64| P2::new(x * c - y * s30, x * s30 + y * c);
    let rect = [rot(0.0, 0.0), rot(26.0, 0.0), rot(26.0, 6.0), rot(0.0, 6.0)];
    let s = recognize_slot(&rect).unwrap();
    assert!(!s.round_ends);
    assert!((s.width - 6.0).abs() < 1e-9);
    let (ra, rb) = (rot(3.0, 3.0), rot(23.0, 3.0));
    assert!(
        (s.a.dist(ra) < 1e-9 && s.b.dist(rb) < 1e-9)
            || (s.a.dist(rb) < 1e-9 && s.b.dist(ra) < 1e-9),
        "{s:?}"
    );

    // Not slots: a square (no long direction), an L, a triangle.
    let sq = [
        P2::new(0.0, 0.0),
        P2::new(6.0, 0.0),
        P2::new(6.0, 6.0),
        P2::new(0.0, 6.0),
    ];
    assert!(recognize_slot(&sq).is_none());
    let l = [
        P2::new(0.0, 0.0),
        P2::new(20.0, 0.0),
        P2::new(20.0, 6.0),
        P2::new(6.0, 6.0),
        P2::new(6.0, 20.0),
        P2::new(0.0, 20.0),
    ];
    assert!(recognize_slot(&l).is_none());
    let tri = [P2::new(0.0, 0.0), P2::new(20.0, 0.0), P2::new(10.0, 3.0)];
    assert!(recognize_slot(&tri).is_none());
}

#[test]
fn slot_must_match_the_tool_width() {
    let mut p = fixture("slot");
    tool_mut(&mut p, 1).diameter = 8.0;
    let e = err(&p, 0);
    assert!(e.contains("wide") && e.contains("Ø8.000"), "{e}");
}

#[test]
fn square_ended_slot_warns_and_circle_is_rejected() {
    let mut p = fixture("slot");
    let rect = vec![
        P2::new(32.0, 7.0),
        P2::new(68.0, 7.0),
        P2::new(68.0, 13.0),
        P2::new(32.0, 13.0),
    ];
    p.geometry[2].shape = Shape::Polyline {
        points: rect,
        closed: true,
    };
    let (tp, w) = ok(&p, 0);
    assert!(w.iter().any(|w| w.contains("square ends")), "{w:?}");
    // Same center line as the obround fixture.
    for (s, m) in feed_moves(&tp) {
        for q in [s, m.seg.end()] {
            assert!((q.y - 10.0).abs() < EPS && q.x > 35.0 - EPS && q.x < 65.0 + EPS);
        }
    }
    common_mut(op_mut(&mut p, 0)).geometry_refs = vec![2];
    assert!(err(&p, 0).contains("circle"));
}

// ------------------------------------------------------------------ bore ----

#[test]
fn bore_helix_has_the_pitch_and_finishes_on_the_wall() {
    let p = fixture("bore");
    let (tp, w) = ok(&p, 0);
    assert!(w.is_empty(), "{w:?}");
    let c = P2::new(15.0, 35.0);
    let mut radii = Vec::new();
    for (s, m) in feed_moves(&tp) {
        if let Seg::Arc { to, center, cw } = m.seg {
            assert_eq!(m.kind, MoveKind::Feed);
            assert!(!cw, "climb bores CCW");
            assert!(center.dist(c) < EPS);
            let r = to.xy().dist(c);
            assert!((s.xy().dist(c) - r).abs() < 1e-9);
            if to.z < s.z - EPS {
                // Helix half-turns: half the pitch each.
                assert!((s.z - to.z - 0.5).abs() < 1e-9, "{} → {}", s.z, to.z);
            }
            radii.push((r * 1e6).round() / 1e6);
        }
    }
    radii.dedup();
    // Rough at 6 − 3 − 0.3, then the finishing ring at 6 − 3.
    assert_eq!(radii, vec![2.7, 3.0]);
    // The rough ring's material reaches the center: exit there.
    let last_feed = feed_moves(&tp).last().unwrap().1.seg.end();
    assert!(last_feed.xy().dist(c) < EPS && (last_feed.z + 5.0).abs() < EPS);
}

#[test]
fn small_tool_in_a_big_hole_leaves_a_core_and_warns() {
    let mut p = fixture("bore");
    common_mut(op_mut(&mut p, 0)).tool_id = 2;
    let (tp, w) = ok(&p, 0);
    assert!(w.iter().any(|w| w.contains("core")), "{w:?}");
    // No feed move ever goes inside the rough radius minus the tool radius.
    let c = P2::new(15.0, 35.0);
    for (_, m) in feed_moves(&tp) {
        assert!(m.seg.end().xy().dist(c) > 4.2 - 1e-6, "{m:?}");
    }
}

#[test]
fn bore_rejects_bad_pitch_and_small_holes() {
    let mut p = fixture("bore");
    let Operation::Bore(b) = op_mut(&mut p, 0) else {
        unreachable!()
    };
    b.pitch = 0.0;
    assert!(err(&p, 0).contains("pitch"));
    let Operation::Bore(b) = op_mut(&mut p, 0) else {
        unreachable!()
    };
    b.pitch = 25.0;
    assert!(err(&p, 0).contains("flute length"));
    let Operation::Bore(b) = op_mut(&mut p, 0) else {
        unreachable!()
    };
    b.pitch = 1.0;
    tool_mut(&mut p, 1).diameter = 11.5;
    assert!(err(&p, 0).contains("too small"));
    // Bore needs circles.
    tool_mut(&mut p, 1).diameter = 6.0;
    common_mut(op_mut(&mut p, 0)).geometry_refs = vec![6];
    assert!(err(&p, 0).contains("not a circle"));
}

// ----------------------------------------------------------------- trace ----

#[test]
fn trace_steps_down_and_alternates_open_paths() {
    let p = fixture("trace");
    let (tp, w) = ok(&p, 0);
    assert!(w.is_empty(), "{w:?}");
    let feeds: Vec<P3> = feed_moves(&tp)
        .filter(|(_, m)| m.kind == MoveKind::Feed)
        .map(|(_, m)| m.seg.end())
        .collect();
    let zs: Vec<f64> = feeds.iter().map(|q| q.z).collect();
    assert!(zs[..3].iter().all(|&z| (z + 0.5).abs() < EPS), "{zs:?}");
    assert!(zs[3..].iter().all(|&z| (z + 1.0).abs() < EPS), "{zs:?}");
    // Out along the path at the first level, back at the second.
    assert!(feeds[2].xy().dist(P2::new(65.0, 35.0)) < EPS);
    assert!(feeds[5].xy().dist(P2::new(35.0, 25.0)) < EPS);

    // Without a stepdown: one pass at the bottom.
    let mut p = fixture("trace");
    common_mut(op_mut(&mut p, 0)).passes.max_stepdown = 0.0;
    let (tp, _) = ok(&p, 0);
    assert!(
        feed_moves(&tp)
            .filter(|(_, m)| m.kind == MoveKind::Feed)
            .all(|(_, m)| (m.seg.end().z + 1.0).abs() < EPS)
    );
}

#[test]
fn path_ops_warn_that_leads_and_ramps_are_unused() {
    let mut p = fixture("trace");
    let c = common_mut(op_mut(&mut p, 0));
    c.linking.lead_in = Lead::Arc {
        radius: 2.0,
        sweep: 90.0,
    };
    c.linking.ramp = Ramp::Helix {
        dia: 2.0,
        angle: 2.0,
    };
    let (_, w) = ok(&p, 0);
    assert_eq!(w.len(), 2, "{w:?}");
}

// --------------------------------------------------------------- engrave ----

#[test]
fn engrave_depth_comes_from_the_width_or_is_given() {
    let mut p = fixture("engrave");
    // Bottom in the fixture says 0.4; make it nonsense to show it is unused.
    common_mut(op_mut(&mut p, 0)).heights.bottom = HeightRef::new(HeightFrom::ModelTop, -9.0);
    let depth_of = |p: &Project| {
        let (tp, _) = ok(p, 0);
        feed_moves(&tp)
            .map(|(_, m)| m.seg.end().z)
            .fold(f64::INFINITY, f64::min)
    };
    // (1/2 − 0.1) / tan 45°.
    assert!((depth_of(&p) + 0.4).abs() < EPS);
    let Operation::Engrave(e) = op_mut(&mut p, 0) else {
        unreachable!()
    };
    e.target = EngraveTarget::Depth { depth: 0.25 };
    assert!((depth_of(&p) + 0.25).abs() < EPS);
}

#[test]
fn engrave_rejects_flat_tools_and_too_deep_vs() {
    let mut p = fixture("engrave");
    let Operation::Engrave(e) = op_mut(&mut p, 0) else {
        unreachable!()
    };
    // 7 mm wide needs (3.5 − 0.1) deep; the Ø6 V is only 2.9 deep.
    e.target = EngraveTarget::Width { width: 7.0 };
    assert!(err(&p, 0).contains("deeper than the V"));
    let Operation::Engrave(e) = op_mut(&mut p, 0) else {
        unreachable!()
    };
    e.target = EngraveTarget::Width { width: 0.2 };
    assert!(err(&p, 0).contains("tip width"));
    common_mut(op_mut(&mut p, 0)).tool_id = 1;
    assert!(err(&p, 0).contains("V-bit"));
}

// --------------------------------------------------------------- chamfer ----

#[test]
fn chamfer_runs_outside_the_part_and_inside_holes() {
    let p = fixture("chamfer");
    let (tp, w) = ok(&p, 1);
    assert!(w.is_empty(), "{w:?}");
    let hole = P2::new(15.0, 35.0);
    let (mut on_hole, mut on_outline) = (0, 0);
    for (_, m) in feed_moves(&tp).filter(|(_, m)| m.kind == MoveKind::Feed) {
        let q = m.seg.end();
        // Tip at top − W/tan45° − tip offset.
        assert!((q.z + 1.5).abs() < EPS, "{q:?}");
        let d = q.xy().dist(hole);
        if d < 10.0 {
            // Inside the Ø12 bore, tip offset 0.5 · tan 45° from the edge.
            assert!((d - 5.5).abs() < 1e-9, "{d}");
            on_hole += 1;
        } else {
            // Outline: 0.5 outside the 120 × 70 rectangle.
            let out = (-q.x).max(q.x - 120.0).max(-q.y).max(q.y - 70.0);
            let corner = (q.x < 0.0 || q.x > 120.0) && (q.y < 0.0 || q.y > 70.0);
            if !corner {
                assert!((out - 0.5).abs() < 1e-9, "{q:?}");
            }
            on_outline += 1;
        }
    }
    assert!(on_hole > 0 && on_outline > 0);
}

#[test]
fn chamfer_rejects_too_wide_chamfers_and_open_profiles() {
    let mut p = fixture("chamfer");
    let Operation::Chamfer2D(c) = op_mut(&mut p, 1) else {
        unreachable!()
    };
    // 5 mm wide + 0.5 tip offset needs Ø11 of cone; T4 is Ø10.
    c.chamfer_width = 5.0;
    assert!(err(&p, 1).contains("needs a cone"));
    let Operation::Chamfer2D(c) = op_mut(&mut p, 1) else {
        unreachable!()
    };
    c.chamfer_width = 1.0;
    c.common.geometry_refs = vec![4];
    assert!(err(&p, 1).contains("open"));
}

// ------------------------------------------------------------------ rest ----

fn cut_count(tp: &Toolpath) -> usize {
    feed_moves(tp).count()
}

/// Feed length, arcs measured as chords (enough to compare).
fn cut_len(tp: &Toolpath) -> f64 {
    feed_moves(tp).map(|(s, m)| s.dist3(m.seg.end())).sum()
}

#[test]
fn rest_machining_without_an_earlier_pocket_clears_everything() {
    let (full, full_len) = {
        let mut p = fixture("rest");
        let Operation::Pocket2D(o) = op_mut(&mut p, 1) else {
            unreachable!()
        };
        o.rest_machining = false;
        let tp = ok(&p, 1).0;
        (cut_count(&tp), cut_len(&tp))
    };
    let (rest, w) = ok(&fixture("rest"), 1);
    assert!(w.is_empty(), "{w:?}");
    // Four small corner rings instead of the whole area.
    assert!(
        cut_len(&rest) * 20.0 < full_len,
        "{} vs {full_len}",
        cut_len(&rest)
    );

    // The earlier pocket disabled (or after this one): nothing to rest from.
    let mut p = fixture("rest");
    common_mut(op_mut(&mut p, 0)).enabled = false;
    let (tp, w) = ok(&p, 1);
    assert!(w.iter().any(|w| w.contains("no earlier pocket")), "{w:?}");
    assert_eq!(cut_count(&tp), full);
    let mut p = fixture("rest");
    p.setups[0].operations.swap(0, 1);
    let (tp, w) = ok(&p, 0);
    assert!(w.iter().any(|w| w.contains("no earlier pocket")), "{w:?}");
    assert_eq!(cut_count(&tp), full);
}

#[test]
fn rest_machining_after_the_same_tool_leaves_nothing() {
    let mut p = fixture("rest");
    common_mut(op_mut(&mut p, 1)).tool_id = 1;
    let (tp, w) = ok(&p, 1);
    assert!(w.iter().any(|w| w.contains("left nothing")), "{w:?}");
    assert_eq!(cut_count(&tp), 0);
}

// ---------------------------------------------------------------- setups ----

#[test]
fn each_setup_generates_its_own_operations() {
    let mut p = fixture("slot");
    let mut second = p.setups[0].clone();
    second.name = "Setup 2".into();
    second.operations = fixture("trace").setups[0].operations.clone();
    p.setups.push(second);
    let g0 = generate(&p, 0).unwrap();
    let g1 = generate(&p, 1).unwrap();
    assert_eq!(g0.toolpaths.len(), 1);
    assert_eq!(g0.toolpaths[0].op_name, "Slot");
    assert_eq!(g1.toolpaths[0].op_name, "Trace");
    assert!(g1.gcode.unwrap().contains("(Setup: Setup 2)"));
    assert!(generate(&p, 2).is_err());
    // Disabled operations are skipped.
    common_mut(op_mut(&mut p, 0)).enabled = false;
    assert!(generate(&p, 0).unwrap().toolpaths.is_empty());
}
