use super::*;
use crate::geom::P2;
use crate::testutil::*;
use crate::toolpath::{Move, ResolvedHeights};

fn heights() -> ResolvedHeights {
    ResolvedHeights {
        clearance: 10.0,
        retract: 5.0,
        feed: 2.0,
        top: 0.0,
        bottom: -6.0,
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

fn check(moves: Vec<Move>) -> Vec<Issue> {
    let p = plate_project(vec![]);
    let tp = Toolpath {
        tool_id: 1,
        rpm: 10000.0,
        op_id: 0,
        op_name: "t".into(),
        heights: heights(),
        moves,
    };
    validate(&[tp], &p.setups[0], &p.tools)
}

fn errors(issues: &[Issue]) -> Vec<&str> {
    issues
        .iter()
        .filter(|i| i.severity == Severity::Error)
        .map(|i| i.message.as_str())
        .collect()
}

fn good() -> Vec<Move> {
    use MoveKind::*;
    vec![
        mv(Rapid, 0.0, 0.0, 10.0, None),
        mv(Rapid, 0.0, 0.0, 2.0, None),
        mv(Plunge, 0.0, 0.0, -2.0, Some(100.0)),
        mv(Feed, 10.0, 0.0, -2.0, Some(300.0)),
        mv(Retract, 10.0, 0.0, 5.0, None),
        mv(Rapid, 0.0, 0.0, 5.0, None),
        mv(Rapid, 0.0, 0.0, 2.0, None),
        mv(Plunge, 0.0, 0.0, -4.0, Some(100.0)),
        mv(Feed, 10.0, 0.0, -4.0, Some(300.0)),
        mv(Retract, 10.0, 0.0, 10.0, None),
    ]
}

#[test]
fn clean_path_has_no_issues() {
    assert!(check(good()).is_empty());
}

#[test]
fn rapid_below_feed_height() {
    let mut m = good();
    m[1] = mv(MoveKind::Rapid, 0.0, 0.0, 1.0, None);
    assert!(errors(&check(m))[0].contains("below feed height"));
}

#[test]
fn xy_rapid_below_retract_height() {
    let mut m = good();
    m[5] = mv(MoveKind::Rapid, 0.0, 0.0, 3.0, None);
    m[4] = mv(MoveKind::Retract, 10.0, 0.0, 3.0, None);
    assert!(
        errors(&check(m))
            .iter()
            .any(|e| e.contains("below retract height"))
    );
}

#[test]
fn below_stock_bottom() {
    let mut m = good();
    m[7] = mv(MoveKind::Plunge, 0.0, 0.0, -9.0, Some(100.0));
    m[8] = mv(MoveKind::Feed, 10.0, 0.0, -9.0, Some(300.0));
    assert!(
        errors(&check(m))
            .iter()
            .any(|e| e.contains("below the bottom of the stock"))
    );
}

#[test]
fn missing_feed_and_rpm() {
    let mut m = good();
    m[3].feed = None;
    assert!(errors(&check(m)).iter().any(|e| e.contains("feed rate")));

    let p = plate_project(vec![]);
    let tp = Toolpath {
        tool_id: 1,
        rpm: 0.0,
        op_id: 0,
        op_name: "t".into(),
        heights: heights(),
        moves: good(),
    };
    let i = validate(&[tp], &p.setups[0], &p.tools);
    assert!(errors(&i).iter().any(|e| e.contains("RPM")));
}

#[test]
fn stepdown_and_stickout_limits() {
    let p = plate_project(vec![]);
    let mut tools = p.tools.clone();
    tools[0].flute_length = 3.0;
    tools[0].stickout = 3.5;
    let tp = Toolpath {
        tool_id: 1,
        rpm: 1.0,
        op_id: 0,
        op_name: "t".into(),
        heights: heights(),
        moves: good(),
    };
    let i = validate(std::slice::from_ref(&tp), &p.setups[0], &tools);
    let e = errors(&i);
    assert!(
        e.iter().all(|e| !e.contains("stepdown")),
        "2 mm steps fit 3 mm flutes"
    );
    assert!(e.iter().any(|e| e.contains("exceeds stickout")));

    tools[0].flute_length = 1.5;
    tools[0].stickout = 30.0;
    let i = validate(&[tp], &p.setups[0], &tools);
    assert!(errors(&i).iter().any(|e| e.contains("stepdown")));
    assert!(
        i.iter()
            .any(|w| w.severity == Severity::Warning && w.message.contains("shank"))
    );
}

#[test]
fn retract_must_be_vertical_and_arcs_consistent() {
    let mut m = good();
    m[4] = mv(MoveKind::Retract, 12.0, 0.0, 5.0, None);
    assert!(errors(&check(m)).iter().any(|e| e.contains("straight up")));

    let mut m = good();
    m[3] = Move {
        kind: MoveKind::Feed,
        seg: Seg::Arc {
            to: P3::new(10.0, 0.0, -2.0),
            center: P2::new(4.0, 0.0),
            cw: true,
        },
        feed: Some(300.0),
    };
    assert!(
        errors(&check(m))
            .iter()
            .any(|e| e.contains("radius mismatch"))
    );
}

#[test]
fn ramp_pieces_count_as_one_step() {
    use MoveKind::*;
    let mut p = plate_project(vec![]);
    p.tools[0].flute_length = 3.0;
    let arc = |x: f64, z: f64| Move {
        kind: Ramp,
        seg: Seg::Arc {
            to: P3::new(x, 0.0, z),
            center: P2::new(1.0, 0.0),
            cw: false,
        },
        feed: Some(150.0),
    };
    let tp = Toolpath {
        tool_id: 1,
        rpm: 10000.0,
        op_id: 0,
        op_name: "t".into(),
        heights: heights(),
        moves: vec![
            mv(Rapid, 0.0, 0.0, 10.0, None),
            mv(Rapid, 0.0, 0.0, 2.0, None),
            mv(Plunge, 0.0, 0.0, 0.0, Some(100.0)),
            // Four half-turn helix pieces of 1 mm each: a 4 mm step in total.
            arc(2.0, -1.0),
            arc(0.0, -2.0),
            arc(2.0, -3.0),
            arc(0.0, -4.0),
            mv(Retract, 0.0, 0.0, 10.0, None),
        ],
    };
    let issues = validate(&[tp], &p.setups[0], &p.tools);
    let e = errors(&issues);
    assert!(
        e.iter()
            .any(|m| m.contains("stepdown 4.000 exceeds flute length")),
        "{e:?}"
    );
}

#[test]
fn dwell_must_stay_put() {
    use MoveKind::*;
    let dwell = |x: f64, secs: f64| Move {
        kind: Dwell,
        seg: Seg::Dwell {
            at: P3::new(x, 0.0, -2.0),
            secs,
        },
        feed: None,
    };
    let mut m = good();
    m.insert(3, dwell(0.0, 0.5));
    assert!(errors(&check(m)).is_empty());
    let mut m = good();
    m.insert(3, dwell(1.0, 0.5));
    assert!(
        errors(&check(m))
            .iter()
            .any(|e| e.contains("current position"))
    );
    let mut m = good();
    m.insert(3, dwell(0.0, 0.0));
    assert!(errors(&check(m)).iter().any(|e| e.contains("> 0")));
}
