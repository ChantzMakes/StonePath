//! Safety validator. Runs on every toolpath before posting; any
//! [`Severity::Error`] blocks G-code output.

use crate::geom::{P3, tol};
use crate::model::{Setup, Tool};
use crate::toolpath::{MoveKind, Seg, Toolpath};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Severity {
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Issue {
    pub severity: Severity,
    pub op: String,
    /// The operation's id, when the issue belongs to one.
    pub op_id: Option<u32>,
    /// Index into the toolpath's moves, when the issue is about one move.
    pub move_index: Option<usize>,
    pub message: String,
}

impl Issue {
    pub fn error(op: &str, idx: Option<usize>, msg: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            op: op.into(),
            op_id: None,
            move_index: idx,
            message: msg.into(),
        }
    }
    pub fn warning(op: &str, idx: Option<usize>, msg: impl Into<String>) -> Self {
        Self {
            severity: Severity::Warning,
            op: op.into(),
            op_id: None,
            move_index: idx,
            message: msg.into(),
        }
    }
}

impl Issue {
    /// The same issue, tied to operation `id`.
    pub fn for_op(mut self, id: u32) -> Self {
        self.op_id = Some(id);
        self
    }
}

impl std::fmt::Display for Issue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let sev = match self.severity {
            Severity::Warning => "warning",
            Severity::Error => "error",
        };
        write!(f, "{sev}: [{}]", self.op)?;
        if let Some(i) = self.move_index {
            write!(f, " move {i}")?;
        }
        write!(f, ": {}", self.message)
    }
}

pub fn has_errors(issues: &[Issue]) -> bool {
    issues.iter().any(|i| i.severity == Severity::Error)
}

const EPS: f64 = tol::POINT_EQ_TOL;

/// Validate toolpaths (model coordinates) against the setup's stock and tools.
pub fn validate(paths: &[Toolpath], setup: &Setup, tools: &[Tool]) -> Vec<Issue> {
    let mut out = Vec::new();
    for tp in paths {
        let from = out.len();
        validate_one(tp, setup, tools, &mut out);
        for i in &mut out[from..] {
            i.op_id = Some(tp.op_id);
        }
    }
    out
}

