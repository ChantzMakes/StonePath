//! End-to-end pipeline: project → toolpaths → validation → G-code.

use crate::estimate::{Estimate, estimate};
use crate::geom::P3;
use crate::model::{Project, Setup, WcsOrigin};
use crate::ops::{OpCtx, OpError, generate_op};
use crate::post::{PostError, post_for};
use crate::toolpath::Toolpath;
use crate::validate::{Issue, has_errors, validate};

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum GenerateError {
    #[error("setup index {0} does not exist")]
    NoSetup(usize),
    #[error("operation \"{op}\": {source}")]
    Op { op: String, source: OpError },
    #[error("post-processor: {0}")]
    Post(#[from] PostError),
}

#[derive(Debug, Clone)]
pub struct Generated {
    /// Toolpaths in model coordinates (for preview).
    pub toolpaths: Vec<Toolpath>,
    pub issues: Vec<Issue>,
    /// `None` when validation found errors.
    pub gcode: Option<String>,
    /// Cycle time (computed even when export is blocked).
    pub estimate: Estimate,
}

/// WCS zero in model coordinates.
pub fn wcs_origin(setup: &Setup) -> P3 {
    let s = &setup.stock;
    match setup.wcs_origin {
        WcsOrigin::StockTopFrontLeft => P3::new(s.min_corner.x, s.min_corner.y, s.top_z()),
        WcsOrigin::StockTopCenter => P3::new(
            s.min_corner.x + s.size.x * 0.5,
            s.min_corner.y + s.size.y * 0.5,
            s.top_z(),
        ),
        WcsOrigin::StockBottomFrontLeft => P3::new(s.min_corner.x, s.min_corner.y, s.bottom_z()),
        WcsOrigin::ModelOrigin => P3::new(0.0, 0.0, 0.0),
    }
}

/// Generate all enabled operations of one setup.
pub fn generate(project: &Project, setup_index: usize) -> Result<Generated, GenerateError> {
    let setup = project
        .setups
        .get(setup_index)
        .ok_or(GenerateError::NoSetup(setup_index))?;
    let ctx = OpCtx { project, setup };
    let mut toolpaths = Vec::new();
    let mut issues = Vec::new();
    for op in setup.operations.iter().filter(|o| o.common().enabled) {
        let name = &op.common().name;
        let mut warnings = Vec::new();
        let tp = generate_op(&ctx, op, &mut warnings).map_err(|source| GenerateError::Op {
            op: name.clone(),
            source,
        })?;
        issues.extend(warnings.into_iter().map(|w| Issue::warning(name, None, w)));
        toolpaths.push(tp);
    }
    issues.extend(validate(&toolpaths, setup, &project.tools));
    if let Some(env) = project.machine.as_ref().and_then(|m| m.envelope) {
        issues.extend(crate::stonesender::envelope_issues(&toolpaths, env));
    }

    let gcode = if has_errors(&issues) {
        None
    } else {
        let origin = wcs_origin(setup);
        let wcs: Vec<Toolpath> = toolpaths.iter().map(|t| t.to_frame(origin)).collect();
        Some(post_for(setup.post.kind).emit(setup, &wcs, &project.tools)?)
    };
    let (estimate, _) = estimate(&toolpaths, project.machine.as_ref(), wcs_origin(setup));
    Ok(Generated {
        toolpaths,
        issues,
        gcode,
        estimate,
    })
}
