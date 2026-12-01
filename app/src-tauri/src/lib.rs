//! StonePath desktop app: thin Tauri commands over [`api`].
//!
//! File dialogs are opened here in Rust and the files read/written here, so
//! the web page never gets general filesystem access.

pub mod api;
pub mod jobs;
pub mod models;

use serde::Serialize;
use std::path::PathBuf;
use stonepath_core::import::ImportResult;
use stonepath_core::library::ToolLibrary;
use stonepath_core::model::{Profile, Project};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, FilePath};

fn to_path(f: FilePath) -> Result<PathBuf, String> {
    f.into_path().map_err(|e| e.to_string())
}

fn file_name(p: &std::path::Path) -> String {
    p.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[derive(Serialize)]
struct Imported {
    name: String,
    result: ImportResult,
}

#[derive(Serialize)]
struct Opened {
    path: String,
    project: Project,
}

#[tauri::command]
async fn open_dxf(app: AppHandle, assume_inch: bool) -> Result<Option<Imported>, String> {
    let Some(f) = app
        .dialog()
        .file()
        .set_title("Import DXF")
        .add_filter("DXF drawing", &["dxf"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = to_path(f)?;
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(Imported {
        name: file_name(&path),
        result: api::import(&bytes, assume_inch)?,
    }))
}

#[tauri::command]
async fn open_project(app: AppHandle) -> Result<Option<Opened>, String> {
    let Some(f) = app
        .dialog()
        .file()
        .set_title("Open project")
        .add_filter("StonePath project", &["json"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = to_path(f)?;
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(Opened {
        path: path.display().to_string(),
        project: api::parse_project(&text)?,
    }))
}

/// Open a project from a known path (the recent files list).
#[tauri::command]
fn open_project_path(path: String) -> Result<Project, String> {
    api::open_project_path(&path)
}

/// Save to `path`, or ask for one when `path` is `None` ("Save as").
/// Returns the path written, or `None` if the dialog was cancelled.
#[tauri::command]
async fn save_project(
    app: AppHandle,
    project: Project,
    path: Option<String>,
) -> Result<Option<String>, String> {
    let path = match path {
        Some(p) => PathBuf::from(p),
        None => {
            let Some(f) = app
                .dialog()
                .file()
                .set_title("Save project")
                .set_file_name("part.stonepath.json")
                .add_filter("StonePath project", &["json"])
                .blocking_save_file()
            else {
                return Ok(None);
            };
            to_path(f)?
        }
    };
    std::fs::write(&path, api::project_json(&project))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
async fn export_nc(
    app: AppHandle,
    gcode: String,
    default_name: String,
) -> Result<Option<String>, String> {
    let Some(f) = app
        .dialog()
        .file()
        .set_title("Export G-code")
        .set_file_name(&default_name)
        .add_filter("G-code", &["nc", "gcode", "ngc", "tap"])
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = to_path(f)?;
    std::fs::write(&path, gcode).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
fn outlines(profiles: Vec<Profile>) -> Vec<api::Outline> {
    api::outlines(&profiles)
}

#[tauri::command]
fn generate(project: Project, setup: usize) -> Result<api::GenerateResponse, String> {
    api::generate(&project, setup)
}

#[tauri::command]
fn sim_start(project: Project, setup: usize) -> Result<api::SimInfo, String> {
    api::sim_start(&project, setup)
}

#[tauri::command]
fn sim_compare(args: api::CompareArgs) -> Result<api::WireComparison, String> {
    api::sim_compare(&args)
}

#[tauri::command]
fn sim_seek(t: f64) -> Result<api::WireFrame, String> {
    api::sim_seek(t)
}

/// The user's tool library lives in the app config folder.
fn library_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    Ok(dir.join("tool_library.json"))
}

#[derive(Serialize)]
struct LoadedLibrary {
    path: String,
    library: ToolLibrary,
}

#[tauri::command]
fn load_library(app: AppHandle) -> Result<LoadedLibrary, String> {
    let path = library_path(&app)?;
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    Ok(LoadedLibrary {
        library: api::parse_library(text.as_deref())?,
        path: path.display().to_string(),
    })
}

#[tauri::command]
fn save_library(app: AppHandle, library: ToolLibrary) -> Result<(), String> {
    let json = api::library_json(&library)?;
    let path = library_path(&app)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(&path, json).map_err(|e| format!("{}: {e}", path.display()))
}

#[tauri::command]
async fn import_library(app: AppHandle) -> Result<Option<ToolLibrary>, String> {
    let Some(f) = app
        .dialog()
        .file()
        .set_title("Import tool library")
        .add_filter("Tool library", &["json"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = to_path(f)?;
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    api::parse_library(Some(&text)).map(Some)
}

#[tauri::command]
async fn export_library(app: AppHandle, library: ToolLibrary) -> Result<Option<String>, String> {
    let json = api::library_json(&library)?;
    let Some(f) = app
        .dialog()
        .file()
        .set_title("Export tool library")
        .set_file_name("tool_library.json")
        .add_filter("Tool library", &["json"])
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = to_path(f)?;
    std::fs::write(&path, json).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
fn stonesender_profiles() -> api::SenderProfiles {
    api::stonesender_profiles()
}

#[tauri::command]
async fn import_sender_profile(app: AppHandle) -> Result<Option<api::SenderProfile>, String> {
    let Some(f) = app
        .dialog()
        .file()
        .set_title("Import a StoneSender profile")
        .add_filter("StoneSender profile", &["json"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = to_path(f)?;
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(api::parse_sender_profile(&text, &file_name(&path))))
}

#[tauri::command]
fn generate_start(project: Project, setup: usize, op_ids: Option<Vec<u32>>) -> Result<u64, String> {
    jobs::start(jobs::StartArgs {
        project,
        setup,
        op_ids,
    })
}

#[tauri::command]
fn generate_status(id: u64) -> Result<jobs::JobStatus, String> {
    jobs::status(id)
}

#[tauri::command]
fn generate_cancel(id: u64) -> Result<(), String> {
    jobs::cancel(id)
}

/// Raw bytes (an ArrayBuffer in the page), not JSON.
#[tauri::command]
fn generate_paths(id: u64) -> Result<tauri::ipc::Response, String> {
    jobs::paths(id).map(tauri::ipc::Response::new)
}

/// Ask for a model file. Returns its path, or `None` if cancelled; the page
/// then asks for units if the format has none and starts the import.
#[tauri::command]
async fn pick_model(app: AppHandle) -> Result<Option<String>, String> {
    let Some(f) = app
        .dialog()
        .file()
        .set_title("Import model")
        .add_filter("3D model", &["step", "stp", "stl", "3mf", "obj"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    Ok(Some(to_path(f)?.display().to_string()))
}

/// A selection on a model → the reference an operation stores (step 4).
#[tauri::command]
fn model_derive(args: models::DeriveArgs) -> Result<stonepath_core::model::GeometryRef, String> {
    models::derive(args)
}

/// "Find features": suggestions only.
#[tauri::command]
fn model_features(
    args: models::FeaturesArgs,
) -> Result<Vec<stonepath_model::derive::Feature>, String> {
    models::features(args)
}

/// Find selections again on a replacement model.
#[tauri::command]
fn model_resolve(
    args: models::ResolveArgs,
) -> Result<Vec<stonepath_core::model::GeometryRef>, String> {
    models::resolve(args)
}

#[tauri::command]
fn model_import_start(args: models::StartArgs) -> u64 {
    models::start(args)
}

#[tauri::command]
fn model_import_status(id: u64) -> Result<models::ImportStatus, String> {
    models::status(id)
}

/// The display mesh: raw bytes (an ArrayBuffer in the page), not JSON.
#[tauri::command]
fn model_mesh(id: u64) -> Result<tauri::ipc::Response, String> {
    models::mesh(id).map(tauri::ipc::Response::new)
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        // Auto-update (M2 plan step 5, decision D55): the page checks GitHub
        // Releases for a newer signed build and restarts into it.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .invoke_handler(tauri::generate_handler![
            open_dxf,
            open_project,
            save_project,
            export_nc,
            outlines,
            generate,
            sim_start,
            sim_seek,
            load_library,
            save_library,
            import_library,
            export_library,
            stonesender_profiles,
            import_sender_profile,
            generate_start,
            generate_status,
            generate_cancel,
            generate_paths,
            open_project_path,
            pick_model,
            model_import_start,
            model_import_status,
            model_mesh,
            model_derive,
            model_features,
            model_resolve,
            sim_compare
        ])
        .run(tauri::generate_context!())
        .expect("error while running StonePath");
}
