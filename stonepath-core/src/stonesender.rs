//! StoneSender machine profiles (M7, decision D42).
//!
//! StoneSender keeps one JSON file per machine profile and exports them as
//! `.cncprofile.json` (the same profile inside a small wrapper). Only what
//! StonePath uses is read: the motion limits for the cycle-time estimate, the
//! travel for the job-size check and the spindle spin-up time for the post.
//! Everything else in the file is ignored. Lengths are mm, rates mm/min,
//! accelerations mm/s² whatever units the profile displays.
//!
//! This module only parses text; the app finds and reads the files.

use crate::model::Machine;
use crate::toolpath::{Seg, Toolpath};
use crate::validate::Issue;
use serde::Deserialize;

/// The schema version of StoneSender profiles this build reads.
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq)]
pub struct SenderProfile {
    pub id: String,
    pub name: String,
    /// `router`, `laser`, `combo` or `rotary`.
    pub machine_type: String,
    /// Travel of X, Y, Z, mm.
    pub envelope: [f64; 3],
    pub rapid_xy: f64,
    pub rapid_z: f64,
    pub accel_xy: f64,
    pub accel_z: f64,
    pub junction_deviation: f64,
    /// Pause after the spindle starts, seconds.
    pub spin_up_secs: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Raw {
    schema_version: u32,
    id: String,
    identity: Identity,
    machine_type: String,
    geometry: Geometry,
    motion: Motion,
    spindle: Spindle,
}

#[derive(Deserialize)]
struct Identity {
    name: String,
}

#[derive(Deserialize)]
struct Geometry {
    envelope: Xyz,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Motion {
    max_rate: Xyz,
    acceleration: Xyz,
    junction_deviation: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Spindle {
    spin_up_delay_sec: f64,
}

#[derive(Deserialize)]
struct Xyz {
    x: f64,
    y: f64,
    z: f64,
}

/// Parse a StoneSender profile: a stored profile or an exported
/// `.cncprofile.json`.
pub fn parse_profile(json: &str) -> Result<SenderProfile, String> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("not a StoneSender profile: {e}"))?;
    // Exported files wrap the profile.
    let v = match v.get("profile") {
        Some(p) if v.get("format").is_some() => p.clone(),
        _ => v,
    };
    let version = v.get("schemaVersion").and_then(|s| s.as_u64());
    if version != Some(SCHEMA_VERSION as u64) {
        return Err(match version {
            Some(n) => format!(
                "StoneSender profile version {n} is not supported (this StonePath reads version {SCHEMA_VERSION})"
            ),
            None => "not a StoneSender profile (no schemaVersion)".into(),
        });
    }
    let r: Raw =
        serde_json::from_value(v).map_err(|e| format!("StoneSender profile is incomplete: {e}"))?;
    debug_assert_eq!(r.schema_version, SCHEMA_VERSION);
    let p = SenderProfile {
        id: r.id,
        name: r.identity.name,
        machine_type: r.machine_type,
        envelope: [
            r.geometry.envelope.x,
            r.geometry.envelope.y,
            r.geometry.envelope.z,
        ],
        rapid_xy: r.motion.max_rate.x.min(r.motion.max_rate.y),
        rapid_z: r.motion.max_rate.z,
        accel_xy: r.motion.acceleration.x.min(r.motion.acceleration.y),
        accel_z: r.motion.acceleration.z,
        junction_deviation: r.motion.junction_deviation,
        spin_up_secs: r.spindle.spin_up_delay_sec,
    };
    let pos = |x: f64| x.is_finite() && x > 0.0;
    let ok = p.envelope.iter().all(|&e| pos(e))
        && [p.rapid_xy, p.rapid_z, p.accel_xy, p.accel_z]
            .into_iter()
            .all(pos)
        && p.junction_deviation.is_finite()
        && p.junction_deviation >= 0.0
        && p.spin_up_secs.is_finite()
        && p.spin_up_secs >= 0.0;
    if !ok {
        return Err(format!(
            "StoneSender profile \"{}\" has invalid travel, rates or spin-up time",
            p.name
        ));
    }
    Ok(p)
}

/// The active profile's id from StoneSender's `app-settings.json`.
pub fn active_profile_id(settings_json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(settings_json).ok()?;
    v.get("activeProfileId")?.as_str().map(str::to_string)
}

impl SenderProfile {
    /// StonePath makes milling jobs: routers (and the router side of a
    /// combo machine) only.
    pub fn check_router(&self) -> Result<(), String> {
        match self.machine_type.as_str() {
            "router" | "combo" => Ok(()),
            other => Err(format!(
                "StoneSender profile \"{}\" is a {other} machine; StonePath makes router jobs",
                self.name
            )),
        }
    }

