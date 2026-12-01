//! Imported 3D models and how a setup places one (M2 redesign, step 3).
//!
//! The project keeps a reference to each model file (path and content
//! hash), not its triangles; the app reloads the file when the project
//! opens. A setup that machines a model stores a [`ModelPlacement`]: the
//! model-to-setup transform and how the stock was sized. The setup's
//! [`super::Stock`] stays the resolved box, so toolpaths and posts work as
//! before.

use crate::geom::P3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelKind {
    /// Triangles only (STL, OBJ, 3MF): faces are grown from coplanar triangles.
    Mesh,
    /// Exact B-rep (STEP).
    Brep,
}

/// Axis-aligned box, mm.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Box3 {
    pub min: P3,
    pub max: P3,
}

/// An imported model file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelRef {
    pub id: u32,
    /// File name, shown in the tree.
    pub name: String,
    /// Where it was imported from: a full path in the desktop app, only the
    /// file name in a browser.
    pub path: String,
    /// Content hash of the file when imported (FNV-1a 64, hex).
    pub hash: String,
    pub kind: ModelKind,
    /// The file's units ("mm", "inch", …); geometry is always mm.
    pub units: String,
    /// Units were assumed on import (STL, OBJ): reloading uses the same.
    #[serde(default)]
    pub units_assumed: bool,
    /// Bounding box in the file's own coordinates, mm.
    pub bbox: Box3,
    /// Shown in the viewport (the eye in the tree).
    #[serde(default = "yes")]
    pub visible: bool,
}

fn yes() -> bool {
    true
}

/// Which way up the model is clamped.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Orientation {
    /// This model axis points up (+Z of the setup).
    Axis { up: AxisDir },
    /// The picked face's outward normal points up ("Pick top face").
    Face { face: u32, normal: P3 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AxisDir {
    PosX,
    NegX,
    PosY,
    NegY,
    PosZ,
    NegZ,
}

/// How the stock box was sized.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum StockMode {
    /// The placed model's box grown by `side` on X and Y, and by `top` and
    /// `bottom` above and below.
    Relative { side: f64, top: f64, bottom: f64 },
    /// A fixed-size block; the placed model's min corner sits at `offset`
    /// from the stock's min corner.
    Fixed { size: P3, offset: P3 },
}

/// How a setup holds a model.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelPlacement {
    pub model_id: u32,
    pub orientation: Orientation,
    /// Model file coordinates → setup coordinates, a 4×4 matrix in
    /// column-major order (as three.js stores it). Rotation from
    /// `orientation`, then a Z shift that puts the model's top at Z 0.
    pub transform: [f64; 16],
    /// The model's bounding box in setup coordinates.
    pub model_box: Box3,
    pub stock: StockMode,
}

impl ModelPlacement {
    /// Apply [`Self::transform`] to a point.
    pub fn apply(&self, p: P3) -> P3 {
        let m = &self.transform;
        P3::new(
            m[0] * p.x + m[4] * p.y + m[8] * p.z + m[12],
            m[1] * p.x + m[5] * p.y + m[9] * p.z + m[13],
            m[2] * p.x + m[6] * p.y + m[10] * p.z + m[14],
        )
    }
}
