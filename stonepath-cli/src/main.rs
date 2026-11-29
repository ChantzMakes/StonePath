//! `stonepath` command-line tool.

use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use stonepath_core::import::{ImportOptions, import_dxf};
use stonepath_core::model::{Project, Shape, Units};
use stonepath_core::validate::Severity;

#[derive(Parser)]
#[command(name = "stonepath", version, about = "StonePath 2D/2.5D CAM")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Load a *.stonepath.json project and print a summary.
    Check { project: PathBuf },
    /// Generate G-code for one setup. Refuses to write output if validation fails.
    Generate {
        project: PathBuf,
        /// Output .nc file.
        #[arg(short, long)]
        output: PathBuf,
        /// Setup index (0-based).
        #[arg(long, default_value_t = 0)]
        setup: usize,
    },
    /// Import a DXF and list its profiles; optionally write a new project.
    Import {
        dxf: PathBuf,
        /// Write a project containing the imported geometry.
        #[arg(long)]
        project_out: Option<PathBuf>,
        /// Units to assume if the DXF does not specify any.
        #[arg(long, value_enum, default_value = "mm")]
        assume_units: CliUnits,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum CliUnits {
    Mm,
    Inch,
}

fn main() -> ExitCode {
    let r = match Cli::parse().cmd {
        Cmd::Check { project } => check(&project),
        Cmd::Generate {
            project,
            output,
            setup,
        } => generate(&project, &output, setup),
        Cmd::Import {
            dxf,
            project_out,
            assume_units,
        } => import(&dxf, project_out.as_deref(), assume_units),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn load(path: &Path) -> Result<Project, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    stonepath_core::project_from_json(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn check(path: &Path) -> Result<(), String> {
    let p = load(path)?;
    println!(
        "{}: {} profile(s), {} tool(s), {} setup(s)",
        path.display(),
        p.geometry.len(),
        p.tools.len(),
        p.setups.len()
    );
    for s in &p.setups {
        println!(
            "  setup \"{}\": {} operation(s)",
            s.name,
            s.operations.len()
        );
        for op in &s.operations {
            let c = op.common();
            let flag = if c.enabled { "" } else { " (disabled)" };
            println!("    - {} [tool {}]{flag}", c.name, c.tool_id);
        }
    }
    Ok(())
}

fn generate(path: &Path, output: &Path, setup: usize) -> Result<(), String> {
    let p = load(path)?;
    let g = stonepath_core::generate(&p, setup).map_err(|e| e.to_string())?;
    for i in &g.issues {
        eprintln!("{i}");
    }
    let Some(gcode) = g.gcode else {
        let n = g
            .issues
            .iter()
            .filter(|i| i.severity == Severity::Error)
            .count();
        return Err(format!("{n} validation error(s); no G-code written"));
    };
    std::fs::write(output, &gcode).map_err(|e| format!("{}: {e}", output.display()))?;
    println!(
        "wrote {} ({} lines, {} toolpath(s))",
        output.display(),
        gcode.lines().count(),
        g.toolpaths.len()
    );
    let e = &g.estimate;
    let mut line = format!("estimated cycle time {}", fmt_secs(e.total_secs));
    if !e.rapid_known {
        line += " + rapids (set machine limits to time rapids and tool changes)";
    } else if !e.accel {
        line += " (acceleration ignored)";
    }
    if e.tool_changes > 0 {
        line += &format!(", {} tool change(s)", e.tool_changes);
    }
    println!("{line}");
    Ok(())
}

fn fmt_secs(s: f64) -> String {
    let s = s.round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

fn import(dxf: &Path, project_out: Option<&Path>, assume: CliUnits) -> Result<(), String> {
    let bytes = std::fs::read(dxf).map_err(|e| format!("{}: {e}", dxf.display()))?;
    let opts = ImportOptions {
        default_units: match assume {
            CliUnits::Mm => Units::Mm,
            CliUnits::Inch => Units::Inch,
        },
        ..ImportOptions::default()
    };
    let r = import_dxf(&bytes, &opts).map_err(|e| e.to_string())?;
    for w in &r.warnings {
        eprintln!("warning: {w}");
    }
    println!(
        "{}: {} profile(s), scale {} mm/unit",
        dxf.display(),
        r.profiles.len(),
        r.scale
    );
    for p in &r.profiles {
        let desc = match &p.shape {
            Shape::Circle { center, radius } => {
                format!(
                    "circle Ø{:.3} at ({:.3}, {:.3})",
                    radius * 2.0,
                    center.x,
                    center.y
                )
            }
            Shape::Polyline { points, closed } => format!(
                "{} polyline, {} points",
                if *closed { "closed" } else { "open" },
                points.len()
            ),
        };
        println!("  #{} [layer {:?}] {desc}", p.id, p.layer);
    }
    if let Some(out) = project_out {
        let proj = Project {
            geometry: r.profiles,
            ..Project::default()
        };
        std::fs::write(out, stonepath_core::project_to_json(&proj))
            .map_err(|e| format!("{}: {e}", out.display()))?;
        println!("wrote {}", out.display());
    }
    Ok(())
}
