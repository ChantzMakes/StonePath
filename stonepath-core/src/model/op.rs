//! Operations and the parameter groups they share.

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------- shared ----

/// What a [`HeightRef`] is measured from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeightFrom {
    StockTop,
    StockBottom,
    /// Top of the placed 3D model (Z = 0 by the placement convention, and
    /// for 2D geometry).
    ModelTop,
    /// Bottom of the placed 3D model (a setup without a model has none).
    ModelBottom,
    /// The selected geometry's own Z: a picked face's height, the lowest
    /// point of an edge chain; Z = 0 for flat 2D profiles.
    Selection,
    /// Each hole's own top (Drill and Bore on holes from a model).
    HoleTop,
    /// Each hole's own bottom (Drill and Bore on holes from a model).
    HoleBottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeightRef {
    pub from: HeightFrom,
    /// mm, positive = up.
    pub offset: f64,
}

impl HeightRef {
    pub const fn new(from: HeightFrom, offset: f64) -> Self {
        Self { from, offset }
    }
}

/// Fusion's five heights.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Heights {
    /// Safe rapid height.
    pub clearance: HeightRef,
    /// Height between passes.
    pub retract: HeightRef,
    /// Switch from rapid to feed.
    pub feed: HeightRef,
    pub top: HeightRef,
    pub bottom: HeightRef,
}

