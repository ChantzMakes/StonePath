use serde::{Deserialize, Serialize};

/// Machine motion limits used for the cycle-time estimate (and simulation
/// playback speed). Every value is user-entered — there are deliberately no
/// defaults (plan §11). The names follow GRBL's settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Machine {
    /// Max rate of X and Y, mm/min (GRBL `$110`/`$111`). Rapids run at this.
    pub rapid_xy: f64,
    /// Max rate of Z, mm/min (`$112`).
    pub rapid_z: f64,
    /// Acceleration of X and Y, mm/s² (`$120`/`$121`). 0 = ignore acceleration.
    pub accel_xy: f64,
    /// Acceleration of Z, mm/s² (`$122`). 0 = ignore acceleration.
    pub accel_z: f64,
    /// Junction deviation, mm (`$11`).
    pub junction_deviation: f64,
    /// Time allowed for each manual tool change (`M0` pause), seconds.
    #[serde(default)]
    pub tool_change_secs: f64,
    /// Travel of X, Y, Z, mm, when known (from a StoneSender profile). Jobs
    /// larger than this are flagged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub envelope: Option<[f64; 3]>,
    /// Name of the StoneSender profile these values came from, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
}

impl Machine {
    /// Problems that make the limits unusable, as messages.
    pub fn problems(&self) -> Vec<String> {
        let mut v = Vec::new();
        let pos = |x: f64| x.is_finite() && x > 0.0;
        let nonneg = |x: f64| x.is_finite() && x >= 0.0;
        if !pos(self.rapid_xy) || !pos(self.rapid_z) {
            v.push("machine rapid rates must be greater than 0".into());
        }
        if !nonneg(self.accel_xy) || !nonneg(self.accel_z) {
            v.push("machine accelerations must be 0 or more".into());
        }
        if (self.accel_xy > 0.0) != (self.accel_z > 0.0) {
            v.push("set both accelerations, or both to 0 to ignore acceleration".into());
        }
        if !nonneg(self.junction_deviation) {
            v.push("junction deviation must be 0 or more".into());
        }
        if !nonneg(self.tool_change_secs) {
            v.push("tool change time must be 0 or more".into());
        }
        v
    }

    /// Whether acceleration is modelled.
    pub fn uses_accel(&self) -> bool {
        self.accel_xy > 0.0 && self.accel_z > 0.0
    }
}
