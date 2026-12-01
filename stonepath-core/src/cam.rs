//! End-to-end pipeline: project → toolpaths → validation → G-code.

use crate::estimate::{Estimate, estimate};
use crate::geom::P3;
use crate::model::{Project, Setup, WcsOrigin};
use crate::ops::{OpCtx, generate_op};
use crate::post::{PostError, post_for};
use crate::toolpath::Toolpath;
use crate::validate::{Issue, has_errors, validate};

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum GenerateError {
    #[error("setup index {0} does not exist")]
    NoSetup(usize),
    #[error("operation index {0} does not exist")]
    NoOp(usize),
    #[error("post-processor: {0}")]
    Post(#[from] PostError),
}

#[derive(Debug, Clone)]
pub struct Generated {
    /// Toolpaths in model coordinates (for preview).
    pub toolpaths: Vec<Toolpath>,
    pub issues: Vec<Issue>,
    /// `None` when validation found errors.
    pub gcode: Option<String>,
    /// Per G-code line: (toolpath index, move index), see
    /// [`crate::post::LineMoves`]. Empty without G-code.
    pub line_moves: crate::post::LineMoves,
    /// Cycle time (computed even when export is blocked).
    pub estimate: Estimate,
}

/// WCS zero in model coordinates.
pub fn wcs_origin(setup: &Setup) -> P3 {
    let s = &setup.stock;
    match setup.wcs_origin {
        WcsOrigin::StockTopFrontLeft => P3::new(s.min_corner.x, s.min_corner.y, s.top_z()),
        WcsOrigin::StockTopCenter => P3::new(
            s.min_corner.x + s.size.x * 0.5,
            s.min_corner.y + s.size.y * 0.5,
            s.top_z(),
        ),
        WcsOrigin::StockBottomFrontLeft => P3::new(s.min_corner.x, s.min_corner.y, s.bottom_z()),
        WcsOrigin::ModelOrigin => P3::new(0.0, 0.0, 0.0),
        // Without a placed model these fall back to the stock: the setup
        // form only offers them when a model is placed.
        WcsOrigin::ModelTopFrontLeft => match &setup.placement {
            Some(m) => P3::new(m.model_box.min.x, m.model_box.min.y, m.model_box.max.z),
            None => P3::new(s.min_corner.x, s.min_corner.y, s.top_z()),
        },
        WcsOrigin::ModelTopCenter => match &setup.placement {
            Some(m) => {
                let (a, b) = (m.model_box.min, m.model_box.max);
                P3::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5, b.z)
            }
            None => P3::new(
                s.min_corner.x + s.size.x * 0.5,
                s.min_corner.y + s.size.y * 0.5,
                s.top_z(),
            ),
        },
        WcsOrigin::Point => setup.wcs_point.unwrap_or(P3::new(0.0, 0.0, 0.0)),
    }
}

/// One operation's toolpath and its warnings, or the reason it has none.
pub type OpOutcome = Result<(Toolpath, Vec<Issue>), Issue>;

/// Generate one operation of a setup (by index into its operations). An
/// operation that can't be generated gives an error issue tied to it, so the
/// rest of the setup still generates and the app can show which one failed.
pub fn generate_one(
    project: &Project,
    setup_index: usize,
    op_index: usize,
) -> Result<OpOutcome, GenerateError> {
    let setup = project
        .setups
        .get(setup_index)
        .ok_or(GenerateError::NoSetup(setup_index))?;
    let op = setup
        .operations
        .get(op_index)
        .ok_or(GenerateError::NoOp(op_index))?;
    let c = op.common();
    let ctx = OpCtx { project, setup };
    let mut warnings = Vec::new();
    Ok(match generate_op(&ctx, op, &mut warnings) {
        Ok(tp) => Ok((
            tp,
            warnings
                .into_iter()
                .map(|w| Issue::warning(&c.name, None, w).for_op(c.id))
                .collect(),
        )),
        Err(e) => Err(Issue::error(&c.name, None, e.to_string()).for_op(c.id)),
    })
}