impl Default for Heights {
    /// Conventional starting values (Fusion-like); the bottom must still be
    /// set per operation.
    fn default() -> Self {
        use HeightFrom::*;
        Self {
            clearance: HeightRef::new(StockTop, 10.0),
            retract: HeightRef::new(StockTop, 5.0),
            feed: HeightRef::new(StockTop, 2.0),
            top: HeightRef::new(StockTop, 0.0),
            bottom: HeightRef::new(Selection, 0.0),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CutDirection {
    #[default]
    Climb,
    Conventional,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Passes {
    pub max_stepdown: f64,
    pub stepover: f64,
    pub stock_to_leave_wall: f64,
    pub stock_to_leave_floor: f64,
    pub finishing_passes: u32,
    pub finishing_stepover: f64,
    pub direction: CutDirection,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Lead {
    None,
    /// `sweep` in degrees.
    Arc {
        radius: f64,
        sweep: f64,
    },
    Line {
        len: f64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Ramp {
    Plunge,
    /// `angle` in degrees from horizontal.
    Helix {
        dia: f64,
        angle: f64,
    },
    Zigzag {
        angle: f64,
        len: f64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Linking {
    pub lead_in: Lead,
    pub lead_out: Lead,
    pub ramp: Ramp,
    /// Stay at depth if the next region's entry is within this distance.
    pub stay_down_distance: f64,
}

impl Default for Linking {
    fn default() -> Self {
        Self {
            lead_in: Lead::None,
            lead_out: Lead::None,
            ramp: Ramp::Plunge,
            stay_down_distance: 0.0,
        }
    }
}

/// Fields every operation has.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OpCommon {
    /// Stable id within the project, for status, selection and references
    /// from the app (M2 redesign, decision D49). Older files have none:
    /// [`crate::project_from_json`] numbers them. 0 = not yet assigned.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub id: u32,
    pub name: String,
    pub tool_id: u32,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub heights: Heights,
    pub passes: Passes,
    pub linking: Linking,
    /// Ids of [`crate::model::Profile`]s this operation machines.
    #[serde(default)]
    pub geometry_refs: Vec<u32>,
    /// Selections on 3D models (step 4), machined along with `geometry_refs`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub model_refs: Vec<super::GeometryRef>,
}

fn yes() -> bool {
    true
}

fn is_zero(v: &u32) -> bool {
    *v == 0
}

// ------------------------------------------------------------ operations ----

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Operation {
    Face(FaceOp),
    Contour2D(ContourOp),
    Pocket2D(PocketOp),
    Drill(DrillOp),
    Bore(BoreOp),
    Slot(SlotOp),
    Trace(TraceOp),
    Engrave(EngraveOp),
    Chamfer2D(ChamferOp),
    Adaptive2D(AdaptiveOp),
}

impl Operation {
    pub fn common(&self) -> &OpCommon {
        match self {
            Operation::Face(o) => &o.common,
            Operation::Contour2D(o) => &o.common,
            Operation::Pocket2D(o) => &o.common,
            Operation::Drill(o) => &o.common,
            Operation::Bore(o) => &o.common,
            Operation::Slot(o) => &o.common,
            Operation::Trace(o) => &o.common,
            Operation::Engrave(o) => &o.common,
            Operation::Chamfer2D(o) => &o.common,
            Operation::Adaptive2D(o) => &o.common,
        }
    }

    pub fn common_mut(&mut self) -> &mut OpCommon {
        match self {
            Operation::Face(o) => &mut o.common,
            Operation::Contour2D(o) => &mut o.common,
            Operation::Pocket2D(o) => &mut o.common,
            Operation::Drill(o) => &mut o.common,
            Operation::Bore(o) => &mut o.common,
            Operation::Slot(o) => &mut o.common,
            Operation::Trace(o) => &mut o.common,
            Operation::Engrave(o) => &mut o.common,
            Operation::Chamfer2D(o) => &mut o.common,
            Operation::Adaptive2D(o) => &mut o.common,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FacePattern {
    Raster,
    Spiral,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaceOp {
    #[serde(flatten)]
    pub common: OpCommon,
    pub pattern: FacePattern,
    /// How far past the stock edge to cut, mm.
    pub overhang: f64,
    /// Raster angle, degrees.
    pub angle: f64,
}

/// Which side of the profile the tool runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContourSide {
    /// Closed profiles: tool inside the profile.
    Inside,
    /// Closed profiles: tool outside the profile.
    Outside,
    /// Open profiles: tool left of the direction of travel.
    Left,
    /// Open profiles: tool right of the direction of travel.
    Right,
    /// Tool center on the profile.
    On,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum TabPlacement {
    Count { count: u32 },
    Spacing { spacing: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TabShape {
    Rectangular,
    Triangular,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tabs {
    pub placement: TabPlacement,
    pub width: f64,
    pub height: f64,
    pub shape: TabShape,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContourOp {
    #[serde(flatten)]
    pub common: OpCommon,
    pub side: ContourSide,
    #[serde(default)]
    pub tabs: Option<Tabs>,
    /// Use `passes.max_stepdown` to step down; otherwise one pass at bottom.
    pub multiple_depths: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PocketOp {
    #[serde(flatten)]
    pub common: OpCommon,
    pub smoothing: bool,
    /// Smallest helix allowed before falling back to zigzag / plunge.
    pub min_ramp_dia: f64,
    /// Only clear what earlier pockets in the setup (larger tools) left.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rest_machining: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DiameterRange {
    pub min: f64,
    pub max: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum DrillCycle {
    Simple,
    /// Full retract every `q` mm.
    Peck {
        q: f64,
    },
    /// Short retract of `retract` mm every `q` mm.
    ChipBreak {
        q: f64,
        retract: f64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrillOp {
    #[serde(flatten)]
    pub common: OpCommon,
    /// Only circles within this diameter range are drilled (all if `None`).
    #[serde(default)]
    pub diameter_filter: Option<DiameterRange>,
    pub cycle: DrillCycle,
    /// Seconds at the bottom of each hole.
    pub dwell: f64,
    /// Emit G81/G83 canned cycles instead of expanded moves (posts without
    /// canned cycles, like GRBL, always expand).
    pub canned_cycles: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoreOp {
    #[serde(flatten)]
    pub common: OpCommon,
    /// Z drop per helical revolution, mm.
    pub pitch: f64,
    pub finishing_pass: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SlotOp {
    #[serde(flatten)]
    pub common: OpCommon,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TraceOp {
    #[serde(flatten)]
    pub common: OpCommon,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum EngraveTarget {
    /// Desired cut width at the surface; depth = (w − tip)/2 / tan(angle/2).
    Width {
        width: f64,
    },
    Depth {
        depth: f64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EngraveOp {
    #[serde(flatten)]
    pub common: OpCommon,
    pub target: EngraveTarget,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChamferOp {
    #[serde(flatten)]
    pub common: OpCommon,
    pub chamfer_width: f64,
    /// Extra depth so the tool tip clears the bottom of the chamfer.
    pub tip_offset: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdaptiveOp {
    #[serde(flatten)]
    pub common: OpCommon,
    /// Target radial engagement, mm.
    pub optimal_load: f64,
    pub min_cutting_radius: f64,
}
