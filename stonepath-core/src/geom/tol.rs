//! Every tolerance and scale factor used by StonePath lives here.
//! No other module may hard-code a geometric tolerance.
//!
//! All lengths are millimetres.

/// Integer scale used when handing coordinates to Clipper2:
/// 1 mm = 10 000 units, i.e. one unit = 0.1 µm.
pub const CLIPPER_SCALE: f64 = 1.0e4;

/// Max chord deviation when flattening arcs / circles / splines to polylines,
/// and when Clipper2 generates round joins during offsetting.
pub const CHORD_TOL: f64 = 0.002;

/// Max deviation allowed when fitting G2/G3 arcs back onto polylines.
pub const ARC_FIT_TOL: f64 = 0.005;

/// Endpoints closer than this are joined when chaining imported entities.
pub const GAP_CLOSE_TOL: f64 = 0.01;

/// Generic "same point" tolerance for comparisons in tests and validators.
pub const POINT_EQ_TOL: f64 = 1.0e-6;

/// Max difference between an arc's start and end radius before the
/// validator rejects it.
pub const ARC_RADIUS_TOL: f64 = 0.002;

/// Fitted arcs with a larger radius than this are emitted as lines instead
/// (huge radii make I/J words numerically fragile), mm.
pub const ARC_FIT_MAX_RADIUS: f64 = 1000.0;

/// Slack when checking that a stay-down link stays inside already-cleared
/// material: the link's swept disk is shrunk by this much, mm.
pub const STAY_DOWN_CLEAR_TOL: f64 = 0.01;

/// Leftover area below which a link counts as fully inside cleared
/// material, mm².
pub const STAY_DOWN_AREA_TOL: f64 = 1.0e-3;

/// Height-map checks: how far outside a boundary a cut may reach before it
/// counts as a gouge (arc fitting + flattening + cell sampling), mm.
pub const SIM_CHECK_TOL: f64 = 0.02;

/// Rest machining ignores leftover material narrower than this, mm
/// (numerical slivers along walls both tools finished).
pub const REST_MIN_WIDTH: f64 = 0.01;

/// Simulation grid: cell count limit (the cell grows to stay under it) and
/// finest cell size, mm.
pub const SIM_MAX_CELLS: usize = 250_000;
pub const SIM_MIN_CELL: f64 = 0.05;

/// Hole and drill diameters further apart than this get a warning, mm.
pub const DIAMETER_MATCH_TOL: f64 = 0.01;

/// Miter limit passed to Clipper2 for `Join::Miter` (multiples of delta).
pub const MITER_LIMIT: f64 = 2.0;

/// Chord tolerance for drawing arcs in the viewer only (never used for G-code), mm.
pub const PREVIEW_CHORD_TOL: f64 = 0.01;

/// Convert millimetres to Clipper integer units.
#[inline]
pub fn to_clipper(v: f64) -> i64 {
    (v * CLIPPER_SCALE).round() as i64
}

/// Convert Clipper integer units back to millimetres.
#[inline]
pub fn from_clipper(v: i64) -> f64 {
    v as f64 / CLIPPER_SCALE
}

// ---------------------------------------------------- 3D models (M2 step 3) ----

/// Mesh vertices closer than this are merged on import (welding), mm.
pub const MESH_WELD_TOL: f64 = 1.0e-5;

/// Triangles belong to the same flat face when their normals differ by less
/// than this angle (degrees) and they lie within `FACE_PLANE_TOL` of the
/// face's plane (M2 plan, step 4 face analysis).
pub const FACE_NORMAL_TOL_DEG: f64 = 0.5;
pub const FACE_PLANE_TOL: f64 = 0.005;

/// A mesh edge between two faces is drawn (and pickable) when the faces
/// meet at more than this angle, degrees. Lower, and every facet of a
/// tessellated cylinder would get a line.
pub const MESH_EDGE_ANGLE_DEG: f64 = 20.0;

/// STEP triangulation for display: max chord deviation, mm. (The OCCT
/// binding takes no angular deflection; see decision D53.)
pub const STEP_LINEAR_DEFLECTION: f64 = 0.01;

// ------------------------------------- geometry from models (M2 step 4) ----

/// A picked face is machinable as a 2D floor when, placed in the setup,
/// all its points lie within this of one Z, mm.
pub const MODEL_FLAT_TOL: f64 = 0.01;

/// A hole is drillable when its axis is within this angle of the setup's
/// Z, degrees.
pub const HOLE_AXIS_TOL_DEG: f64 = 0.5;

/// A silhouette or section still fits the setup when the placement it was
/// taken with differs from the setup's by less than this in every element.
pub const TRANSFORM_EQ_TOL: f64 = 1.0e-9;

/// A face loop is a hole's rim when its points lie within this of a fitted
/// circle, mm. Mesh vertices sit on the true surface, so this only absorbs
/// float rounding (STL stores f32).
pub const CIRCLE_FIT_TOL: f64 = 0.005;

/// A loop must have at least this many points to be fitted as a circle.
pub const CIRCLE_FIT_MIN_POINTS: usize = 6;

/// A wall triangle of a hole has its normal within this of perpendicular to
/// the hole's axis (sine of the angle).
pub const HOLE_WALL_SIN_TOL: f64 = 0.02;

/// Finding a selection again after a re-import: a candidate matches when
/// its normal (or axis) is within `SIGNATURE_NORMAL_TOL_DEG`, its centroid
/// within `SIGNATURE_POS_TOL` mm and its area (length, radius) within
/// `SIGNATURE_SIZE_REL_TOL` of the stored signature.
pub const SIGNATURE_NORMAL_TOL_DEG: f64 = 0.5;
pub const SIGNATURE_POS_TOL: f64 = 0.01;
pub const SIGNATURE_SIZE_REL_TOL: f64 = 1.0e-3;

/// A wall beside a face loop counts as rising or dropping when it leaves
/// the face's plane by more than this, mm.
pub const LOOP_STEP_TOL: f64 = 1.0e-4;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_round_trip_is_exact_to_a_tenth_micron() {
        for v in [0.0, 1.0, -3.5, 123.456_7, 0.000_04] {
            assert!((from_clipper(to_clipper(v)) - v).abs() <= 0.5 / CLIPPER_SCALE);
        }
    }
}