/// Validate, post and time a setup from its operations' outcomes (in
/// operation order, enabled operations only). Any failed operation or
/// validation error blocks the G-code.
pub fn finish(
    project: &Project,
    setup_index: usize,
    outcomes: Vec<OpOutcome>,
) -> Result<Generated, GenerateError> {
    let setup = project
        .setups
        .get(setup_index)
        .ok_or(GenerateError::NoSetup(setup_index))?;
    let mut toolpaths = Vec::new();
    let mut issues = Vec::new();
    for o in outcomes {
        match o {
            Ok((tp, w)) => {
                toolpaths.push(tp);
                issues.extend(w);
            }
            Err(e) => issues.push(e),
        }
    }
    issues.extend(validate(&toolpaths, setup, &project.tools));
    if let Some(env) = project.machine.as_ref().and_then(|m| m.envelope) {
        issues.extend(crate::stonesender::envelope_issues(&toolpaths, env));
    }

    let (gcode, line_moves) = if has_errors(&issues) {
        (None, Vec::new())
    } else {
        let origin = wcs_origin(setup);
        let wcs: Vec<Toolpath> = toolpaths.iter().map(|t| t.to_frame(origin)).collect();
        let (g, map) = post_for(setup.post.kind).emit_mapped(setup, &wcs, &project.tools)?;
        (Some(g), map)
    };
    let (estimate, _) = estimate(&toolpaths, project.machine.as_ref(), wcs_origin(setup));
    Ok(Generated {
        toolpaths,
        issues,
        gcode,
        line_moves,
        estimate,
    })
}

/// Generate all enabled operations of one setup.
pub fn generate(project: &Project, setup_index: usize) -> Result<Generated, GenerateError> {
    let setup = project
        .setups
        .get(setup_index)
        .ok_or(GenerateError::NoSetup(setup_index))?;
    let mut outcomes = Vec::new();
    for (i, op) in setup.operations.iter().enumerate() {
        if op.common().enabled {
            outcomes.push(generate_one(project, setup_index, i)?);
        }
    }
    finish(project, setup_index, outcomes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m3() -> Project {
        crate::project_from_json(include_str!("../tests/fixtures/m3_part.stonepath.json")).unwrap()
    }

    #[test]
    fn issues_and_paths_carry_the_operation_id() {
        let p = m3();
        let g = generate(&p, 0).unwrap();
        let ids: Vec<u32> = p.setups[0]
            .operations
            .iter()
            .filter(|o| o.common().enabled)
            .map(|o| o.common().id)
            .collect();
        assert_eq!(g.toolpaths.iter().map(|t| t.op_id).collect::<Vec<_>>(), ids);
        assert!(ids.iter().all(|&i| i > 0));
    }

    #[test]
    fn every_gcode_line_knows_its_move() {
        let p = m3();
        let g = generate(&p, 0).unwrap();
        let gcode = g.gcode.as_deref().unwrap();
        let lines: Vec<&str> = gcode.lines().collect();
        assert_eq!(g.line_moves.len(), lines.len());
        let mut mapped = 0;
        for (text, m) in lines.iter().zip(&g.line_moves) {
            let w = text.split(' ').next().unwrap_or("");
            let motion = ["G0", "G1", "G2", "G3"].contains(&w) || w.starts_with(['X', 'Y', 'Z']);
            match m {
                Some((t, i)) => {
                    let tp = &g.toolpaths[*t as usize];
                    assert!((*i as usize) < tp.moves.len());
                    mapped += 1;
                }
                None => assert!(!motion, "motion line without a move: {text}"),
            }
        }
        assert!(mapped > lines.len() / 2);
        // The text is the same as the plain post.
        let s = &p.setups[0];
        let wcs: Vec<Toolpath> = g
            .toolpaths
            .iter()
            .map(|t| t.to_frame(wcs_origin(s)))
            .collect();
        assert_eq!(
            post_for(s.post.kind).emit(s, &wcs, &p.tools).unwrap(),
            gcode
        );
    }

    #[test]
    fn a_failing_operation_is_an_error_on_it_not_the_setup() {
        let mut p = m3();
        // Point the second operation at a tool that doesn't exist.
        let bad = p.setups[0].operations[1].common().id;
        p.setups[0].operations[1].common_mut().tool_id = 999;
        let g = generate(&p, 0).unwrap();
        let errs: Vec<&Issue> = g
            .issues
            .iter()
            .filter(|i| i.severity == crate::validate::Severity::Error)
            .collect();
        assert_eq!(errs.len(), 1, "{:?}", g.issues);
        assert_eq!(errs[0].op_id, Some(bad));
        assert!(g.gcode.is_none(), "an error blocks the G-code");
        // The other operations still generated.
        assert_eq!(
            g.toolpaths.len(),
            p.setups[0]
                .operations
                .iter()
                .filter(|o| o.common().enabled)
                .count()
                - 1
        );
        // One at a time gives the same outcome.
        assert!(generate_one(&p, 0, 1).unwrap().is_err());
        assert!(generate_one(&p, 0, 0).unwrap().is_ok());
        assert_eq!(
            generate_one(&p, 0, 99).unwrap_err(),
            GenerateError::NoOp(99)
        );
    }
}
