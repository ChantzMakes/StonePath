//! What an operation machines: the drawing profiles it names and the
//! profiles derived from its selections on a placed 3D model (M2 redesign
//! step 4, decision D54).
//!
//! A model selection keeps its loops and holes in model coordinates; here
//! they go through the setup's placement into setup coordinates and become
//! ordinary [`Profile`]s at their own heights, so every operation works on
//! drawings and models alike. Silhouettes and sections are taken in setup
//! coordinates and refuse a setup that has been turned since.

use super::{OpCtx, OpError};
use crate::geom::{P2, P3, tol};
use crate::model::{
    GeometryKind, GeometryRef, HoleDepth, OpCommon, Profile, ProfileSource, Project, Setup, Shape,
};

/// Ids of derived profiles start here, clear of drawing profile ids: model
/// selection `k` of an operation numbers its profiles from
/// `DERIVED_ID_BASE + k * DERIVED_ID_STRIDE`.
pub const DERIVED_ID_BASE: u32 = 0x4000_0000;
pub const DERIVED_ID_STRIDE: u32 = 0x1_0000;

/// The operation has something to machine.
pub fn need_geometry(c: &OpCommon) -> Result<(), OpError> {
    if c.geometry_refs.is_empty() && c.model_refs.is_empty() {
        return Err(OpError::Invalid("no geometry selected".into()));
    }
    Ok(())
}

/// Why the operation can't use its model selections, if it can't: a
/// selection a re-import could not find again.
pub fn missing_selection(c: &OpCommon) -> Option<&str> {
    c.model_refs.iter().find_map(|r| r.missing.as_deref())
}

/// The operation's profiles: drawing profiles in `geometry_refs` order,
/// then those derived from each model selection.
pub fn selected(ctx: &OpCtx, c: &OpCommon) -> Result<Vec<Profile>, OpError> {
    let mut out = Vec::new();
    for &id in &c.geometry_refs {
        out.push(
            ctx.project
                .profile(id)
                .ok_or(OpError::UnknownProfile(id))?
                .clone(),
        );
    }
    for (k, r) in c.model_refs.iter().enumerate() {
        let base = DERIVED_ID_BASE + k as u32 * DERIVED_ID_STRIDE;
        out.extend(ref_profiles(ctx.project, ctx.setup, r, base)?);
    }
    Ok(out)
}

fn model_name(project: &Project, id: u32) -> String {
    project
        .models
        .iter()
        .find(|m| m.id == id)
        .map_or_else(|| format!("model {id}"), |m| m.name.clone())
}

