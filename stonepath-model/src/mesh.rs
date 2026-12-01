//! Indexed triangle meshes: welding, edge adjacency, flat faces grown from
//! coplanar triangles, and the edges drawn between faces.

use std::collections::HashMap;
use stonepath_core::geom::tol::{
    FACE_NORMAL_TOL_DEG, FACE_PLANE_TOL, MESH_EDGE_ANGLE_DEG, MESH_WELD_TOL,
};

pub type V3 = [f64; 3];

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}
pub fn unit(a: V3) -> V3 {
    let n = norm(a);
    if n > 0.0 {
        [a[0] / n, a[1] / n, a[2] / n]
    } else {
        [0.0, 0.0, 0.0]
    }
}

/// Axis-aligned bounding box, mm.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Bbox {
    pub min: V3,
    pub max: V3,
}

impl Bbox {
    pub fn of(points: impl IntoIterator<Item = V3>) -> Option<Bbox> {
        let mut it = points.into_iter();
        let first = it.next()?;
        let mut b = Bbox {
            min: first,
            max: first,
        };
        for p in it {
            for k in 0..3 {
                b.min[k] = b.min[k].min(p[k]);
                b.max[k] = b.max[k].max(p[k]);
            }
        }
        Some(b)
    }
}

/// Triangles over shared vertices, counter-clockwise seen from outside.
#[derive(Clone, Debug, Default)]
pub struct TriMesh {
    pub pos: Vec<V3>,
    pub tris: Vec<[u32; 3]>,
}

/// No neighbour across this edge (an open boundary).
pub const NONE: u32 = u32::MAX;

impl TriMesh {
    pub fn scale(&mut self, k: f64) {
        for p in &mut self.pos {
            for c in p.iter_mut() {
                *c *= k;
            }
        }
    }

    pub fn bbox(&self) -> Option<Bbox> {
        Bbox::of(self.tris.iter().flatten().map(|&i| self.pos[i as usize]))
    }

    pub fn normal(&self, t: usize) -> V3 {
        let [a, b, c] = self.tris[t].map(|i| self.pos[i as usize]);
        unit(cross(sub(b, a), sub(c, a)))
    }

    fn area2(&self, t: usize) -> f64 {
        let [a, b, c] = self.tris[t].map(|i| self.pos[i as usize]);
        norm(cross(sub(b, a), sub(c, a)))
    }

