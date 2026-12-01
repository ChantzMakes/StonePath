//! Selections on a model → [`GeometryRef`]s, and finding them again after
//! the model file is re-imported.

use super::{Analysis, Step, Welder, outline, p3, v3};
use crate::mesh::{V3, dot, norm, sub, unit};
use std::collections::HashMap;
use stonepath_core::geom::tol;
use stonepath_core::model::{DerivedLoop, GeometryKind, GeometryRef, Signature};

#[derive(Debug, thiserror::Error, PartialEq)]
#[error("{0}")]
pub struct SelectError(pub String);

fn err<T>(m: impl Into<String>) -> Result<T, SelectError> {
    Err(SelectError(m.into()))
}

/// Derive what the selection `ids` of `kind` gives (faces, edges or hole
/// wall faces; none for the silhouette and sections). `t` is the setup's
/// placement transform, used by the silhouette and sections only.
pub fn derive(
    a: &Analysis,
    model_id: u32,
    model_hash: &str,
    kind: &GeometryKind,
    ids: &[u32],
    t: &[f64; 16],
) -> Result<GeometryRef, SelectError> {
    let mut r = GeometryRef {
        model_id,
        model_hash: model_hash.to_string(),
        kind: kind.clone(),
        ids: Vec::new(),
        signatures: Vec::new(),
        loops: Vec::new(),
        holes: Vec::new(),
        taken_with: None,
        missing: None,
    };
    match kind {
        GeometryKind::FaceArea | GeometryKind::FaceOutline => {
            if ids.is_empty() {
                return err("no face selected");
            }
            for &id in ids {
                let Some(f) = a.faces.get(id as usize) else {
                    return err(format!("face {id} is not on this model"));
                };
                if !f.planar {
                    return err(format!("face {id} is not flat. Pick a flat face."));
                }
                for l in &f.loops {
                    let island = !l.outer && l.step == Step::Rises;
                    if l.outer || (island && *kind == GeometryKind::FaceArea) {
                        r.loops.push(DerivedLoop {
                            points: a.loop_points(l).into_iter().map(p3).collect(),
                            closed: true,
                            island,
                        });
                    }
                }
                r.ids.push(id);
                r.signatures.push(f.signature());
            }
        }
        GeometryKind::EdgeChain => {
            if ids.is_empty() {
                return err("no edge selected");
            }
            let mut segs: Vec<[V3; 2]> = Vec::new();
            for &id in ids {
                let s: Vec<[V3; 2]> = a
                    .edges
                    .iter()
                    .filter(|e| e.1 == id)
                    .map(|e| e.0)
                    .collect();
                if s.is_empty() {
                    return err(format!("edge {id} is not on this model"));
                }
                r.signatures.push(edge_signature(&s));
                segs.extend(s);
                r.ids.push(id);
            }
            r.loops = chain(&segs);
        }
        GeometryKind::Holes => {
            for &id in ids {
                let Some(h) = a.holes.iter().find(|h| h.faces.contains(&id)) else {
                    return err(format!("face {id} is not the wall of a hole"));
                };
                if r.ids.contains(&h.id()) {
                    continue;
                }
                r.ids.push(h.id());
                r.signatures.push(h.signature());
                r.holes.push(h.hole.clone());
            }
            if r.holes.is_empty() {
                return err("no hole selected");
            }
        }
        GeometryKind::Silhouette => {
            r.loops = outline::silhouette(a, t);
            r.taken_with = Some(*t);
            if r.loops.is_empty() {
                return err("the model has no outline from above in this setup");
            }
        }
        GeometryKind::Section { z } => {
            r.loops = outline::section(a, t, *z);
            r.taken_with = Some(*t);
            if r.loops.is_empty() {
                return err(format!("the model has no material at Z {z:.3} in this setup"));
            }
        }
    }
    Ok(r)
}

/// Unit chord, length and length-weighted midpoint of an edge's segments.
fn edge_signature(segs: &[[V3; 2]]) -> Signature {
    let mut len = 0.0;
    let mut mid = [0.0; 3];
    for [p, q] in segs {
        let l = norm(sub(*q, *p));
        len += l;
        for k in 0..3 {
            mid[k] += l * (p[k] + q[k]) / 2.0;
        }
    }
    let mid = if len > 0.0 { mid.map(|v| v / len) } else { mid };
    let ends = chain(segs);
    let chord = ends
        .first()
        .filter(|l| !l.closed)
        .and_then(|l| Some(unit(sub(v3(*l.points.last()?), v3(*l.points.first()?)))))
        .unwrap_or([0.0; 3]);
    Signature {
        normal: p3(chord),
        size: len,
        centroid: p3(mid),
    }
}

