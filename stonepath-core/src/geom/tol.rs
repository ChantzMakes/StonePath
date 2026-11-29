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
