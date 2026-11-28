//! Linking: entry/exit moves, leads, and travel between cuts.
//!
//! M1 scope: plunge entry only, retract between every cut (no stay-down).

use crate::geom::{P2, P3, Path2, Seg2};
use crate::model::{Feeds, Lead, Linking, Ramp};
use crate::toolpath::{Move, MoveKind, ResolvedHeights, Seg};

/// One closed or open loop to cut at a single Z.
#[derive(Clone, Debug, PartialEq)]
pub struct CutLoop {
    pub path: Path2,
    /// Lead arcs/lines go to the left of travel (the side away from material).
    pub free_left: bool,
    /// Upper bound for lead radius / length (e.g. inside small holes).
    pub max_lead: Option<f64>,
}

pub struct Linker<'a> {
    h: ResolvedHeights,
    feeds: &'a Feeds,
    linking: &'a Linking,
    moves: Vec<Move>,
    pos: Option<P3>,
    warned_ramp: bool,
}

const EPS: f64 = crate::geom::tol::POINT_EQ_TOL;

fn seg3(s: Seg2, z: f64) -> Seg {
    match s {
        Seg2::Line { to } => Seg::Line { to: to.with_z(z) },
        Seg2::Arc { to, center, cw } => Seg::Arc {
            to: to.with_z(z),
            center,
            cw,
        },
    }
}

impl<'a> Linker<'a> {
    pub fn new(h: ResolvedHeights, feeds: &'a Feeds, linking: &'a Linking) -> Self {
        Self {
            h,
            feeds,
            linking,
            moves: Vec::new(),
            pos: None,
            warned_ramp: false,
        }
    }

    fn push(&mut self, kind: MoveKind, seg: Seg, feed: Option<f64>) {
        self.pos = Some(seg.end());
        self.moves.push(Move { kind, seg, feed });
    }

    fn line(&mut self, kind: MoveKind, to: P3, feed: Option<f64>) {
        self.push(kind, Seg::Line { to }, feed);
    }

    /// Cut `l` at height `z`, travelling there safely from wherever we are.
    pub fn cut(&mut self, l: &CutLoop, z: f64, warnings: &mut Vec<String>) {
        if !self.warned_ramp && !matches!(self.linking.ramp, Ramp::Plunge) {
            warnings.push("ramp entry is not implemented yet; using plunge".into());
            self.warned_ramp = true;
        }
        let path = &l.path;
        let side = |t: P2| if l.free_left { t.perp() } else { -t.perp() };

        let s = path.start;
        let t_in = path.start_tangent();
        let lead_in = make_lead(
            &self.linking.lead_in,
            s,
            t_in,
            side(t_in),
            true,
            l.max_lead,
            warnings,
        );
        let entry = lead_in.map_or(s, |(p, _)| p);

        // Travel to above the entry point.
        match self.pos {
            None => self.line(MoveKind::Rapid, entry.with_z(self.h.clearance), None),
            Some(p) => {
                if p.xy().dist(entry) > EPS {
                    if p.z < self.h.retract - EPS {
                        self.line(MoveKind::Retract, p.xy().with_z(self.h.retract), None);
                    }
                    let zt = self.pos.unwrap().z;
                    self.line(MoveKind::Rapid, entry.with_z(zt), None);
                }
            }
        }
        if self.pos.unwrap().z > self.h.feed + EPS {
            self.line(MoveKind::Rapid, entry.with_z(self.h.feed), None);
        }
        self.line(MoveKind::Plunge, entry.with_z(z), Some(self.feeds.plunge));

        let cut = Some(self.feeds.cut);
        if let Some((_, seg)) = lead_in {
            self.push(MoveKind::LeadIn, seg3(seg, z), cut);
        }
        for &seg in &path.segs {
            self.push(MoveKind::Feed, seg3(seg, z), cut);
        }
        let e = path.end();
        let t_out = path.end_tangent();
        if let Some((_, seg)) = make_lead(
            &self.linking.lead_out,
            e,
            t_out,
            side(t_out),
            false,
            l.max_lead,
            warnings,
        ) {
            self.push(MoveKind::LeadOut, seg3(seg, z), cut);
        }
        let p = self.pos.unwrap();
        self.line(MoveKind::Retract, p.xy().with_z(self.h.retract), None);
    }

