//! Golden-file tests: fixture project → exact expected G-code.
//!
//! To accept intentional output changes, run with `STONEPATH_BLESS=1` and
//! review the diff of `tests/golden/*.nc` before committing.

use std::path::PathBuf;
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

/// Each fixture's geometry is exactly what the importer makes of its DXF.
fn dxf_matches_fixture_geometry(name: &str) {
    let json =
        std::fs::read_to_string(dir("fixtures").join(format!("{name}.stonepath.json"))).unwrap();
    let project = project_from_json(&json).unwrap();
    let dxf = std::fs::read(dir("fixtures").join(format!("{name}.dxf"))).unwrap();
    let r = import_dxf(&dxf, &ImportOptions::default()).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    assert_eq!(r.profiles, project.geometry);
}

#[test]
fn m1_plate_dxf_matches_fixture_geometry() {
    dxf_matches_fixture_geometry("m1_plate");
}

#[test]
fn m3_part_dxf_matches_fixture_geometry() {
    dxf_matches_fixture_geometry("m3_part");
}