/// Profiles from one model selection, in setup coordinates.
pub fn ref_profiles(
    project: &Project,
    setup: &Setup,
    r: &GeometryRef,
    base: u32,
) -> Result<Vec<Profile>, OpError> {
    if let Some(m) = &r.missing {
        return Err(OpError::Invalid(m.clone()));
    }
    let name = model_name(project, r.model_id);
    let place = match &setup.placement {
        Some(p) if p.model_id == r.model_id => p,
        _ => {
            return Err(OpError::Invalid(format!(
                "the selection is on {name}, which setup \"{}\" does not machine. Choose {name} in the setup or reselect.",
                setup.name
            )));
        }
    };
    let id = |k: usize| base + k as u32;
    let polyline = |k: usize, pts: Vec<P2>, closed: bool, z: f64, source| Profile {
        id: id(k),
        layer: String::new(),
        shape: Shape::Polyline {
            points: pts,
            closed,
        },
        source,
        z,
        hole: None,
    };
    let mut out = Vec::new();
    match &r.kind {
        GeometryKind::FaceArea | GeometryKind::FaceOutline => {
            for (k, l) in r.loops.iter().enumerate() {
                let pts: Vec<P3> = l.points.iter().map(|&p| place.apply(p)).collect();
                let (lo, hi) = z_range(&pts);
                if hi - lo > tol::MODEL_FLAT_TOL {
                    return Err(OpError::Invalid(format!(
                        "the selected face of {name} is not flat in this setup (it spans Z {lo:.3} to {hi:.3}). Turn the setup so it faces up, or reselect."
                    )));
                }
                let z = (lo + hi) * 0.5;
                out.push(polyline(
                    k,
                    pts.iter().map(|p| p.xy()).collect(),
                    true,
                    z,
                    ProfileSource::ModelFace,
                ));
            }
        }
        GeometryKind::EdgeChain => {
            for (k, l) in r.loops.iter().enumerate() {
                let pts: Vec<P3> = l.points.iter().map(|&p| place.apply(p)).collect();
                let (lo, _) = z_range(&pts);
                out.push(polyline(
                    k,
                    pts.iter().map(|p| p.xy()).collect(),
                    l.closed,
                    lo,
                    ProfileSource::ModelEdgeChain,
                ));
            }
        }
        GeometryKind::Holes => {
            let cos_tol = tol::HOLE_AXIS_TOL_DEG.to_radians().cos();
            for (k, h) in r.holes.iter().enumerate() {
                let a = place.apply(h.start);
                let b = place.apply(h.end());
                let axis = place.apply_dir(h.axis);
                if axis.z.abs() < cos_tol {
                    return Err(OpError::Invalid(format!(
                        "a selected hole of {name} is not vertical in this setup. Turn the setup or reselect."
                    )));
                }
                // The upper end is where the tool goes in.
                let (top, bottom, open_top, open_bottom) = if a.z >= b.z {
                    (a, b, h.open_start, h.open_end)
                } else {
                    (b, a, h.open_end, h.open_start)
                };
                if !open_top {
                    return Err(OpError::Invalid(format!(
                        "a selected hole of {name} opens downward in this setup, so it can't be reached from above. Turn the setup or reselect."
                    )));
                }
                out.push(Profile {
                    id: id(k),
                    layer: String::new(),
                    shape: Shape::Circle {
                        center: top.xy(),
                        radius: h.radius,
                    },
                    source: ProfileSource::ModelFace,
                    z: top.z,
                    hole: Some(HoleDepth {
                        bottom: bottom.z,
                        through: open_bottom,
                        approximate: h.approximate,
                    }),
                });
            }
        }
        GeometryKind::Silhouette | GeometryKind::Section { .. } => {
            let what = if r.kind == GeometryKind::Silhouette {
                "silhouette"
            } else {
                "section"
            };
            let same = r.taken_with.is_some_and(|t| {
                t.iter()
                    .zip(place.transform.iter())
                    .all(|(a, b)| (a - b).abs() < tol::TRANSFORM_EQ_TOL)
            });
            if !same {
                return Err(OpError::Invalid(format!(
                    "the {what} of {name} was taken with the model placed differently. Reselect it."
                )));
            }
            let source = if what == "silhouette" {
                ProfileSource::Silhouette
            } else {
                ProfileSource::Section
            };
            for (k, l) in r.loops.iter().enumerate() {
                let (lo, _) = z_range(&l.points);
                out.push(polyline(
                    k,
                    l.points.iter().map(|p| p.xy()).collect(),
                    l.closed,
                    lo,
                    source,
                ));
            }
        }
    }
    Ok(out)
}

fn z_range(pts: &[P3]) -> (f64, f64) {
    pts.iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p.z), hi.max(p.z))
        })
}

