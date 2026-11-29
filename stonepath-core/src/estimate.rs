//! Cycle-time estimate and the motion timeline used for simulation playback.
//!
//! Moves are expanded the way the GRBL post emits them (rapids that change Z
//! and XY become two moves: Z first going up, XY first going down; arcs are
//! split into chords like GRBL does with `$12`) and timed with a GRBL-style
//! planner:
//! - nominal speed = programmed feed (rapids: max rate), capped by the
//!   per-axis max rates along the move direction;
//! - junction speeds from the junction-deviation rule (`$11`);
//! - trapezoidal acceleration with per-axis limits, look-ahead over the whole
//!   run between sync points (program start/end, dwells, tool changes).
//!
//! Without [`Machine`] limits only feed moves are timed (distance / feed) and
//! rapid time is reported as unknown; playback then uses
//! [`PLAYBACK_RAPID_FALLBACK`] for rapids.
//!
//! The program is assumed to start at the WCS origin's XY at the first
//! move's height (the machine position is not known before the first move).

use crate::geom::{P3, flatten_arc, tol};
use crate::model::Machine;
use crate::toolpath::{MoveKind, Seg, Toolpath};
use serde::Serialize;

/// Display-only rapid rate (mm/min) for playback when no machine limits are
/// set. Never used for reported times.
pub const PLAYBACK_RAPID_FALLBACK: f64 = 3000.0;

/// One straight piece of motion (or a pause) on the timeline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimedPiece {
    /// Index of the toolpath.
    pub path: usize,
    /// Index of the move within the toolpath, `None` for a tool change pause.
    pub mv: Option<usize>,
    pub kind: MoveKind,
    pub from: P3,
    pub to: P3,
    /// Start and end time, seconds from program start.
    pub t0: f64,
    pub t1: f64,
}

/// Every piece of motion of a program, timed, in order.
#[derive(Clone, Debug, Default)]
pub struct Timeline {
    pub pieces: Vec<TimedPiece>,
}

impl Timeline {
    pub fn duration(&self) -> f64 {
        self.pieces.last().map_or(0.0, |p| p.t1)
    }

    /// Index of the piece running at time `t` (the last one if `t` is past
    /// the end), or `None` for an empty timeline.
    pub fn piece_at(&self, t: f64) -> Option<usize> {
        if self.pieces.is_empty() {
            return None;
        }
        let i = self.pieces.partition_point(|p| p.t1 < t);
        Some(i.min(self.pieces.len() - 1))
    }

    /// Tool position at time `t`.
    pub fn position_at(&self, t: f64) -> Option<P3> {
        let p = self.pieces[self.piece_at(t)?];
        Some(lerp3(p.from, p.to, piece_fraction(&p, t)))
    }
}

/// How far through piece `p` time `t` is, in [0, 1]. Time within a piece is
/// taken as uniform: good enough for playback.
pub fn piece_fraction(p: &TimedPiece, t: f64) -> f64 {
    if p.t1 <= p.t0 {
        if t >= p.t1 { 1.0 } else { 0.0 }
    } else {
        ((t - p.t0) / (p.t1 - p.t0)).clamp(0.0, 1.0)
    }
}