    /// Retract to clearance and return the moves.
    pub fn finish(mut self) -> Vec<Move> {
        if let Some(p) = self.pos
            && p.z < self.h.clearance - EPS
        {
            self.line(MoveKind::Retract, p.xy().with_z(self.h.clearance), None);
        }
        self.moves
    }
}

/// Lead geometry at `p` with travel tangent `t` and free-side normal `n`.
/// Lead-in returns (start point, segment ending at `p`);
/// lead-out returns (end point, segment starting at `p`).
fn make_lead(
    lead: &Lead,
    p: P2,
    t: P2,
    n: P2,
    is_in: bool,
    max: Option<f64>,
    warnings: &mut Vec<String>,
) -> Option<(P2, Seg2)> {
    let mut clamp = |v: f64, what: &str| -> f64 {
        match max {
            Some(m) if v > m + EPS => {
                warnings.push(format!(
                    "lead {what} {v:.3} reduced to {m:.3} to fit inside the profile"
                ));
                m
            }
            _ => v,
        }
    };
    match *lead {
        Lead::None => None,
        Lead::Line { len } if len > 0.0 => {
            let len = clamp(len, "length");
            if is_in {
                Some((p - t * len, Seg2::Line { to: p }))
            } else {
                let q = p + t * len;
                Some((q, Seg2::Line { to: q }))
            }
        }
        Lead::Arc { radius, sweep } if radius > 0.0 && sweep > 0.0 => {
            let r = clamp(radius, "radius");
            let th = sweep.min(180.0).to_radians();
            let c = p + n * r;
            let cw = t.cross(n) < 0.0;
            let a = (p - c).angle();
            let sign = if cw { -1.0 } else { 1.0 };
            if is_in {
                let q = c + P2::from_angle(a - sign * th) * r;
                Some((
                    q,
                    Seg2::Arc {
                        to: p,
                        center: c,
                        cw,
                    },
                ))
            } else {
                let q = c + P2::from_angle(a + sign * th) * r;
                Some((
                    q,
                    Seg2::Arc {
                        to: q,
                        center: c,
                        cw,
                    },
                ))
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::arc_tangent;

    #[test]
    fn arc_lead_in_is_tangent_and_on_free_side() {
        let p = P2::new(0.0, 0.0);
        let t = P2::new(1.0, 0.0);
        let n = t.perp(); // free side = left (+Y)
        let mut w = vec![];
        let (q, seg) = make_lead(
            &Lead::Arc {
                radius: 2.0,
                sweep: 90.0,
            },
            p,
            t,
            n,
            true,
            None,
            &mut w,
        )
        .unwrap();
        // Quarter arc centred at (0, 2) starting at (-2, 2).
        assert!(q.dist(P2::new(-2.0, 2.0)) < 1e-12, "{q:?}");
        let Seg2::Arc { to, center, cw } = seg else {
            panic!()
        };
        assert_eq!(to, p);
        assert!(!cw);
        assert!(
            arc_tangent(p, center, cw).dist(t) < 1e-12,
            "tangent at join"
        );
    }

    #[test]
    fn arc_lead_out_continues_tangent() {
        let p = P2::new(0.0, 0.0);
        let t = P2::new(0.0, 1.0);
        let n = -t.perp(); // free side = right (+X)
        let mut w = vec![];
        let (q, seg) = make_lead(
            &Lead::Arc {
                radius: 1.0,
                sweep: 90.0,
            },
            p,
            t,
            n,
            false,
            None,
            &mut w,
        )
        .unwrap();
        let Seg2::Arc { center, cw, .. } = seg else {
            panic!()
        };
        assert!(cw);
        assert!(arc_tangent(p, center, cw).dist(t) < 1e-12);
        assert!(q.dist(P2::new(1.0, 1.0)) < 1e-12, "{q:?}");
    }

    #[test]
    fn lead_is_clamped_with_warning() {
        let mut w = vec![];
        let p = P2::default();
        let t = P2::new(1.0, 0.0);
        let (q, _) = make_lead(
            &Lead::Line { len: 5.0 },
            p,
            t,
            t.perp(),
            true,
            Some(1.0),
            &mut w,
        )
        .unwrap();
        assert_eq!(q, P2::new(-1.0, 0.0));
        assert_eq!(w.len(), 1);
    }
}
