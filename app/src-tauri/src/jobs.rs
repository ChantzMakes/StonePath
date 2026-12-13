//! Generation off the UI thread (M2 redesign step 2, decision D50).
//!
//! `start` runs a setup's operations on a worker thread, one at a time, and
//! returns a job id at once. The UI polls `status` for progress and the final
//! report, and can `cancel` (checked between operations). Toolpaths come back
//! from `paths` as one binary buffer (see [`encode_paths`]), not JSON.
//!
//! Each operation's result is cached by a hash of everything it depends on,
//! so generating one operation reuses the others, and Post always sees
//! results that match the project.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use stonepath_core::cam::{OpOutcome, finish, generate_one};
use stonepath_core::estimate::Estimate;
use stonepath_core::geom::tol;
use stonepath_core::model::Project;
use stonepath_core::preview::toolpath_runs_spans;
use stonepath_core::toolpath::MoveKind;
use stonepath_core::validate::{Issue, Severity};

#[derive(Debug, Clone, Deserialize)]
pub struct StartArgs {
    pub project: Project,
    #[serde(default)]
    pub setup: usize,
    /// Operations to generate again even if cached; None = none forced
    /// (every enabled operation is still brought up to date).
    #[serde(default)]
    pub op_ids: Option<Vec<u32>>,
}

/// One operation's state after a job.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct OpReport {
    pub op_id: u32,
    /// "ok", "warning" or "error".
    pub status: &'static str,
    /// Reused from an earlier job (its inputs had not changed).
    pub cached: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct JobReport {
    pub ops: Vec<OpReport>,
    pub issues: Vec<Issue>,
    /// None when an operation failed or validation found errors.
    pub gcode: Option<String>,
    pub estimate: Estimate,
}

#[derive(Debug, Clone, Serialize)]
pub struct JobStatus {
    pub id: u64,
    /// "running", "done", "cancelled" or "failed".
    pub state: &'static str,
    /// Operations finished and to do in this job.
    pub done: usize,
    pub total: usize,
    /// The operation being generated.
    pub current: Option<u32>,
    pub error: Option<String>,
    pub report: Option<JobReport>,
}

struct Job {
    cancel: Arc<AtomicBool>,
    status: Arc<Mutex<JobStatus>>,
    /// The toolpaths of a finished job, encoded.
    paths: Arc<Mutex<Option<Vec<u8>>>>,
}

static NEXT: AtomicU64 = AtomicU64::new(1);
static JOBS: Mutex<Option<HashMap<u64, Job>>> = Mutex::new(None);
/// Operation results by input hash.
static CACHE: Mutex<Option<HashMap<u64, OpOutcome>>> = Mutex::new(None);
/// Finished jobs kept for `status` / `paths`.
const KEEP_JOBS: usize = 8;
const CACHE_MAX: usize = 512;

/// Hash of what operation `i` of setup `s` reads: the operation, its tool,
/// the profiles it references, the units and the setup (stock, WCS, post,
/// model placement).
/// Rest machining also reads the earlier operations, so it includes them
/// and every tool and profile. The app's status (app/src/project/status.ts)
/// uses the same dependencies, so editing a tool marks only the operations
/// that use it.
pub fn input_hash(p: &Project, s: usize, i: usize) -> u64 {
    let setup = &p.setups[s];
    let op = &setup.operations[i];
    let c = op.common();
    let op_json = serde_json::to_string(op).unwrap_or_default();
    let mut h = DefaultHasher::new();
    op_json.hash(&mut h);
    let tool = p.tools.iter().find(|t| t.id == c.tool_id);
    let refs: Vec<_> = p
        .geometry
        .iter()
        .filter(|g| c.geometry_refs.contains(&g.id))
        .collect();
    serde_json::to_string(&(
        &p.units,
        tool,
        refs,
        &setup.name,
        &setup.wcs_origin,
        &setup.wcs_point,
        &setup.stock,
        &setup.post,
        &setup.placement,
    ))
    .unwrap_or_default()
    .hash(&mut h);
    if op_json.contains("\"rest_machining\":true") {
        serde_json::to_string(&(&setup.operations[..i], &p.tools, &p.geometry))
            .unwrap_or_default()
            .hash(&mut h);
    }
    h.finish()
}

