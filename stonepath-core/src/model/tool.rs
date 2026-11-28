use serde::{Deserialize, Serialize};

/// A cutting tool. There are deliberately no default feeds/speeds: the user
/// must enter them (see plan §11).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tool {
    /// Stable id referenced by operations.
    pub id: u32,
    /// Tool number shown in G-code comments / tool-change prompts.
    pub number: u32,
    pub name: String,
    pub kind: ToolKind,
    pub diameter: f64,
    pub flute_length: f64,
    pub stickout: f64,
    pub feeds: Feeds,
}

impl Tool {
    pub fn radius(&self) -> f64 {
        self.diameter * 0.5
    }
}

/// Angles in degrees (full included angle).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ToolKind {
    FlatEndmill,
    BallEndmill,
    Chamfer { angle: f64 },
    Drill { point_angle: f64 },
    VBit { angle: f64, tip_dia: f64 },
}

/// RPM and feeds in mm/min.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Feeds {
    pub rpm: f64,
    pub cut: f64,
    pub plunge: f64,
    pub ramp: f64,
}
