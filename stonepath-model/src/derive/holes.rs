//! Holes: circular openings in flat faces whose walls are a cylinder.
//!
//! An inner loop of a flat face that drops away and fits a circle is a
//! hole's rim. Its wall is found by flooding from the rim over triangles
//! that stand perpendicular to the axis at the rim's radius; the deepest
//! wall point gives the length. At the far end, the faces that close the
//! wall tell an open end (their normals point on along the axis, out of the
//! part) from a floor (pointing back up the hole). A through hole is found
//! from both ends and kept once.

use super::{Analysis, Step, p3};
use crate::mesh::{V3, cross, dot, norm, sub, unit};
use std::collections::{BTreeSet, HashSet};
use stonepath_core::geom::tol;
use stonepath_core::model::{DerivedHole, ModelKind, Signature};

#[derive(Clone, Debug)]
pub struct HoleData {
    /// Starts at the rim it was found from, axis into the material.
    pub hole: DerivedHole,
    /// The faces of its wall, ascending. The first is the hole's id.
    pub faces: Vec<u32>,
}

impl HoleData {
    pub fn id(&self) -> u32 {
        self.faces[0]
    }

    pub fn signature(&self) -> Signature {
        Signature {
            normal: self.hole.axis,
            size: self.hole.radius,
            centroid: self.hole.start,
        }
    }

    /// The same cylinder, found from either end.
    pub fn same_as(&self, o: &DerivedHole) -> bool {
        let h = &self.hole;
        let near = |a: stonepath_core::geom::P3, b: stonepath_core::geom::P3| {
            a.dist3(b) <= tol::SIGNATURE_POS_TOL
        };
        (h.radius - o.radius).abs() <= tol::SIGNATURE_POS_TOL
            && ((near(h.start, o.start) && near(h.end(), o.end()))
                || (near(h.start, o.end()) && near(h.end(), o.start)))
    }
}

pub(super) fn find_holes(a: &Analysis) -> Vec<HoleData> {
    let mut out: Vec<HoleData> = Vec::new();
    for (f, fd) in a.faces.iter().enumerate() {
        if !fd.planar {
            continue;
        }
        for l in &fd.loops {
            if l.outer || l.step != Step::Drops {
                continue;
            }
            let pts = a.loop_points(l);
            let Some((center, radius)) = fit_circle(&pts, fd.normal) else {
                continue;
            };
            let axis = fd.normal.map(|v| -v);
            let Some(h) = trace_hole(a, f as u32, &l.verts, center, radius, axis) else {
                continue;
            };
            if !out.iter().any(|o| o.same_as(&h.hole)) {
                out.push(h);
            }
        }
    }
    out
}

