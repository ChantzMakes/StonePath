//! Toolpath IR. Operations emit this; only `post` turns it into G-code text.

use crate::geom::{P2, P3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MoveKind {
    Rapid,
    Feed,
    Plunge,
    Ramp,
    LeadIn,
    LeadOut,
    /// Vertical move up at rapid.
    Retract,
    /// Pause in place ([`Seg::Dwell`]).
    Dwell,
}

impl MoveKind {
    /// Rapid-traverse moves (no feed rate).
    pub fn is_rapid(self) -> bool {
        matches!(self, MoveKind::Rapid | MoveKind::Retract)
    }

    /// Moves that engage material at a feed rate.
    pub fn is_cutting(self) -> bool {
        !self.is_rapid() && self != MoveKind::Dwell
    }
}

/// One segment, ending at `to`. Arcs lie in XY; a Z change along an arc
/// makes it helical.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Seg {
    Line {
        to: P3,
    },
    Arc {
        to: P3,
        center: P2,
        cw: bool,
    },
    /// Stay at `at` (the current position) for `secs` seconds.
    Dwell {
        at: P3,
        secs: f64,
    },
}

impl Seg {
    pub fn end(&self) -> P3 {
        match *self {
            Seg::Line { to } | Seg::Arc { to, .. } | Seg::Dwell { at: to, .. } => to,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Move {
    pub kind: MoveKind,
    pub seg: Seg,
    /// mm/min; `None` for rapids.
    pub feed: Option<f64>,
}

/// The operation's five heights as absolute Z values (same frame as the moves).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResolvedHeights {
    pub clearance: f64,
    pub retract: f64,
    pub feed: f64,
    pub top: f64,
    pub bottom: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Toolpath {
    pub tool_id: u32,
    pub rpm: f64,
    /// The operation's id ([`crate::model::OpCommon::id`]).
    pub op_id: u32,
    pub op_name: String,
    /// Kept with the path so the validator can enforce rapid rules.
    pub heights: ResolvedHeights,
    pub moves: Vec<Move>,
}

impl Toolpath {
    /// Shift every coordinate (moves, arc centers, heights) by `-origin`.
    pub fn to_frame(&self, origin: P3) -> Toolpath {
        let p = |q: P3| P3::new(q.x - origin.x, q.y - origin.y, q.z - origin.z);
        let c = |q: P2| P2::new(q.x - origin.x, q.y - origin.y);
        let h = self.heights;
        Toolpath {
            heights: ResolvedHeights {
                clearance: h.clearance - origin.z,
                retract: h.retract - origin.z,
                feed: h.feed - origin.z,
                top: h.top - origin.z,
                bottom: h.bottom - origin.z,
            },
            moves: self
                .moves
                .iter()
                .map(|m| Move {
                    seg: match m.seg {
                        Seg::Line { to } => Seg::Line { to: p(to) },
                        Seg::Arc { to, center, cw } => Seg::Arc {
                            to: p(to),
                            center: c(center),
                            cw,
                        },
                        Seg::Dwell { at, secs } => Seg::Dwell { at: p(at), secs },
                    },
                    ..*m
                })
                .collect(),
            ..self.clone()
        }
    }
}
