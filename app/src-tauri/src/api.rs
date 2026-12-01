//! The app's command layer: plain functions over serde values, shared by the
//! Tauri commands and the dev bridge, and unit-tested without a window.

use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use stonepath_core::cam::wcs_origin;
use stonepath_core::estimate::{Estimate, estimate};
use stonepath_core::geom::{P2, P3, tol};
use stonepath_core::import::{ImportOptions, ImportResult, import_dxf};
use stonepath_core::library::{ToolLibrary, library_from_json, library_to_json};
use stonepath_core::model::{Machine, Profile, Project, Units};
use stonepath_core::preview::{PreviewPath, preview_paths, profile_outline};
use stonepath_core::sim::{CellRect, Frame, SimSession, auto_cell};
use stonepath_core::stonesender::{active_profile_id, parse_profile};
use stonepath_core::toolpath::MoveKind;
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

/// Read a project file by path (recent files). Only `.json` files.
pub fn open_project_path(path: &str) -> Result<Project, String> {
    let p = std::path::Path::new(path);
    if p.extension().and_then(|e| e.to_str()) != Some("json") {
        return Err(format!("{path}: not a StonePath project (.json)"));
    }
    let text = std::fs::read_to_string(p).map_err(|e| format!("{path}: {e}"))?;
    parse_project(&text)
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
    pub estimate: Estimate,
}

pub fn generate(p: &Project, setup: usize) -> Result<GenerateResponse, String> {
    let g = stonepath_core::generate(p, setup).map_err(|e| e.to_string())?;
    Ok(GenerateResponse {
        paths: preview_paths(&g.toolpaths),
        issues: g.issues,
        gcode: g.gcode,
        estimate: g.estimate,
    })
}

// ---------------------------------------------------------- simulation ----

/// The one running simulation (the app shows one at a time).
/// With its stock bottom (for the comparison with the model).
static SIM: Mutex<Option<(SimSession, f64)>> = Mutex::new(None);

#[derive(Debug, Serialize)]
pub struct SimInfo {
    pub duration: f64,
    /// Grid: `nx` x `ny` cells of `cell` mm from `origin` (stock min corner).
    pub nx: usize,
    pub ny: usize,
    pub cell: f64,
    pub origin: P2,
    pub top: f64,
    pub bottom: f64,
    /// Op name of each toolpath (frames refer to them by index).
    pub ops: Vec<String>,
}

/// Cell heights of a rectangle, row by row, as little-endian f32 in base64
/// (a full map is too big for JSON numbers).
#[derive(Debug, Serialize)]
pub struct WirePatch {
    pub rect: CellRect,
    pub z: String,
}

#[derive(Debug, Serialize)]
pub struct WireFrame {
    pub t: f64,
    pub pos: P3,
    pub path: usize,
    pub tool_id: u32,
    pub kind: MoveKind,
    pub patch: Option<WirePatch>,
}

fn wire(f: Frame) -> WireFrame {
    WireFrame {
        t: f.t,
        pos: f.pos,
        path: f.path,
        tool_id: f.tool_id,
        kind: f.kind,
        patch: f.patch.map(|p| {
            let bytes: Vec<u8> = p.z.iter().flat_map(|v| v.to_le_bytes()).collect();
            WirePatch {
                rect: p.rect,
                z: base64(&bytes),
            }
        }),
    }
}

fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= c.len() {
                s.push(A[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

/// Generate the setup's toolpaths (even if validation fails) and start a
/// simulation of them.
pub fn sim_start(p: &Project, setup: usize) -> Result<SimInfo, String> {
    let g = stonepath_core::generate(p, setup).map_err(|e| e.to_string())?;
    let s = &p.setups[setup];
    let (_, timeline) = estimate(&g.toolpaths, p.machine.as_ref(), wcs_origin(s));
    let cell = auto_cell(&s.stock);
    let session =
        SimSession::new(s, &p.tools, &g.toolpaths, timeline, cell).map_err(|e| e.to_string())?;
    let m = session.map();
    let info = SimInfo {
        duration: session.duration(),
        nx: m.nx,
        ny: m.ny,
        cell: m.cell,
        origin: m.origin,
        top: m.top,
        bottom: s.stock.bottom_z(),
        ops: g.toolpaths.iter().map(|t| t.op_name.clone()).collect(),
    };
    *SIM.lock().map_err(|e| e.to_string())? = Some((session, s.stock.bottom_z()));
    Ok(info)
}

/// Move the running simulation to time `t` (seconds).
pub fn sim_seek(t: f64) -> Result<WireFrame, String> {
    let mut g = SIM.lock().map_err(|e| e.to_string())?;
    let (s, _) = g.as_mut().ok_or("no simulation is running")?;
    Ok(wire(s.seek(t)))
}

#[derive(Debug, Deserialize)]
pub struct CompareArgs {
    /// The model the setup machines, by hash.
    pub hash: String,
    /// The setup's placement transform.
    pub transform: crate::models::Transform,
}

/// [`stonepath_core::sim::Comparison`] with `delta` as little-endian f32 in
/// base64, like the simulation patches.
#[derive(Debug, Serialize)]
pub struct WireComparison {
    pub nx: usize,
    pub ny: usize,
    pub delta: String,
    pub leftover_cells: usize,
    pub gouge_cells: usize,
    pub max_leftover: f64,
    pub max_gouge: f64,
}

/// Compare the running simulation's stock, as it is now, with the model.
pub fn sim_compare(a: &CompareArgs) -> Result<WireComparison, String> {
    let g = SIM.lock().map_err(|e| e.to_string())?;
    let (s, bottom) = g.as_ref().ok_or("no simulation is running")?;
    let m = s.map();
    let top = crate::models::top_surface(&a.hash, &a.transform, m.origin, m.cell, m.nx, m.ny)?;
    let c = stonepath_core::sim::compare(m, &top, *bottom);
    let bytes: Vec<u8> = c.delta.iter().flat_map(|v| v.to_le_bytes()).collect();
    Ok(WireComparison {
        nx: c.nx,
        ny: c.ny,
        delta: base64(&bytes),
        leftover_cells: c.leftover_cells,
        gouge_cells: c.gouge_cells,
        max_leftover: c.max_leftover,
        max_gouge: c.max_gouge,
    })
}

// -------------------------------------------------------- tool library ----

/// Parse a library file; a missing file (`None`) is an empty library.
pub fn parse_library(text: Option<&str>) -> Result<ToolLibrary, String> {
    match text {
        None => Ok(ToolLibrary::default()),
        Some(t) => library_from_json(t).map_err(|e| e.to_string()),
    }
}

/// Library JSON ready to write, or the problems that block saving.
pub fn library_json(l: &ToolLibrary) -> Result<String, String> {
    let p = l.problems();
    if p.is_empty() {
        Ok(library_to_json(l))
    } else {
        Err(p.join("; "))
    }
}

// ---------------------------------------------------------- StoneSender ----

/// A StoneSender machine profile as offered for import (decision D42).
#[derive(Serialize, Debug)]
pub struct SenderProfile {
    pub id: String,
    pub name: String,
    /// StoneSender's current profile.
    pub active: bool,
    /// Limits and travel; `tool_change_secs` is 0 (StoneSender has none, the
    /// app keeps its own). None if the profile can't be used.
    pub machine: Option<Machine>,
    pub spin_up_secs: f64,
    /// Why the profile can't be used.
    pub error: Option<String>,
}

fn unusable(name: String, error: String) -> SenderProfile {
    SenderProfile {
        id: String::new(),
        name,
        active: false,
        machine: None,
        spin_up_secs: 0.0,
        error: Some(error),
    }
}

fn sender_entry(text: &str, fallback_name: &str, active: Option<&str>) -> SenderProfile {
    match parse_profile(text) {
        Ok(p) => {
            let error = p.check_router().err();
            SenderProfile {
                active: active == Some(p.id.as_str()),
                machine: error.is_none().then(|| p.machine(0.0)),
                spin_up_secs: p.spin_up_secs,
                error,
                id: p.id,
                name: p.name,
            }
        }
        Err(e) => unusable(fallback_name.to_string(), e),
    }
}

/// A profile file the user picked (an exported `.cncprofile.json` or a
/// stored profile).
pub fn parse_sender_profile(text: &str, file_name: &str) -> SenderProfile {
    sender_entry(text, file_name, None)
}

/// StoneSender's data folder (Tauri's app data dir for its identifier).
pub fn stonesender_dir() -> Option<std::path::PathBuf> {
    const ID: &str = "com.chantzmakes.stonesender";
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
    };
    let base = if cfg!(windows) {
        env("APPDATA")?
    } else if cfg!(target_os = "macos") {
        env("HOME")?.join("Library/Application Support")
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share")))?
    };
    Some(base.join(ID))
}

/// The profiles StoneSender has stored in `dir`, active one first, then by
/// name. Empty if StoneSender isn't installed or has no profiles.
pub fn stonesender_profiles_in(dir: &std::path::Path) -> Vec<SenderProfile> {
    let active = std::fs::read_to_string(dir.join("app-settings.json"))
        .ok()
        .and_then(|t| active_profile_id(&t));
    let Ok(rd) = std::fs::read_dir(dir.join("profiles")) else {
        return Vec::new();
    };
    let mut out: Vec<SenderProfile> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .map(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            match std::fs::read_to_string(&p) {
                Ok(t) => sender_entry(&t, &name, active.as_deref()),
                Err(e) => unusable(name, e.to_string()),
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

#[derive(Serialize, Debug)]
pub struct SenderProfiles {
    /// Where StonePath looked (shown to the user).
    pub dir: String,
    pub profiles: Vec<SenderProfile>,
}

pub fn stonesender_profiles() -> SenderProfiles {
    match stonesender_dir() {
        Some(d) => SenderProfiles {
            dir: d.display().to_string(),
            profiles: stonesender_profiles_in(&d),
        },
        None => SenderProfiles {
            dir: String::new(),
            profiles: Vec::new(),
        },
    }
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
struct JobArgs {
    id: u64,
}
#[derive(Deserialize)]
struct PathArgs {
    path: String,
}
#[derive(Deserialize)]
struct NamedTextArgs {
    text: String,
    #[serde(default)]
    name: String,
}
#[derive(Deserialize)]
struct ProjectArgs {
    project: Project,
}
#[derive(Deserialize)]
struct SeekArgs {
    t: f64,
}
#[derive(Deserialize)]
struct LibraryArgs {
    library: ToolLibrary,
}
#[derive(Deserialize)]
struct GenerateArgs {
    project: Project,
    #[serde(default)]
    setup: usize,
}

/// Commands whose answer is raw bytes rather than JSON (the dev bridge sends
/// them as `application/octet-stream`).
pub fn dispatch_binary(cmd: &str, args: &serde_json::Value) -> Option<Result<Vec<u8>, String>> {
    match cmd {
        "generate_paths" => Some(
            serde_json::from_value::<JobArgs>(args.clone())
                .map_err(|e| format!("bad arguments: {e}"))
                .and_then(|a| crate::jobs::paths(a.id)),
        ),
        "model_mesh" => Some(
            serde_json::from_value::<JobArgs>(args.clone())
                .map_err(|e| format!("bad arguments: {e}"))
                .and_then(|a| crate::models::mesh(a.id)),
        ),
        _ => None,
    }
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
        "open_project_path" => ser(open_project_path(&de::<PathArgs>(args)?.path)?),
        "project_json" => ser(project_json(&de::<ProjectArgs>(args)?.project)),
        "generate" => {
            let a: GenerateArgs = de(args)?;
            ser(generate(&a.project, a.setup)?)
        }
        "sim_start" => {
            let a: GenerateArgs = de(args)?;
            ser(sim_start(&a.project, a.setup)?)
        }
        "sim_seek" => ser(sim_seek(de::<SeekArgs>(args)?.t)?),
        "parse_library" => ser(parse_library(Some(&de::<TextArgs>(args)?.text))?),
        "library_json" => ser(library_json(&de::<LibraryArgs>(args)?.library)?),
        "stonesender_profiles" => ser(stonesender_profiles()),
        "generate_start" => ser(crate::jobs::start(de(args)?)?),
        "generate_status" => ser(crate::jobs::status(de::<JobArgs>(args)?.id)?),
        "generate_cancel" => ser(crate::jobs::cancel(de::<JobArgs>(args)?.id)?),
        "model_import_start" => ser(crate::models::start(de(args)?)),
        "model_import_status" => ser(crate::models::status(de::<JobArgs>(args)?.id)?),
        "model_derive" => ser(crate::models::derive(de(args)?)?),
        "model_features" => ser(crate::models::features(de(args)?)?),
        "model_resolve" => ser(crate::models::resolve(de(args)?)?),
        "sim_compare" => ser(sim_compare(&de::<CompareArgs>(args)?)?),
        "parse_sender_profile" => {
            let a: NamedTextArgs = de(args)?;
            ser(parse_sender_profile(&a.text, &a.name))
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
    fn simulation_session_over_the_m3_part() {
        let text = String::from_utf8(fixture("fixtures/m3_part.stonepath.json")).unwrap();
        let proj = dispatch("parse_project", json!({ "text": text })).unwrap();
        let info = dispatch("sim_start", json!({ "project": proj, "setup": 0 })).unwrap();
        let dur = info["duration"].as_f64().unwrap();
        assert!(dur > 60.0);
        let (nx, ny) = (info["nx"].as_u64().unwrap(), info["ny"].as_u64().unwrap());
        assert!(nx * ny <= tol::SIM_MAX_CELLS as u64);
        assert_eq!(info["ops"].as_array().unwrap().len(), 4);
        let f = dispatch("sim_seek", json!({ "t": dur })).unwrap();
        let p = &f["patch"];
        let r = &p["rect"];
        let cells = (r["i1"].as_u64().unwrap() - r["i0"].as_u64().unwrap())
            * (r["j1"].as_u64().unwrap() - r["j0"].as_u64().unwrap());
        assert_eq!(
            p["z"].as_str().unwrap().len() as u64,
            (cells * 4).div_ceil(3) * 4
        );
        // Rewinding sends the whole map.
        let f = dispatch("sim_seek", json!({ "t": 1.0 })).unwrap();
        let r = &f["patch"]["rect"];
        assert_eq!(
            r["i1"].as_u64().unwrap() * r["j1"].as_u64().unwrap(),
            nx * ny
        );
        assert!(dispatch("sim_seek", json!({ "t": "x" })).is_err());
    }

    #[test]
    fn finds_stonesender_profiles() {
        let fx = format!(
            "{}/../../stonepath-core/tests/fixtures/stonesender",
            env!("CARGO_MANIFEST_DIR")
        );
        let read = |n: &str| std::fs::read_to_string(format!("{fx}/{n}")).unwrap();
        let dir = std::env::temp_dir().join(format!("stonepath-ss-{}", std::process::id()));
        let profiles = dir.join("profiles");
        std::fs::create_dir_all(&profiles).unwrap();
        let shapeoko = read("shapeoko.json");
        let id = stonepath_core::stonesender::parse_profile(&shapeoko)
            .unwrap()
            .id;
        std::fs::write(profiles.join("a.json"), &shapeoko).unwrap();
        // A stored profile is the exported file's inner object.
        let laser: serde_json::Value =
            serde_json::from_str(&read("desk-laser.cncprofile.json")).unwrap();
        std::fs::write(profiles.join("b.json"), laser["profile"].to_string()).unwrap();
        std::fs::write(profiles.join("c.json"), "junk").unwrap();
        std::fs::write(profiles.join("notes.txt"), "ignored").unwrap();
        std::fs::write(
            dir.join("app-settings.json"),
            format!(r#"{{"activeProfileId":"{id}"}}"#),
        )
        .unwrap();
        let list = stonesender_profiles_in(&dir);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(list.len(), 3, "{list:?}");
        assert!(
            list[0].active && list[0].name == "Shapeoko 3 (Standard)",
            "{list:?}"
        );
        let m = list[0].machine.as_ref().unwrap();
        assert_eq!(m.envelope, Some([425.0, 425.0, 75.0]));
        assert_eq!(list[0].spin_up_secs, 4.0);
        assert!(list.iter().any(
            |p| p.machine.is_none() && p.error.as_deref().is_some_and(|e| e.contains("laser"))
        ));
        assert!(list.iter().any(|p| p.name == "c.json" && p.error.is_some()));
        assert!(
            stonesender_profiles_in(&dir).is_empty(),
            "missing folder gives nothing"
        );
        // A picked export goes through the same checks.
        let e = parse_sender_profile(&read("garage-shapeoko.cncprofile.json"), "x");
        assert_eq!(e.name, "Garage Shapeoko");
        assert!(e.error.is_none() && e.machine.is_some());
        let v = dispatch(
            "parse_sender_profile",
            serde_json::json!({"text": "junk", "name": "j.json"}),
        )
        .unwrap();
        assert_eq!(v["name"], "j.json");
        assert!(v["machine"].is_null() && v["error"].is_string());
    }

    #[test]
    fn base64_matches_rfc4648() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn library_round_trip_and_problems() {
        let empty = parse_library(None).unwrap();
        assert!(empty.tools.is_empty());
        let text = r#"{"format_version":1,"tools":[{"id":1,"number":1,"name":"6 mm",
            "kind":{"type":"FlatEndmill"},"diameter":6,"flute_length":20,"stickout":30,
            "presets":[{"material":"MDF","feeds":{"rpm":1,"cut":1,"plunge":1,"ramp":1}}]}]}"#;
        let l = dispatch("parse_library", json!({ "text": text })).unwrap();
        let out = dispatch("library_json", json!({ "library": l })).unwrap();
        assert_eq!(
            parse_library(Some(out.as_str().unwrap()))
                .unwrap()
                .tools
                .len(),
            1
        );
        let mut bad = l.clone();
        bad["tools"][0]["presets"][0]["feeds"]["rpm"] = json!(0);
        assert!(
            dispatch("library_json", json!({ "library": bad }))
                .unwrap_err()
                .contains("greater than 0")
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
