//! Golden-file tests: fixture project → exact expected G-code.
//!
//! To accept intentional output changes, run with `STONEPATH_BLESS=1` and
//! review the diff of `tests/golden/*.nc` before committing.

use std::path::PathBuf;
use stonepath_core::geom::tol::POINT_EQ_TOL;
use stonepath_core::import::{ImportOptions, import_dxf};
use stonepath_core::{generate, project_from_json};

fn dir(sub: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(sub)
}

fn golden(name: &str) {
    let json =
        std::fs::read_to_string(dir("fixtures").join(format!("{name}.stonepath.json"))).unwrap();
    let project = project_from_json(&json).unwrap();
    let g = generate(&project, 0).unwrap();
    assert!(g.issues.is_empty(), "unexpected issues: {:#?}", g.issues);
    let actual = g.gcode.expect("validation blocked output");
    let path = dir("golden").join(format!("{name}.nc"));
    if std::env::var_os("STONEPATH_BLESS").is_some() {
        std::fs::write(&path, &actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("missing {}; run with STONEPATH_BLESS=1", path.display()))
        .replace("\r\n", "\n");
    if actual != expected {
        let (i, (a, e)) = actual
            .lines()
            .zip(expected.lines())
            .enumerate()
            .find(|(_, (a, e))| a != e)
            .unwrap_or((
                actual.lines().count().min(expected.lines().count()),
                ("<eof>", "<eof>"),
            ));
        panic!(
            "{name}.nc differs at line {}:\n  expected: {e}\n  actual:   {a}\n(STONEPATH_BLESS=1 to accept)",
            i + 1
        );
    }
}

#[test]
fn m1_plate() {
    golden("m1_plate");
}

#[test]
fn m3_part() {
    golden("m3_part");
}

#[test]
fn m7_stonesender() {
    golden("m7_stonesender");
}

#[test]
fn m6_adaptive() {
    golden("m6_adaptive");
}

#[test]
fn m5_bore() {
    golden("m5_bore");
}

#[test]
fn m5_slot() {
    golden("m5_slot");
}

#[test]
fn m5_trace() {
    golden("m5_trace");
}

#[test]
fn m5_engrave() {
    golden("m5_engrave");
}

#[test]
fn m5_chamfer() {
    golden("m5_chamfer");
}

#[test]
fn m5_rest() {
    golden("m5_rest");
}

/// Each fixture's geometry is exactly what the importer makes of its DXF.
fn dxf_matches_fixture_geometry(name: &str, dxf: &str) {
    let json =
        std::fs::read_to_string(dir("fixtures").join(format!("{name}.stonepath.json"))).unwrap();
    let project = project_from_json(&json).unwrap();
    let dxf = std::fs::read(dir("fixtures").join(format!("{dxf}.dxf"))).unwrap();
    let r = import_dxf(&dxf, &ImportOptions::default()).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    // Within POINT_EQ_TOL, not bit for bit: bulge arcs go through sin/cos,
    // whose last digit differs between the Windows and Linux maths libraries.
    let got = serde_json::to_value(&r.profiles).unwrap();
    let want = serde_json::to_value(&project.geometry).unwrap();
    if let Err(at) = same_within(&got, &want, "geometry") {
        panic!("{name}: {at}");
    }
}

/// Equal JSON, numbers within POINT_EQ_TOL; Err names the first difference.
fn same_within(a: &serde_json::Value, b: &serde_json::Value, at: &str) -> Result<(), String> {
    use serde_json::Value as V;
    match (a, b) {
        (V::Number(x), V::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            if (x - y).abs() <= POINT_EQ_TOL {
                Ok(())
            } else {
                Err(format!("{at}: imported {x}, fixture {y}"))
            }
        }
        (V::Array(x), V::Array(y)) if x.len() == y.len() => x
            .iter()
            .zip(y)
            .enumerate()
            .try_for_each(|(i, (p, q))| same_within(p, q, &format!("{at}[{i}]"))),
        (V::Object(x), V::Object(y)) if x.len() == y.len() => {
            x.iter().try_for_each(|(k, p)| match y.get(k) {
                Some(q) => same_within(p, q, &format!("{at}.{k}")),
                None => Err(format!("{at}: fixture has no {k}")),
            })
        }
        _ if a == b => Ok(()),
        _ => Err(format!("{at}: imported {a}, fixture {b}")),
    }
}

#[test]
fn m1_plate_dxf_matches_fixture_geometry() {
    dxf_matches_fixture_geometry("m1_plate", "m1_plate");
}

#[test]
fn m3_part_dxf_matches_fixture_geometry() {
    dxf_matches_fixture_geometry("m3_part", "m3_part");
}

#[test]
fn m5_fixtures_match_the_m5_dxf() {
    for op in ["bore", "slot", "trace", "engrave", "chamfer", "rest"] {
        dxf_matches_fixture_geometry(&format!("m5_{op}"), "m5_part");
    }
}

#[test]
fn geometry_comparison_allows_rounding_and_names_a_real_difference() {
    let a = serde_json::json!([{ "p": [{ "x": 1.0, "y": 2.0 }], "layer": "A" }]);
    let b = serde_json::json!([{ "p": [{ "x": 1.0 + 1e-12, "y": 2.0 }], "layer": "A" }]);
    assert!(same_within(&a, &b, "g").is_ok());
    let c = serde_json::json!([{ "p": [{ "x": 1.01, "y": 2.0 }], "layer": "A" }]);
    assert_eq!(
        same_within(&a, &c, "g").unwrap_err(),
        "g[0].p[0].x: imported 1, fixture 1.01"
    );
    let d = serde_json::json!([{ "p": [{ "x": 1.0, "y": 2.0 }], "layer": "B" }]);
    assert!(
        same_within(&a, &d, "g")
            .unwrap_err()
            .starts_with("g[0].layer")
    );
}
