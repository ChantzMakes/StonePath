//! Geometry import: bytes → [`Profile`]s.
//!
//! Steps: read entities (flattened at [`tol::CHORD_TOL`]) → scale to mm →
//! chain open pieces per layer within [`tol::GAP_CLOSE_TOL`] → normalize
//! orientation by nesting depth (outer CCW, holes CW).

mod dxf;

use crate::geom::{P2, point_in_ring, signed_area, tol};
use crate::model::{Profile, Shape, Units};

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ImportError {
    #[error("DXF parse error at line {line}: {msg}")]
    Parse { line: usize, msg: String },
    #[error("unsupported input: {0}")]
    Unsupported(String),
}

#[derive(Clone, Debug)]
pub struct ImportOptions {
    pub chord_tol: f64,
    pub gap_tol: f64,
    /// Units to assume when the file does not say (`$INSUNITS` missing or 0).
    pub default_units: Units,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            chord_tol: tol::CHORD_TOL,
            gap_tol: tol::GAP_CLOSE_TOL,
            default_units: Units::Mm,
        }
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct ImportResult {
    pub profiles: Vec<Profile>,
    /// mm per drawing unit that was applied.
    pub scale: f64,
    pub warnings: Vec<String>,
}

pub(crate) enum RawShape {
    /// Points + closed flag (closing edge implicit when closed).
    Chain(Vec<P2>, bool),
    Circle(P2, f64),
}

pub(crate) struct Piece {
    pub layer: String,
    pub shape: RawShape,
}

/// Import an ASCII DXF file.
pub fn import_dxf(bytes: &[u8], opts: &ImportOptions) -> Result<ImportResult, ImportError> {
    let raw = dxf::read(bytes, opts.chord_tol)?;
    let mut warnings = raw.warnings;
    let scale = match raw.insunits {
        Some(1) => 25.4,
        Some(4) => 1.0,
        Some(5) => 10.0,
        Some(6) => 1000.0,
        Some(0) | None => {
            let s = match opts.default_units {
                Units::Mm => 1.0,
                Units::Inch => 25.4,
            };
            warnings.push(format!(
                "drawing has no units; assuming {:?}",
                opts.default_units
            ));
            s
        }
        Some(u) => {
            warnings.push(format!("unknown $INSUNITS {u}; assuming mm"));
            1.0
        }
    };
    let pieces = raw
        .pieces
        .into_iter()
        .map(|p| Piece {
            layer: p.layer,
            shape: match p.shape {
                RawShape::Chain(pts, c) => {
                    RawShape::Chain(pts.into_iter().map(|q| q * scale).collect(), c)
                }
                RawShape::Circle(c, r) => RawShape::Circle(c * scale, r * scale),
            },
        })
        .collect();
    let profiles = build_profiles(pieces, opts.gap_tol, &mut warnings);
    Ok(ImportResult {
        profiles,
        scale,
        warnings,
    })
}

/// Remove consecutive duplicate points.
fn dedupe(pts: &mut Vec<P2>) {
    pts.dedup_by(|a, b| a.dist(*b) < tol::POINT_EQ_TOL);
}

