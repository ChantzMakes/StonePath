use super::*;
use crate::geom::signed_area;
use std::f64::consts::PI;

/// Build an ASCII DXF from entity bodies given as (code, value) lists.
fn doc(insunits: Option<i32>, entities: &[(&str, Vec<(i32, String)>)]) -> Vec<u8> {
    let mut s = String::new();
    let mut put = |c: i32, v: &str| s.push_str(&format!("{c}\n{v}\n"));
    if let Some(u) = insunits {
        put(0, "SECTION");
        put(2, "HEADER");
        put(9, "$INSUNITS");
        put(70, &u.to_string());
        put(0, "ENDSEC");
    }
    put(0, "SECTION");
    put(2, "ENTITIES");
    for (kind, body) in entities {
        put(0, kind);
        for (c, v) in body {
            put(*c, v);
        }
    }
    put(0, "ENDSEC");
    put(0, "EOF");
    s.into_bytes()
}

fn v(c: i32, x: f64) -> (i32, String) {
    (c, x.to_string())
}

fn line(a: (f64, f64), b: (f64, f64)) -> (&'static str, Vec<(i32, String)>) {
    (
        "LINE",
        vec![
            (8, "0".into()),
            v(10, a.0),
            v(20, a.1),
            v(11, b.0),
            v(21, b.1),
        ],
    )
}

fn import(bytes: &[u8]) -> ImportResult {
    import_dxf(bytes, &ImportOptions::default()).unwrap()
}

fn poly(p: &Profile) -> (&Vec<P2>, bool) {
    match &p.shape {
        Shape::Polyline { points, closed } => (points, *closed),
        s => panic!("expected polyline, got {s:?}"),
    }
}

#[test]
fn four_shuffled_lines_chain_into_ccw_rectangle() {
    // Out of order, one reversed, one with a 5 µm gap.
    let d = doc(
        Some(4),
        &[
            line((50.0, 30.0), (0.0, 30.0)),
            line((0.0, 0.0), (50.0, 0.0)),
            line((50.0, 30.0), (50.0, 0.0)),
            line((0.0, 0.005), (0.0, 30.0)),
        ],
    );
    let r = import(&d);
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    assert_eq!(r.profiles.len(), 1);
    let (pts, closed) = poly(&r.profiles[0]);
    assert!(closed);
    assert_eq!(pts.len(), 4);
    assert!((signed_area(pts) - 1500.0).abs() < 0.2);
}

#[test]
fn gap_larger_than_tolerance_stays_open() {
    let d = doc(
        Some(4),
        &[
            line((0.0, 0.0), (10.0, 0.0)),
            line((10.1, 0.0), (20.0, 0.0)),
        ],
    );
    let r = import(&d);
    assert_eq!(r.profiles.len(), 2);
    assert!(r.profiles.iter().all(|p| !poly(p).1));
}

#[test]
fn hole_inside_outer_is_cw_and_circle_kept_exact() {
    let mut outer: Vec<(i32, String)> = vec![(8, "0".into()), (90, "4".into()), (70, "1".into())];
    for (x, y) in [(0.0, 0.0), (0.0, 30.0), (50.0, 30.0), (50.0, 0.0)] {
        // Written CW on purpose.
        outer.push(v(10, x));
        outer.push(v(20, y));
    }
    let mut hole: Vec<(i32, String)> = vec![(8, "0".into()), (70, "1".into())];
    for (x, y) in [(5.0, 5.0), (15.0, 5.0), (15.0, 10.0), (5.0, 10.0)] {
        // Written CCW on purpose.
        hole.push(v(10, x));
        hole.push(v(20, y));
    }
    let circle = (
        "CIRCLE",
        vec![(8, "0".into()), v(10, 25.0), v(20, 15.0), v(40, 5.0)],
    );
    let r = import(&doc(
        Some(4),
        &[("LWPOLYLINE", outer), ("LWPOLYLINE", hole), circle],
    ));
    assert_eq!(r.profiles.len(), 3);
    assert!(signed_area(poly(&r.profiles[0]).0) > 0.0, "outer CCW");
    assert!(signed_area(poly(&r.profiles[1]).0) < 0.0, "hole CW");
    assert_eq!(
        r.profiles[2].shape,
        Shape::Circle {
            center: P2::new(25.0, 15.0),
            radius: 5.0
        }
    );
}

#[test]
fn lwpolyline_bulge_makes_semicircle() {
    // Slot: two straights joined by two 180° bulges.
    let mut e: Vec<(i32, String)> = vec![(8, "0".into()), (70, "1".into())];
    for (x, y, b) in [
        (0.0, 0.0, 0.0),
        (20.0, 0.0, 1.0),
        (20.0, 10.0, 0.0),
        (0.0, 10.0, 1.0),
    ] {
        e.push(v(10, x));
        e.push(v(20, y));
        e.push(v(42, b));
    }
    let r = import(&doc(Some(4), &[("LWPOLYLINE", e)]));
    let (pts, closed) = poly(&r.profiles[0]);
    assert!(closed);
    let exact = 200.0 + PI * 25.0;
    let a = signed_area(pts);
    assert!(a > 0.0 && (a - exact).abs() < 0.05, "area {a} vs {exact}");
    // Furthest point of the right cap is 5 mm past x = 20.
    let max_x = pts.iter().map(|p| p.x).fold(f64::MIN, f64::max);
    assert!((max_x - 25.0).abs() < 1e-6);
}

