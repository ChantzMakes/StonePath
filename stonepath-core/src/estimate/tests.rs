use super::*;
use crate::geom::P2;
use crate::toolpath::{Move, ResolvedHeights};

fn tp(tool_id: u32, moves: Vec<Move>) -> Toolpath {
    Toolpath {
        tool_id,
        rpm: 1000.0,
        op_id: 0,
        op_name: format!("op{tool_id}"),
        heights: ResolvedHeights {
            clearance: 10.0,
            retract: 5.0,
            feed: 2.0,
            top: 0.0,
            bottom: -1.0,
        },
        moves,
    }
}

fn mv(kind: MoveKind, x: f64, y: f64, z: f64, feed: Option<f64>) -> Move {
    Move {
        kind,
        seg: Seg::Line {
            to: P3::new(x, y, z),
        },
        feed,
    }
}
fn rapid(x: f64, y: f64, z: f64) -> Move {
    mv(MoveKind::Rapid, x, y, z, None)
}
fn feed(x: f64, y: f64, z: f64, f: f64) -> Move {
    mv(MoveKind::Feed, x, y, z, Some(f))
}

fn machine(accel: f64, jd: f64) -> Machine {
    Machine {
        rapid_xy: 6000.0,
        rapid_z: 1200.0,
        accel_xy: accel,
        accel_z: accel,
        junction_deviation: jd,
        tool_change_secs: 20.0,
        envelope: None,
        profile: None,
    }
}

const O: P3 = P3::new(0.0, 0.0, 0.0);

fn close(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps
}

#[test]
fn feed_only_without_machine() {
    let p = [tp(
        1,
        vec![
            rapid(0.0, 0.0, 0.0),
            feed(100.0, 0.0, 0.0, 600.0),
            rapid(100.0, 50.0, 0.0),
        ],
    )];
    let (e, tl) = estimate(&p, None, O);
    assert!(close(e.cutting_secs, 10.0, 1e-9), "{e:?}");
    assert!(!e.rapid_known);
    assert_eq!(e.rapid_secs, 0.0);
    assert_eq!(e.total_secs, 10.0);
    assert!(close(e.rapid_length, 50.0, 1e-9));
    // Playback still gives rapids a duration.
    assert!(close(
        tl.duration(),
        10.0 + 50.0 / PLAYBACK_RAPID_FALLBACK * 60.0,
        1e-9
    ));
}

#[test]
fn rapids_split_like_the_post_and_use_axis_limits() {
    let p = [tp(
        1,
        vec![
            rapid(0.0, 0.0, 10.0),
            // Down: XY first (100 mm at 6000) then Z (8 mm at 1200).
            rapid(100.0, 0.0, 2.0),
            // Diagonal XY rapid: each axis runs at its max, 45° → √2 faster.
            rapid(200.0, 100.0, 2.0),
        ],
    )];
    let (e, tl) = estimate(&p, Some(&machine(0.0, 0.0)), P3::new(0.0, 0.0, 10.0));
    assert!(e.rapid_known && !e.accel);
    let want = 1.0 + 8.0 / 20.0 + 100.0 * 2f64.sqrt() / (6000.0 * 2f64.sqrt() / 60.0);
    assert!(
        close(e.rapid_secs, want, 1e-9),
        "{} vs {want}",
        e.rapid_secs
    );
    assert_eq!(tl.pieces.len(), 4, "start, XY, Z, diagonal");
    assert_eq!(tl.pieces[1].to, P3::new(100.0, 0.0, 10.0));
}

#[test]
fn feed_is_capped_by_axis_max_rate() {
    let p = [tp(
        1,
        vec![rapid(0.0, 0.0, 0.0), feed(0.0, 0.0, -12.0, 5000.0)],
    )];
    let (e, _) = estimate(&p, Some(&machine(0.0, 0.0)), O);
    assert!(
        close(e.cutting_secs, 12.0 / 20.0, 1e-9),
        "Z limited to 1200 mm/min"
    );
}

#[test]
fn trapezoid_and_triangle_profiles() {
    // 100 mm at 100 mm/s, a = 1000: 5 mm to accelerate, 5 to stop.
    assert!(close(trapezoid(100.0, 0.0, 0.0, 100.0, 1000.0), 1.1, 1e-12));
    // 1 mm never reaches cruise: peak √(a·L).
    let t = trapezoid(1.0, 0.0, 0.0, 100.0, 1000.0);
    assert!(close(t, 2.0 * 1000f64.sqrt() / 1000.0, 1e-12));
    assert!(close(
        trapezoid(10.0, 100.0, 100.0, 100.0, 1000.0),
        0.1,
        1e-12
    ));
}