pub fn lerp3(a: P3, b: P3, f: f64) -> P3 {
    P3::new(
        a.x + (b.x - a.x) * f,
        a.y + (b.y - a.y) * f,
        a.z + (b.z - a.z) * f,
    )
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OpTime {
    pub op_name: String,
    pub tool_id: u32,
    /// Motion and dwell time of the op (tool changes excluded).
    pub secs: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Estimate {
    /// Everything: motion, dwells and tool changes. Excludes rapids when
    /// `rapid_known` is false.
    pub total_secs: f64,
    /// Feed moves (cutting, plunges, ramps, leads).
    pub cutting_secs: f64,
    /// Rapids; 0 when `rapid_known` is false.
    pub rapid_secs: f64,
    pub dwell_secs: f64,
    pub tool_change_secs: f64,
    pub tool_changes: u32,
    /// Path lengths, mm.
    pub cut_length: f64,
    pub rapid_length: f64,
    pub ops: Vec<OpTime>,
    /// Machine limits were set, so rapids are timed.
    pub rapid_known: bool,
    /// Acceleration was modelled.
    pub accel: bool,
}

/// A piece before timing.
#[derive(Clone, Copy)]
struct Raw {
    path: usize,
    mv: Option<usize>,
    kind: MoveKind,
    from: P3,
    to: P3,
    /// mm/min, for feed moves.
    feed: f64,
    /// Pause length for dwells / tool changes.
    pause: f64,
}

fn expand(paths: &[Toolpath], machine: Option<&Machine>, start: P3) -> Vec<Raw> {
    let eq = |a: f64, b: f64| (a - b).abs() <= tol::POINT_EQ_TOL;
    let mut out = Vec::new();
    let mut pos: Option<P3> = None;
    let mut tool: Option<u32> = None;
    for (pi, tp) in paths.iter().enumerate() {
        if tool.is_some_and(|t| t != tp.tool_id) {
            let at = pos.unwrap_or(start);
            out.push(Raw {
                path: pi,
                mv: None,
                kind: MoveKind::Dwell,
                from: at,
                to: at,
                feed: 0.0,
                pause: machine.map_or(0.0, |m| m.tool_change_secs),
            });
        }
        tool = Some(tp.tool_id);
        for (mi, m) in tp.moves.iter().enumerate() {
            let to = m.seg.end();
            let from = pos.unwrap_or(P3::new(start.x, start.y, to.z));
            let mut push = |from: P3, to: P3, pause: f64| {
                out.push(Raw {
                    path: pi,
                    mv: Some(mi),
                    kind: m.kind,
                    from,
                    to,
                    feed: m.feed.unwrap_or(0.0),
                    pause,
                })
            };
            match m.seg {
                Seg::Dwell { secs, .. } => push(from, from, secs),
                _ if m.kind.is_rapid() => {
                    let xy_same = eq(from.x, to.x) && eq(from.y, to.y);
                    if xy_same || eq(from.z, to.z) {
                        push(from, to, 0.0);
                    } else if to.z > from.z {
                        let mid = from.xy().with_z(to.z);
                        push(from, mid, 0.0);
                        push(mid, to, 0.0);
                    } else {
                        let mid = to.xy().with_z(from.z);
                        push(from, mid, 0.0);
                        push(mid, to, 0.0);
                    }
                }
                Seg::Line { .. } => push(from, to, 0.0),
                Seg::Arc { center, cw, .. } => {
                    let mut pts = Vec::new();
                    flatten_arc(from.xy(), to.xy(), center, cw, tol::CHORD_TOL, &mut pts);
                    let n = pts.len() as f64;
                    let mut a = from;
                    for (k, q) in pts.iter().enumerate() {
                        let b = q.with_z(from.z + (to.z - from.z) * (k as f64 + 1.0) / n);
                        push(a, b, 0.0);
                        a = b;
                    }
                }
            }
            pos = Some(to);
        }
    }
    out
}

/// Largest value along unit direction `u` allowed by per-axis limits.
fn axis_limit(u: P3, xy: f64, z: f64) -> f64 {
    let mut lim = f64::INFINITY;
    for (c, m) in [(u.x, xy), (u.y, xy), (u.z, z)] {
        if c.abs() > 1e-12 {
            lim = lim.min(m / c.abs());
        }
    }
    lim
}

/// Seconds to cover `l` starting at `v0`, ending at `v1`, cruising at most
/// at `vn`, accelerating at `a` (all mm and s). `a = ∞` means instant.
fn trapezoid(l: f64, v0: f64, v1: f64, vn: f64, a: f64) -> f64 {
    if !a.is_finite() {
        return l / vn;
    }
    let da = (vn * vn - v0 * v0) / (2.0 * a);
    let dd = (vn * vn - v1 * v1) / (2.0 * a);
    if da + dd <= l {
        (vn - v0) / a + (vn - v1) / a + (l - da - dd) / vn
    } else {
        let vp = ((2.0 * a * l + v0 * v0 + v1 * v1) * 0.5).sqrt();
        (vp - v0).max(0.0) / a + (vp - v1).max(0.0) / a
    }
}

struct Block {
    len: f64,
    u: P3,
    /// mm/s
    nominal: f64,
    /// mm/s², ∞ when acceleration is ignored.
    accel: f64,
}

/// Time each block of one run between sync points (rest at both ends).
fn plan_run(blocks: &[Block], jd: f64, m: Option<&Machine>) -> Vec<f64> {
    let n = blocks.len();
    if n == 0 {
        return Vec::new();
    }
    if blocks.iter().all(|b| !b.accel.is_finite()) {
        return blocks.iter().map(|b| b.len / b.nominal).collect();
    }
    let m = m.expect("acceleration needs machine limits");
    // Max entry speed² of each block.
    let mut max_entry = vec![0.0; n];
    for i in 1..n {
        let (p, c) = (&blocks[i - 1], &blocks[i]);
        let cos = -(p.u.x * c.u.x + p.u.y * c.u.y + p.u.z * c.u.z);
        let vj2 = if cos > 0.999_999 {
            0.0
        } else {
            let cos = cos.max(-0.999_999);
            let j = P3::new(c.u.x - p.u.x, c.u.y - p.u.y, c.u.z - p.u.z);
            let jl = (j.x * j.x + j.y * j.y + j.z * j.z).sqrt();
            let ja = if jl > 1e-12 {
                let ju = P3::new(j.x / jl, j.y / jl, j.z / jl);
                axis_limit(ju, m.accel_xy, m.accel_z)
            } else {
                c.accel
            };
            let s = (0.5 * (1.0 - cos)).sqrt();
            (ja * jd * s / (1.0 - s)).max(0.0)
        };
        max_entry[i] = vj2.min(p.nominal * p.nominal).min(c.nominal * c.nominal);
    }
    // Backward pass: each entry reachable from the next entry by decelerating.
    let mut entry = max_entry.clone();
    let mut next = 0.0; // exit² of the last block
    for i in (0..n).rev() {
        let b = &blocks[i];
        entry[i] = entry[i].min(next + 2.0 * b.accel * b.len);
        next = entry[i];
    }
    // Forward pass.
    entry[0] = 0.0;
    let mut times = Vec::with_capacity(n);
    for i in 0..n {
        let b = &blocks[i];
        let exit2 = if i + 1 < n {
            let e = entry[i + 1].min(entry[i] + 2.0 * b.accel * b.len);
            entry[i + 1] = e;
            e
        } else {
            0.0
        };
        times.push(trapezoid(
            b.len,
            entry[i].sqrt(),
            exit2.sqrt(),
            b.nominal,
            b.accel,
        ));
    }
    times
}

/// Time a program. `paths` and `start` must be in the same frame.
pub fn estimate(paths: &[Toolpath], machine: Option<&Machine>, start: P3) -> (Estimate, Timeline) {
    let machine = machine.filter(|m| m.problems().is_empty());
    let raw = expand(paths, machine, start);
    let accel = machine.is_some_and(|m| m.uses_accel());
    let jd = machine.map_or(0.0, |m| m.junction_deviation);

    // Durations per raw piece: runs of motion between pauses are planned
    // together.
    let mut secs = vec![0.0; raw.len()];
    let mut run: Vec<Block> = Vec::new();
    let mut run_idx: Vec<usize> = Vec::new();
    let finish = |run: &mut Vec<Block>, run_idx: &mut Vec<usize>, secs: &mut [f64]| {
        for (k, t) in plan_run(run, jd, machine).into_iter().enumerate() {
            secs[run_idx[k]] = t;
        }
        run.clear();
        run_idx.clear();
    };
    for (i, r) in raw.iter().enumerate() {
        // A spindle speed change (`S… M3`) makes GRBL finish all motion first.
        if i > 0 && r.path != raw[i - 1].path && paths[r.path].rpm != paths[raw[i - 1].path].rpm {
            finish(&mut run, &mut run_idx, &mut secs);
        }
        let d = P3::new(r.to.x - r.from.x, r.to.y - r.from.y, r.to.z - r.from.z);
        let len = (d.x * d.x + d.y * d.y + d.z * d.z).sqrt();
        if r.kind == MoveKind::Dwell || r.mv.is_none() {
            finish(&mut run, &mut run_idx, &mut secs);
            secs[i] = r.pause;
            continue;
        }
        if len <= tol::POINT_EQ_TOL {
            continue;
        }
        let u = P3::new(d.x / len, d.y / len, d.z / len);
        let rapid = r.kind.is_rapid();
        let nominal = match machine {
            Some(m) => {
                let lim = axis_limit(u, m.rapid_xy, m.rapid_z);
                if rapid { lim } else { r.feed.min(lim) }
            }
            None if rapid => PLAYBACK_RAPID_FALLBACK,
            None => r.feed,
        } / 60.0;
        if nominal <= 0.0 {
            continue;
        }
        let a = match machine {
            Some(m) if accel => axis_limit(u, m.accel_xy, m.accel_z),
            _ => f64::INFINITY,
        };
        run.push(Block {
            len,
            u,
            nominal,
            accel: a,
        });
        run_idx.push(i);
    }
    finish(&mut run, &mut run_idx, &mut secs);

    let mut est = Estimate {
        total_secs: 0.0,
        cutting_secs: 0.0,
        rapid_secs: 0.0,
        dwell_secs: 0.0,
        tool_change_secs: 0.0,
        tool_changes: 0,
        cut_length: 0.0,
        rapid_length: 0.0,
        ops: paths
            .iter()
            .map(|tp| OpTime {
                op_name: tp.op_name.clone(),
                tool_id: tp.tool_id,
                secs: 0.0,
            })
            .collect(),
        rapid_known: machine.is_some(),
        accel,
    };
    let mut pieces = Vec::with_capacity(raw.len());
    let mut t = 0.0;
    for (r, &s) in raw.iter().zip(&secs) {
        let len = r.from.dist3(r.to);
        if r.mv.is_none() {
            est.tool_changes += 1;
            est.tool_change_secs += s;
        } else if r.kind == MoveKind::Dwell {
            est.dwell_secs += s;
            est.ops[r.path].secs += s;
        } else if r.kind.is_rapid() {
            est.rapid_length += len;
            if est.rapid_known {
                est.rapid_secs += s;
                est.ops[r.path].secs += s;
            }
        } else {
            est.cut_length += len;
            est.cutting_secs += s;
            est.ops[r.path].secs += s;
        }
        pieces.push(TimedPiece {
            path: r.path,
            mv: r.mv,
            kind: r.kind,
            from: r.from,
            to: r.to,
            t0: t,
            t1: t + s,
        });
        t += s;
    }
    est.total_secs = est.cutting_secs + est.rapid_secs + est.dwell_secs + est.tool_change_secs;
    (est, Timeline { pieces })
}

#[cfg(test)]
mod tests;
