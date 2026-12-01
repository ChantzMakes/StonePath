//! Derivation on the committed fixture block (tests/fixtures): 80 × 50 × 20,
//! a stepped pocket (40 × 30 to Z 15, then 20 × 14 to Z 10), two Ø8 through
//! holes at (65, 12) and (65, 38), a 2 mm chamfer on the top front edge.

use super::*;
use crate::{AssumeUnits, import};
use stonepath_core::geom::{P2, region_area, signed_area};
use stonepath_core::model::GeometryKind;

pub(crate) fn fixture(name: &str) -> Analysis {
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    let bytes = std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    let m = import(name, &bytes, AssumeUnits::Mm).unwrap();
    Analysis::new(&m.geom, m.info.kind)
}

/// The model the right way up with its top at Z 0 (as a setup places it).
pub(crate) const TOP_AT_0: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, -20.0, 1.0,
];

/// The flat up-facing face at model height `z` with this area.
pub(crate) fn floor(a: &Analysis, z: f64, area: f64) -> u32 {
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

fn xy_area(loops: &[stonepath_core::model::DerivedLoop]) -> f64 {
    loops
        .iter()
        .map(|l| signed_area(&l.points.iter().map(|p| p.xy()).collect::<Vec<P2>>()))
        .sum()
}

fn check_block(a: &Analysis, exact: bool) {
    // Holes: two Ø8 through holes, exact on a B-rep.
    assert_eq!(a.holes.len(), 2, "{:?}", a.holes);
    for h in &a.holes {
        assert!((h.hole.radius - 4.0).abs() < if exact { 1e-6 } else { 1e-3 });
        assert!((h.hole.length - 20.0).abs() < 1e-6);
        assert!(
            h.hole.open_start && h.hole.open_end,
            "through: {:?}",
            h.hole
        );
        assert_eq!(h.hole.approximate, !exact);
        let c = h.hole.start;
        assert!((c.x - 65.0).abs() < 1e-3, "{c:?}");
        assert!(
            (c.y - 12.0).abs() < 1e-3 || (c.y - 38.0).abs() < 1e-3,
            "{c:?}"
        );
    }

    // Features in a setup with the top at Z 0.
    let f = find_features(a, &TOP_AT_0);
    let lower = floor(a, 10.0, 280.0);
    let upper = floor(a, 15.0, 40.0 * 30.0 - 280.0);
    assert_eq!(
        f[0],
        Feature::Pocket {
            floors: vec![
                PocketFloor {
                    face: upper,
                    z: -5.0,
                    area: a.faces[upper as usize].area
                },
                PocketFloor {
                    face: lower,
                    z: -10.0,
                    area: a.faces[lower as usize].area
                },
            ]
        }
    );
    match &f[1] {
        Feature::Holes {
            diameter,
            ids,
            through,
            top,
            bottom,
            approximate,
        } => {
            assert_eq!(*diameter, 8.0);
            assert_eq!(ids.len(), 2);
            assert_eq!(*through, 2);
            assert!(top.abs() < 1e-9 && (bottom + 20.0).abs() < 1e-9);
            assert_eq!(*approximate, !exact);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(f[2], Feature::Outline { loops: 1 });
    assert_eq!(f.len(), 3, "{f:?}");

    // The lower floor as a pocket area: its own outline, no islands.
    let r = derive(a, 1, "h", &GeometryKind::FaceArea, &[lower], &TOP_AT_0).unwrap();
    assert_eq!(r.loops.len(), 1);
    assert!((xy_area(&r.loops) - 280.0).abs() < 1e-6);
    // The upper floor: its opening to the lower floor drops, so it is not an
    // island; the pocket area is the whole 40 × 30.
    let r = derive(a, 1, "h", &GeometryKind::FaceArea, &[upper], &TOP_AT_0).unwrap();
    assert_eq!(r.loops.len(), 1);
    assert!((xy_area(&r.loops) - 1200.0).abs() < 1e-6);

    // Silhouette: the 80 × 50 outline, at the model bottom.
    let r = derive(a, 1, "h", &GeometryKind::Silhouette, &[], &TOP_AT_0).unwrap();
    assert_eq!(r.loops.len(), 1);
    assert!((xy_area(&r.loops) - 4000.0).abs() < 1e-3);
    assert!(r.loops[0].points.iter().all(|p| (p.z + 20.0).abs() < 1e-9));
    assert_eq!(r.taken_with, Some(TOP_AT_0));

    // Section 7 below the top (model Z 13, under the upper floor at 15):
    // the block, the lower 20 × 14 pocket and both holes.
    let r = derive(
        a,
        1,
        "h",
        &GeometryKind::Section { z: -7.0 },
        &[],
        &TOP_AT_0,
    )
    .unwrap();
    assert_eq!(r.loops.len(), 4, "{:?}", r.loops.len());
    let rings: Vec<Vec<P2>> = r
        .loops
        .iter()
        .map(|l| l.points.iter().map(|p| p.xy()).collect())
        .collect();
    let holes = 2.0 * std::f64::consts::PI * 16.0;
    assert!(
        (region_area(&rings) - (4000.0 - 280.0 - holes)).abs() < 0.5,
        "{}",
        region_area(&rings)
    );

    // Holes by a wall face.
    let wall = a.holes[0].faces[0];
    let r = derive(a, 1, "h", &GeometryKind::Holes, &[wall], &TOP_AT_0).unwrap();
    assert_eq!(r.holes.len(), 1);
    assert_eq!(r.ids, vec![a.holes[0].id()]);

    // Re-importing the same file finds everything again under the same ids.
    for kind in [GeometryKind::FaceArea, GeometryKind::FaceOutline] {
        let r = derive(a, 1, "h", &kind, &[lower], &TOP_AT_0).unwrap();
        let again = resolve(a, &r, &TOP_AT_0, "h2", "block", "Pocket floor");
        assert_eq!(again.missing, None);
        assert_eq!(again.ids, r.ids);
        assert_eq!(again.model_hash, "h2");
    }
}

#[test]
fn the_stl_block_gives_its_pocket_holes_and_outline() {
    check_block(&fixture("block.stl"), false);
}

#[cfg(feature = "step")]
#[test]
fn the_step_block_gives_its_pocket_holes_and_outline_exactly() {
    check_block(&fixture("block.step"), true);
}

#[test]
fn a_face_that_is_not_flat_is_refused_and_unknown_ids_say_so() {
    let a = fixture("block.stl");
    let e = derive(&a, 1, "h", &GeometryKind::FaceArea, &[9999], &TOP_AT_0).unwrap_err();
    assert_eq!(e.0, "face 9999 is not on this model");
    let top = floor(
        &a,
        20.0,
        a.faces
            .iter()
            .filter(|f| f.normal[2] > 0.999 && (f.centroid[2] - 20.0).abs() < 1e-6)
            .map(|f| f.area)
            .next()
            .unwrap(),
    );
    let e = derive(&a, 1, "h", &GeometryKind::Holes, &[top], &TOP_AT_0).unwrap_err();
    assert!(e.0.contains("not the wall of a hole"), "{e}");
}

/// Step 4 acceptance: a STEP file re-exported with its faces numbered
/// differently is found again by signature; one without the pocket makes
/// the pocket selection missing, with the message the op shows.
#[cfg(feature = "step")]
#[test]
fn replacing_the_step_resolves_by_signature_and_reports_what_is_gone() {
    let a = fixture("block.step");
    let lower = floor(&a, 10.0, 280.0);
    let refs = [
        derive(&a, 1, "h", &GeometryKind::FaceArea, &[lower], &TOP_AT_0).unwrap(),
        derive(&a, 1, "h", &GeometryKind::FaceOutline, &[lower], &TOP_AT_0).unwrap(),
        derive(
            &a,
            1,
            "h",
            &GeometryKind::Holes,
            &[a.holes[0].faces[0], a.holes[1].faces[0]],
            &TOP_AT_0,
        )
        .unwrap(),
        derive(&a, 1, "h", &GeometryKind::Silhouette, &[], &TOP_AT_0).unwrap(),
    ];

    let b = fixture("block_renumbered.step");
    let lower_b = floor(&b, 10.0, 280.0);
    assert_ne!(lower, lower_b, "the fixture should renumber the floor");
    for r in &refs {
        let n = resolve(&b, r, &TOP_AT_0, "h2", "bracket.step", "Pocket floor");
        assert_eq!(n.missing, None, "{:?}", r.kind);
        assert_eq!(n.loops.len(), r.loops.len());
        assert_eq!(n.holes.len(), r.holes.len());
        assert!((xy_area(&n.loops) - xy_area(&r.loops)).abs() < 1e-6);
    }
    let n = resolve(
        &b,
        &refs[0],
        &TOP_AT_0,
        "h2",
        "bracket.step",
        "Pocket floor",
    );
    assert_eq!(n.ids, vec![lower_b]);

    let c = fixture("block_no_pocket.step");
    let n = resolve(
        &c,
        &refs[0],
        &TOP_AT_0,
        "h3",
        "bracket.step",
        "Pocket floor",
    );
    assert_eq!(
        n.missing.as_deref(),
        Some("Pocket floor no longer found in bracket.step. Reselect the face.")
    );
    // The old geometry is kept so the op still shows what it was.
    assert_eq!(n.loops, refs[0].loops);
    // The holes are still there.
    let n = resolve(&c, &refs[2], &TOP_AT_0, "h3", "bracket.step", "Drill holes");
    assert_eq!(n.missing, None);
    assert_eq!(n.holes.len(), 2);
}
