//! Linking: entry moves (plunge, helix, zigzag), leads, tabs, and travel
//! between cuts.
//!
//! Travel between cuts retracts to the retract height, unless the next entry
//! is within `stay_down_distance` and the straight link at the current depth
//! runs entirely through material this toolpath has already removed; then
//! the tool stays down and feeds across.

mod order;

pub use order::order_points;

use crate::geom::{BoolOp, P2, P3, Path2, Seg2, boolean, flatten_arc, region_area, sweep, tol};
use crate::model::{Feeds, Lead, Linking};
use crate::toolpath::{Move, MoveKind, ResolvedHeights, Seg};
use std::f64::consts::PI;

/// Raised sections of a contour pass that leave holding tabs.
#[derive(Clone, Debug, PartialEq)]
pub struct TabCut {
    /// Arc-length intervals along the loop's path, ascending, non-overlapping.
    pub intervals: Vec<(f64, f64)>,
    /// Tool tip Z over a tab.
    pub top_z: f64,
    /// Ramp up and down instead of vertical steps.
    pub triangular: bool,
}

/// One closed or open loop to cut at a single Z.
#[derive(Clone, Debug, PartialEq)]
pub struct CutLoop {
    pub path: Path2,
    /// Lead arcs/lines go to the left of travel (the side away from material).
    pub free_left: bool,
    /// Upper bound for lead radius / length (e.g. inside small holes).
    pub max_lead: Option<f64>,
    /// Tabs on passes below their `top_z`.
    pub tabs: Option<TabCut>,
}

/// How to get from the cleared level down to cutting depth at an entry
/// point `p`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entry {
    Plunge,
    /// Helix of tool-center `radius` around `p`, then a flat turn at depth
    /// and a move to `p`. `angle` in degrees from horizontal.
    Helix {
        radius: f64,
        angle: f64,
        cw: bool,
    },
    /// Back and forth along `p` → `p + dir·len`, ending at `p`.
    Zigzag {
        dir: P2,
        len: f64,
        angle: f64,
    },
}

impl Entry {
    fn start(&self, p: P2) -> P2 {
        match *self {
            Entry::Helix { radius, .. } => p + P2::new(radius, 0.0),
            _ => p,
        }
    }
}

pub struct Linker<'a> {
    h: ResolvedHeights,
    feeds: &'a Feeds,
    linking: &'a Linking,
    tool_radius: f64,
    moves: Vec<Move>,
    pos: Option<P3>,
    /// Cutting moves as polylines with the highest Z along each; only kept
    /// when stay-down linking is on.
    cleared: Vec<(f64, Vec<P2>)>,
}

