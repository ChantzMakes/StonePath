//! Step 3 acceptance: the block fixture imports from STL, 3MF and STEP with
//! the right bounding box and units, and a click on the lower pocket floor
//! picks exactly that face.
//!
//! The fixture is made in test code, not downloaded (M2 plan, step 3): a
//! block 80 × 50 × 20 mm with a stepped pocket (upper step 40 × 30 at
//! Z 15, lower step 20 × 14 at Z 10), two Ø8 through holes and a 2 mm
//! chamfer along the top front edge. `write_fixtures` (feature `step`,
//! `STONEPATH_WRITE_FIXTURES=1`) builds it with OCCT and writes the STEP,
//! STL and 3MF files in tests/fixtures; they are committed so the mesh
//! tests run without a C++ toolchain.

use std::path::PathBuf;
use stonepath_model::mesh::{V3, cross, dot, sub};
use stonepath_model::{AssumeUnits, Imported, ModelKind, import};

fn fixture(name: &str) -> (String, Vec<u8>) {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    let bytes = std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    (name.to_string(), bytes)
}

const BBOX: ([f64; 3], [f64; 3]) = ([0.0, 0.0, 0.0], [80.0, 50.0, 20.0]);
/// Lower pocket floor: Z 10, X 20..40, Y 18..32.
const FLOOR_Z: f64 = 10.0;
const FLOOR_AREA: f64 = 20.0 * 14.0;

fn assert_bbox(m: &Imported) {
    let b = &m.info.bbox;
    let (min, max) = ([b.min.x, b.min.y, b.min.z], [b.max.x, b.max.y, b.max.z]);
    for k in 0..3 {
        assert!((min[k] - BBOX.0[k]).abs() <= 0.001, "{b:?}");
        assert!((max[k] - BBOX.1[k]).abs() <= 0.001, "{b:?}");
    }
}

fn tri(m: &Imported, t: usize) -> [V3; 3] {
    let p = &m.mesh.positions;
    [0, 1, 2].map(|k| {
        let v = m.mesh.indices[t * 3 + k] as usize * 3;
        [p[v] as f64, p[v + 1] as f64, p[v + 2] as f64]
    })
}

/// Face under a vertical ray from above at (x, y): the highest triangle hit.
fn pick_from_above(m: &Imported, x: f64, y: f64) -> u32 {
    let mut best: Option<(f64, u32)> = None;
    for t in 0..m.mesh.tri_face.len() {
        let [a, b, c] = tri(m, t);
        let n = cross(sub(b, a), sub(c, a));
        if n[2].abs() < 1e-12 {
            continue;
        }
        // Barycentric test in XY.
        let s = |p: V3, q: V3| (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0]);
        let (d1, d2, d3) = (s(a, b), s(b, c), s(c, a));
        let inside = (d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0) || (d1 <= 0.0 && d2 <= 0.0 && d3 <= 0.0);
        if !inside {
            continue;
        }
        let z = a[2] - (n[0] * (x - a[0]) + n[1] * (y - a[1])) / n[2];
        if best.is_none_or(|(bz, _)| z > bz) {
            best = Some((z, m.mesh.tri_face[t]));
        }
    }
    best.expect("the ray hits the model").1
}

/// The picked face is the whole lower floor and nothing else.
fn assert_floor_face(m: &Imported, face: u32) {
    let mut area = 0.0;
    for t in 0..m.mesh.tri_face.len() {
        if m.mesh.tri_face[t] != face {
            continue;
        }
        let [a, b, c] = tri(m, t);
        for p in [a, b, c] {
            assert!((p[2] - FLOOR_Z).abs() < 1e-4, "{p:?} is not on the floor");
            assert!((20.0 - 1e-4..=40.0 + 1e-4).contains(&p[0]), "{p:?}");
            assert!((18.0 - 1e-4..=32.0 + 1e-4).contains(&p[1]), "{p:?}");
        }
        let n = cross(sub(b, a), sub(c, a));
        assert!(n[2] > 0.0, "the floor faces up");
        area += dot(n, n).sqrt() / 2.0;
    }
    assert!((area - FLOOR_AREA).abs() < 1e-3, "floor area {area}");
}

