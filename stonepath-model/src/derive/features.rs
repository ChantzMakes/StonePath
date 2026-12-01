//! "Find features": what a placed model suggests machining. Only suggests;
//! the app creates nothing until the user asks.
//!
//! - Pockets: flat floors facing up, below the model top, walled in all
//!   round (their outer loop rises). A floor whose opening drops to a
//!   deeper floor is the same pocket, so a stepped pocket is one feature
//!   with several floors.
//! - Holes that are vertical and open upward, grouped by diameter.
//! - The outline seen from above.

use super::{Analysis, Step, outline, xform, xform_dir};
use serde::Serialize;
use stonepath_core::geom::{P2, point_in_ring, tol};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PocketFloor {
    /// Face id.
    pub face: u32,
    /// Height in setup coordinates.
    pub z: f64,
    pub area: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type")]
pub enum Feature {
    /// Floors from the highest to the deepest.
    Pocket { floors: Vec<PocketFloor> },
    /// Holes of one diameter: their ids (one wall face each), how many go
    /// right through, and their depth range in the setup.
    Holes {
        diameter: f64,
        ids: Vec<u32>,
        through: usize,
        top: f64,
        bottom: f64,
        approximate: bool,
    },
    /// The model's outline from above, as `loops` closed outlines.
    Outline { loops: usize },
}

pub fn find_features(a: &Analysis, t: &[f64; 16]) -> Vec<Feature> {
    let top = a
        .pos
        .iter()
        .map(|&p| xform(t, p)[2])
        .fold(f64::NEG_INFINITY, f64::max);
    let cos_up = tol::FACE_NORMAL_TOL_DEG.to_radians().cos();
    let ring = |verts: &[u32]| -> Vec<P2> {
        verts
            .iter()
            .map(|&v| {
                let p = xform(t, a.pos[v as usize]);
                P2::new(p[0], p[1])
            })
            .collect()
    };

    // Pocket floors.
    let floors: Vec<(u32, f64)> = a
        .faces
        .iter()
        .enumerate()
        .filter(|(_, f)| {
            f.planar
                && xform_dir(t, f.normal)[2] >= cos_up
                && f.loops.first().is_some_and(|l| l.step == Step::Rises)
        })
        .map(|(i, f)| (i as u32, xform(t, f.centroid)[2]))
        .filter(|&(_, z)| z < top - tol::LOOP_STEP_TOL)
        .collect();
    let mut group: Vec<usize> = (0..floors.len()).collect();
    fn root(g: &mut [usize], i: usize) -> usize {
        let mut r = i;
        while g[r] != r {
            r = g[r];
        }
        g[i] = r;
        r
    }
    for (i, &(fa, za)) in floors.iter().enumerate() {
        let face = &a.faces[fa as usize];
        for l in face
            .loops
            .iter()
            .filter(|l| !l.outer && l.step == Step::Drops)
        {
            let opening = ring(&l.verts);
            for (j, &(fb, zb)) in floors.iter().enumerate() {
                let c = xform(t, a.faces[fb as usize].centroid);
                if zb < za && point_in_ring(P2::new(c[0], c[1]), &opening) {
                    let (ri, rj) = (root(&mut group, i), root(&mut group, j));
                    group[ri] = rj;
                }
            }
        }
    }
    let mut pockets: Vec<Vec<PocketFloor>> = Vec::new();
    let mut roots: Vec<usize> = Vec::new();
    for (i, &(f, z)) in floors.iter().enumerate() {
        let r = root(&mut group, i);
        let k = match roots.iter().position(|&x| x == r) {
            Some(k) => k,
            None => {
                roots.push(r);
                pockets.push(Vec::new());
                roots.len() - 1
            }
        };
        pockets[k].push(PocketFloor {
            face: f,
            z,
            area: a.faces[f as usize].area,
        });
    }
    let mut out: Vec<Feature> = pockets
        .into_iter()
        .map(|mut floors| {
            floors.sort_by(|a, b| b.z.total_cmp(&a.z).then(a.face.cmp(&b.face)));
            Feature::Pocket { floors }
        })
        .collect();

    // Holes, by diameter.
    let cos_axis = tol::HOLE_AXIS_TOL_DEG.to_radians().cos();
    let mut groups: Vec<Feature> = Vec::new();
    for h in &a.holes {
        let d = &h.hole;
        let (s, e) = (xform(t, super::v3(d.start)), xform(t, super::v3(d.end())));
        if xform_dir(t, super::v3(d.axis))[2].abs() < cos_axis {
            continue;
        }
        let (hi, lo, open_top, open_bottom) = if s[2] >= e[2] {
            (s[2], e[2], d.open_start, d.open_end)
        } else {
            (e[2], s[2], d.open_end, d.open_start)
        };
        if !open_top {
            continue;
        }
        let dia = (2.0 * d.radius * 1000.0).round() / 1000.0;
        let found = groups.iter_mut().find(
            |g| matches!(g, Feature::Holes { diameter, .. } if (*diameter - dia).abs() < 1e-9),
        );
        match found {
            Some(Feature::Holes {
                ids,
                through,
                top,
                bottom,
                approximate,
                ..
            }) => {
                ids.push(h.id());
                *through += usize::from(open_bottom);
                *top = top.max(hi);
                *bottom = bottom.min(lo);
                *approximate |= d.approximate;
            }
            _ => groups.push(Feature::Holes {
                diameter: dia,
                ids: vec![h.id()],
                through: usize::from(open_bottom),
                top: hi,
                bottom: lo,
                approximate: d.approximate,
            }),
        }
    }
    groups.sort_by(|a, b| match (a, b) {
        (Feature::Holes { diameter: x, .. }, Feature::Holes { diameter: y, .. }) => x.total_cmp(y),
        _ => std::cmp::Ordering::Equal,
    });
    out.extend(groups);

    let loops = outline::silhouette(a, t).len();
    if loops > 0 {
        out.push(Feature::Outline { loops });
    }
    out
}
