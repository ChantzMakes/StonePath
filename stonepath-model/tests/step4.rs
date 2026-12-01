//! Step 4 acceptance: machining the fixture block from selections on the
//! model (M2 plan, step 4).
//!
//! The project (tests/fixtures/step4_block.stonepath.json) has the block
//! placed top up with its top at Z 0 and four operations whose geometry
//! comes from the model: a pocket on each floor of the stepped pocket (the
//! selected face sets the bottom), a drill on both holes (hole top to hole
//! bottom) and an outside contour on the silhouette down to the model
//! bottom. The test derives each selection from the model and puts it in
//! the operation, so the golden G-code covers derivation and generation.
//!
//! - STEP (feature `step`): exact; its G-code is the golden file
//!   (tests/golden/step4_block.nc, `STONEPATH_BLESS=1` to accept changes).
//! - STL: the same operations from the triangles agree with the golden
//!   file within 0.01 mm.
//! - Simulating the program and comparing the stock with the model finds
//!   no gouges, and leftover only where it is expected: the pocket corners
//!   a 6 mm endmill can't reach, the chamfer (not machined), the drill
//!   point's cone at the bottom of the holes and the stock corners outside
//!   the part.

use std::path::PathBuf;
use stonepath_core::geom::P2;
use stonepath_core::model::{GeometryKind, Project};
use stonepath_core::sim::{compare, simulate};
use stonepath_core::{generate, project_from_json};
use stonepath_model::derive::{Analysis, derive};
use stonepath_model::{AssumeUnits, import};

fn path(p: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(p)
}

fn analysis(name: &str) -> Analysis {
    let bytes = std::fs::read(path("fixtures").join(name)).unwrap();
    let m = import(name, &bytes, AssumeUnits::Mm).unwrap();
    Analysis::new(&m.geom, m.info.kind)
}

/// The flat face facing up at model height `z` with this area.
fn floor(a: &Analysis, z: f64, area: f64) -> u32 {
    a.faces
        .iter()
        .position(|f| {
            f.planar
                && f.normal[2] > 0.999
                && (f.centroid[2] - z).abs() < 1e-6
                && (f.area - area).abs() < 1e-3
        })
        .unwrap_or_else(|| panic!("no floor at Z {z} of area {area}")) as u32
}

/// The fixture project with every operation's selection derived from `a`.
fn project(a: &Analysis, name: &str) -> Project {
    let json =
        std::fs::read_to_string(path("fixtures").join("step4_block.stonepath.json")).unwrap();
    let mut p = project_from_json(&json).unwrap();
    p.models[0].name = name.to_string();
    p.models[0].kind = a.kind;
    let t = p.setups[0].placement.as_ref().unwrap().transform;
    let upper = floor(a, 15.0, 40.0 * 30.0 - 20.0 * 14.0);
    let lower = floor(a, 10.0, 20.0 * 14.0);
    let walls: Vec<u32> = a.holes.iter().map(|h| h.faces[0]).collect();
    for op in &mut p.setups[0].operations {
        let c = op.common_mut();
        let (kind, ids) = match c.name.as_str() {
            "Upper pocket" => (GeometryKind::FaceArea, vec![upper]),
            "Lower pocket" => (GeometryKind::FaceArea, vec![lower]),
            "Holes" => (GeometryKind::Holes, walls.clone()),
            "Outline" => (GeometryKind::Silhouette, vec![]),
            other => panic!("unexpected op {other}"),
        };
        c.model_refs = vec![derive(a, 1, "fixture", &kind, &ids, &t).unwrap()];
    }
    p
}

fn gcode(p: &Project) -> String {
    let g = generate(p, 0).unwrap();
    assert!(g.issues.is_empty(), "unexpected issues: {:#?}", g.issues);
    g.gcode.expect("validation blocked output")
}

fn golden() -> PathBuf {
    path("golden").join("step4_block.nc")
}

