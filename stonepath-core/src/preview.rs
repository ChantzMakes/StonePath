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

/// Where one move is drawn: run index and the inclusive range of that run's
/// points. A move with no extent (the first move, a dwell) has
/// `first == last`, at the point where it happens; None before any run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveSpan {
    pub run: usize,
    pub first: usize,
    pub last: usize,
}

/// Flatten a toolpath into runs of equal [`MoveKind`]. The first move has no
/// known start and only sets the position.
pub fn toolpath_runs(tp: &Toolpath, chord_tol: f64) -> Vec<PreviewRun> {
    toolpath_runs_spans(tp, chord_tol).0
}

/// [`toolpath_runs`], plus where each move of the toolpath lies in them.
pub fn toolpath_runs_spans(
    tp: &Toolpath,
    chord_tol: f64,
) -> (Vec<PreviewRun>, Vec<Option<MoveSpan>>) {
    let mut runs: Vec<PreviewRun> = Vec::new();
    let mut spans: Vec<Option<MoveSpan>> = Vec::with_capacity(tp.moves.len());
    let mut pos: Option<P3> = None;
    // The last point drawn, for moves without extent.
    let here = |runs: &Vec<PreviewRun>| {
        runs.last().map(|r| MoveSpan {
            run: runs.len() - 1,
            first: r.points.len() - 1,
            last: r.points.len() - 1,
        })
    };
    for m in &tp.moves {
        let to = m.seg.end();
        let Some(from) = pos else {
            pos = Some(to);
            spans.push(None);
            continue;
        };
        let mut pts = Vec::new();
        match m.seg {
            // No extent to draw.
            Seg::Dwell { .. } => {
                spans.push(here(&runs));
                continue;
            }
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
        let n = pts.len();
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
        let r = runs.len() - 1;
        let len = runs[r].points.len();
        spans.push(Some(MoveSpan {
            run: r,
            first: len - 1 - n,
            last: len - 1,
        }));
        pos = Some(to);
    }
    (runs, spans)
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
    pub op_id: u32,
    pub op_name: String,
    pub tool_id: u32,
    pub runs: Vec<PreviewRun>,
}

pub fn preview_paths(paths: &[Toolpath]) -> Vec<PreviewPath> {
    paths
        .iter()
        .map(|tp| PreviewPath {
            op_id: tp.op_id,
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
            op_id: 0,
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
    fn spans_say_where_each_move_is_drawn() {
        use MoveKind::*;
        let t = tp(vec![
            line(Rapid, 0.0, 0.0, 10.0),
            line(Rapid, 0.0, 0.0, 2.0),
            line(Plunge, 0.0, 0.0, -1.0),
            Move {
                kind: Dwell,
                seg: Seg::Dwell {
                    at: P3::new(0.0, 0.0, -1.0),
                    secs: 1.0,
                },
                feed: None,
            },
            line(Feed, 5.0, 0.0, -1.0),
            line(Feed, 5.0, 5.0, -1.0),
        ]);
        let (runs, spans) = toolpath_runs_spans(&t, 0.01);
        assert_eq!(runs, toolpath_runs(&t, 0.01));
        assert_eq!(spans.len(), t.moves.len());
        let s = |run, first, last| Some(MoveSpan { run, first, last });
        assert_eq!(
            spans,
            vec![
                None,
                s(0, 0, 1),
                s(1, 0, 1),
                s(1, 1, 1),
                s(2, 0, 1),
                s(2, 1, 2)
            ]
        );
        // Every span ends at the move's end point.
        for (m, sp) in t.moves.iter().zip(&spans).skip(1) {
            let sp = sp.unwrap();
            assert_eq!(runs[sp.run].points[sp.last], m.seg.end());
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
            source: Default::default(),
            z: 0.0,
            hole: None,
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
