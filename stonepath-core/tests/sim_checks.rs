//! Height-map checks on the M3 fixture: every feature is cut to its depth,
//! nothing is removed where it should not be, and the tabs remain.

use stonepath_core::geom::{P2, tol};
use stonepath_core::sim::{HeightMap, simulate};
use stonepath_core::{generate, project_from_json};

const CELL: f64 = 0.2;

fn m3() -> (HeightMap, f64) {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/m3_part.stonepath.json"
    );
    let project = project_from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
    let g = generate(&project, 0).unwrap();
    assert!(g.issues.is_empty(), "{:#?}", g.issues);
    let setup = &project.setups[0];
    let hm = simulate(setup, &project.tools, &g.toolpaths, CELL).unwrap();
    (hm, setup.stock.bottom_z())
}

/// Signed distance to an axis-aligned rectangle (negative inside).
fn rect_sd(q: P2, x0: f64, y0: f64, x1: f64, y1: f64) -> f64 {
    let dx = (x0 - q.x).max(q.x - x1);
    let dy = (y0 - q.y).max(q.y - y1);
    if dx <= 0.0 && dy <= 0.0 {
        dx.max(dy)
    } else {
        dx.max(0.0).hypot(dy.max(0.0))
    }
}

const HOLES: [(f64, f64); 4] = [(8.0, 8.0), (92.0, 8.0), (92.0, 62.0), (8.0, 62.0)];
const ISLAND: (f64, f64, f64) = (50.0, 35.0, 6.0);
const TOOL_R: f64 = 3.0;
/// Half the point angle of the 5 mm drill (T2).
const DRILL_HALF_ANGLE: f64 = 59.0;
/// Outline contour start (middle of the longest edge, on the tool path) and
/// its lead arc radius.
const LEADS: P2 = P2::new(50.0, 70.0 + TOOL_R);
const LEAD_R: f64 = 2.0;

#[test]
fn m3_part_features_reach_depth_and_nothing_else_is_cut() {
    let (hm, bottom) = m3();
    let t = tol::SIM_CHECK_TOL;
    let island = P2::new(ISLAND.0, ISLAND.1);
    let mut counts = [0usize; 5];
    for (q, z) in hm.cells() {
        let outline = rect_sd(q, 0.0, 0.0, 100.0, 70.0);
        let pocket = rect_sd(q, 20.0, 17.0, 80.0, 53.0);
        let d_island = q.dist(island) - ISLAND.2;
        let d_hole = HOLES
            .iter()
            .map(|&(x, y)| q.dist(P2::new(x, y)) - 2.5)
            .fold(f64::INFINITY, f64::min);
        // Nothing goes below the stock bottom or the pocket floor.
        assert!(z >= bottom - 1e-9);
        if outline > t && outline < 2.0 * TOOL_R - t {
            // Kerf: through, except at the tabs (checked separately).
            assert!(z == bottom || z == bottom + 2.0, "kerf at {q:?}: {z}");
            counts[0] += 1;
        } else if outline > 2.0 * TOOL_R + t && q.dist(LEADS) > LEAD_R * 2.0 + TOOL_R + t {
            // Frame outside the kerf: faced only (the outline's lead arcs at
            // the middle of the top edge reach a little further out).
            assert_eq!(z, 0.0, "frame at {q:?}");
            counts[1] += 1;
        } else if outline < -t && pocket > t && d_hole > t {
            assert_eq!(z, 0.0, "part top at {q:?}");
            counts[2] += 1;
        } else if pocket < -0.2 && d_island > 0.2 {
            let corner = (q.x < 20.0 + TOOL_R || q.x > 80.0 - TOOL_R)
                && (q.y < 17.0 + TOOL_R || q.y > 53.0 - TOOL_R);
            if !corner {
                assert_eq!(z, -4.0, "pocket floor at {q:?}");
                counts[3] += 1;
            }
        } else if d_island < -t {
            assert_eq!(z, 0.0, "island at {q:?}");
        } else if d_hole < -0.2 {
            // Drill tip at the stock bottom: the 118° point leaves a cone.
            let r = d_hole + 2.5;
            let cone = bottom + r / DRILL_HALF_ANGLE.to_radians().tan();
            assert!((z - cone).abs() < 1e-9, "hole at {q:?}: {z} vs {cone}");
            counts[4] += 1;
        }
    }
    // Each class was actually sampled.
    assert!(counts.iter().all(|&c| c > 100), "{counts:?}");
}

#[test]
fn m3_part_keeps_four_tabs_of_the_set_width() {
    let (hm, bottom) = m3();
    let tab_top = bottom + 2.0;
    // Walk the kerf center line (tool center path, 3 mm outside the outline,
    // straight sides only) and collect runs at tab height.
    let mut runs: Vec<f64> = Vec::new();
    let mut in_tab = false;
    let step = CELL * 0.25;
    let sides = [
        (P2::new(0.0, -TOOL_R), P2::new(100.0, -TOOL_R)),
        (P2::new(100.0 + TOOL_R, 0.0), P2::new(100.0 + TOOL_R, 70.0)),
        (P2::new(100.0, 70.0 + TOOL_R), P2::new(0.0, 70.0 + TOOL_R)),
        (P2::new(-TOOL_R, 70.0), P2::new(-TOOL_R, 0.0)),
    ];
    for (a, b) in sides {
        let n = (a.dist(b) / step) as usize;
        for i in 0..=n {
            let q = a + (b - a) * (i as f64 / n as f64);
            let z = hm.at(q).unwrap();
            let tab = (z - tab_top).abs() < 1e-9;
            if tab && !in_tab {
                runs.push(0.0);
            }
            if tab {
                *runs.last_mut().unwrap() += step;
            }
            in_tab = tab;
        }
        in_tab = false;
    }
    assert_eq!(runs.len(), 4, "{runs:?}");
    for r in runs {
        // Width at the kerf center = tab width (4 mm), within a cell.
        assert!((r - 4.0).abs() <= 2.0 * CELL, "{r}");
    }
}