#[test]
fn stl_fixture_imports_with_the_right_box_and_assumed_units() {
    let (name, bytes) = fixture("block.stl");
    let m = import(&name, &bytes, AssumeUnits::Mm).unwrap();
    assert_eq!(m.info.kind, ModelKind::Mesh);
    assert_eq!(m.info.units, "mm");
    assert!(m.info.units_assumed);
    assert_bbox(&m);
    // The same file read as inches is 25.4 times bigger.
    let inch = import(&name, &bytes, AssumeUnits::Inch).unwrap();
    assert!((inch.info.bbox.max.x - 80.0 * 25.4).abs() < 0.001);
}

#[test]
fn threemf_fixture_imports_with_its_own_units() {
    let (name, bytes) = fixture("block.3mf");
    let m = import(&name, &bytes, AssumeUnits::Inch).unwrap();
    assert_eq!(m.info.units, "mm");
    assert!(!m.info.units_assumed, "3MF states its units");
    assert_bbox(&m);
}

#[test]
fn clicking_the_lower_floor_of_the_stl_picks_its_coplanar_triangles() {
    let (name, bytes) = fixture("block.stl");
    let m = import(&name, &bytes, AssumeUnits::Mm).unwrap();
    let face = pick_from_above(&m, 30.0, 25.0);
    assert_floor_face(&m, face);
}

#[cfg(feature = "step")]
#[test]
fn step_fixture_imports_as_a_brep_with_the_right_box() {
    let (name, bytes) = fixture("block.step");
    let m = import(&name, &bytes, AssumeUnits::Inch).unwrap();
    assert_eq!(m.info.kind, ModelKind::Brep);
    assert_eq!(m.info.units, "mm");
    assert!(!m.info.units_assumed);
    assert_bbox(&m);
}

#[cfg(feature = "step")]
#[test]
fn clicking_the_lower_floor_of_the_step_picks_exactly_one_brep_face() {
    let (name, bytes) = fixture("block.step");
    let m = import(&name, &bytes, AssumeUnits::Mm).unwrap();
    let face = pick_from_above(&m, 30.0, 25.0);
    assert_floor_face(&m, face);
    // A B-rep face is one face of the file, not a group of triangles: the
    // floor is the only face at Z 10 facing up.
    let others = (0..m.mesh.tri_face.len())
        .filter(|&t| m.mesh.tri_face[t] != face)
        .filter(|&t| tri(&m, t).iter().all(|p| (p[2] - FLOOR_Z).abs() < 1e-4))
        .count();
    assert_eq!(others, 0);
}

#[cfg(feature = "step")]
#[test]
fn a_step_file_without_solids_is_refused_with_advice() {
    let text = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('','',(''),(''),'','','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN'));\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n";
    let e = import("empty.step", text.as_bytes(), AssumeUnits::Mm)
        .err()
        .unwrap()
        .to_string();
    assert_eq!(
        e,
        "This STEP file has no solid bodies. Export it as a solid and try again."
    );
}