/// Chain segments end to end into polylines: open chains first (from a
/// free end), then closed loops.
fn chain(segs: &[[V3; 2]]) -> Vec<DerivedLoop> {
    let mut w = Welder::new(tol::MESH_WELD_TOL);
    let mut adj: HashMap<u32, Vec<(u32, usize)>> = HashMap::new();
    for (i, [p, q]) in segs.iter().enumerate() {
        let (a, b) = (w.id(*p), w.id(*q));
        if a == b {
            continue;
        }
        adj.entry(a).or_default().push((b, i));
        adj.entry(b).or_default().push((a, i));
    }
    let mut used = vec![false; segs.len()];
    let mut out = Vec::new();
    let mut verts: Vec<u32> = adj.keys().copied().collect();
    verts.sort_unstable();
    // Free ends first, then whatever is left (closed loops).
    let order: Vec<u32> = verts
        .iter()
        .copied()
        .filter(|v| adj[v].len() == 1)
        .chain(verts.iter().copied())
        .collect();
    for s in order {
        while let Some(&(n, i)) = adj[&s].iter().find(|(_, i)| !used[*i]) {
            used[i] = true;
            let mut pts = vec![w.pts[s as usize], w.pts[n as usize]];
            let mut cur = n;
            let mut closed = false;
            while let Some(&(m, j)) = adj[&cur].iter().find(|(_, j)| !used[*j]) {
                used[j] = true;
                if m == s {
                    closed = true;
                    break;
                }
                pts.push(w.pts[m as usize]);
                cur = m;
            }
            out.push(DerivedLoop {
                points: pts.into_iter().map(p3).collect(),
                closed,
                island: false,
            });
        }
    }
    out
}

fn sig_match(want: &Signature, got: &Signature, either_way: bool) -> bool {
    let (n0, n1) = (v3(want.normal), v3(got.normal));
    let cos = tol::SIGNATURE_NORMAL_TOL_DEG.to_radians().cos();
    let normal_ok = if norm(n0) == 0.0 || norm(n1) == 0.0 {
        norm(n0) == norm(n1)
    } else {
        let d = dot(n0, n1);
        d >= cos || (either_way && -d >= cos)
    };
    normal_ok
        && (want.size - got.size).abs() <= tol::SIGNATURE_SIZE_REL_TOL * want.size.abs().max(1.0)
        && want.centroid.dist3(got.centroid) <= tol::SIGNATURE_POS_TOL
}

/// The candidate that matches `want` best (nearest centroid), if any.
fn best<'a>(
    want: &Signature,
    cands: impl Iterator<Item = (u32, Signature)> + 'a,
    either_way: bool,
) -> Option<u32> {
    cands
        .filter(|(_, s)| sig_match(want, s, either_way))
        .min_by(|a, b| {
            want.centroid
                .dist3(a.1.centroid)
                .total_cmp(&want.centroid.dist3(b.1.centroid))
        })
        .map(|(id, _)| id)
}

/// Find a selection again on a re-imported model `a` (file `name`, hash
/// `hash`): first by id, checked against its signature, then by signature
/// alone. A selection that can't be found keeps its old geometry and gets
/// [`GeometryRef::missing`]: "`what` no longer found in `name`. Reselect
/// the face." Silhouettes and sections are taken again.
pub fn resolve(
    a: &Analysis,
    r: &GeometryRef,
    t: &[f64; 16],
    hash: &str,
    name: &str,
    what: &str,
) -> GeometryRef {
    let noun = match &r.kind {
        GeometryKind::FaceArea | GeometryKind::FaceOutline if r.ids.len() > 1 => "faces",
        GeometryKind::FaceArea | GeometryKind::FaceOutline => "face",
        GeometryKind::EdgeChain => "edges",
        GeometryKind::Holes if r.holes.len() > 1 => "holes",
        GeometryKind::Holes => "hole",
        GeometryKind::Silhouette => "outline",
        GeometryKind::Section { .. } => "section",
    };
    let missing = || GeometryRef {
        missing: Some(format!(
            "{what} no longer found in {name}. Reselect the {noun}."
        )),
        ..r.clone()
    };
    let ids: Option<Vec<u32>> = match &r.kind {
        GeometryKind::Silhouette | GeometryKind::Section { .. } => Some(Vec::new()),
        GeometryKind::FaceArea | GeometryKind::FaceOutline => r
            .ids
            .iter()
            .enumerate()
            .map(|(i, &id)| {
                let Some(want) = r.signatures.get(i) else {
                    return a.faces.get(id as usize).map(|_| id);
                };
                let faces = || {
                    a.faces
                        .iter()
                        .enumerate()
                        .filter(|(_, f)| f.planar)
                        .map(|(k, f)| (k as u32, f.signature()))
                };
                faces()
                    .find(|(k, s)| *k == id && sig_match(want, s, false))
                    .map(|(k, _)| k)
                    .or_else(|| best(want, faces(), false))
            })
            .collect(),
        GeometryKind::EdgeChain => {
            let mut by_edge: HashMap<u32, Vec<[V3; 2]>> = HashMap::new();
            for (s, e) in &a.edges {
                by_edge.entry(*e).or_default().push(*s);
            }
            let sigs: Vec<(u32, Signature)> = by_edge
                .iter()
                .map(|(&e, s)| (e, edge_signature(s)))
                .collect();
            r.ids
                .iter()
                .enumerate()
                .map(|(i, &id)| {
                    let Some(want) = r.signatures.get(i) else {
                        return by_edge.contains_key(&id).then_some(id);
                    };
                    sigs.iter()
                        .find(|(k, s)| *k == id && sig_match(want, s, true))
                        .map(|(k, _)| *k)
                        .or_else(|| best(want, sigs.iter().copied(), true))
                })
                .collect()
        }
        GeometryKind::Holes => r
            .holes
            .iter()
            .map(|want| a.holes.iter().find(|h| h.same_as(want)).map(|h| h.id()))
            .collect(),
    };
    let Some(ids) = ids else {
        return missing();
    };
    match derive(a, r.model_id, hash, &r.kind, &ids, t) {
        Ok(new) => new,
        Err(_) => missing(),
    }
}
