//! 3D model import off the UI thread (M2 redesign step 3).
//!
//! `start` reads a model file on a worker thread and returns a job id at
//! once; the UI polls `status` for the stage it is in ("Triangulating", …)
//! and, when done, the model's [`ModelInfo`]. The display mesh comes from
//! `mesh` as one binary buffer (`DisplayMesh::encode`), not JSON.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use stonepath_model::{AssumeUnits, ModelInfo};

/// Where the model comes from.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Source {
    /// A file on this computer (the desktop app, reopening a project, the
    /// dev bridge's tests).
    Path { path: String },
    /// The file's bytes (a browser upload through the dev bridge).
    Bytes { name: String, bytes: Vec<u8> },
}

#[derive(Debug, Clone, Deserialize)]
pub struct StartArgs {
    #[serde(flatten)]
    pub source: Source,
    /// Used only by formats without units (STL, OBJ).
    pub units: AssumeUnits,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportStatus {
    pub id: u64,
    /// "running", "done" or "failed".
    pub state: &'static str,
    /// What it is doing now, for the progress line.
    pub stage: &'static str,
    pub error: Option<String>,
    pub info: Option<ModelInfo>,
    /// The file's path (or name, for uploaded bytes), stored in the project.
    pub path: String,
}

struct Job {
    status: Arc<Mutex<ImportStatus>>,
    mesh: Arc<Mutex<Option<Vec<u8>>>>,
}

static NEXT: AtomicU64 = AtomicU64::new(1);
static JOBS: Mutex<Option<HashMap<u64, Job>>> = Mutex::new(None);
/// Finished imports kept for `status` / `mesh`.
const KEEP_JOBS: usize = 8;

fn file_name(path: &str) -> String {
    PathBuf::from(path)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string())
}

pub fn start(args: StartArgs) -> u64 {
    let path = match &args.source {
        Source::Path { path } => path.clone(),
        Source::Bytes { name, .. } => name.clone(),
    };
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let status = Arc::new(Mutex::new(ImportStatus {
        id,
        state: "running",
        stage: "Reading the file",
        error: None,
        info: None,
        path,
    }));
    let mesh = Arc::new(Mutex::new(None));
    {
        let mut jobs = JOBS.lock().unwrap();
        let jobs = jobs.get_or_insert_with(HashMap::new);
        while jobs.len() >= KEEP_JOBS {
            let Some(&old) = jobs.keys().min() else { break };
            jobs.remove(&old);
        }
        jobs.insert(
            id,
            Job {
                status: status.clone(),
                mesh: mesh.clone(),
            },
        );
    }
    std::thread::spawn(move || {
        let r = run(&args, &status);
        let mut st = status.lock().unwrap();
        match r {
            Ok((info, buf)) => {
                *mesh.lock().unwrap() = Some(buf);
                st.info = Some(info);
                st.state = "done";
            }
            Err(e) => {
                st.error = Some(e);
                st.state = "failed";
            }
        }
    });
    id
}

fn run(args: &StartArgs, status: &Mutex<ImportStatus>) -> Result<(ModelInfo, Vec<u8>), String> {
    let (name, bytes) = match &args.source {
        Source::Path { path } => (
            file_name(path),
            std::fs::read(path).map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => {
                    format!("{path} was not found. Was it moved or renamed? Use Replace model… to find it.")
                }
                _ => format!("{path}: {e}"),
            })?,
        ),
        Source::Bytes { name, bytes } => (name.clone(), bytes.clone()),
    };
    let stage = |s: &'static str| status.lock().unwrap().stage = s;
    let m = stonepath_model::import_with_progress(&name, &bytes, args.units, &stage)
        .map_err(|e| e.to_string())?;
    Ok((m.info, m.mesh.encode()))
}

fn job<T>(id: u64, f: impl FnOnce(&Job) -> Result<T, String>) -> Result<T, String> {
    let jobs = JOBS.lock().unwrap();
    let job = jobs
        .as_ref()
        .and_then(|j| j.get(&id))
        .ok_or_else(|| format!("no model import {id}"))?;
    f(job)
}

pub fn status(id: u64) -> Result<ImportStatus, String> {
    job(id, |j| Ok(j.status.lock().unwrap().clone()))
}

pub fn mesh(id: u64) -> Result<Vec<u8>, String> {
    job(id, |j| {
        j.mesh
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| format!("model import {id} has no mesh (not finished)"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(id: u64) -> ImportStatus {
        for _ in 0..2000 {
            let s = status(id).unwrap();
            if s.state != "running" {
                return s;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("import {id} did not finish");
    }

    #[test]
    fn imports_a_file_and_serves_its_mesh() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../stonepath-model/tests/fixtures/block.stl"
        );
        let id = start(StartArgs {
            source: Source::Path { path: path.into() },
            units: AssumeUnits::Mm,
        });
        let s = wait(id);
        assert_eq!(s.state, "done", "{:?}", s.error);
        let info = s.info.unwrap();
        assert_eq!(info.name, "block.stl");
        assert_eq!(info.bbox.max.x, 80.0);
        assert_eq!(&mesh(id).unwrap()[..4], b"SPM1");
    }

    #[test]
    fn a_missing_file_says_what_to_do() {
        let id = start(StartArgs {
            source: Source::Path {
                path: "C:/nowhere/part.stl".into(),
            },
            units: AssumeUnits::Mm,
        });
        let s = wait(id);
        assert_eq!(s.state, "failed");
        assert!(s.error.unwrap().contains("Use Replace model"));
    }

    #[test]
    fn unsupported_files_are_refused_with_the_formats() {
        let id = start(StartArgs {
            source: Source::Bytes {
                name: "part.dwg".into(),
                bytes: vec![1, 2, 3],
            },
            units: AssumeUnits::Mm,
        });
        let s = wait(id);
        assert_eq!(
            s.error.unwrap(),
            "StonePath can't import .dwg files. Use STL, OBJ, 3MF or STEP."
        );
    }
}