/// The height [`crate::model::HeightFrom::Selection`] measures from: the
/// lowest of the selected profiles (0 for drawings, which lie at Z 0).
pub fn selection_z(profiles: &[Profile]) -> f64 {
    let z = profiles.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
    if z.is_finite() { z } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;
    use crate::testutil::*;

    /// A setup machining model 1, the model the right way up (identity).
    fn placed(project: &mut Project) {
        project.models.push(ModelRef {
            id: 1,
            name: "block.step".into(),
            path: "block.step".into(),
            hash: "h".into(),
            kind: ModelKind::Brep,
            units: "mm".into(),
            units_assumed: false,
            bbox: Box3 {
                min: P3::new(0.0, 0.0, 0.0),
                max: P3::new(80.0, 50.0, 20.0),
            },
            visible: true,
        });
        let mut t = [0.0; 16];
        t[0] = 1.0;
        t[5] = 1.0;
        t[10] = 1.0;
        t[15] = 1.0;
        t[14] = -20.0;
        project.setups[0].placement = Some(ModelPlacement {
            model_id: 1,
            orientation: Orientation::Axis { up: AxisDir::PosZ },
            transform: t,
            model_box: Box3 {
                min: P3::new(0.0, 0.0, -20.0),
                max: P3::new(80.0, 50.0, 0.0),
            },
            stock: StockMode::Relative {
                side: 0.0,
                top: 0.0,
                bottom: 0.0,
            },
        });
    }

    fn face_ref(z: f64) -> GeometryRef {
        let sq = |x0: f64, y0: f64, x1: f64, y1: f64| {
            vec![
                P3::new(x0, y0, z),
                P3::new(x1, y0, z),
                P3::new(x1, y1, z),
                P3::new(x0, y1, z),
            ]
        };
        GeometryRef {
            model_id: 1,
            model_hash: "h".into(),
            kind: GeometryKind::FaceArea,
            ids: vec![7],
            signatures: vec![],
            loops: vec![
                DerivedLoop {
                    points: sq(20.0, 18.0, 40.0, 32.0),
                    closed: true,
                    island: false,
                },
                DerivedLoop {
                    points: sq(28.0, 23.0, 32.0, 27.0),
                    closed: true,
                    island: true,
                },
            ],
            holes: vec![],
            taken_with: None,
            missing: None,
        }
    }

    #[test]
    fn a_face_becomes_profiles_at_its_height_in_setup_coordinates() {
        let mut p = plate_project(vec![]);
        placed(&mut p);
        let ps = ref_profiles(&p, &p.setups[0], &face_ref(10.0), DERIVED_ID_BASE).unwrap();
        assert_eq!(ps.len(), 2);
        assert_eq!(ps[0].z, -10.0);
        assert_eq!(ps[0].source, ProfileSource::ModelFace);
        assert_eq!(ps[1].id, DERIVED_ID_BASE + 1);
        assert_eq!(selection_z(&ps), -10.0);
    }

    #[test]
    fn a_face_that_is_not_flat_in_the_setup_is_refused() {
        let mut p = plate_project(vec![]);
        placed(&mut p);
        let mut r = face_ref(10.0);
        r.loops[0].points[2].z = 11.0;
        let e = ref_profiles(&p, &p.setups[0], &r, 0).unwrap_err();
        assert!(e.to_string().contains("not flat in this setup"), "{e}");
    }

    #[test]
    fn a_selection_on_a_model_the_setup_does_not_machine_is_refused() {
        let p = plate_project(vec![]);
        let e = ref_profiles(&p, &p.setups[0], &face_ref(10.0), 0).unwrap_err();
        assert!(e.to_string().contains("does not machine"), "{e}");
    }

    #[test]
    fn a_missing_selection_gives_its_message() {
        let mut p = plate_project(vec![]);
        placed(&mut p);
        let mut r = face_ref(10.0);
        r.missing = Some("Pocket floor no longer found in block.step. Reselect the face.".into());
        let e = ref_profiles(&p, &p.setups[0], &r, 0).unwrap_err();
        assert_eq!(
            e.to_string(),
            "Pocket floor no longer found in block.step. Reselect the face."
        );
    }

    #[test]
    fn holes_go_in_from_their_open_upper_end() {
        let mut p = plate_project(vec![]);
        placed(&mut p);
        let hole = DerivedHole {
            start: P3::new(65.0, 12.0, 0.0),
            axis: P3::new(0.0, 0.0, 1.0),
            length: 20.0,
            radius: 4.0,
            open_start: true,
            open_end: true,
            approximate: false,
        };
        let r = GeometryRef {
            kind: GeometryKind::Holes,
            loops: vec![],
            holes: vec![hole.clone()],
            ..face_ref(0.0)
        };
        let ps = ref_profiles(&p, &p.setups[0], &r, 0).unwrap();
        assert_eq!(ps[0].z, 0.0);
        assert_eq!(
            ps[0].hole,
            Some(HoleDepth {
                bottom: -20.0,
                through: true,
                approximate: false
            })
        );
        // Blind from below: open only at the bottom.
        let r = GeometryRef {
            holes: vec![DerivedHole {
                open_end: false,
                ..hole
            }],
            ..r
        };
        let e = ref_profiles(&p, &p.setups[0], &r, 0).unwrap_err();
        assert!(e.to_string().contains("opens downward"), "{e}");
    }

    #[test]
    fn a_silhouette_taken_with_another_placement_is_refused() {
        let mut p = plate_project(vec![]);
        placed(&mut p);
        let mut t = p.setups[0].placement.as_ref().unwrap().transform;
        let r = GeometryRef {
            kind: GeometryKind::Silhouette,
            taken_with: Some(t),
            ..face_ref(-20.0)
        };
        assert!(ref_profiles(&p, &p.setups[0], &r, 0).is_ok());
        t[14] = -19.0;
        let r = GeometryRef {
            taken_with: Some(t),
            ..r
        };
        let e = ref_profiles(&p, &p.setups[0], &r, 0).unwrap_err();
        assert!(e.to_string().contains("placed differently"), "{e}");
    }
}