fn validate_one(tp: &Toolpath, setup: &Setup, tools: &[Tool], out: &mut Vec<Issue>) {
    let op = tp.op_name.as_str();
    let h = tp.heights;
    let stock_top = setup.stock.top_z();
    let stock_bottom = setup.stock.bottom_z();
    let Some(tool) = tools.iter().find(|t| t.id == tp.tool_id) else {
        out.push(Issue::error(
            op,
            None,
            format!("tool id {} not found", tp.tool_id),
        ));
        return;
    };
    if tp.rpm.is_nan() || tp.rpm <= 0.0 {
        out.push(Issue::error(op, None, "spindle RPM is missing or zero"));
    }

    let mut pos: Option<P3> = None;
    let mut last_plunge_z: Option<f64> = None;
    let mut run_ref = stock_top;
    let mut prev_descending = false;
    let mut min_cut_z = f64::INFINITY;
    let mut cutting_moves = 0usize;
    // (count, first index, lowest z) of moves below the stock.
    let mut below: (usize, Option<usize>, f64) = (0, None, f64::INFINITY);

    for (i, m) in tp.moves.iter().enumerate() {
        let to = m.seg.end();
        let idx = Some(i);

        if to.z < stock_bottom - EPS {
            below.0 += 1;
            below.1.get_or_insert(i);
            below.2 = below.2.min(to.z);
        }

        let is_dwell_seg = matches!(m.seg, Seg::Dwell { .. });
        if is_dwell_seg != (m.kind == MoveKind::Dwell) {
            out.push(Issue::error(op, idx, "dwell kind and segment do not match"));
            pos = Some(to);
            continue;
        }
        if let Seg::Dwell { secs, .. } = m.seg {
            if secs.is_nan() || secs <= 0.0 {
                out.push(Issue::error(op, idx, "dwell time must be > 0"));
            }
            if pos.is_none_or(|p| p.dist3(to) > EPS) {
                out.push(Issue::error(
                    op,
                    idx,
                    "dwell must stay at the current position",
                ));
            }
            prev_descending = false;
            pos = Some(to);
            continue;
        }

        if m.kind.is_rapid() {
            if matches!(m.seg, Seg::Arc { .. }) {
                out.push(Issue::error(op, idx, "rapid move cannot be an arc"));
            }
            let xy_moves = pos.is_none_or(|p| p.xy().dist(to.xy()) > EPS);
            match m.kind {
                MoveKind::Retract => {
                    if pos.is_some() && xy_moves {
                        out.push(Issue::error(
                            op,
                            idx,
                            "retract must be straight up (XY changed)",
                        ));
                    }
                    if pos.is_some_and(|p| to.z < p.z - EPS) {
                        out.push(Issue::error(op, idx, "retract moves down"));
                    }
                }
                _ => {
                    if to.z < h.feed - EPS {
                        out.push(Issue::error(
                            op,
                            idx,
                            format!("rapid to Z {:.3}, below feed height {:.3}", to.z, h.feed),
                        ));
                    }
                    // Posts do Z-first when going up, XY-first when going down,
                    // so XY travel happens at the higher of the two Zs.
                    let travel_z = pos.map_or(to.z, |p| p.z.max(to.z));
                    if xy_moves && travel_z < h.retract - EPS {
                        out.push(Issue::error(
                            op,
                            idx,
                            format!(
                                "XY rapid at Z {travel_z:.3}, below retract height {:.3}",
                                h.retract
                            ),
                        ));
                    }
                }
            }
        } else {
            cutting_moves += 1;
            match m.feed {
                Some(f) if f > 0.0 => {}
                _ => out.push(Issue::error(op, idx, "feed rate is missing or zero")),
            }
            let Some(from) = pos else {
                out.push(Issue::error(
                    op,
                    idx,
                    "cutting move with unknown start position",
                ));
                pos = Some(to);
                continue;
            };
            if let Seg::Arc { center, .. } = m.seg {
                let r0 = from.xy().dist(center);
                let r1 = to.xy().dist(center);
                if r0 < EPS {
                    out.push(Issue::error(op, idx, "arc has zero radius"));
                } else if (r0 - r1).abs() > tol::ARC_RADIUS_TOL {
                    out.push(Issue::error(
                        op,
                        idx,
                        format!("arc start/end radius mismatch {r0:.4} vs {r1:.4}"),
                    ));
                }
            }
            min_cut_z = min_cut_z.min(to.z);
            let descending = matches!(m.kind, MoveKind::Plunge | MoveKind::Ramp);
            if descending {
                // A run of consecutive plunge/ramp moves (e.g. helix pieces)
                // counts as one step, measured from where the run started:
                // the previous run's bottom, or the stock top.
                if !prev_descending {
                    run_ref = last_plunge_z.unwrap_or(stock_top);
                }
                let step = (run_ref - to.z).max(0.0);
                if step > tool.flute_length + EPS {
                    out.push(Issue::error(
                        op,
                        idx,
                        format!(
                            "stepdown {step:.3} exceeds flute length {:.3} of T{}",
                            tool.flute_length, tool.number
                        ),
                    ));
                }
                last_plunge_z = Some(to.z);
            }
            prev_descending = descending;
        }
        if m.kind.is_rapid() {
            prev_descending = false;
        }
        pos = Some(to);
    }

    if below.0 > 0 {
        out.push(Issue::error(
            op,
            below.1,
            format!(
                "{} move(s) go below the bottom of the stock ({:.3}); lowest Z {:.3}",
                below.0, stock_bottom, below.2
            ),
        ));
    }

    if cutting_moves == 0 {
        out.push(Issue::warning(op, None, "toolpath has no cutting moves"));
        return;
    }
    let depth = stock_top - min_cut_z;
    if depth > tool.stickout + EPS {
        out.push(Issue::error(
            op,
            None,
            format!(
                "total depth {depth:.3} exceeds stickout {:.3} of T{}",
                tool.stickout, tool.number
            ),
        ));
    } else if depth > tool.flute_length + EPS {
        out.push(Issue::warning(
            op,
            None,
            format!(
                "total depth {depth:.3} exceeds flute length {:.3} of T{}; the shank may rub the wall",
                tool.flute_length, tool.number
            ),
        ));
    }
}

#[cfg(test)]
mod tests;