fn trace_hole(
    a: &Analysis,
    face: u32,
    rim: &[u32],
    center: V3,
    radius: f64,
    axis: V3,
) -> Option<HoleData> {
    let depth = |p: V3| dot(sub(p, center), axis);
    let radial = |p: V3| {
        let v = sub(p, center);
        let d = dot(v, axis);
        norm(sub(v, axis.map(|k| k * d)))
    };
    let is_wall = |t: u32| {
        dot(a.tri_normal(t), axis).abs() < tol::HOLE_WALL_SIN_TOL
            && a.tris[t as usize].iter().all(|&v| {
                let p = a.pos[v as usize];
                (radial(p) - radius).abs() <= tol::CIRCLE_FIT_TOL
                    && depth(p) >= -tol::CIRCLE_FIT_TOL
            })
    };
    let mut wall: HashSet<u32> = HashSet::new();
    let mut stack: Vec<u32> = Vec::new();
    for i in 0..rim.len() {
        let (p, q) = (rim[i], rim[(i + 1) % rim.len()]);
        for u in a.across(p, q, u32::MAX) {
            if a.tri_face[u as usize] != face && is_wall(u) && wall.insert(u) {
                stack.push(u);
            }
        }
    }
    while let Some(t) = stack.pop() {
        let tri = a.tris[t as usize];
        for e in 0..3 {
            for u in a.across(tri[e], tri[(e + 1) % 3], t) {
                if !wall.contains(&u) && is_wall(u) {
                    wall.insert(u);
                    stack.push(u);
                }
            }
        }
    }
    if wall.is_empty() {
        return None;
    }
    let length = wall
        .iter()
        .flat_map(|&t| a.tris[t as usize])
        .map(|v| depth(a.pos[v as usize]))
        .fold(0.0, f64::max);
    if length <= tol::CIRCLE_FIT_TOL {
        return None;
    }
    // What closes the far end: faces touching the wall's deepest edges.
    let mut cap = 0.0;
    for &t in &wall {
        let tri = a.tris[t as usize];
        for e in 0..3 {
            let (p, q) = (tri[e], tri[(e + 1) % 3]);
            let deep = |v: u32| (depth(a.pos[v as usize]) - length).abs() <= tol::CIRCLE_FIT_TOL;
            if !(deep(p) && deep(q)) {
                continue;
            }
            for u in a.across(p, q, t) {
                if !wall.contains(&u) {
                    let n = a.tri_normal(u);
                    cap += dot(n, axis);
                }
            }
        }
    }
    let faces: BTreeSet<u32> = wall.iter().map(|&t| a.tri_face[t as usize]).collect();
    Some(HoleData {
        hole: DerivedHole {
            start: p3(center),
            axis: p3(axis),
            length,
            radius,
            open_start: true,
            open_end: cap > 0.0,
            approximate: a.kind == ModelKind::Mesh,
        },
        faces: faces.into_iter().collect(),
    })
}

/// Least-squares circle through points lying in a plane with normal `n`:
/// its centre and radius, if every point is within [`tol::CIRCLE_FIT_TOL`].
pub(crate) fn fit_circle(pts: &[V3], n: V3) -> Option<(V3, f64)> {
    if pts.len() < tol::CIRCLE_FIT_MIN_POINTS {
        return None;
    }
    let helper = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = unit(cross(n, helper));
    let v = cross(n, u);
    let k = pts.len() as f64;
    let o = pts
        .iter()
        .fold([0.0; 3], |s, p| [s[0] + p[0], s[1] + p[1], s[2] + p[2]])
        .map(|c| c / k);
    let xy: Vec<(f64, f64)> = pts
        .iter()
        .map(|&p| {
            let d = sub(p, o);
            (dot(d, u), dot(d, v))
        })
        .collect();
    // x² + y² + D x + E y + F = 0, least squares (Kåsa).
    let mut m = [[0.0; 3]; 3];
    let mut r = [0.0; 3];
    for &(x, y) in &xy {
        let row = [x, y, 1.0];
        let b = -(x * x + y * y);
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += row[i] * row[j];
            }
            r[i] += row[i] * b;
        }
    }
    let s = solve3(m, r)?;
    let (cx, cy) = (-s[0] / 2.0, -s[1] / 2.0);
    let rad2 = cx * cx + cy * cy - s[2];
    if rad2 <= 0.0 {
        return None;
    }
    let rad = rad2.sqrt();
    let worst = xy
        .iter()
        .map(|&(x, y)| ((x - cx).hypot(y - cy) - rad).abs())
        .fold(0.0, f64::max);
    if worst > tol::CIRCLE_FIT_TOL {
        return None;
    }
    let c = [
        o[0] + cx * u[0] + cy * v[0],
        o[1] + cx * u[1] + cy * v[1],
        o[2] + cx * u[2] + cy * v[2],
    ];
    Some((c, rad))
}

fn solve3(m: [[f64; 3]; 3], r: [f64; 3]) -> Option<[f64; 3]> {
    let det = |m: &[[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let d = det(&m);
    if d.abs() < 1e-18 {
        return None;
    }
    let mut out = [0.0; 3];
    for (k, o) in out.iter_mut().enumerate() {
        let mut mk = m;
        for i in 0..3 {
            mk[i][k] = r[i];
        }
        *o = det(&mk) / d;
    }
    Some(out)
}