/// Chain open pieces (per layer), close loops, normalize orientation.
fn build_profiles(pieces: Vec<Piece>, gap: f64, warnings: &mut Vec<String>) -> Vec<Profile> {
    // (source order key, layer, shape); ids follow first appearance in the file.
    let mut shapes: Vec<(usize, String, Shape)> = Vec::new();
    let mut open: Vec<(usize, String, Vec<P2>)> = Vec::new();
    for (k, p) in pieces.into_iter().enumerate() {
        match p.shape {
            RawShape::Circle(c, r) if r > 0.0 => shapes.push((
                k,
                p.layer,
                Shape::Circle {
                    center: c,
                    radius: r,
                },
            )),
            RawShape::Circle(..) => warnings.push("skipped zero-radius circle".into()),
            RawShape::Chain(mut pts, closed) => {
                dedupe(&mut pts);
                if closed && pts.len() >= 3 {
                    if pts[0].dist(*pts.last().unwrap()) < tol::POINT_EQ_TOL {
                        pts.pop();
                    }
                    shapes.push((
                        k,
                        p.layer,
                        Shape::Polyline {
                            points: pts,
                            closed: true,
                        },
                    ));
                } else if pts.len() >= 2 {
                    open.push((k, p.layer, pts));
                }
            }
        }
    }

    let mut used = vec![false; open.len()];
    for i in 0..open.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let key = open[i].0;
        let layer = open[i].1.clone();
        let mut chain = open[i].2.clone();
        let mut closed = false;
        loop {
            if chain.len() >= 3 && chain[0].dist(*chain.last().unwrap()) <= gap {
                chain.pop();
                closed = true;
                break;
            }
            let end = *chain.last().unwrap();
            if let Some((j, rev)) = nearest(&open, &used, &layer, end, gap) {
                used[j] = true;
                let mut pts = open[j].2.clone();
                if rev {
                    pts.reverse();
                }
                chain.extend_from_slice(&pts[1..]);
                continue;
            }
            let start = chain[0];
            if let Some((j, rev)) = nearest(&open, &used, &layer, start, gap) {
                used[j] = true;
                let mut pts = open[j].2.clone();
                if !rev {
                    pts.reverse();
                }
                // pts now ends at `start`.
                pts.pop();
                pts.extend_from_slice(&chain);
                chain = pts;
                continue;
            }
            break;
        }
        dedupe(&mut chain);
        if closed && chain.len() < 3 {
            warnings.push(format!(
                "dropped degenerate closed chain on layer {layer:?}"
            ));
            continue;
        }
        shapes.push((
            key,
            layer,
            Shape::Polyline {
                points: chain,
                closed,
            },
        ));
    }

    shapes.sort_by_key(|s| s.0);
    let mut shapes: Vec<(String, Shape)> = shapes.into_iter().map(|(_, l, s)| (l, s)).collect();
    normalize_orientation(&mut shapes);
    shapes
        .into_iter()
        .enumerate()
        .map(|(i, (layer, shape))| Profile {
            source: Default::default(),
            z: 0.0,
            hole: None,
            id: i as u32 + 1,
            layer,
            shape,
        })
        .collect()
}

/// Unused piece on `layer` with an endpoint nearest to `q` (within `gap`).
/// Returns (index, reversed) where reversed means its *end* touches `q`.
fn nearest(
    open: &[(usize, String, Vec<P2>)],
    used: &[bool],
    layer: &str,
    q: P2,
    gap: f64,
) -> Option<(usize, bool)> {
    let mut best: Option<(usize, bool, f64)> = None;
    for (j, (_, l, pts)) in open.iter().enumerate() {
        if used[j] || l != layer {
            continue;
        }
        for (rev, p) in [(false, pts[0]), (true, *pts.last().unwrap())] {
            let d = p.dist(q);
            if d <= gap && best.is_none_or(|b| d < b.2) {
                best = Some((j, rev, d));
            }
        }
    }
    best.map(|(j, r, _)| (j, r))
}

/// Outer (even nesting depth) CCW, holes (odd depth) CW.
fn normalize_orientation(shapes: &mut [(String, Shape)]) {
    let probe = |s: &Shape| -> Option<P2> {
        match s {
            Shape::Polyline {
                points,
                closed: true,
            } => Some(points[0]),
            Shape::Circle { center, radius } => Some(*center + P2::new(*radius, 0.0)),
            _ => None,
        }
    };
    let contains = |s: &Shape, p: P2| -> bool {
        match s {
            Shape::Polyline {
                points,
                closed: true,
            } => point_in_ring(p, points),
            Shape::Circle { center, radius } => center.dist(p) < *radius,
            _ => false,
        }
    };
    let depths: Vec<usize> = (0..shapes.len())
        .map(|i| match probe(&shapes[i].1) {
            None => 0,
            Some(p) => (0..shapes.len())
                .filter(|&j| j != i && contains(&shapes[j].1, p))
                .count(),
        })
        .collect();
    for (i, (_, s)) in shapes.iter_mut().enumerate() {
        if let Shape::Polyline {
            points,
            closed: true,
        } = s
        {
            let ccw = signed_area(points) > 0.0;
            let want_ccw = depths[i] % 2 == 0;
            if ccw != want_ccw {
                points.reverse();
            }
        }
    }
}

#[cfg(test)]
mod tests;
