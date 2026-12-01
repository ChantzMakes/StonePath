use super::*;
use crate::estimate::estimate;
use crate::model::Feeds;
use crate::testutil::tool6;
use crate::toolpath::{Move, MoveKind, ResolvedHeights};

fn tp(moves: Vec<Move>) -> Toolpath {
    Toolpath {
        tool_id: 1,
        rpm: 1.0,
        op_id: 0,
        op_name: "t".into(),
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

fn line(x: f64, y: f64, z: f64) -> Move {
    Move {
        kind: MoveKind::Feed,
        seg: Seg::Line {
            to: P3::new(x, y, z),
        },
        feed: Some(600.0),
    }
}

fn stock() -> Stock {
    Stock {
        size: P3::new(40.0, 20.0, 10.0),
        min_corner: P3::new(0.0, 0.0, -10.0),
    }
}

fn tool(kind: ToolKind) -> Tool {
    Tool { kind, ..tool6() }
}

#[test]
fn slot_is_tool_width_and_ramp_is_linear() {
    let mut hm = HeightMap::from_stock(&stock(), 0.1);
    hm.cut(
        &tp(vec![
            line(5.0, 10.0, 0.0),
            line(5.0, 10.0, -2.0),
            line(35.0, 10.0, -2.0),
            line(35.0, 10.0, 0.0),
        ]),
        &tool6(),
    );
    assert_eq!(hm.at(P2::new(20.0, 10.0)), Some(-2.0));
    assert_eq!(hm.at(P2::new(20.0, 12.9)), Some(-2.0));
    assert_eq!(hm.at(P2::new(20.0, 13.1)), Some(0.0));
    assert_eq!(hm.at(P2::new(1.0, 10.0)), Some(0.0), "round end r = 3");
    assert_eq!(hm.at(P2::new(-1.0, 10.0)), None);

    let mut hm = HeightMap::from_stock(&stock(), 0.1);
    hm.cut(
        &tp(vec![line(10.0, 10.0, 0.0), line(30.0, 10.0, -2.0)]),
        &tool6(),
    );
    let z = hm.at(P2::new(20.05, 10.05)).unwrap();
    // Lowest point under the 3 mm radius disk centered at x = 20.05 is
    // where the tool center was at x = 23.05.
    assert!((z - (-2.0 * 13.05 / 20.0)).abs() < 0.02, "{z}");
}

#[test]
fn arcs_cut_a_ring() {
    let mut hm = HeightMap::from_stock(&stock(), 0.1);
    let c = P2::new(20.0, 10.0);
    let arc = |x: f64| Move {
        kind: MoveKind::Feed,
        seg: Seg::Arc {
            to: P3::new(x, 10.0, -1.0),
            center: c,
            cw: false,
        },
        feed: Some(1.0),
    };
    hm.cut(
        &tp(vec![line(26.0, 10.0, -1.0), arc(14.0), arc(26.0)]),
        &tool6(),
    );
    assert_eq!(hm.at(P2::new(20.05, 16.05)), Some(-1.0));
    assert_eq!(hm.at(P2::new(20.05, 10.05)), Some(0.0), "center stays");
}

#[test]
fn ball_slot_has_a_round_bottom() {
    let mut hm = HeightMap::from_stock(&stock(), 0.1);
    hm.cut(
        &tp(vec![line(5.0, 10.0, -2.0), line(35.0, 10.0, -2.0)]),
        &tool(ToolKind::BallEndmill),
    );
    for (q, z) in hm.cells().filter(|(q, _)| (q.x - 20.0).abs() < 0.1) {
        let y = (q.y - 10.0).abs();
        let want = if y < 3.0 {
            (-2.0 + 3.0 - (9.0 - y * y).sqrt()).min(0.0)
        } else {
            0.0
        };
        assert!((z - want).abs() < 1e-9, "y {y}: {z} vs {want}");
    }
}

#[test]
fn drill_point_and_v_bit_leave_cones() {
    let mut hm = HeightMap::from_stock(&stock(), 0.1);
    let drill = tool(ToolKind::Drill { point_angle: 118.0 });
    hm.cut(
        &tp(vec![line(10.05, 10.05, 2.0), line(10.05, 10.05, -5.0)]),
        &drill,
    );
    let rise = 1.0 / 59f64.to_radians().tan();
    for (q, z) in hm.cells() {
        let r = q.dist(P2::new(10.05, 10.05));
        if r <= 3.0 {
            assert!((z - (-5.0 + r * rise).min(0.0)).abs() < 1e-9, "r {r}: {z}");
        } else {
            assert_eq!(z, 0.0);
        }
    }

    // 90° V-bit with a 0.5 mm flat, 1 mm deep: groove 0.5 + 2·1 wide at top.
    let mut hm = HeightMap::from_stock(&stock(), 0.05);
    let v = tool(ToolKind::VBit {
        angle: 90.0,
        tip_dia: 0.5,
    });
    hm.cut(&tp(vec![line(5.0, 10.0, -1.0), line(35.0, 10.0, -1.0)]), &v);
    let z = |y: f64| hm.at(P2::new(20.0, y)).unwrap();
    assert_eq!(z(10.1), -1.0, "flat tip");
    assert!((z(10.575) - (-1.0 + 0.575 - 0.25)).abs() < 1e-9);
    assert_eq!(z(11.3), 0.0, "outside the groove");
}

#[test]
fn sloped_ball_move_matches_brute_force() {
    let ball = ToolShape::Ball { r: 3.0 };
    let (a, b) = (P3::new(10.0, 10.0, 0.0), P3::new(30.0, 13.0, -4.0));
    let mut hm = HeightMap::from_stock(&stock(), 0.5);
    hm.stamp(a, b, &ball);
    for (q, z) in hm.cells() {
        let mut best = hm.top;
        for k in 0..=8_000 {
            let p = lerp3(a, b, k as f64 / 8_000.0);
            let d = p.xy().dist(q);
            if d <= 3.0 {
                best = best.min(p.z + ball.height(d));
            }
        }
        assert!((z - best).abs() < 2e-3, "{q:?}: {z} vs {best}");
    }
}

#[test]
fn auto_cell_limits_the_grid() {
    let s = Stock {
        size: P3::new(1000.0, 1000.0, 10.0),
        min_corner: P3::new(0.0, 0.0, -10.0),
    };
    let c = auto_cell(&s);
    let hm = HeightMap::from_stock(&s, c);
    assert!(hm.nx * hm.ny <= tol::SIM_MAX_CELLS, "{c}");
    assert_eq!(auto_cell(&stock()), 0.06, "40 × 20 stock");
}

/// Two toolpaths: a slot with the flat tool, then a ball groove.
fn session_paths() -> (Setup, Vec<Tool>, Vec<Toolpath>) {
    let setup = Setup {
        name: "s".into(),
        wcs_origin: crate::model::WcsOrigin::StockTopFrontLeft,
        wcs_point: None,
        stock: stock(),
        post: Default::default(),
        placement: None,
        operations: vec![],
    };
    let ball = Tool {
        id: 2,
        kind: ToolKind::BallEndmill,
        feeds: Feeds {
            rpm: 1.0,
            cut: 1.0,
            plunge: 1.0,
            ramp: 1.0,
        },
        ..tool6()
    };
    let mut groove = tp(vec![
        line(5.0, 5.0, 5.0),
        line(5.0, 5.0, -1.0),
        line(35.0, 15.0, -3.0),
        line(35.0, 15.0, 5.0),
    ]);
    groove.tool_id = 2;
    let slot = tp(vec![
        line(5.0, 10.0, 5.0),
        line(5.0, 10.0, -2.0),
        line(35.0, 10.0, -2.0),
        line(35.0, 10.0, 5.0),
    ]);
    (setup, vec![tool6(), ball], vec![slot, groove])
}

#[test]
fn session_replays_to_the_same_map_as_simulate() {
    let (setup, tools, paths) = session_paths();
    let whole = simulate(&setup, &tools, &paths, 0.2).unwrap();
    let (_, tl) = estimate(&paths, None, P3::new(0.0, 0.0, 10.0));
    let mut s = SimSession::new(&setup, &tools, &paths, tl, 0.2).unwrap();
    let dur = s.duration();
    assert!(dur > 0.0);

    // Step through in uneven increments, rebuilding the map from patches.
    let mut mirror = HeightMap::from_stock(&setup.stock, 0.2);
    let mut t = 0.0;
    let mut kinds = Vec::new();
    while t < dur {
        t = (t + dur / 37.3).min(dur);
        let f = s.seek(t);
        kinds.push(f.tool_id);
        if let Some(p) = f.patch {
            let w = p.rect.i1 - p.rect.i0;
            for (k, &z) in p.z.iter().enumerate() {
                let (i, j) = (p.rect.i0 + k % w, p.rect.j0 + k / w);
                mirror.z[j * mirror.nx + i] = z as f64;
            }
        }
    }
    assert!(kinds.contains(&1) && kinds.contains(&2));
    for ((_, a), (_, b)) in s.map().cells().zip(whole.cells()) {
        assert!((a - b).abs() < 1e-9);
    }
    for ((_, a), (_, b)) in mirror.cells().zip(whole.cells()) {
        assert!((a - b).abs() < 1e-4, "patches rebuild the map");
    }

    // Seeking back replays from scratch and returns the whole map.
    let f = s.seek(dur * 0.25);
    let p = f.patch.expect("full patch");
    assert_eq!(p.z.len(), s.map().nx * s.map().ny);
    assert!(s.map().cells().any(|(_, z)| z == 0.0));
    let end = s.seek(dur * 2.0);
    assert_eq!(end.t, dur);
    assert_eq!(end.pos, P3::new(35.0, 15.0, 5.0));
    for ((_, a), (_, b)) in s.map().cells().zip(whole.cells()) {
        assert!((a - b).abs() < 1e-9);
    }
}

#[test]
fn unknown_tool_is_an_error() {
    let (setup, _, paths) = session_paths();
    assert_eq!(
        simulate(&setup, &[tool6()], &paths, 0.5).unwrap_err(),
        SimError::UnknownTool(2)
    );
}

#[test]
fn comparing_with_the_model_finds_leftover_and_gouges() {
    let mut hm = HeightMap::from_stock(&stock(), 1.0);
    let n = hm.nx * hm.ny;
    // Model: a flat top 2 below the stock top, absent in the last cell.
    let mut model: Vec<Option<f64>> = vec![Some(hm.top - 2.0); n];
    model[n - 1] = None;
    // Cut cell 0 exactly to the model, cell 1 too deep, leave the rest.
    hm.z[0] = hm.top - 2.0 + tol::SIM_CHECK_TOL / 2.0;
    hm.z[1] = hm.top - 2.5;
    let bottom = hm.top - 10.0;
    hm.z[n - 1] = bottom;
    let c = compare(&hm, &model, bottom);
    assert_eq!(c.delta[0], 0.0);
    assert!((c.delta[1] + 0.5).abs() < 1e-6);
    assert_eq!(c.delta[n - 1], 0.0, "no model, cut to the bottom");
    assert_eq!(c.gouge_cells, 1);
    assert_eq!(c.leftover_cells, n - 3);
    assert!((c.max_leftover - 2.0).abs() < 1e-9 && (c.max_gouge - 0.5).abs() < 1e-9);
}
