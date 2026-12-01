//! Helpers shared by the operations.

use super::{OpCtx, OpError, z_levels};
use crate::geom::{P2, Path2, fit_polyline, fit_ring, point_in_ring, signed_area, tol};
use crate::link::{Entry, Linker};
use crate::model::{
    HeightRef, Heights, Lead, Linking, OpCommon, Profile, ProfileSource, Project, Ramp, Shape,
    Tool,
};
use crate::toolpath::{MoveKind, Seg};

const EPS: f64 = tol::POINT_EQ_TOL;

/// The op's tool, which must have a diameter.
pub(super) fn tool_for<'a>(ctx: &OpCtx<'a>, c: &OpCommon) -> Result<&'a Tool, OpError> {
    let tool = ctx
        .project
        .tool(c.tool_id)
        .ok_or(OpError::UnknownTool(c.tool_id))?;
    if tool.diameter.is_nan() || tool.diameter <= 0.0 {
        return Err(OpError::Invalid(format!(
            "tool {} has no diameter",
            tool.number
        )));
    }
    Ok(tool)
}

pub(super) fn need_geometry(c: &OpCommon) -> Result<(), OpError> {
    super::selection::need_geometry(c)
}

/// The op's linking without leads or ramps, warning when they were set:
/// path-following ops start on the geometry and plunge.
pub(super) fn plain_linking(l: &Linking, op: &str, warnings: &mut Vec<String>) -> Linking {
    if !matches!(l.lead_in, Lead::None) || !matches!(l.lead_out, Lead::None) {
        warnings.push(format!("{op} cuts on the geometry; leads are not used"));
    }
    if !matches!(l.ramp, Ramp::Plunge) {
        warnings.push(format!("{op} plunges; ramp entry is not used"));
    }
    Linking {
        lead_in: Lead::None,
        lead_out: Lead::None,
        ramp: Ramp::Plunge,
        stay_down_distance: l.stay_down_distance,
    }
}

/// Z levels: stepped by `max_stepdown` when it is > 0, else one at `bottom`.
pub(super) fn levels(top: f64, bottom: f64, max_stepdown: f64) -> Result<Vec<f64>, OpError> {
    z_levels(top, bottom, max_stepdown, max_stepdown > 0.0)
}

/// `h` with the bottom replaced by a depth below its top (ops whose depth
/// comes from their own parameters).
pub(super) fn heights_with_depth(h: &Heights, depth: f64) -> Heights {
    Heights {
        bottom: HeightRef::new(h.top.from, h.top.offset - depth),
        ..h.clone()
    }
}

/// A profile as a path to follow, and whether it is closed. Closed
/// polylines run counter-clockwise from the middle of their longest edge;
/// circles from their +X point, counter-clockwise.
pub(super) fn profile_path(prof: &Profile) -> (Path2, bool) {
    match &prof.shape {
        Shape::Circle { center, radius } => (Path2::circle(*center, *radius, 0.0, false), true),
        Shape::Polyline {
            points,
            closed: false,
        } => (fit_polyline(points, tol::ARC_FIT_TOL), false),
        Shape::Polyline {
            points,
            closed: true,
        } => {
            let mut ring = points.clone();
            if signed_area(&ring) < 0.0 {
                ring.reverse();
            }
            (
                fit_ring(&start_at_longest_edge(&ring), tol::ARC_FIT_TOL),
                true,
            )
        }
    }
}

/// True if a closed profile is a hole in the part: a hole picked on a model,
/// or a profile inside an odd number of the other closed profiles (of the
/// drawing, or for profiles from a model, of the operation's `selected`).
pub(super) fn is_hole(prof: &Profile, project: &Project, selected: &[Profile]) -> bool {
    if prof.hole.is_some() {
        return true;
    }
    let others: &[Profile] = if prof.source == ProfileSource::Dxf {
        &project.geometry
    } else {
        selected
    };
    let probe = match &prof.shape {
        Shape::Circle { center, radius } => *center + P2::new(*radius, 0.0),
        Shape::Polyline { points, .. } => match points.first() {
            Some(&p) => p,
            None => return false,
        },
    };
    let depth = others
        .iter()
        .filter(|o| o.id != prof.id)
        .filter(|o| match &o.shape {
            Shape::Circle { center, radius } => probe.dist(*center) < *radius,
            Shape::Polyline {
                points,
                closed: true,
            } => point_in_ring(probe, points),
            _ => false,
        })
        .count();
    depth % 2 == 1
}

/// Cut `path` at each Z of `zs`. Between levels the tool steps down in
/// place: open paths alternate direction, closed paths go round again.
pub(super) fn follow(linker: &mut Linker, path: &Path2, closed: bool, zs: &[f64]) {
    let rev = path.reversed();
    for (k, &z) in zs.iter().enumerate() {
        let p = if !closed && k % 2 == 1 { &rev } else { path };
        match linker.pos() {
            Some(q) if k > 0 && q.xy().dist(p.start) <= EPS && q.z >= z - EPS => {
                if q.z > z + EPS {
                    linker.cut_seg(
                        MoveKind::Plunge,
                        Seg::Line {
                            to: p.start.with_z(z),
                        },
                    );
                }
            }
            _ => linker.enter(p.start, z, z, &Entry::Plunge),
        }
        linker.feed_path(p, z);
    }
}

/// Rotate a ring so it starts at the midpoint of its longest edge (a straight
/// run is the best place for a tangent lead).
pub(super) fn start_at_longest_edge(ring: &[P2]) -> Vec<P2> {
    let n = ring.len();
    let mut best = 0;
    let mut best_len = -1.0;
    for i in 0..n {
        let l = ring[i].dist(ring[(i + 1) % n]);
        if l > best_len + 1e-9 {
            best = i;
            best_len = l;
        }
    }
    let mid = (ring[best] + ring[(best + 1) % n]) * 0.5;
    let mut out = Vec::with_capacity(n + 1);
    out.push(mid);
    for k in 1..=n {
        out.push(ring[(best + k) % n]);
    }
    out
}