    /// Merge vertices within [`MESH_WELD_TOL`] and drop triangles that
    /// collapse. STL repeats every vertex per triangle; this rebuilds the
    /// shared vertices that adjacency needs.
    pub fn weld(&mut self) {
        let q = |v: f64| (v / MESH_WELD_TOL).round() as i64;
        let mut map: HashMap<[i64; 3], u32> = HashMap::new();
        let mut pos = Vec::new();
        let mut remap = Vec::with_capacity(self.pos.len());
        for p in &self.pos {
            let key = [q(p[0]), q(p[1]), q(p[2])];
            let id = *map.entry(key).or_insert_with(|| {
                pos.push(*p);
                (pos.len() - 1) as u32
            });
            remap.push(id);
        }
        self.pos = pos;
        let tris = std::mem::take(&mut self.tris);
        self.tris = tris
            .into_iter()
            .map(|t| t.map(|i| remap[i as usize]))
            .filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2])
            .collect();
        // Zero-area slivers (three welded points on a line) have no normal.
        let keep: Vec<bool> = (0..self.tris.len())
            .map(|t| self.area2(t) > 1e-12)
            .collect();
        let mut k = keep.iter();
        self.tris.retain(|_| *k.next().unwrap());
    }

    /// For each triangle edge (v0→v1, v1→v2, v2→v0), the triangle across it,
    /// or [`NONE`]. An edge shared by more than two triangles (non-manifold)
    /// pairs the first two found and leaves the rest open.
    pub fn adjacency(&self) -> Vec<[u32; 3]> {
        let mut open: HashMap<(u32, u32), (u32, u8)> = HashMap::new();
        let mut adj = vec![[NONE; 3]; self.tris.len()];
        for (t, tri) in self.tris.iter().enumerate() {
            for e in 0..3 {
                let (a, b) = (tri[e], tri[(e + 1) % 3]);
                let key = (a.min(b), a.max(b));
                match open.remove(&key) {
                    Some((u, f)) if adj[u as usize][f as usize] == NONE => {
                        adj[u as usize][f as usize] = t as u32;
                        adj[t][e] = u;
                    }
                    _ => {
                        open.insert(key, (t as u32, e as u8));
                    }
                }
            }
        }
        adj
    }

    /// Group triangles into flat faces: each face grows from a seed across
    /// shared edges while normals stay within [`FACE_NORMAL_TOL_DEG`] of the
    /// seed's and points within [`FACE_PLANE_TOL`] of its plane. Returns the
    /// face of each triangle and the face count. Faces are numbered in
    /// triangle order, so the same file always gives the same ids.
    pub fn flat_faces(&self, adj: &[[u32; 3]]) -> (Vec<u32>, u32) {
        let cos_tol = FACE_NORMAL_TOL_DEG.to_radians().cos();
        let mut face = vec![NONE; self.tris.len()];
        let mut n = 0u32;
        let mut stack = Vec::new();
        for seed in 0..self.tris.len() {
            if face[seed] != NONE {
                continue;
            }
            let normal = self.normal(seed);
            let d = dot(normal, self.pos[self.tris[seed][0] as usize]);
            face[seed] = n;
            stack.push(seed);
            while let Some(t) = stack.pop() {
                for &u in &adj[t] {
                    if u == NONE || face[u as usize] != NONE {
                        continue;
                    }
                    let u = u as usize;
                    let flat = dot(self.normal(u), normal) >= cos_tol
                        && self.tris[u].iter().all(|&i| {
                            (dot(normal, self.pos[i as usize]) - d).abs() <= FACE_PLANE_TOL
                        });
                    if flat {
                        face[u] = n;
                        stack.push(u);
                    }
                }
            }
            n += 1;
        }
        (face, n)
    }

    /// The edges drawn between faces: open boundaries, and edges where two
    /// faces meet at more than [`MESH_EDGE_ANGLE_DEG`]. Each segment's edge
    /// id is shared by every segment between the same pair of faces.
    pub fn feature_edges(&self, adj: &[[u32; 3]], face: &[u32]) -> Vec<([V3; 2], u32)> {
        let cos_edge = MESH_EDGE_ANGLE_DEG.to_radians().cos();
        let mut ids: HashMap<(u32, u32), u32> = HashMap::new();
        let mut out = Vec::new();
        for (t, tri) in self.tris.iter().enumerate() {
            for e in 0..3 {
                let u = adj[t][e];
                let key = if u == NONE {
                    (face[t], NONE)
                } else {
                    let u = u as usize;
                    // Each shared edge once, from its lower triangle.
                    if u < t || face[u] == face[t] {
                        continue;
                    }
                    if dot(self.normal(t), self.normal(u)) > cos_edge {
                        continue;
                    }
                    (face[t].min(face[u]), face[t].max(face[u]))
                };
                let next = ids.len() as u32;
                let id = *ids.entry(key).or_insert(next);
                let (a, b) = (tri[e], tri[(e + 1) % 3]);
                out.push(([self.pos[a as usize], self.pos[b as usize]], id));
            }
        }
        out
    }
}

/// What the viewport draws and picks: triangles with a face id each, and
/// line segments with an edge id each. Vertices are split per face so a
/// face's normals never blend into its neighbours'.
#[derive(Clone, Debug, Default)]
pub struct DisplayMesh {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub indices: Vec<u32>,
    pub tri_face: Vec<u32>,
    pub edge_positions: Vec<f32>,
    pub seg_edge: Vec<u32>,
    pub face_count: u32,
    pub edge_count: u32,
}