fn report_status(o: &OpOutcome) -> &'static str {
    match o {
        Err(_) => "error",
        Ok((_, w)) if w.iter().any(|i| i.severity == Severity::Error) => "error",
        Ok((_, w)) if !w.is_empty() => "warning",
        Ok(_) => "ok",
    }
}

pub fn start(args: StartArgs) -> Result<u64, String> {
    let StartArgs {
        mut project,
        setup,
        op_ids,
    } = args;
    project.assign_op_ids();
    let s = project
        .setups
        .get(setup)
        .ok_or_else(|| format!("setup index {setup} does not exist"))?;
    let enabled: Vec<usize> = (0..s.operations.len())
        .filter(|&i| s.operations[i].common().enabled)
        .collect();
    let forced = op_ids.unwrap_or_default();
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let status = Arc::new(Mutex::new(JobStatus {
        id,
        state: "running",
        done: 0,
        total: enabled.len(),
        current: None,
        error: None,
        report: None,
    }));
    let job = Job {
        cancel: Arc::new(AtomicBool::new(false)),
        status: status.clone(),
        paths: Arc::new(Mutex::new(None)),
    };
    let (cancel, paths) = (job.cancel.clone(), job.paths.clone());
    {
        let mut jobs = JOBS.lock().unwrap();
        let jobs = jobs.get_or_insert_with(HashMap::new);
        // Forget the oldest finished jobs; a running job is never dropped.
        while jobs.len() >= KEEP_JOBS {
            let finished = jobs
                .iter()
                .filter(|(_, j)| j.status.lock().unwrap().state != "running")
                .map(|(&k, _)| k)
                .min();
            let Some(old) = finished else { break };
            jobs.remove(&old);
        }
        jobs.insert(id, job);
    }
    std::thread::spawn(move || {
        let r = run(&project, setup, &enabled, &forced, &cancel, &status);
        let mut st = status.lock().unwrap();
        st.current = None;
        match r {
            Ok(Some((report, buf))) => {
                *paths.lock().unwrap() = Some(buf);
                st.report = Some(report);
                st.state = "done";
            }
            Ok(None) => st.state = "cancelled",
            Err(e) => {
                st.error = Some(e);
                st.state = "failed";
            }
        }
    });
    Ok(id)
}

type Done = (JobReport, Vec<u8>);

fn run(
    p: &Project,
    s: usize,
    enabled: &[usize],
    forced: &[u32],
    cancel: &AtomicBool,
    status: &Mutex<JobStatus>,
) -> Result<Option<Done>, String> {
    let ops = &p.setups[s].operations;
    let mut outcomes = Vec::with_capacity(enabled.len());
    let mut reports = Vec::with_capacity(enabled.len());
    for (k, &i) in enabled.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let op_id = ops[i].common().id;
        status.lock().unwrap().current = Some(op_id);
        let key = input_hash(p, s, i);
        let hit = if forced.contains(&op_id) {
            None
        } else {
            CACHE
                .lock()
                .unwrap()
                .as_ref()
                .and_then(|c| c.get(&key).cloned())
        };
        let cached = hit.is_some();
        let outcome = match hit {
            Some(o) => o,
            None => {
                let o = generate_one(p, s, i).map_err(|e| e.to_string())?;
                let mut c = CACHE.lock().unwrap();
                let c = c.get_or_insert_with(HashMap::new);
                if c.len() >= CACHE_MAX {
                    c.clear();
                }
                c.insert(key, o.clone());
                o
            }
        };
        reports.push(OpReport {
            op_id,
            status: report_status(&outcome),
            cached,
        });
        outcomes.push(outcome);
        status.lock().unwrap().done = k + 1;
    }
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let g = finish(p, s, outcomes).map_err(|e| e.to_string())?;
    // Validation issues can turn an op's status to warning or error.
    for r in &mut reports {
        let mine = g.issues.iter().filter(|i| i.op_id == Some(r.op_id));
        for i in mine {
            r.status = match (r.status, i.severity) {
                (_, Severity::Error) | ("error", _) => "error",
                _ => "warning",
            };
        }
    }
    let buf = encode_paths(&g.toolpaths, &g.line_moves);
    Ok(Some((
        JobReport {
            ops: reports,
            issues: g.issues,
            gcode: g.gcode,
            estimate: g.estimate,
        },
        buf,
    )))
}

