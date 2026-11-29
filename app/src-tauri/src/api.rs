//! The app's command layer: plain functions over serde values, shared by the
//! Tauri commands and the dev bridge, and unit-tested without a window.

use serde::{Deserialize, Serialize};
use stonepath_core::geom::{P2, tol};
use stonepath_core::import::{ImportOptions, ImportResult, import_dxf};
use stonepath_core::model::{Profile, Project, Units};
use stonepath_core::preview::{PreviewPath, preview_paths, profile_outline};
use stonepath_core::validate::Issue;

#[derive(Debug, Serialize)]
pub struct Outline {
    pub id: u32,
    pub points: Vec<P2>,
}

/// Viewer outlines for every profile.
pub fn outlines(profiles: &[Profile]) -> Vec<Outline> {
    profiles
        .iter()
        .map(|p| Outline {
            id: p.id,
            points: profile_outline(p, tol::PREVIEW_CHORD_TOL),
        })
        .collect()
}

pub fn import(bytes: &[u8], assume_inch: bool) -> Result<ImportResult, String> {
    let opts = ImportOptions {
        default_units: if assume_inch { Units::Inch } else { Units::Mm },
        ..ImportOptions::default()
    };
    import_dxf(bytes, &opts).map_err(|e| e.to_string())
}

pub fn parse_project(text: &str) -> Result<Project, String> {
    stonepath_core::project_from_json(text).map_err(|e| e.to_string())
}

pub fn project_json(p: &Project) -> String {
    stonepath_core::project_to_json(p)
}

#[derive(Debug, Serialize)]
pub struct GenerateResponse {
    pub paths: Vec<PreviewPath>,
    pub issues: Vec<Issue>,
    /// `None` when validation found errors: export stays blocked.
    pub gcode: Option<String>,
}

pub fn generate(p: &Project, setup: usize) -> Result<GenerateResponse, String> {
    let g = stonepath_core::generate(p, setup).map_err(|e| e.to_string())?;
    Ok(GenerateResponse {
        paths: preview_paths(&g.toolpaths),
        issues: g.issues,
        gcode: g.gcode,
    })
}

// ------------------------------------------------------------- dispatch ----

#[derive(Deserialize)]
struct ImportArgs {
    bytes: Vec<u8>,
    #[serde(default)]
    assume_inch: bool,
}
#[derive(Deserialize)]
struct ProfilesArgs {
    profiles: Vec<Profile>,
}
#[derive(Deserialize)]
struct TextArgs {
    text: String,
}
#[derive(Deserialize)]
struct ProjectArgs {
    project: Project,
}
#[derive(Deserialize)]
struct GenerateArgs {
    project: Project,
    #[serde(default)]
    setup: usize,
}

/// Name-based entry point for the dev bridge. Command names and argument
/// shapes match the Tauri commands (see `lib.rs`).
pub fn dispatch(cmd: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
    fn de<T: for<'a> Deserialize<'a>>(v: serde_json::Value) -> Result<T, String> {
        serde_json::from_value(v).map_err(|e| format!("bad arguments: {e}"))
    }
    fn ser<T: Serialize>(v: T) -> Result<serde_json::Value, String> {
        serde_json::to_value(v).map_err(|e| e.to_string())
    }
    match cmd {
        "import_dxf" => {
            let a: ImportArgs = de(args)?;
            ser(import(&a.bytes, a.assume_inch)?)
        }
        "outlines" => ser(outlines(&de::<ProfilesArgs>(args)?.profiles)),
        "parse_project" => ser(parse_project(&de::<TextArgs>(args)?.text)?),
        "project_json" => ser(project_json(&de::<ProjectArgs>(args)?.project)),
        "generate" => {
            let a: GenerateArgs = de(args)?;
            ser(generate(&a.project, a.setup)?)
        }
        other => Err(format!("unknown command {other:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../stonepath-core/tests");

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(format!("{FIXTURES}/{name}")).unwrap()
    }

    #[test]
    fn generate_matches_m1_golden() {
        let p =
            parse_project(&String::from_utf8(fixture("fixtures/m1_plate.stonepath.json")).unwrap())
                .unwrap();
        let r = generate(&p, 0).unwrap();
        let golden = String::from_utf8(fixture("golden/m1_plate.nc")).unwrap();
        assert_eq!(r.gcode.as_deref(), Some(golden.as_str()));
        assert_eq!(r.paths.len(), 2);
        assert!(r.issues.is_empty());
    }

    #[test]
    fn dispatch_round_trip_through_json() {
        let imported = dispatch(
            "import_dxf",
            json!({ "bytes": fixture("fixtures/m1_plate.dxf") }),
        )
        .unwrap();
        assert_eq!(imported["profiles"].as_array().unwrap().len(), 2);
        let o = dispatch("outlines", json!({ "profiles": imported["profiles"] })).unwrap();
        assert_eq!(o.as_array().unwrap().len(), 2);

        let text = String::from_utf8(fixture("fixtures/m1_plate.stonepath.json")).unwrap();
        let proj = dispatch("parse_project", json!({ "text": text })).unwrap();
        let g = dispatch("generate", json!({ "project": proj, "setup": 0 })).unwrap();
        assert!(g["gcode"].as_str().unwrap().starts_with("(StonePath"));
        let back = dispatch("project_json", json!({ "project": proj })).unwrap();
        assert_eq!(
            parse_project(back.as_str().unwrap()).unwrap(),
            parse_project(&text).unwrap()
        );

        assert!(dispatch("nope", json!({})).is_err());
        assert!(
            dispatch("generate", json!({ "project": 1 }))
                .unwrap_err()
                .contains("bad arguments")
        );
    }

    #[test]
    fn errors_block_gcode_but_still_return_preview() {
        let text = String::from_utf8(fixture("fixtures/m1_plate.stonepath.json")).unwrap();
        let mut p = parse_project(&text).unwrap();
        p.tools[0].stickout = 3.0;
        let r = generate(&p, 0).unwrap();
        assert!(r.gcode.is_none());
        assert!(!r.paths.is_empty());
        assert!(r.issues.iter().any(|i| i.message.contains("stickout")));
    }
}
