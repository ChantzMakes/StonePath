//! Outlines in setup coordinates: the silhouette seen from above and a
//! section at a height. Both depend on how the model is placed, so they
//! are taken with a placement transform and recorded with it.

use super::{Analysis, Welder, xform, xform_dir};
use crate::mesh::V3;
use std::collections::HashMap;
use stonepath_core::geom::{BoolOp, P2, P3, Ring, boolean, signed_area};
use stonepath_core::model::DerivedLoop;

/// A face (or triangle) looks up when its normal's Z is above this.
const UP_Z: f64 = 1.0e-9;

/// The model's outline from above: the union of everything that faces up,
/// projected to XY (flat faces by their loops, curved ones triangle by
/// triangle). Only outer boundaries are kept, for outside-profile cutouts;
/// holes through the part are left to Drill and Bore. The loops lie at the
/// model's bottom.
pub fn silhouette(a: &Analysis, t: &[f64; 16]) -> Vec<DerivedLoop> {
    let pos: Vec<V3> = a.pos.iter().map(|&p| xform(t, p)).collect();
    let xy = |v: u32| P2::new(pos[v as usize][0], pos[v as usize][1]);
    let mut rings: Vec<Ring> = Vec::new();
    for fd in &a.faces {
        if fd.planar && xform_dir(t, fd.normal)[2] > UP_Z {
            for l in &fd.loops {
                rings.push(l.verts.iter().map(|&v| xy(v)).collect());
            }
            continue;
        }
        for &tri in &fd.tris {
            if xform_dir(t, a.tri_normal(tri))[2] > UP_Z {
                rings.push(a.tris[tri as usize].iter().map(|&v| xy(v)).collect());
            }
        }
    }
    let bottom = a
        .tris
        .iter()
        .flatten()
        .map(|&v| pos[v as usize][2])
        .fold(f64::INFINITY, f64::min);
    boolean(BoolOp::Union, &rings, &[])
        .into_iter()
        .filter(|r| signed_area(r) > 0.0)
        .map(|r| DerivedLoop {
            points: r.iter().map(|p| p.with_z(bottom)).collect(),
            closed: true,
            island: false,
        })
        .collect()
}

/// The model cut at height `z` (setup coordinates): closed loops with the
/// material on their left, so outer boundaries run counter-clockwise.
pub fn section(a: &Analysis, t: &[f64; 16], z: f64) -> Vec<DerivedLoop> {
    let pos: Vec<V3> = a.pos.iter().map(|&p| xform(t, p)).collect();
    let mut w = Welder::new(1.0e-6);
    let mut next: HashMap<u32, u32> = HashMap::new();
    for (ti, tri) in a.tris.iter().enumerate() {
        let p = tri.map(|v| pos[v as usize]);
        let above = p.map(|q| q[2] >= z);
        if above.iter().all(|&b| b) || above.iter().all(|&b| !b) {
            continue;
        }
        let mut cut: Vec<V3> = Vec::new();
        for e in 0..3 {
            let (u, v) = (p[e], p[(e + 1) % 3]);
            if above[e] != above[(e + 1) % 3] {
                let s = (z - u[2]) / (v[2] - u[2]);
                cut.push([u[0] + (v[0] - u[0]) * s, u[1] + (v[1] - u[1]) * s, z]);
            }
        }
        if cut.len() != 2 {
            continue;
        }
        let n = xform_dir(t, a.tri_normal(ti as u32));
        let d = [cut[1][0] - cut[0][0], cut[1][1] - cut[0][1]];
        // Material is behind the normal: keep it on the left of travel.
        let (s, e) = if -d[1] * n[0] + d[0] * n[1] < 0.0 {
            (cut[0], cut[1])
        } else {
            (cut[1], cut[0])
        };
        let (si, ei) = (w.id(s), w.id(e));
        if si != ei {
            next.insert(si, ei);
        }
    }
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut starts: Vec<u32> = next.keys().copied().collect();
    starts.sort_unstable();
    for s in starts {
        if seen.contains(&s) {
            continue;
        }
        let mut pts = Vec::new();
        let mut cur = s;
        let mut closed = false;
        while seen.insert(cur) {
            let p = w.pts[cur as usize];
            pts.push(P3::new(p[0], p[1], z));
            match next.get(&cur) {
                Some(&n) if n == s => {
                    closed = true;
                    break;
                }
                Some(&n) => cur = n,
                None => break,
            }
        }
        if closed && pts.len() >= 3 {
            out.push(DerivedLoop {
                points: pts,
                closed: true,
                island: false,
            });
        }
    }
    out
}

/// The model's top surface in setup coordinates, sampled at the centres of
/// an `nx` × `ny` grid of `cell` mm from `origin` (the simulator's grid),
/// row by row: the highest point of the model above each centre, or `None`
/// where the model is not.
pub fn top_surface(
    a: &Analysis,
    t: &[f64; 16],
    origin: P2,
    cell: f64,
    nx: usize,
    ny: usize,
) -> Vec<Option<f64>> {
    let pos: Vec<V3> = a.pos.iter().map(|&p| xform(t, p)).collect();
    let mut out: Vec<Option<f64>> = vec![None; nx * ny];
    let eps = 1.0e-9;
    for tri in &a.tris {
        let [p, q, r] = tri.map(|v| pos[v as usize]);
        // Plane z = z0 + gx (x - x0) + gy (y - y0); skip vertical triangles.
        let (u, v) = (
            [q[0] - p[0], q[1] - p[1], q[2] - p[2]],
            [r[0] - p[0], r[1] - p[1], r[2] - p[2]],
        );
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        if n[2].abs() <= eps * (n[0].abs() + n[1].abs() + n[2].abs()).max(eps) {
            continue;
        }
        let (gx, gy) = (-n[0] / n[2], -n[1] / n[2]);
        let lo = |k: usize| p[k].min(q[k]).min(r[k]);
        let hi = |k: usize| p[k].max(q[k]).max(r[k]);
        let i0 = (((lo(0) - origin.x) / cell - 0.5).ceil().max(0.0)) as usize;
        let j0 = (((lo(1) - origin.y) / cell - 0.5).ceil().max(0.0)) as usize;
        let i1 = (((hi(0) - origin.x) / cell - 0.5).floor() + 1.0).clamp(0.0, nx as f64) as usize;
        let j1 = (((hi(1) - origin.y) / cell - 0.5).floor() + 1.0).clamp(0.0, ny as f64) as usize;
        let side =
            |a: V3, b: V3, x: f64, y: f64| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
        for j in j0..j1 {
            let y = origin.y + (j as f64 + 0.5) * cell;
            for i in i0..i1 {
                let x = origin.x + (i as f64 + 0.5) * cell;
                let (d1, d2, d3) = (side(p, q, x, y), side(q, r, x, y), side(r, p, x, y));
                let inside = (d1 >= -eps && d2 >= -eps && d3 >= -eps)
                    || (d1 <= eps && d2 <= eps && d3 <= eps);
                if !inside {
                    continue;
                }
                let z = p[2] + gx * (x - p[0]) + gy * (y - p[1]);
                let c = &mut out[j * nx + i];
                *c = Some(c.map_or(z, |o: f64| o.max(z)));
            }
        }
    }
    out
}
