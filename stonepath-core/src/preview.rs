//! Display data for viewers: toolpaths and profiles flattened to polylines.
//!
//! Nothing here feeds G-code; arcs are chorded at [`tol::PREVIEW_CHORD_TOL`]
//! purely for drawing.

use crate::geom::{P2, P3, flatten_arc, tol};
use crate::model::{Profile, Shape};
use crate::toolpath::{MoveKind, Seg, Toolpath};
use serde::Serialize;

/// Consecutive moves of one kind, as a connected polyline.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PreviewRun {
    pub kind: MoveKind,
    /// At least two points; the first is where the run starts.
    pub points: Vec<P3>,
}

/// Flatten a toolpath into runs of equal [`MoveKind`]. The first move has no
/// known start and only sets the position.
pub fn toolpath_runs(tp: &Toolpath, chord_tol: f64) -> Vec<PreviewRun> {
    let mut runs: Vec<PreviewRun> = Vec::new();
    let mut pos: Option<P3> = None;
    for m in &tp.moves {
        let to = m.seg.end();
        let Some(from) = pos else {
            pos = Some(to);
            continue;
        };
        let mut pts = Vec::new();
        match m.seg {
            // No extent to draw.
            Seg::Dwell { .. } => continue,
            Seg::Line { .. } => pts.push(to),
            Seg::Arc { center, cw, .. } => {
                let mut flat = Vec::new();
                flatten_arc(from.xy(), to.xy(), center, cw, chord_tol, &mut flat);
                let n = flat.len() as f64;
                // Helical arcs: interpolate Z along the chord points.
                pts.extend(
                    flat.iter()
                        .enumerate()
                        .map(|(i, p)| p.with_z(from.z + (to.z - from.z) * (i as f64 + 1.0) / n)),
                );
            }
        }
        match runs.last_mut() {
            Some(r) if r.kind == m.kind => r.points.extend(pts),
            _ => {
                let mut points = vec![from];
                points.extend(pts);
                runs.push(PreviewRun {
                    kind: m.kind,
                    points,
                });
            }
        }
        pos = Some(to);
    }
    runs
}

/// Outline of a profile at Z = 0. Closed shapes repeat the first point.
pub fn profile_outline(p: &Profile, chord_tol: f64) -> Vec<P2> {
    match &p.shape {
        Shape::Polyline { points, closed } => {
            let mut v = points.clone();
            if *closed && let Some(&f) = points.first() {
                v.push(f);
            }
            v
        }
        Shape::Circle { center, radius } => {
            let s = *center + P2::new(*radius, 0.0);
            let mut v = vec![s];
            // Two half arcs: a full-circle sweep from a point to itself.
            let m = *center - P2::new(*radius, 0.0);
            flatten_arc(s, m, *center, false, chord_tol, &mut v);
            flatten_arc(m, s, *center, false, chord_tol, &mut v);
            v
        }
    }
}

/// Toolpaths of a whole generation, tagged with their operation.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PreviewPath {
    pub op_name: String,
    pub tool_id: u32,
    pub runs: Vec<PreviewRun>,
}

pub fn preview_paths(paths: &[Toolpath]) -> Vec<PreviewPath> {
    paths
        .iter()
        .map(|tp| PreviewPath {
            op_name: tp.op_name.clone(),
            tool_id: tp.tool_id,
            runs: toolpath_runs(tp, tol::PREVIEW_CHORD_TOL),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toolpath::{Move, ResolvedHeights};

    fn tp(moves: Vec<Move>) -> Toolpath {
        Toolpath {
            tool_id: 1,
            rpm: 1.0,
            op_name: "t".into(),
            heights: ResolvedHeights {
                clearance: 10.0,
                retract: 5.0,
                feed: 2.0,
                top: 0.0,
                bottom: -1.0,
            },
            moves,
        }
    }

    fn line(kind: MoveKind, x: f64, y: f64, z: f64) -> Move {
        Move {
            kind,
            seg: Seg::Line {
                to: P3::new(x, y, z),
            },
            feed: None,
        }
    }

    #[test]
    fn runs_group_by_kind_and_share_endpoints() {
        use MoveKind::*;
        let r = toolpath_runs(
            &tp(vec![
                line(Rapid, 0.0, 0.0, 10.0),
                line(Rapid, 0.0, 0.0, 2.0),
                line(Plunge, 0.0, 0.0, -1.0),
                line(Feed, 5.0, 0.0, -1.0),
                line(Feed, 5.0, 5.0, -1.0),
                line(Retract, 5.0, 5.0, 5.0),
            ]),
            0.01,
        );
        let kinds: Vec<_> = r.iter().map(|r| r.kind).collect();
        assert_eq!(kinds, vec![Rapid, Plunge, Feed, Retract]);
        assert_eq!(r[0].points.len(), 2);
        assert_eq!(r[2].points.len(), 3);
        for w in r.windows(2) {
            assert_eq!(w[0].points.last(), w[1].points.first());
        }
    }

    #[test]
    fn arcs_are_chorded_within_tolerance_and_helical_z_interpolates() {
        let r = toolpath_runs(
            &tp(vec![
                line(MoveKind::Rapid, 10.0, 0.0, 0.0),
                Move {
                    kind: MoveKind::Feed,
                    seg: Seg::Arc {
                        to: P3::new(-10.0, 0.0, -2.0),
                        center: P2::new(0.0, 0.0),
                        cw: false,
                    },
                    feed: Some(100.0),
                },
            ]),
            0.01,
        );
        let pts = &r[0].points;
        assert!(pts.len() > 10);
        for p in pts {
            assert!((p.xy().len() - 10.0).abs() < 1e-9);
            assert!(p.y >= -1e-9, "CCW from +X to -X passes through +Y");
        }
        assert_eq!(pts.last().unwrap().z, -2.0);
        assert!(pts.windows(2).all(|w| w[1].z <= w[0].z));
    }

    #[test]
    fn circle_outline_is_closed() {
        let p = Profile {
            id: 1,
            layer: String::new(),
            shape: Shape::Circle {
                center: P2::new(1.0, 2.0),
                radius: 3.0,
            },
        };
        let o = profile_outline(&p, 0.01);
        assert_eq!(o.first(), o.last());
        assert!(
            o.iter()
                .all(|q| (q.dist(P2::new(1.0, 2.0)) - 3.0).abs() < 1e-9)
        );
    }
}