#[test]
fn collinear_moves_blend_and_corners_slow_down() {
    let m = machine(1000.0, 0.01);
    let straight = [tp(
        1,
        vec![
            rapid(0.0, 0.0, 0.0),
            feed(50.0, 0.0, 0.0, 6000.0),
            feed(100.0, 0.0, 0.0, 6000.0),
        ],
    )];
    let (e, _) = estimate(&straight, Some(&m), O);
    assert!(e.accel);
    assert!(close(e.cutting_secs, 1.1, 1e-9), "{}", e.cutting_secs);

    let corner = [tp(
        1,
        vec![
            rapid(0.0, 0.0, 0.0),
            feed(50.0, 0.0, 0.0, 6000.0),
            feed(50.0, 50.0, 0.0, 6000.0),
        ],
    )];
    let (c, _) = estimate(&corner, Some(&m), O);
    // 90° corner: v² = a·δ·s/(1−s), s = sin 45°; junction accel along the
    // diagonal is √2·a (per-axis limits).
    let s = 0.5f64.sqrt();
    let vj = (1000.0 * 2f64.sqrt() * 0.01 * s / (1.0 - s)).sqrt();
    let leg = |v1: f64| trapezoid(50.0, 0.0, v1, 100.0, 1000.0);
    assert!(
        close(c.cutting_secs, 2.0 * leg(vj), 1e-9),
        "{} vs {}",
        c.cutting_secs,
        2.0 * leg(vj)
    );
    assert!(c.cutting_secs > e.cutting_secs);

    // A reversal stops completely.
    let back = [tp(
        1,
        vec![
            rapid(0.0, 0.0, 0.0),
            feed(50.0, 0.0, 0.0, 6000.0),
            feed(0.0, 0.0, 0.0, 6000.0),
        ],
    )];
    let (b, _) = estimate(&back, Some(&m), O);
    assert!(close(b.cutting_secs, 2.0 * leg(0.0), 1e-9));
}

#[test]
fn arcs_time_by_length() {
    let full = Move {
        kind: MoveKind::Feed,
        seg: Seg::Arc {
            to: P3::new(20.0, 0.0, 0.0),
            center: P2::new(0.0, 0.0),
            cw: false,
        },
        feed: Some(600.0),
    };
    let half = Move {
        seg: Seg::Arc {
            to: P3::new(-20.0, 0.0, 0.0),
            center: P2::new(0.0, 0.0),
            cw: false,
        },
        ..full
    };
    let p = [tp(1, vec![rapid(20.0, 0.0, 0.0), half, full])];
    let (e, _) = estimate(&p, None, P3::new(20.0, 0.0, 0.0));
    let want = 2.0 * std::f64::consts::PI * 20.0 / 10.0;
    assert!(
        close(e.cutting_secs, want, want * 1e-4),
        "{} vs {want}",
        e.cutting_secs
    );
}

#[test]
fn dwells_and_tool_changes_add_time() {
    let dwell = Move {
        kind: MoveKind::Dwell,
        seg: Seg::Dwell {
            at: P3::new(0.0, 0.0, 0.0),
            secs: 1.5,
        },
        feed: None,
    };
    let p = [
        tp(1, vec![rapid(0.0, 0.0, 0.0), dwell]),
        tp(2, vec![rapid(0.0, 0.0, 0.0)]),
        tp(2, vec![rapid(0.0, 0.0, 0.0)]),
        tp(1, vec![rapid(0.0, 0.0, 0.0)]),
    ];
    let (e, tl) = estimate(&p, Some(&machine(0.0, 0.0)), O);
    assert_eq!(e.tool_changes, 2);
    assert_eq!(e.tool_change_secs, 40.0);
    assert_eq!(e.dwell_secs, 1.5);
    assert_eq!(e.total_secs, 41.5);
    assert_eq!(e.ops[0].secs, 1.5);
    let (e0, _) = estimate(&p, None, O);
    assert_eq!(e0.tool_changes, 2);
    assert_eq!(e0.tool_change_secs, 0.0, "unknown without machine limits");
    assert!(close(tl.duration(), 41.5, 1e-12));
}

#[test]
fn timeline_positions() {
    let p = [tp(
        1,
        vec![rapid(0.0, 0.0, 0.0), feed(60.0, 0.0, 0.0, 600.0)],
    )];
    let (_, tl) = estimate(&p, None, O);
    assert_eq!(tl.position_at(3.0), Some(P3::new(30.0, 0.0, 0.0)));
    assert_eq!(tl.position_at(99.0), Some(P3::new(60.0, 0.0, 0.0)));
    assert_eq!(tl.position_at(-1.0), Some(P3::new(0.0, 0.0, 0.0)));
    assert_eq!(Timeline::default().position_at(0.0), None);
}

#[test]
fn bad_machine_limits_are_ignored() {
    let mut m = machine(1000.0, 0.01);
    m.rapid_xy = 0.0;
    assert!(!m.problems().is_empty());
    let p = [tp(
        1,
        vec![rapid(0.0, 0.0, 0.0), feed(10.0, 0.0, 0.0, 600.0)],
    )];
    let (e, _) = estimate(&p, Some(&m), O);
    assert!(!e.rapid_known);
    assert!(close(e.cutting_secs, 1.0, 1e-12));
}
