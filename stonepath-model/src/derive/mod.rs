//! Machining geometry from a 3D model (M2 redesign step 4, decision D54).
//!
//! [`Analysis::new`] reads a [`ModelGeom`] once: it welds the vertices of
//! all faces together, chains each face's boundary into loops and tells,
//! for each loop, whether the wall beside it rises (a pocket wall or an
//! island) or drops away (an opening). It finds the holes: circular
//! openings whose walls are a cylinder. Everything here is in model
//! coordinates; only the silhouette, sections and feature finding look at
//! the model as placed in a setup.
//!
//! The same code serves B-rep and mesh models. A STEP face's triangulation
//! nodes lie exactly on its surface, so loops and hole radii are exact up to
//! float precision; a mesh's holes are fitted to facets and marked
//! approximate.

mod features;
mod holes;
mod outline;
mod select;

pub use features::{Feature, PocketFloor, find_features};
pub use holes::HoleData;
pub use outline::{section, silhouette, top_surface};
pub use select::{SelectError, derive, resolve};

use crate::mesh::{ModelGeom, V3, cross, dot, norm, sub, unit};
use std::collections::HashMap;
use stonepath_core::geom::tol;
use stonepath_core::model::{ModelKind, Signature};

/// How the wall beside a face loop leaves the face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Above the face (along its normal): a pocket wall, or an island.
    Rises,
    /// Below the face: an opening to something deeper, or the part's edge.
    Drops,
    /// Neither (a coplanar neighbour, or an open mesh edge).
    Level,
}

#[derive(Clone, Debug)]
pub struct FaceLoop {
    /// Welded vertex ids, in order; the closing edge is implicit.
    pub verts: Vec<u32>,
    /// The outer boundary (counter-clockwise seen along the face normal).
    pub outer: bool,
    pub step: Step,
}

#[derive(Clone, Debug)]
pub struct FaceData {
    pub tris: Vec<u32>,
    pub area: f64,
    /// Area-weighted unit normal.
    pub normal: V3,
    /// Area centroid.
    pub centroid: V3,
    /// All its points lie within [`tol::FACE_PLANE_TOL`] of one plane.
    pub planar: bool,
    /// Outer loop first (for planar faces).
    pub loops: Vec<FaceLoop>,
}

impl FaceData {
    pub fn signature(&self) -> Signature {
        Signature {
            normal: p3(self.normal),
            size: self.area,
            centroid: p3(self.centroid),
        }
    }
}

pub struct Analysis {
    pub kind: ModelKind,
    /// Welded positions.
    pub pos: Vec<V3>,
    /// Triangles over welded positions.
    pub tris: Vec<[u32; 3]>,
    pub tri_face: Vec<u32>,
    pub faces: Vec<FaceData>,
    pub holes: Vec<HoleData>,
    /// Edge segments with their edge ids (as drawn and picked).
    pub edges: Vec<([V3; 2], u32)>,
    pub edge_count: u32,
    /// Undirected welded edge → triangles using it.
    edge_tris: HashMap<(u32, u32), Vec<u32>>,
}

pub(crate) fn p3(v: V3) -> stonepath_core::geom::P3 {
    stonepath_core::geom::P3::new(v[0], v[1], v[2])
}

pub(crate) fn v3(p: stonepath_core::geom::P3) -> V3 {
    [p.x, p.y, p.z]
}

fn ekey(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

/// Merges points closer than `tol` (looking in neighbouring cells too, so
/// two points either side of a cell boundary still merge).
struct Welder {
    tol: f64,
    cells: HashMap<[i64; 3], Vec<u32>>,
    pts: Vec<V3>,
}

impl Welder {
    fn new(tol: f64) -> Self {
        Self {
            tol,
            cells: HashMap::new(),
            pts: Vec::new(),
        }
    }

    fn id(&mut self, p: V3) -> u32 {
        let k = p.map(|v| (v / self.tol).floor() as i64);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(ids) = self.cells.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) {
                        for &i in ids {
                            if norm(sub(self.pts[i as usize], p)) <= self.tol {
                                return i;
                            }
                        }
                    }
                }
            }
        }
        let i = self.pts.len() as u32;
        self.pts.push(p);
        self.cells.entry(k).or_default().push(i);
        i
    }
}

