//! StonePath core: a headless 2D/2.5D CAM library.
//!
//! Pipeline: import → geometry selection → offsets → passes → linking →
//! [`toolpath`] IR → post → G-code. Operations never emit G-code text.
//!
//! This crate has no UI and no filesystem access; callers pass bytes/strings.

pub mod cam;
pub mod engagement;
pub mod estimate;
pub mod geom;
pub mod import;
pub mod library;
pub mod link;
pub mod model;
pub mod ops;
pub mod post;
pub mod preview;
pub mod sim;
pub mod stonesender;
pub mod toolpath;
pub mod validate;

pub use cam::{GenerateError, Generated, generate};

#[cfg(test)]
pub(crate) mod testutil;

use model::Project;

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("invalid project JSON: {0}")]
    Json(String),
    #[error("unsupported project format version {found} (this build reads up to {supported})")]
    Version { found: u32, supported: u32 },
}

/// Parse a `*.stonepath.json` document.
pub fn project_from_json(s: &str) -> Result<Project, ProjectError> {
    let p: Project = serde_json::from_str(s).map_err(|e| ProjectError::Json(e.to_string()))?;
    if p.format_version > model::PROJECT_FORMAT_VERSION {
        return Err(ProjectError::Version {
            found: p.format_version,
            supported: model::PROJECT_FORMAT_VERSION,
        });
    }
    let mut p = p;
    p.assign_op_ids();
    Ok(p)
}

/// Serialize a project as pretty JSON.
pub fn project_to_json(p: &Project) -> String {
    serde_json::to_string_pretty(p).expect("Project serialization is infallible")
}
