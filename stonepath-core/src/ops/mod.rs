//! Operations: each turns an operation definition + geometry into a
//! [`Toolpath`] in model coordinates.

pub mod bore;
pub mod chamfer;
pub mod contour;
pub mod drill;
pub mod engrave;
pub mod face;
pub mod pocket;
mod shared;
pub mod slot;
pub mod trace;

#[cfg(test)]
mod m5_tests;

use crate::model::{HeightFrom, HeightRef, Heights, Operation, Project, Setup};
use crate::toolpath::{ResolvedHeights, Toolpath};

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum OpError {
    #[error("tool id {0} not found in project")]
    UnknownTool(u32),
    #[error("profile id {0} not found in project")]
    UnknownProfile(u32),
    #[error("not supported yet: {0}")]
    Unsupported(String),
    #[error("{0}")]
    Invalid(String),
}

pub struct OpCtx<'a> {
    pub project: &'a Project,
    pub setup: &'a Setup,
}

/// Absolute model-space Z of a height reference.
pub fn resolve_height(h: &HeightRef, setup: &Setup) -> f64 {
    let base = match h.from {
        HeightFrom::StockTop => setup.stock.top_z(),
        HeightFrom::StockBottom => setup.stock.bottom_z(),
        // 2D geometry lies in the Z = 0 plane.
        HeightFrom::ModelTop | HeightFrom::Selection => 0.0,
    };
    base + h.offset
}

/// Resolve and sanity-check the five heights.
pub fn resolve_heights(h: &Heights, setup: &Setup) -> Result<ResolvedHeights, OpError> {
    let r = ResolvedHeights {
        clearance: resolve_height(&h.clearance, setup),
        retract: resolve_height(&h.retract, setup),
        feed: resolve_height(&h.feed, setup),
        top: resolve_height(&h.top, setup),
        bottom: resolve_height(&h.bottom, setup),
    };
    let ok = r.clearance >= r.retract && r.retract >= r.feed && r.feed >= r.top && r.top > r.bottom;
    if !ok {
        return Err(OpError::Invalid(format!(
            "heights must satisfy clearance ≥ retract ≥ feed ≥ top > bottom \
             (got {:.3} / {:.3} / {:.3} / {:.3} / {:.3})",
            r.clearance, r.retract, r.feed, r.top, r.bottom
        )));
    }
    Ok(r)
}

/// Cutting Z levels from `top` down to `bottom`, evenly split so no step
/// exceeds `max_stepdown`. A single level at `bottom` when not stepping.
pub fn z_levels(
    top: f64,
    bottom: f64,
    max_stepdown: f64,
    multiple: bool,
) -> Result<Vec<f64>, OpError> {
    if !multiple {
        return Ok(vec![bottom]);
    }
    if max_stepdown <= 0.0 {
        return Err(OpError::Invalid("max stepdown must be > 0".into()));
    }
    let depth = top - bottom;
    let n = ((depth / max_stepdown) - 1e-9).ceil().max(1.0) as usize;
    Ok((1..=n)
        .map(|i| {
            if i == n {
                bottom
            } else {
                top - depth * (i as f64) / (n as f64)
            }
        })
        .collect())
}

/// Generate one operation. Warnings are appended to `warnings`.
pub fn generate_op(
    ctx: &OpCtx,
    op: &Operation,
    warnings: &mut Vec<String>,
) -> Result<Toolpath, OpError> {
    match op {
        Operation::Contour2D(c) => contour::contour(ctx, c, warnings),
        Operation::Pocket2D(o) => pocket::pocket(ctx, o, warnings),
        Operation::Drill(o) => drill::drill(ctx, o, warnings),
        Operation::Face(o) => face::face(ctx, o, warnings),
        Operation::Bore(o) => bore::bore(ctx, o, warnings),
        Operation::Slot(o) => slot::slot(ctx, o, warnings),
        Operation::Trace(o) => trace::trace(ctx, o, warnings),
        Operation::Engrave(o) => engrave::engrave(ctx, o, warnings),
        Operation::Chamfer2D(o) => chamfer::chamfer(ctx, o, warnings),
        other => Err(OpError::Unsupported(format!(
            "{} operations are not implemented yet",
            op_type_name(other)
        ))),
    }
}

pub fn op_type_name(op: &Operation) -> &'static str {
    match op {
        Operation::Face(_) => "Face",
        Operation::Contour2D(_) => "2D Contour",
        Operation::Pocket2D(_) => "2D Pocket",
        Operation::Drill(_) => "Drill",
        Operation::Bore(_) => "Bore",
        Operation::Slot(_) => "Slot",
        Operation::Trace(_) => "Trace",
        Operation::Engrave(_) => "Engrave",
        Operation::Chamfer2D(_) => "2D Chamfer",
        Operation::Adaptive2D(_) => "2D Adaptive",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z_levels_even_split() {
        assert_eq!(
            z_levels(0.0, -6.0, 2.0, true).unwrap(),
            vec![-2.0, -4.0, -6.0]
        );
        // 5 mm at max 2 → three equal 1.666… steps, last exactly at bottom.
        let z = z_levels(0.0, -5.0, 2.0, true).unwrap();
        assert_eq!(z.len(), 3);
        assert!((z[0] + 5.0 / 3.0).abs() < 1e-12);
        assert_eq!(z[2], -5.0);
        assert_eq!(z_levels(0.0, -6.0, 2.0, false).unwrap(), vec![-6.0]);
        assert!(z_levels(0.0, -6.0, 0.0, true).is_err());
    }
}