impl Analysis {
    pub fn new(g: &ModelGeom, kind: ModelKind) -> Analysis {
        let mut w = Welder::new(tol::MESH_WELD_TOL);
        let remap: Vec<u32> = g.pos.iter().map(|&p| w.id(p)).collect();
        let tris: Vec<[u32; 3]> = g
            .tris
            .iter()
            .map(|t| t.map(|i| remap[i as usize]))
            .collect();
        let pos = w.pts;
        let mut edge_tris: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
        for (t, tri) in tris.iter().enumerate() {
            for e in 0..3 {
                edge_tris
                    .entry(ekey(tri[e], tri[(e + 1) % 3]))
                    .or_default()
                    .push(t as u32);
            }
        }
        let mut a = Analysis {
            kind,
            pos,
            tris,
            tri_face: g.tri_face.clone(),
            faces: Vec::new(),
            holes: Vec::new(),
            edges: g.edges.clone(),
            edge_count: g.edge_count,
            edge_tris,
        };
        let mut by_face: Vec<Vec<u32>> = vec![Vec::new(); g.face_count as usize];
        for (t, &f) in a.tri_face.iter().enumerate() {
            if let Some(v) = by_face.get_mut(f as usize) {
                v.push(t as u32);
            }
        }
        a.faces = by_face.into_iter().map(|tris| a.face_data(tris)).collect();
        for f in 0..a.faces.len() {
            for l in 0..a.faces[f].loops.len() {
                let s = a.loop_step(f as u32, &a.faces[f].loops[l].verts);
                a.faces[f].loops[l].step = s;
            }
        }
        a.holes = holes::find_holes(&a);
        a
    }

    pub fn tri_normal(&self, t: u32) -> V3 {
        let [a, b, c] = self.tris[t as usize].map(|i| self.pos[i as usize]);
        unit(cross(sub(b, a), sub(c, a)))
    }

    fn tri_area(&self, t: u32) -> f64 {
        let [a, b, c] = self.tris[t as usize].map(|i| self.pos[i as usize]);
        0.5 * norm(cross(sub(b, a), sub(c, a)))
    }