    /// Machine limits for StonePath, keeping a tool change time already set
    /// (StoneSender's profile has none).
    pub fn machine(&self, tool_change_secs: f64) -> Machine {
        Machine {
            rapid_xy: self.rapid_xy,
            rapid_z: self.rapid_z,
            accel_xy: self.accel_xy,
            accel_z: self.accel_z,
            junction_deviation: self.junction_deviation,
            tool_change_secs,
            envelope: Some(self.envelope),
            profile: Some(self.name.clone()),
        }
    }
}

/// True if angle `a` is on the arc from `a0` to `a1` (clockwise if `cw`;
/// equal ends are a full circle).
fn on_arc(a: f64, a0: f64, a1: f64, cw: bool) -> bool {
    let tau = std::f64::consts::TAU;
    let (sweep, t) = if cw {
        (a0 - a1, a0 - a)
    } else {
        (a1 - a0, a - a0)
    };
    let sweep = sweep.rem_euclid(tau);
    let sweep = if sweep < 1e-12 { tau } else { sweep };
    t.rem_euclid(tau) <= sweep
}

/// Warnings for a job wider, deeper or taller than the machine travels.
/// Where the job sits in the travel depends on the work zero set at the
/// machine, so only the job's size can be checked here; StoneSender checks
/// the real position before running.
pub fn envelope_issues(paths: &[Toolpath], envelope: [f64; 3]) -> Vec<Issue> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut add = |p: [f64; 3]| {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    };
    for tp in paths {
        let Some(first) = tp.moves.first() else {
            continue;
        };
        let mut from = first.seg.end();
        for m in &tp.moves {
            let to = m.seg.end();
            add([to.x, to.y, to.z]);
            if let Seg::Arc { center, cw, .. } = m.seg {
                // Axis extremes the arc passes through.
                let r = center.dist(to.xy());
                let (a0, a1) = ((from.xy() - center).angle(), (to.xy() - center).angle());
                for k in 0..4 {
                    let a = k as f64 * std::f64::consts::FRAC_PI_2;
                    if on_arc(a, a0, a1, cw) {
                        add([center.x + r * a.cos(), center.y + r * a.sin(), to.z]);
                    }
                }
            }
            from = to;
        }
    }
    let mut out = Vec::new();
    if lo[0] > hi[0] {
        return out;
    }
    for (i, axis) in ["X", "Y", "Z"].into_iter().enumerate() {
        let span = hi[i] - lo[i];
        if span > envelope[i] + 1e-6 {
            out.push(Issue::warning(
                "Machine",
                None,
                format!(
                    "the job spans {span:.1} mm in {axis} but the machine travels {:.1} mm",
                    envelope[i]
                ),
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> String {
        let path = format!(
            "{}/tests/fixtures/stonesender/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn reads_a_stored_profile() {
        let p = parse_profile(&fixture("shapeoko.json")).unwrap();
        assert_eq!(p.name, "Shapeoko 3 (Standard)");
        assert_eq!(p.envelope, [425.0, 425.0, 75.0]);
        assert_eq!((p.rapid_xy, p.rapid_z), (5000.0, 1500.0));
        assert_eq!((p.accel_xy, p.accel_z), (400.0, 50.0));
        assert_eq!(p.junction_deviation, 0.01);
        assert_eq!(p.spin_up_secs, 4.0);
        p.check_router().unwrap();
        let m = p.machine(30.0);
        assert!(m.problems().is_empty());
        assert_eq!(m.tool_change_secs, 30.0);
        assert_eq!(m.profile.as_deref(), Some("Shapeoko 3 (Standard)"));
    }

    #[test]
    fn reads_an_exported_profile_and_refuses_a_laser() {
        let p = parse_profile(&fixture("garage-shapeoko.cncprofile.json")).unwrap();
        assert_eq!(p.name, "Garage Shapeoko");
        p.check_router().unwrap();
        let laser = parse_profile(&fixture("desk-laser.cncprofile.json")).unwrap();
        assert!(laser.check_router().unwrap_err().contains("laser"));
    }

    #[test]
    fn rejects_other_versions_and_junk() {
        assert!(parse_profile("{}").unwrap_err().contains("schemaVersion"));
        let v2 = fixture("shapeoko.json").replace("\"schemaVersion\": 1", "\"schemaVersion\": 2");
        assert!(parse_profile(&v2).unwrap_err().contains("version 2"));
        assert!(parse_profile("not json").is_err());
        let bad = fixture("shapeoko.json")
            .replace("\"junctionDeviation\": 0.01", "\"junctionDeviation\": -1");
        assert!(parse_profile(&bad).is_err());
    }

    #[test]
    fn flags_a_job_larger_than_the_travel() {
        let json = include_str!("../tests/fixtures/m7_stonesender.stonepath.json");
        let mut project = crate::project_from_json(json).unwrap();
        let p = parse_profile(&fixture("shapeoko.json")).unwrap();
        project.machine = Some(p.machine(0.0));
        let g = crate::generate(&project, 0).unwrap();
        assert!(g.issues.is_empty(), "{:?}", g.issues);
        // The part is 120 wide (the face pass overhangs to 128).
        project.machine.as_mut().unwrap().envelope = Some([100.0, 425.0, 75.0]);
        let g = crate::generate(&project, 0).unwrap();
        assert_eq!(g.issues.len(), 1, "{:?}", g.issues);
        assert!(
            g.issues[0].message.contains("in X"),
            "{}",
            g.issues[0].message
        );
        assert!(g.gcode.is_some(), "a warning does not block export");
    }

    #[test]
    fn arc_extremes() {
        use std::f64::consts::PI;
        // Counter-clockwise from 0 to π passes π/2, not 3π/2.
        assert!(on_arc(PI / 2.0, 0.0, PI, false));
        assert!(!on_arc(1.5 * PI, 0.0, PI, false));
        assert!(on_arc(1.5 * PI, 0.0, PI, true));
        assert!(on_arc(1.0, 0.5, 0.5, false));
    }

    #[test]
    fn finds_the_active_profile() {
        assert_eq!(
            active_profile_id(r#"{"activeProfileId":"abc","theme":"dark"}"#).as_deref(),
            Some("abc")
        );
        assert_eq!(active_profile_id(r#"{"activeProfileId":null}"#), None);
        assert_eq!(active_profile_id("junk"), None);
    }
}