pub fn status(id: u64) -> Result<JobStatus, String> {
    let jobs = JOBS.lock().unwrap();
    let job = jobs
        .as_ref()
        .and_then(|j| j.get(&id))
        .ok_or_else(|| format!("no generate job {id}"))?;
    Ok(job.status.lock().unwrap().clone())
}

pub fn cancel(id: u64) -> Result<(), String> {
    let jobs = JOBS.lock().unwrap();
    let job = jobs
        .as_ref()
        .and_then(|j| j.get(&id))
        .ok_or_else(|| format!("no generate job {id}"))?;
    job.cancel.store(true, Ordering::Relaxed);
    Ok(())
}

pub fn paths(id: u64) -> Result<Vec<u8>, String> {
    let jobs = JOBS.lock().unwrap();
    let job = jobs
        .as_ref()
        .and_then(|j| j.get(&id))
        .ok_or_else(|| format!("no generate job {id}"))?;
    let p = job.paths.lock().unwrap();
    p.clone()
        .ok_or_else(|| format!("generate job {id} has no toolpaths (not finished)"))
}

/// Move kind codes in the binary buffer (app/src/project/paths.ts mirrors them).
pub fn kind_code(k: MoveKind) -> u32 {
    match k {
        MoveKind::Rapid => 0,
        MoveKind::Feed => 1,
        MoveKind::Plunge => 2,
        MoveKind::Ramp => 3,
        MoveKind::LeadIn => 4,
        MoveKind::LeadOut => 5,
        MoveKind::Retract => 6,
        MoveKind::Dwell => 7,
    }
}

/// No entry (a move with nothing drawn, a line with no move).
pub const NONE: u32 = u32::MAX;