/// Magic + version of the binary display mesh (see [`DisplayMesh::encode`]).
pub const DISPLAY_MAGIC: &[u8; 4] = b"SPM1";

impl DisplayMesh {
    /// Build from triangles over shared vertices, each with a face id.
    /// Normals: area-weighted per vertex within each face.
    pub fn from_faces(
        pos: &[V3],
        tris: &[[u32; 3]],
        tri_face: &[u32],
        face_count: u32,
        edges: &[([V3; 2], u32)],
    ) -> DisplayMesh {
        let mut index: HashMap<(u32, u32), u32> = HashMap::new();
        let mut verts: Vec<V3> = Vec::new();
        let mut normals: Vec<V3> = Vec::new();
        let mut indices = Vec::with_capacity(tris.len() * 3);
        for (t, tri) in tris.iter().enumerate() {
            let f = tri_face[t];
            let [a, b, c] = tri.map(|i| pos[i as usize]);
            // Not normalised: longer for bigger triangles (area weighting).
            let n = cross(sub(b, a), sub(c, a));
            for &v in tri {
                let id = *index.entry((v, f)).or_insert_with(|| {
                    verts.push(pos[v as usize]);
                    normals.push([0.0; 3]);
                    (verts.len() - 1) as u32
                });
                let m = &mut normals[id as usize];
                for k in 0..3 {
                    m[k] += n[k];
                }
                indices.push(id);
            }
        }
        let edge_count = edges.iter().map(|e| e.1 + 1).max().unwrap_or(0);
        DisplayMesh {
            positions: verts.iter().flatten().map(|&v| v as f32).collect(),
            normals: normals
                .iter()
                .flat_map(|&n| unit(n))
                .map(|v| v as f32)
                .collect(),
            indices,
            tri_face: tri_face.to_vec(),
            edge_positions: edges
                .iter()
                .flat_map(|(s, _)| s.iter().flatten())
                .map(|&v| v as f32)
                .collect(),
            seg_edge: edges.iter().map(|e| e.1).collect(),
            face_count,
            edge_count,
        }
    }

    pub fn triangle_count(&self) -> u32 {
        self.tri_face.len() as u32
    }

