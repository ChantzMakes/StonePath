//! Project data model. Serialized as JSON in `*.stonepath.json`.
//!
//! All lengths are mm regardless of [`Project::units`]; `units` only controls
//! how values are displayed and how import/export converts.

mod machine;
mod model3d;
mod op;
mod tool;

pub use machine::*;
pub use model3d::*;
pub use op::*;
pub use tool::*;

use crate::geom::{P2, P3};
use serde::{Deserialize, Serialize};

/// File-format version written into every project.
pub const PROJECT_FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub format_version: u32,
    pub units: Units,
    #[serde(default)]
    pub setups: Vec<Setup>,
    #[serde(default)]
    pub tools: Vec<Tool>,
    #[serde(default)]
    pub geometry: Vec<Profile>,
    /// Imported 3D models (M2 redesign step 3).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<ModelRef>,
    /// Motion limits for the cycle-time estimate; `None` until the user
    /// enters them (rapid time is then unknown).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<Machine>,
}

impl Project {
    /// Give every operation a unique, non-zero id. Ids already unique are
    /// kept; missing (0) and repeated ones get the next free numbers, in
    /// setup and operation order.
    pub fn assign_op_ids(&mut self) {
        let mut seen = std::collections::HashSet::new();
        let mut next = self
            .setups
            .iter()
            .flat_map(|s| &s.operations)
            .map(|o| o.common().id)
            .max()
            .unwrap_or(0);
        for op in self.setups.iter_mut().flat_map(|s| &mut s.operations) {
            let c = op.common_mut();
            if c.id == 0 || !seen.insert(c.id) {
                next += 1;
                c.id = next;
                seen.insert(next);
            }
        }
    }

    /// The setup index and operation with this id.
    pub fn find_op(&self, id: u32) -> Option<(usize, &Operation)> {
        self.setups.iter().enumerate().find_map(|(i, s)| {
            s.operations
                .iter()
                .find(|o| o.common().id == id)
                .map(|o| (i, o))
        })
    }
}

impl Default for Project {
    fn default() -> Self {
        Self {
            format_version: PROJECT_FORMAT_VERSION,
            units: Units::Mm,
            setups: Vec::new(),
            tools: Vec::new(),
            geometry: Vec::new(),
            models: Vec::new(),
            machine: None,
        }
    }
}

impl Project {
    pub fn tool(&self, id: u32) -> Option<&Tool> {
        self.tools.iter().find(|t| t.id == id)
    }

    pub fn profile(&self, id: u32) -> Option<&Profile> {
        self.geometry.iter().find(|p| p.id == id)
    }
}

/// Display / import-export units. Internal values are always mm.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Units {
    #[default]
    Mm,
    Inch,
}

/// One 2D profile: imported from a drawing (in the Z = 0 plane), or derived
/// from a selection on a 3D model at its own height (step 4).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: u32,
    /// Source layer name (DXF layer), empty if none.
    #[serde(default)]
    pub layer: String,
    pub shape: Shape,
    #[serde(default, skip_serializing_if = "ProfileSource::is_dxf")]
    pub source: ProfileSource,
    /// Height of the profile in setup coordinates (a face's Z, a hole's
    /// top); 0 for drawings.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub z: f64,
    /// A hole's depth, for circles derived from a model's holes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole: Option<HoleDepth>,
}

impl Profile {
    /// A profile from a drawing.
    pub fn dxf(id: u32, layer: impl Into<String>, shape: Shape) -> Profile {
        Profile {
            id,
            layer: layer.into(),
            shape,
            source: ProfileSource::Dxf,
            z: 0.0,
            hole: None,
        }
    }
}

/// Where a profile came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProfileSource {
    #[default]
    Dxf,
    ModelFace,
    ModelEdgeChain,
    Silhouette,
    Section,
}

impl ProfileSource {
    fn is_dxf(&self) -> bool {
        *self == ProfileSource::Dxf
    }
}

/// The bottom of a hole derived from a model: [`Profile::z`] is its top.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HoleDepth {
    pub bottom: f64,
    /// The hole comes out of the bottom of the part.
    pub through: bool,
    /// Fitted to mesh facets (STL, OBJ, 3MF) rather than an exact cylinder.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub approximate: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Shape {
    /// Flattened chain. For closed profiles the closing edge is implicit and
    /// orientation is normalized on import (outer CCW, holes CW).
    Polyline { points: Vec<P2>, closed: bool },
    /// Kept exact so Drill / Bore can use center + diameter directly.
    Circle { center: P2, radius: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Setup {
    pub name: String,
    pub wcs_origin: WcsOrigin,
    /// The picked WCS zero, for [`WcsOrigin::Point`], in setup coordinates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wcs_point: Option<P3>,
    pub stock: Stock,
    pub post: PostConfig,
    /// The 3D model this setup machines and how it is held (step 3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<ModelPlacement>,
    #[serde(default)]
    pub operations: Vec<Operation>,
}

/// Where the work coordinate system (G54) zero is placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WcsOrigin {
    /// Top face, min X, min Y corner of the stock.
    StockTopFrontLeft,
    /// Top face, XY center of the stock.
    StockTopCenter,
    /// Bottom face, min X, min Y corner of the stock.
    StockBottomFrontLeft,
    /// The drawing's own origin (model top = Z 0).
    ModelOrigin,
    /// Top of the placed 3D model, min X, min Y corner of its box.
    ModelTopFrontLeft,
    /// Top of the placed 3D model, XY center of its box.
    ModelTopCenter,
    /// A picked point or vertex ([`Setup::wcs_point`]).
    Point,
}

/// Rectangular stock block, positioned in model coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stock {
    /// Size along X, Y, Z.
    pub size: P3,
    /// Min-X, min-Y, min-Z corner of the stock in model coordinates.
    /// The 2D model sits at Z = 0, so e.g. `z = -size.z + 0.5` leaves 0.5 mm
    /// of stock above the model top.
    pub min_corner: P3,
}

impl Stock {
    pub fn top_z(&self) -> f64 {
        self.min_corner.z + self.size.z
    }
    pub fn bottom_z(&self) -> f64 {
        self.min_corner.z
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PostConfig {
    pub kind: PostKind,
    /// Decimal places for coordinates.
    pub decimals: u8,
    #[serde(default)]
    pub line_numbers: bool,
    /// Pause after each spindle start (`G4 P…`) so it is up to speed before
    /// cutting, seconds. 0 = none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub spin_up_secs: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl Default for PostConfig {
    fn default() -> Self {
        Self {
            kind: PostKind::Grbl,
            decimals: 3,
            line_numbers: false,
            spin_up_secs: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PostKind {
    /// Plain GRBL 1.1 for any sender: tool changes pause with `M0`.
    #[default]
    Grbl,
    /// GRBL for StoneSender: a `;stonesender` header and `Tn M6` tool changes,
    /// which StoneSender stops at and guides (decision D41).
    StoneSender,
}