    /// Triangles across the edge a–b, other than `t`.
    pub fn across(&self, a: u32, b: u32, t: u32) -> impl Iterator<Item = u32> + '_ {
        self.edge_tris
            .get(&ekey(a, b))
            .into_iter()
            .flatten()
            .copied()
            .filter(move |&u| u != t)
    }

    fn face_data(&self, tris: Vec<u32>) -> FaceData {
        let mut area = 0.0;
        let mut nsum = [0.0; 3];
        let mut csum = [0.0; 3];
        for &t in &tris {
            let [a, b, c] = self.tris[t as usize].map(|i| self.pos[i as usize]);
            let n = cross(sub(b, a), sub(c, a));
            let ar = 0.5 * norm(n);
            area += ar;
            for k in 0..3 {
                nsum[k] += n[k];
                csum[k] += ar * (a[k] + b[k] + c[k]) / 3.0;
            }
        }
        let normal = unit(nsum);
        let centroid = if area > 0.0 {
            csum.map(|v| v / area)
        } else {
            [0.0; 3]
        };
        let d = dot(normal, centroid);
        let planar = norm(nsum) > 0.0
            && tris.iter().all(|&t| {
                self.tris[t as usize]
                    .iter()
                    .all(|&i| (dot(normal, self.pos[i as usize]) - d).abs() <= tol::FACE_PLANE_TOL)
            });
        let loops = self.face_loops(&tris, normal);
        FaceData {
            tris,
            area,
            normal,
            centroid,
            planar,
            loops,
        }
    }

    /// Boundary loops of a set of triangles: directed edges with no reverse
    /// inside the set, chained end to start. Outer first.
    fn face_loops(&self, tris: &[u32], normal: V3) -> Vec<FaceLoop> {
        let mut inside: HashMap<(u32, u32), u32> = HashMap::new();
        for &t in tris {
            let tri = self.tris[t as usize];
            for e in 0..3 {
                *inside.entry((tri[e], tri[(e + 1) % 3])).or_default() += 1;
            }
        }
        let mut next: HashMap<u32, Vec<u32>> = HashMap::new();
        for &(a, b) in inside.keys() {
            if !inside.contains_key(&(b, a)) {
                next.entry(a).or_default().push(b);
            }
        }
        let mut loops = Vec::new();
        let mut starts: Vec<u32> = next.keys().copied().collect();
        starts.sort_unstable();
        for s in starts {
            while let Some(first) = next.get_mut(&s).and_then(|v| v.pop()) {
                let mut verts = vec![s];
                let mut cur = first;
                while cur != s {
                    verts.push(cur);
                    match next.get_mut(&cur).and_then(|v| v.pop()) {
                        Some(n) => cur = n,
                        None => break,
                    }
                }
                if verts.len() >= 3 {
                    loops.push(verts);
                }
            }
        }
        // Signed area seen along the normal: outer loops run counter-clockwise.
        let area = |l: &Vec<u32>| -> f64 {
            let mut s = [0.0; 3];
            for i in 0..l.len() {
                let a = self.pos[l[i] as usize];
                let b = self.pos[l[(i + 1) % l.len()] as usize];
                let c = cross(a, b);
                for k in 0..3 {
                    s[k] += c[k];
                }
            }
            0.5 * dot(s, normal)
        };
        let mut v: Vec<(f64, Vec<u32>)> = loops.into_iter().map(|l| (area(&l), l)).collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        v.into_iter()
            .enumerate()
            .map(|(i, (_, verts))| FaceLoop {
                verts,
                outer: i == 0,
                step: Step::Level,
            })
            .collect()
    }

    /// Whether the wall beside a loop of face `f` rises above it or drops.
    fn loop_step(&self, f: u32, verts: &[u32]) -> Step {
        let fd = &self.faces[f as usize];
        let n = fd.normal;
        let (mut up, mut down) = (0, 0);
        for i in 0..verts.len() {
            let (a, b) = (verts[i], verts[(i + 1) % verts.len()]);
            for u in self.across(a, b, u32::MAX) {
                if self.tri_face[u as usize] == f {
                    continue;
                }
                let c = self.tris[u as usize]
                    .iter()
                    .copied()
                    .find(|&v| v != a && v != b)
                    .unwrap_or(a);
                let d = dot(n, sub(self.pos[c as usize], self.pos[a as usize]));
                if d > tol::LOOP_STEP_TOL {
                    up += 1;
                } else if d < -tol::LOOP_STEP_TOL {
                    down += 1;
                }
            }
        }
        match up.cmp(&down) {
            std::cmp::Ordering::Greater => Step::Rises,
            std::cmp::Ordering::Less => Step::Drops,
            std::cmp::Ordering::Equal => Step::Level,
        }
    }

    pub fn loop_points(&self, l: &FaceLoop) -> Vec<V3> {
        l.verts.iter().map(|&v| self.pos[v as usize]).collect()
    }

    /// Faces' areas, for tests and diagnostics.
    pub fn face_area(&self, f: u32) -> f64 {
        self.faces[f as usize]
            .tris
            .iter()
            .map(|&t| self.tri_area(t))
            .sum()
    }
}

/// Apply a column-major 4×4 transform to a point.
pub(crate) fn xform(m: &[f64; 16], p: V3) -> V3 {
    [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
    ]
}

/// Apply the rotation of a column-major 4×4 transform to a direction.
pub(crate) fn xform_dir(m: &[f64; 16], d: V3) -> V3 {
    [
        m[0] * d[0] + m[4] * d[1] + m[8] * d[2],
        m[1] * d[0] + m[5] * d[1] + m[9] * d[2],
        m[2] * d[0] + m[6] * d[1] + m[10] * d[2],
    ]
}

#[cfg(test)]
pub(crate) mod tests;