    /// Little-endian binary for the viewport (an ArrayBuffer in the page):
    /// `SPM1`, then u32 vertex, triangle, segment, face and edge counts, then
    /// f32 positions (3 per vertex), f32 normals (3 per vertex), u32 indices
    /// (3 per triangle), u32 face per triangle, f32 segment ends (6 per
    /// segment), u32 edge per segment. Every field is 4-byte aligned.
    pub fn encode(&self) -> Vec<u8> {
        let nv = (self.positions.len() / 3) as u32;
        let nt = self.tri_face.len() as u32;
        let ns = self.seg_edge.len() as u32;
        let mut b = Vec::with_capacity(
            24 + 4
                * (self.positions.len()
                    + self.normals.len()
                    + self.indices.len()
                    + self.tri_face.len()
                    + self.edge_positions.len()
                    + self.seg_edge.len()),
        );
        b.extend_from_slice(DISPLAY_MAGIC);
        for v in [nv, nt, ns, self.face_count, self.edge_count] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for v in self.positions.iter().chain(&self.normals) {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for v in self.indices.iter().chain(&self.tri_face) {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for v in &self.edge_positions {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for v in &self.seg_edge {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b
    }
}

/// The model's own geometry in mm and f64, kept for deriving machining
/// geometry (step 4): triangles with a face id each, and edge segments with
/// an edge id each. The display mesh is built from it.
#[derive(Clone, Debug, Default)]
pub struct ModelGeom {
    pub pos: Vec<V3>,
    pub tris: Vec<[u32; 3]>,
    pub tri_face: Vec<u32>,
    pub face_count: u32,
    pub edges: Vec<([V3; 2], u32)>,
    pub edge_count: u32,
}

impl ModelGeom {
    pub fn display(&self) -> DisplayMesh {
        let mut d = DisplayMesh::from_faces(
            &self.pos,
            &self.tris,
            &self.tri_face,
            self.face_count,
            &self.edges,
        );
        d.edge_count = self.edge_count;
        d
    }
}

/// Faces and edges of a triangle mesh file (STL, OBJ, 3MF).
pub fn geom_from_mesh(m: &TriMesh) -> ModelGeom {
    let adj = m.adjacency();
    let (face, n) = m.flat_faces(&adj);
    let edges = m.feature_edges(&adj, &face);
    let edge_count = edges.iter().map(|e| e.1 + 1).max().unwrap_or(0);
    ModelGeom {
        pos: m.pos.clone(),
        tris: m.tris.clone(),
        tri_face: face,
        face_count: n,
        edges,
        edge_count,
    }
}

/// Faces, edges and display mesh for a triangle mesh file (STL, OBJ, 3MF).
pub fn display_from_mesh(m: &TriMesh) -> DisplayMesh {
    geom_from_mesh(m).display()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unit cube from 12 triangles with every vertex repeated, as STL has it.
    pub fn soup_cube(size: f64) -> TriMesh {
        let c = |i: usize| -> V3 {
            [
                (i & 1) as f64 * size,
                ((i >> 1) & 1) as f64 * size,
                ((i >> 2) & 1) as f64 * size,
            ]
        };
        // Outward, counter-clockwise.
        let quads = [
            [0, 2, 3, 1], // z = 0
            [4, 5, 7, 6], // z = 1
            [0, 1, 5, 4], // y = 0
            [2, 6, 7, 3], // y = 1
            [0, 4, 6, 2], // x = 0
            [1, 3, 7, 5], // x = 1
        ];
        let mut m = TriMesh::default();
        for q in quads {
            for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                let base = m.pos.len() as u32;
                m.pos.extend(t.map(c));
                m.tris.push([base, base + 1, base + 2]);
            }
        }
        m
    }

    #[test]
    fn welding_a_cube_gives_8_vertices_and_closed_adjacency() {
        let mut m = soup_cube(10.0);
        assert_eq!(m.pos.len(), 36);
        m.weld();
        assert_eq!(m.pos.len(), 8);
        assert_eq!(m.tris.len(), 12);
        assert!(m.adjacency().iter().flatten().all(|&u| u != NONE));
    }

    #[test]
    fn a_cube_has_six_flat_faces_and_twelve_edges() {
        let mut m = soup_cube(10.0);
        m.weld();
        let adj = m.adjacency();
        let (face, n) = m.flat_faces(&adj);
        assert_eq!(n, 6);
        // The two triangles of each side share a face.
        for q in 0..6 {
            assert_eq!(face[2 * q], face[2 * q + 1]);
        }
        let edges = m.feature_edges(&adj, &face);
        assert_eq!(edges.len(), 12);
        let ids: std::collections::HashSet<u32> = edges.iter().map(|e| e.1).collect();
        assert_eq!(ids.len(), 12);
        // The diagonals inside each side are not drawn.
        for ([a, b], _) in &edges {
            let d: Vec<f64> = (0..3).map(|k| (a[k] - b[k]).abs()).collect();
            assert_eq!(d.iter().filter(|&&x| x > 0.0).count(), 1, "{a:?} {b:?}");
        }
    }

    #[test]
    fn display_mesh_splits_vertices_per_face_and_encodes() {
        let mut m = soup_cube(1.0);
        m.weld();
        let d = display_from_mesh(&m);
        // 4 corners per side, unshared, so each side's normal is exact.
        assert_eq!(d.positions.len() / 3, 24);
        for n in d.normals.chunks(3) {
            assert_eq!(n.iter().filter(|&&v| v.abs() == 1.0).count(), 1);
        }
        let b = d.encode();
        assert_eq!(&b[..4], DISPLAY_MAGIC);
        assert_eq!(b.len(), 24 + 4 * (24 * 6 + 12 * 3 + 12 + 12 * 6 + 12));
    }
}