/// Toolpaths for the viewer, little-endian u32 / f32:
/// - header: `runs, vertices, moves, lines`;
/// - per run: `op_id, kind, first vertex, vertex count`. A run is a polyline
///   of one move kind; arcs are flattened;
/// - per move, in toolpath then move order: `op_id, move index, first
///   vertex, last vertex` (inclusive; both [`NONE`] when nothing is drawn);
/// - per G-code line: the row in the move table, or [`NONE`];
/// - per vertex: `x, y, z` (model mm).
pub fn encode_paths(
    paths: &[stonepath_core::toolpath::Toolpath],
    line_moves: &[Option<(u32, u32)>],
) -> Vec<u8> {
    let mut runs: Vec<[u32; 4]> = Vec::new();
    let mut moves: Vec<[u32; 4]> = Vec::new();
    let mut verts: Vec<f32> = Vec::new();
    // Row of each toolpath's first move in the move table.
    let mut move_row = Vec::with_capacity(paths.len());
    for tp in paths {
        move_row.push(moves.len() as u32);
        let (rs, spans) = toolpath_runs_spans(tp, tol::PREVIEW_CHORD_TOL);
        let run0 = runs.len();
        for r in &rs {
            let first = (verts.len() / 3) as u32;
            for q in &r.points {
                verts.extend([q.x as f32, q.y as f32, q.z as f32]);
            }
            runs.push([tp.op_id, kind_code(r.kind), first, r.points.len() as u32]);
        }
        for (j, sp) in spans.iter().enumerate() {
            let (a, b) = match sp {
                Some(sp) => {
                    let base = runs[run0 + sp.run][2];
                    (base + sp.first as u32, base + sp.last as u32)
                }
                None => (NONE, NONE),
            };
            moves.push([tp.op_id, j as u32, a, b]);
        }
    }
    let lines: Vec<u32> = line_moves
        .iter()
        .map(|m| match m {
            Some((t, j)) => move_row.get(*t as usize).map_or(NONE, |r| r + j),
            None => NONE,
        })
        .collect();
    let mut out = Vec::with_capacity(
        16 + (runs.len() + moves.len()) * 16 + lines.len() * 4 + verts.len() * 4,
    );
    for n in [runs.len(), verts.len() / 3, moves.len(), lines.len()] {
        out.extend((n as u32).to_le_bytes());
    }
    for r in runs.iter().chain(&moves) {
        for v in r {
            out.extend(v.to_le_bytes());
        }
    }
    for v in &lines {
        out.extend(v.to_le_bytes());
    }
    for v in &verts {
        out.extend(v.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m3() -> Project {
        let json = std::fs::read_to_string(format!(
            "{}/../../stonepath-core/tests/fixtures/m3_part.stonepath.json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        stonepath_core::project_from_json(&json).unwrap()
    }

    /// The job store is shared: one job test at a time, so another test's
    /// jobs never push this one's results out of it.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    fn serial() -> std::sync::MutexGuard<'static, ()> {
        ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn wait(id: u64) -> JobStatus {
        for _ in 0..6000 {
            let s = status(id).unwrap();
            if s.state != "running" {
                return s;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("job {id} did not finish");
    }

    /// Every golden fixture posts its golden file byte for byte through a job.
    #[test]
    fn jobs_post_the_golden_files() {
        let _one = serial();
        let core = format!("{}/../../stonepath-core/tests", env!("CARGO_MANIFEST_DIR"));
        let mut n = 0;
        for e in std::fs::read_dir(format!("{core}/golden")).unwrap() {
            let path = e.unwrap().path();
            let name = path.file_stem().unwrap().to_str().unwrap().to_string();
            let json =
                std::fs::read_to_string(format!("{core}/fixtures/{name}.stonepath.json")).unwrap();
            let p = stonepath_core::project_from_json(&json).unwrap();
            let golden = std::fs::read_to_string(&path)
                .unwrap()
                .replace("\r\n", "\n");
            // The golden files are setup 0; other setups must match the one-shot path.
            for setup in 0..p.setups.len() {
                let s = wait(
                    start(StartArgs {
                        project: p.clone(),
                        setup,
                        op_ids: None,
                    })
                    .unwrap(),
                );
                let gcode = s.report.unwrap().gcode;
                if setup == 0 {
                    assert_eq!(
                        gcode.as_deref(),
                        Some(&*golden),
                        "{name}: job G-code differs from the golden file"
                    );
                } else {
                    assert_eq!(
                        gcode,
                        stonepath_core::generate(&p, setup).unwrap().gcode,
                        "{name} setup {setup}"
                    );
                }
            }
            n += 1;
        }
        assert!(n >= 10, "found {n} golden files");
    }

    #[test]
    fn runs_in_the_background_and_matches_generate() {
        let _one = serial();
        let p = m3();
        let id = start(StartArgs {
            project: p.clone(),
            setup: 0,
            op_ids: None,
        })
        .unwrap();
        let s = wait(id);
        assert_eq!(s.state, "done", "{s:?}");
        let r = s.report.unwrap();
        let g = stonepath_core::generate(&p, 0).unwrap();
        assert_eq!(r.gcode, g.gcode, "same G-code as the one-shot path");
        assert_eq!(r.ops.len(), s.total);
        // Binary toolpaths decode to the preview runs.
        let buf = paths(id).unwrap();
        let u = |i: usize| u32::from_le_bytes(buf[i * 4..i * 4 + 4].try_into().unwrap());
        let (n_runs, n_verts, n_moves, n_lines) =
            (u(0) as usize, u(1) as usize, u(2) as usize, u(3) as usize);
        assert_eq!(
            buf.len(),
            16 + (n_runs + n_moves) * 16 + n_lines * 4 + n_verts * 12
        );
        let expect: usize = g
            .toolpaths
            .iter()
            .map(|t| toolpath_runs_spans(t, tol::PREVIEW_CHORD_TOL).0.len())
            .sum();
        assert_eq!(n_runs, expect);
        assert_eq!(
            n_moves,
            g.toolpaths.iter().map(|t| t.moves.len()).sum::<usize>()
        );
        assert_eq!(n_lines, g.gcode.as_deref().unwrap().lines().count());
        // A G1 line's move ends at a vertex with that line's Z (model = WCS
        // here up to the origin shift, so compare a move's own vertices).
        let lines0 = 4 + (n_runs + n_moves) * 4;
        let verts0 = lines0 + n_lines;
        let f = |i: usize| f32::from_le_bytes(buf[i * 4..i * 4 + 4].try_into().unwrap());
        let mapped = (0..n_lines).filter(|&l| u(lines0 + l) != NONE).count();
        assert!(mapped > 0);
        for l in 0..n_lines {
            let row = u(lines0 + l);
            if row == NONE {
                continue;
            }
            let m = 4 + n_runs * 4 + row as usize * 4;
            let (op, j, a, b) = (u(m), u(m + 1) as usize, u(m + 2), u(m + 3));
            let tp = g.toolpaths.iter().find(|t| t.op_id == op).unwrap();
            if a != NONE {
                assert!(a <= b && (b as usize) < n_verts);
                let end = tp.moves[j].seg.end();
                let v = verts0 + b as usize * 3;
                assert!(
                    (f(v) as f64 - end.x).abs() < 1e-3 && (f(v + 2) as f64 - end.z).abs() < 1e-3
                );
            }
        }

        // Same project again: every operation comes from the cache.
        let again = wait(
            start(StartArgs {
                project: p.clone(),
                setup: 0,
                op_ids: None,
            })
            .unwrap(),
        );
        assert!(again.report.as_ref().unwrap().ops.iter().all(|o| o.cached));
        // Forcing one regenerates only that one.
        let first = r.ops[0].op_id;
        let forced = wait(
            start(StartArgs {
                project: p.clone(),
                setup: 0,
                op_ids: Some(vec![first]),
            })
            .unwrap(),
        );
        let ops = forced.report.unwrap().ops;
        assert!(!ops[0].cached && ops[1..].iter().all(|o| o.cached));
        // Changing one operation's stepdown invalidates only that operation.
        let mut q = p.clone();
        let changed = q.setups[0]
            .operations
            .iter()
            .position(|o| o.common().enabled)
            .unwrap()
            + 1;
        q.setups[0].operations[changed]
            .common_mut()
            .passes
            .max_stepdown *= 0.5;
        let after = wait(
            start(StartArgs {
                project: q,
                setup: 0,
                op_ids: None,
            })
            .unwrap(),
        )
        .report
        .unwrap();
        let fresh: Vec<bool> = after.ops.iter().map(|o| !o.cached).collect();
        assert_eq!(fresh.iter().filter(|f| **f).count(), 1, "{fresh:?}");
    }

    #[test]
    fn editing_a_tool_invalidates_only_the_operations_using_it() {
        let _one = serial();
        let mut p = m3();
        // Warm the cache.
        wait(
            start(StartArgs {
                project: p.clone(),
                setup: 0,
                op_ids: None,
            })
            .unwrap(),
        );
        let ops = &p.setups[0].operations;
        let tool = ops
            .iter()
            .find(|o| o.common().enabled)
            .unwrap()
            .common()
            .tool_id;
        let users: Vec<u32> = ops
            .iter()
            .filter(|o| o.common().enabled && o.common().tool_id == tool)
            .map(|o| o.common().id)
            .collect();
        assert!(
            users.len() < ops.iter().filter(|o| o.common().enabled).count(),
            "fixture uses several tools"
        );
        p.tools.iter_mut().find(|t| t.id == tool).unwrap().feeds.cut *= 0.9;
        let r = wait(
            start(StartArgs {
                project: p,
                setup: 0,
                op_ids: None,
            })
            .unwrap(),
        )
        .report
        .unwrap();
        for o in &r.ops {
            assert_eq!(!o.cached, users.contains(&o.op_id), "{:?}", r.ops);
        }
    }

    #[test]
    fn a_failed_operation_reports_error_and_blocks_gcode() {
        let _one = serial();
        let mut p = m3();
        p.setups[0].operations[0].common_mut().tool_id = 999;
        let s = wait(
            start(StartArgs {
                project: p,
                setup: 0,
                op_ids: None,
            })
            .unwrap(),
        );
        let r = s.report.unwrap();
        assert_eq!(r.ops[0].status, "error");
        assert!(r.gcode.is_none());
        assert!(r.issues.iter().any(|i| i.op_id == Some(r.ops[0].op_id)));
    }

    #[test]
    fn cancel_stops_between_operations() {
        let _one = serial();
        let p = m3();
        let id = start(StartArgs {
            project: p,
            setup: 0,
            op_ids: Some(vec![1, 2, 3, 4, 5]),
        })
        .unwrap();
        cancel(id).unwrap();
        let s = wait(id);
        // It may have finished before the cancel landed; it never fails.
        assert!(s.state == "cancelled" || s.state == "done", "{s:?}");
        assert!(status(u64::MAX).is_err());
    }
}
