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
        apply_transform(&self.transform, p)
    }

    /// Apply the rotation part of [`Self::transform`] to a direction.
    pub fn apply_dir(&self, d: P3) -> P3 {
        let m = &self.transform;
        P3::new(
            m[0] * d.x + m[4] * d.y + m[8] * d.z,
            m[1] * d.x + m[5] * d.y + m[9] * d.z,
            m[2] * d.x + m[6] * d.y + m[10] * d.z,
        )
    }
}

/// Apply a column-major 4×4 transform to a point.
pub fn apply_transform(m: &[f64; 16], p: P3) -> P3 {
    P3::new(
        m[0] * p.x + m[4] * p.y + m[8] * p.z + m[12],
        m[1] * p.x + m[5] * p.y + m[9] * p.z + m[13],
        m[2] * p.x + m[6] * p.y + m[10] * p.z + m[14],
    )
}

// ------------------------------------------------------ model selections ----
// M2 redesign step 4 (decision D54): operations take geometry from faces,
// edges and holes of a placed model. A reference keeps what it was derived
// from (ids and signatures, to find it again after a re-import) and the
// derived geometry itself, so a project generates without the model file.

/// What a model selection is, and so how an operation uses it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum GeometryKind {
    /// A flat face as an area (Pocket): its outer loop is the boundary and
    /// inner loops where the material rises are islands. Inner loops that
    /// drop away (openings to deeper floors, holes) are left out.
    FaceArea,
    /// A flat face's outer loop (Contour).
    FaceOutline,
    /// A chain of edges, open or closed (Contour, Trace).
    EdgeChain,
    /// Holes (Drill, Bore): each is a cylinder of the model.
    Holes,
    /// The model's outline seen from above (outside-profile cutouts).
    Silhouette,
    /// A slice of the model at a height `z` in setup coordinates.
    Section { z: f64 },
}

/// A face, edge or hole described by its geometry, to find it again when a
/// re-exported file numbers it differently. Faces: outward normal, area and
/// the centroid of the outer loop. Edges: unit chord, length and midpoint.
/// Holes: axis, radius and the centre of one end. Model coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Signature {
    pub normal: P3,
    pub size: f64,
    pub centroid: P3,
}

/// A loop or chain derived from a selection. In model coordinates, except
/// for [`GeometryKind::Silhouette`] and [`GeometryKind::Section`], which are
/// taken in setup coordinates ([`GeometryRef::taken_with`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DerivedLoop {
    pub points: Vec<P3>,
    pub closed: bool,
    /// An inner loop the operation keeps out of (an island).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub island: bool,
}

/// A cylindrical hole, model coordinates: from `start` along the unit `axis`
/// for `length`. An end is open when the hole comes out of the part there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DerivedHole {
    pub start: P3,
    pub axis: P3,
    pub length: f64,
    pub radius: f64,
    pub open_start: bool,
    pub open_end: bool,
    /// Fitted to mesh facets rather than read from an exact cylinder.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub approximate: bool,
}

impl DerivedHole {
    pub fn end(&self) -> P3 {
        P3::new(
            self.start.x + self.axis.x * self.length,
            self.start.y + self.axis.y * self.length,
            self.start.z + self.axis.z * self.length,
        )
    }
}

/// An operation's selection on a 3D model ([`super::OpCommon::model_refs`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GeometryRef {
    pub model_id: u32,
    /// Hash of the model file the selection was made on.
    pub model_hash: String,
    pub kind: GeometryKind,
    /// Face ids (faces, holes: one wall face per hole) or edge ids (chains).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ids: Vec<u32>,
    /// One per id, for finding them again after a re-import.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub signatures: Vec<Signature>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loops: Vec<DerivedLoop>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<DerivedHole>,
    /// Silhouette and section: the placement transform they were taken
    /// with; their loops are in setup coordinates and go stale if the setup
    /// is turned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taken_with: Option<[f64; 16]>,
    /// Set when a re-import could not find the selection: why, and what to do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing: Option<String>,
}