const EPS: f64 = tol::POINT_EQ_TOL;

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
    pub fn new(
        h: ResolvedHeights,
        feeds: &'a Feeds,
        linking: &'a Linking,
        tool_radius: f64,
    ) -> Self {
        Self {
            h,
            feeds,
            linking,
            tool_radius,
            moves: Vec::new(),
            pos: None,
            cleared: Vec::new(),
        }
    }

    pub fn pos(&self) -> Option<P3> {
        self.pos
    }

    fn stay_down_on(&self) -> bool {
        self.linking.stay_down_distance > 0.0
    }

    /// Append a move as is (feed included).
    pub fn push(&mut self, kind: MoveKind, seg: Seg, feed: Option<f64>) {
        if kind.is_cutting()
            && self.stay_down_on()
            && let Some(from) = self.pos
        {
            let to = seg.end();
            let mut pts = vec![from.xy()];
            match seg {
                Seg::Arc { center, cw, .. } => {
                    flatten_arc(from.xy(), to.xy(), center, cw, tol::CHORD_TOL, &mut pts)
                }
                _ => pts.push(to.xy()),
            }
            self.cleared.push((from.z.max(to.z), pts));
        }
        self.pos = Some(seg.end());
        self.moves.push(Move { kind, seg, feed });
    }

    fn feed_for(&self, kind: MoveKind) -> f64 {
        match kind {
            MoveKind::Plunge => self.feeds.plunge,
            MoveKind::Ramp => self.feeds.ramp,
            _ => self.feeds.cut,
        }
    }

    /// Append a cutting move at the feed for its kind.
    pub fn cut_seg(&mut self, kind: MoveKind, seg: Seg) {
        let f = self.feed_for(kind);
        self.push(kind, seg, Some(f));
    }

    fn rapid(&mut self, kind: MoveKind, to: P3) {
        self.push(kind, Seg::Line { to }, None);
    }

    fn here(&self) -> P3 {
        self.pos.expect("position is known after the first move")
    }

    /// Feed in a straight line to `to` at the current Z.
    pub fn feed_to(&mut self, to: P2) {
        let p = self.here();
        if p.xy().dist(to) > EPS {
            self.cut_seg(MoveKind::Feed, Seg::Line { to: to.with_z(p.z) });
        }
    }

    /// Feed along `path` at `z`; the tool must already be at its start.
    pub fn feed_path(&mut self, path: &Path2, z: f64) {
        for &s in &path.segs {
            self.cut_seg(MoveKind::Feed, seg3(s, z));
        }
    }

    /// True if the tool may feed straight to `to` at its current depth and
    /// then descend to `z` there (see the module docs).
    fn can_stay_down(&self, to: P2, z: f64) -> bool {
        let Some(p) = self.pos else { return false };
        if !self.stay_down_on() || p.z >= self.h.retract - EPS || z > p.z + EPS {
            return false;
        }
        let d = p.xy().dist(to);
        if d > self.linking.stay_down_distance {
            return false;
        }
        if d <= EPS {
            return true;
        }
        // Only cuts whose swept area can reach the link matter.
        let m = 2.0 * self.tool_radius;
        let (lo, hi) = (
            P2::new(p.x.min(to.x) - m, p.y.min(to.y) - m),
            P2::new(p.x.max(to.x) + m, p.y.max(to.y) + m),
        );
        let near = |pts: &[P2]| {
            let (mut a, mut b) = (pts[0], pts[0]);
            for q in pts {
                a = P2::new(a.x.min(q.x), a.y.min(q.y));
                b = P2::new(b.x.max(q.x), b.y.max(q.y));
            }
            a.x <= hi.x && b.x >= lo.x && a.y <= hi.y && b.y >= lo.y
        };
        let done: Vec<Vec<P2>> = self
            .cleared
            .iter()
            .filter(|(zc, pts)| *zc <= p.z + EPS && near(pts))
            .map(|(_, pts)| pts.clone())
            .collect();
        if done.is_empty() {
            return false;
        }
        let cleared = sweep(&done, self.tool_radius);
        let link = sweep(
            &[vec![p.xy(), to]],
            self.tool_radius - tol::STAY_DOWN_CLEAR_TOL,
        );
        region_area(&boolean(BoolOp::Difference, &link, &cleared)) <= tol::STAY_DOWN_AREA_TOL
    }

    /// Retract (if below the retract height), rapid over `s`, and come down
    /// to the feed height.
    pub fn travel(&mut self, s: P2) {
        match self.pos {
            None => self.rapid(MoveKind::Rapid, s.with_z(self.h.clearance)),
            Some(p) => {
                if p.z < self.h.retract - EPS {
                    self.rapid(MoveKind::Retract, p.xy().with_z(self.h.retract));
                }
                if p.xy().dist(s) > EPS {
                    let z = self.here().z;
                    self.rapid(MoveKind::Rapid, s.with_z(z));
                }
            }
        }
        if self.here().z > self.h.feed + EPS {
            self.rapid(MoveKind::Rapid, s.with_z(self.h.feed));
        }
    }

    /// Get to `p` at cutting depth `z`. Material above `z_cleared` at the
    /// entry is already gone, so ramps start there.
    pub fn enter(&mut self, p: P2, z: f64, z_cleared: f64, entry: &Entry) {
        let s = entry.start(p);
        if self.can_stay_down(s, z) {
            self.feed_to(s);
        } else {
            self.travel(s);
        }
        if let Entry::Plunge = entry {
            if self.here().z > z + EPS {
                self.cut_seg(MoveKind::Plunge, Seg::Line { to: s.with_z(z) });
            }
            return;
        }
        let zc = z_cleared.max(z);
        if self.here().z > zc + EPS {
            self.cut_seg(MoveKind::Plunge, Seg::Line { to: s.with_z(zc) });
        }
        let za = self.here().z;
        match *entry {
            Entry::Helix { radius, angle, cw } => {
                if za > z + EPS {
                    self.helix(p, radius, cw, za, z, angle);
                }
                self.feed_to(p);
            }
            Entry::Zigzag { dir, len, angle } => {
                if za > z + EPS {
                    self.zigzag(p, dir, len, za, z, angle);
                }
            }
            Entry::Plunge => unreachable!(),
        }
    }

    fn helix(&mut self, c: P2, r: f64, cw: bool, za: f64, zb: f64, angle: f64) {
        let theta = (za - zb) / (r * angle.to_radians().tan());
        let n = (theta / PI).ceil().max(1.0) as usize;
        let a0 = (self.here().xy() - c).angle();
        let sign = if cw { -1.0 } else { 1.0 };
        let at = |a: f64| c + P2::from_angle(a) * r;
        for k in 1..=n {
            let f = k as f64 / n as f64;
            let to = at(a0 + sign * theta * f).with_z(za + (zb - za) * f);
            self.cut_seg(MoveKind::Ramp, Seg::Arc { to, center: c, cw });
        }
        // One flat turn to clean up the helix floor.
        let a1 = a0 + sign * theta;
        for a in [a1 + sign * PI, a1] {
            let to = at(a).with_z(zb);
            self.cut_seg(MoveKind::Feed, Seg::Arc { to, center: c, cw });
        }
    }

    fn zigzag(&mut self, p: P2, dir: P2, len: f64, za: f64, zb: f64, angle: f64) {
        let q = p + dir * len;
        let legs = ((za - zb) / (len * angle.to_radians().tan()))
            .ceil()
            .max(1.0) as usize;
        let n = legs + legs % 2;
        for k in 1..=n {
            let to = if k % 2 == 1 { q } else { p };
            let z = za + (zb - za) * k as f64 / n as f64;
            self.cut_seg(MoveKind::Ramp, Seg::Line { to: to.with_z(z) });
        }
        self.feed_to(q);
        self.feed_to(p);
    }

    /// Cut `l` at height `z`: plunge at the lead-in start, lead in, follow
    /// the path (raising over tabs), lead out.
    pub fn cut(&mut self, l: &CutLoop, z: f64, warnings: &mut Vec<String>) {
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
        self.enter(entry, z, z, &Entry::Plunge);

        if let Some((_, seg)) = lead_in {
            self.cut_seg(MoveKind::LeadIn, seg3(seg, z));
        }
        match &l.tabs {
            Some(t) if z < t.top_z - EPS => self.path_with_tabs(path, z, t),
            _ => self.feed_path(path, z),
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
            self.cut_seg(MoveKind::LeadOut, seg3(seg, z));
        }
    }

    fn path_with_tabs(&mut self, path: &Path2, z: f64, t: &TabCut) {
        let cuts: Vec<f64> = t.intervals.iter().flat_map(|&(a, b)| [a, b]).collect();
        let pieces = path.split_at_lengths(&cuts);
        for (i, piece) in pieces.iter().enumerate() {
            if i % 2 == 0 {
                self.feed_path(piece, z);
            } else if t.triangular {
                let parts = piece.split_at_lengths(&[piece.length() * 0.5]);
                self.sloped(&parts[0], z, t.top_z, MoveKind::Feed);
                self.sloped(&parts[1], t.top_z, z, MoveKind::Ramp);
            } else {
                let up = piece.start.with_z(t.top_z);
                self.cut_seg(MoveKind::Feed, Seg::Line { to: up });
                self.feed_path(piece, t.top_z);
                let down = piece.end().with_z(z);
                self.cut_seg(MoveKind::Plunge, Seg::Line { to: down });
            }
        }
    }

    /// Follow `path` with Z changing linearly with length from `za` to `zb`.
    fn sloped(&mut self, path: &Path2, za: f64, zb: f64, kind: MoveKind) {
        let total = path.length();
        let mut done = 0.0;
        for (i, &s) in path.segs.iter().enumerate() {
            done += s.length(path.seg_start(i));
            let z = if total > 0.0 {
                za + (zb - za) * done / total
            } else {
                zb
            };
            self.cut_seg(kind, seg3(s, z));
        }
    }

    /// Retract to clearance and return the moves.
    pub fn finish(mut self) -> Vec<Move> {
        if let Some(p) = self.pos
            && p.z < self.h.clearance - EPS
        {
            self.rapid(MoveKind::Retract, p.xy().with_z(self.h.clearance));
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
