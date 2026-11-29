//! StonePath desktop app: thin Tauri commands over [`api`].
//!
//! File dialogs are opened here in Rust and the files read/written here, so
//! the web page never gets general filesystem access.

pub mod api;

use serde::Serialize;
use std::path::PathBuf;
use stonepath_core::import::ImportResult;
use stonepath_core::model::{Profile, Project};
use tauri::AppHandle;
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

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            open_dxf,
            open_project,
            save_project,
            export_nc,
            outlines,
            generate
        ])
        .run(tauri::generate_context!())
        .expect("error while running StonePath");
}