/// Build the fixture with OCCT and write it (run once, then commit):
/// `STONEPATH_WRITE_FIXTURES=1 cargo test -p stonepath-model --features step write_fixtures`
#[cfg(feature = "step")]
#[test]
fn write_fixtures() {
    use glam::{DVec3, dvec3};
    use opencascade::primitives::{EdgeType, Shape};
    if std::env::var_os("STONEPATH_WRITE_FIXTURES").is_none() {
        return;
    }
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    std::fs::create_dir_all(&dir).unwrap();

    let block = Shape::box_from_corners(dvec3(0.0, 0.0, 0.0), dvec3(80.0, 50.0, 20.0));
    let on_front_top = |p: DVec3| p.y.abs() < 1e-9 && (p.z - 20.0).abs() < 1e-9;
    let edge = block
        .edges()
        .find(|e| {
            e.edge_type() == EdgeType::Line
                && on_front_top(e.start_point())
                && on_front_top(e.end_point())
        })
        .expect("top front edge");
    let mut part = block.chamfer_edge(2.0, &edge);
    let cuts = [
        Shape::box_from_corners(dvec3(10.0, 10.0, 15.0), dvec3(50.0, 40.0, 21.0)),
        Shape::box_from_corners(dvec3(20.0, 18.0, 10.0), dvec3(40.0, 32.0, 16.0)),
        Shape::cylinder(dvec3(65.0, 12.0, -1.0), 4.0, DVec3::Z, 22.0),
        Shape::cylinder(dvec3(65.0, 38.0, -1.0), 4.0, DVec3::Z, 22.0),
    ];
    for c in &cuts {
        part = part.subtract(c).shape;
    }
    part.write_step(dir.join("block.step")).unwrap();
    part.write_stl_with_tolerance(dir.join("block.stl"), 0.01)
        .unwrap();

    // 3MF from the same triangles.
    let stl = std::fs::read(dir.join("block.stl")).unwrap();
    let m = stonepath_model::formats::stl(&stl).unwrap();
    std::fs::write(dir.join("block.3mf"), three_mf(&m.pos, &m.tris)).unwrap();

    // Step 4 re-import fixtures. The same part built in another order (holes,
    // then the pocket, then the chamfer), so its faces are numbered
    // differently, and the part without its pocket.
    let chamfered = |s: Shape| {
        let edge = s
            .edges()
            .find(|e| {
                e.edge_type() == EdgeType::Line
                    && on_front_top(e.start_point())
                    && on_front_top(e.end_point())
            })
            .expect("top front edge");
        s.chamfer_edge(2.0, &edge)
    };
    let fresh = || Shape::box_from_corners(dvec3(0.0, 0.0, 0.0), dvec3(80.0, 50.0, 20.0));
    // OCCT numbers faces in the order the shell lists them, whatever the
    // build history, so the renumbered file is the same solid with its
    // shell's face list reversed, as a re-export from another CAD might.
    let text = std::fs::read_to_string(dir.join("block.step")).unwrap();
    let start = text.find("CLOSED_SHELL('',(").unwrap() + "CLOSED_SHELL('',(".len();
    let end = start + text[start..].find("))").unwrap();
    let mut faces: Vec<&str> = text[start..end].split(',').map(str::trim).collect();
    faces.reverse();
    let renumbered = format!("{}{}{}", &text[..start], faces.join(","), &text[end..]);
    std::fs::write(dir.join("block_renumbered.step"), renumbered).unwrap();
    let mut no_pocket = chamfered(fresh());
    for c in &cuts[2..] {
        no_pocket = no_pocket.subtract(c).shape;
    }
    no_pocket
        .write_step(dir.join("block_no_pocket.step"))
        .unwrap();
}

/// A minimal 3MF package (mm) for a mesh.
#[cfg(feature = "step")]
fn three_mf(pos: &[V3], tris: &[[u32; 3]]) -> Vec<u8> {
    use std::fmt::Write as _;
    use std::io::Write as _;
    let mut model = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n<resources><object id=\"1\" type=\"model\"><mesh><vertices>\n",
    );
    for p in pos {
        writeln!(
            model,
            "<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>",
            p[0], p[1], p[2]
        )
        .unwrap();
    }
    model.push_str("</vertices><triangles>\n");
    for t in tris {
        writeln!(
            model,
            "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>",
            t[0], t[1], t[2]
        )
        .unwrap();
    }
    model.push_str("</triangles></mesh></object></resources>\n<build><item objectid=\"1\"/></build>\n</model>\n");
    let files = [
        (
            "[Content_Types].xml",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/></Types>\n".to_string(),
        ),
        (
            "_rels/.rels",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>\n".to_string(),
        ),
        ("3D/3dmodel.model", model),
    ];
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, text) in files {
        zip.start_file(name, opts).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