#[cfg(feature = "step")]
#[test]
fn the_step_block_machines_to_the_golden_program() {
    let actual = gcode(&project(&analysis("block.step"), "block.step"));
    if std::env::var_os("STONEPATH_BLESS").is_some() {
        std::fs::create_dir_all(golden().parent().unwrap()).unwrap();
        std::fs::write(golden(), &actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(golden())
        .expect("missing golden; run with STONEPATH_BLESS=1")
        .replace("\r\n", "\n");
    for (i, (a, e)) in actual.lines().zip(expected.lines()).enumerate() {
        assert_eq!(a, e, "step4_block.nc differs at line {}", i + 1);
    }
    assert_eq!(actual.lines().count(), expected.lines().count());
}

/// Numbers in a G-code line, with their letters.
fn words(line: &str) -> Vec<(char, f64)> {
    let mut out = Vec::new();
    let mut it = line.split(|c: char| c.is_ascii_alphabetic()).skip(1);
    for letter in line.chars().filter(|c| c.is_ascii_alphabetic()) {
        let v = it.next().unwrap_or("").trim();
        out.push((letter, v.parse().unwrap_or(f64::NAN)));
    }
    out
}

#[test]
fn the_stl_block_machines_within_a_hundredth_of_the_step_program() {
    let a = analysis("block.stl");
    let actual = gcode(&project(&a, "block.stl"));
    let expected = std::fs::read_to_string(golden())
        .expect("missing golden; run the step tests with STONEPATH_BLESS=1")
        .replace("\r\n", "\n");
    let (al, el): (Vec<&str>, Vec<&str>) = (actual.lines().collect(), expected.lines().collect());
    assert_eq!(
        al.len(),
        el.len(),
        "the STL program has a different number of lines"
    );
    let mut worst = 0.0f64;
    for (i, (a, e)) in al.iter().zip(&el).enumerate() {
        if a.starts_with('(') || a.starts_with(';') {
            continue; // Comments name the file.
        }
        let (wa, we) = (words(a), words(e));
        assert_eq!(
            wa.iter().map(|w| w.0).collect::<String>(),
            we.iter().map(|w| w.0).collect::<String>(),
            "line {}: {a} / {e}",
            i + 1
        );
        for ((_, x), (_, y)) in wa.iter().zip(&we) {
            if x.is_nan() && y.is_nan() {
                continue;
            }
            worst = worst.max((x - y).abs());
            assert!((x - y).abs() <= 0.01 + 1e-9, "line {}: {a} / {e}", i + 1);
        }
    }
    eprintln!("STL against STEP: largest difference {worst:.4} mm");
}

const TOOL_R: f64 = 3.0;

/// Where a 6 mm endmill is expected to leave material (setup XY).
fn expected_leftover(q: P2, cell: f64) -> bool {
    let near = TOOL_R + cell;
    // Inside corners of the two pocket steps.
    let corner = |x0: f64, y0: f64, x1: f64, y1: f64| {
        (q.x >= x0 && q.x <= x1 && q.y >= y0 && q.y <= y1)
            && ((q.x - x0).min(x1 - q.x) < near && (q.y - y0).min(y1 - q.y) < near)
    };
    let pocket_corner = corner(10.0, 10.0, 50.0, 40.0) || corner(20.0, 18.0, 40.0, 32.0);
    // The chamfer along the top front edge (no operation machines it).
    let chamfer = q.y <= 2.0 + cell && (0.0..=80.0).contains(&q.x);
    // The drill's point cone at the bottom of each through hole (the drill
    // stops at the stock bottom).
    let hole = [(65.0, 12.0), (65.0, 38.0)]
        .iter()
        .any(|&(x, y)| (q.x - x).hypot(q.y - y) < 4.0 + cell);
    // Stock corners beyond the reach of the contour around the part.
    let outside = q.x < 0.0 || q.x > 80.0 || q.y < 0.0 || q.y > 50.0;
    let stock_corner = outside && (q.x < 0.0 || q.x > 80.0) && (q.y < 0.0 || q.y > 50.0);
    pocket_corner || chamfer || hole || stock_corner
}

fn check_sim(a: &Analysis, name: &str) {
    let p = project(a, name);
    let g = generate(&p, 0).unwrap();
    let setup = &p.setups[0];
    let cell = 0.2;
    let hm = simulate(setup, &p.tools, &g.toolpaths, cell).unwrap();
    let t = setup.placement.as_ref().unwrap().transform;
    let top = stonepath_model::derive::top_surface(a, &t, hm.origin, hm.cell, hm.nx, hm.ny);
    let c = compare(&hm, &top, setup.stock.bottom_z());
    let at = |k: usize| hm.center(k % hm.nx, k / hm.nx);
    let gouges: Vec<P2> = (0..c.delta.len())
        .filter(|&k| c.delta[k] < 0.0)
        .map(at)
        .collect();
    assert!(
        gouges.is_empty(),
        "{name}: {} gouges, deepest {:.3} mm, first at {:?}",
        gouges.len(),
        c.max_gouge,
        gouges.first()
    );
    let stray: Vec<(P2, f32)> = (0..c.delta.len())
        .filter(|&k| c.delta[k] > 0.0 && !expected_leftover(at(k), cell))
        .map(|k| (at(k), c.delta[k]))
        .collect();
    assert!(
        stray.is_empty(),
        "{name}: {} unexpected leftover cells, e.g. {:?}",
        stray.len(),
        &stray[..stray.len().min(5)]
    );
    // The chamfer is left, up to its 2 mm at the part's front edge; the
    // stock corners keep their full 20 mm.
    let chamfer = (0..c.delta.len())
        .filter(|&k| {
            let q = at(k);
            q.y > 0.0 && q.y < 2.0 && q.x > 0.0 && q.x < 80.0
        })
        .map(|k| c.delta[k])
        .fold(0.0f32, f32::max);
    assert!((chamfer - 2.0).abs() < 0.25, "chamfer leftover {chamfer}");
    assert!((c.max_leftover - 20.0).abs() < 1e-6, "{}", c.max_leftover);
}

#[test]
fn simulating_the_stl_block_leaves_only_what_the_tool_cannot_reach() {
    check_sim(&analysis("block.stl"), "block.stl");
}

#[cfg(feature = "step")]
#[test]
fn simulating_the_step_block_leaves_only_what_the_tool_cannot_reach() {
    check_sim(&analysis("block.step"), "block.step");
}