#[test]
fn arc_entity_endpoints_and_chord_tolerance() {
    let arc = (
        "ARC",
        vec![
            (8, "0".into()),
            v(10, 0.0),
            v(20, 0.0),
            v(40, 10.0),
            v(50, 0.0),
            v(51, 90.0),
        ],
    );
    let r = import(&doc(Some(4), &[arc]));
    let (pts, closed) = poly(&r.profiles[0]);
    assert!(!closed);
    assert!(pts[0].dist(P2::new(10.0, 0.0)) < 1e-9);
    assert!(pts.last().unwrap().dist(P2::new(0.0, 10.0)) < 1e-9);
    for w in pts.windows(2) {
        let sag = 10.0 - ((w[0] + w[1]) * 0.5).len();
        assert!(sag <= tol::CHORD_TOL + 1e-12);
    }
}

#[test]
fn inch_drawing_is_scaled_to_mm() {
    let c = (
        "CIRCLE",
        vec![(8, "0".into()), v(10, 1.0), v(20, 2.0), v(40, 0.5)],
    );
    let r = import(&doc(Some(1), &[c]));
    assert_eq!(r.scale, 25.4);
    assert_eq!(
        r.profiles[0].shape,
        Shape::Circle {
            center: P2::new(25.4, 50.8),
            radius: 12.7
        }
    );
}

#[test]
fn missing_units_warns_and_uses_default() {
    let r = import(&doc(None, &[line((0.0, 0.0), (1.0, 0.0))]));
    assert_eq!(r.scale, 1.0);
    assert!(r.warnings.iter().any(|w| w.contains("no units")));
}

#[test]
fn polyline_vertex_seqend_and_unsupported_entities() {
    let mut ents = vec![(
        "POLYLINE",
        vec![(8, "0".into()), (66, "1".into()), (70, "1".into())],
    )];
    for (x, y) in [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)] {
        ents.push(("VERTEX", vec![(8, "0".into()), v(10, x), v(20, y)]));
    }
    ents.push(("SEQEND", vec![(8, "0".into())]));
    ents.push(("TEXT", vec![(8, "0".into()), (1, "hello".into())]));
    let r = import(&doc(Some(4), &ents));
    assert_eq!(r.profiles.len(), 1);
    let (pts, closed) = poly(&r.profiles[0]);
    assert!(closed && pts.len() == 3);
    assert!(r.warnings.iter().any(|w| w.contains("TEXT")));
}

#[test]
fn spline_quadratic_bezier_matches_closed_form() {
    // Degree-2 clamped B-spline with 3 control points = quadratic Bézier.
    let mut e: Vec<(i32, String)> = vec![
        (8, "0".into()),
        (71, "2".into()),
        (72, "6".into()),
        (73, "3".into()),
    ];
    for k in [0.0, 0.0, 0.0, 1.0, 1.0, 1.0] {
        e.push(v(40, k));
    }
    for (x, y) in [(0.0, 0.0), (10.0, 20.0), (20.0, 0.0)] {
        e.push(v(10, x));
        e.push(v(20, y));
    }
    let r = import(&doc(Some(4), &[("SPLINE", e)]));
    let (pts, closed) = poly(&r.profiles[0]);
    assert!(!closed);
    assert!(pts[0].dist(P2::new(0.0, 0.0)) < 1e-9);
    assert!(pts.last().unwrap().dist(P2::new(20.0, 0.0)) < 1e-9);
    // Apex of the Bézier is (10, 10); some sample must be within tolerance.
    let best = pts
        .iter()
        .map(|p| p.dist(P2::new(10.0, 10.0)))
        .fold(f64::MAX, f64::min);
    assert!(best < 0.05, "closest sample to apex {best}");
    // Every sample lies on the curve y = 2x - x²/10.
    for p in pts {
        assert!((p.y - (2.0 * p.x - p.x * p.x / 10.0)).abs() < 1e-6);
    }
}

#[test]
fn full_ellipse_is_closed() {
    let e = (
        "ELLIPSE",
        vec![
            (8, "0".into()),
            v(10, 0.0),
            v(20, 0.0),
            v(11, 10.0),
            v(21, 0.0),
            v(40, 0.5),
            v(41, 0.0),
            v(42, 2.0 * PI),
        ],
    );
    let r = import(&doc(Some(4), &[e]));
    let (pts, closed) = poly(&r.profiles[0]);
    assert!(closed);
    let a = signed_area(pts);
    assert!((a - PI * 10.0 * 5.0).abs() < 0.1, "area {a}");
}

#[test]
fn binary_dxf_is_rejected() {
    let err = import_dxf(b"AutoCAD Binary DXF\r\n\x1a\0", &ImportOptions::default()).unwrap_err();
    assert!(matches!(err, ImportError::Unsupported(_)));
}

#[test]
fn garbage_is_a_parse_error() {
    let err = import_dxf(b"hello\nworld\n", &ImportOptions::default()).unwrap_err();
    assert!(matches!(err, ImportError::Parse { line: 1, .. }));
}
