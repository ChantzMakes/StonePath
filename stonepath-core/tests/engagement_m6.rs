//! M6 acceptance on the adaptive fixture:
//! - the radial engagement measured on the real moves (exact geometry,
//!   independent of the planner's raster) never exceeds the optimal load
//!   + 10 %, and the tool cuts full width only while entering;
//! - the height map shows the pocket floor at depth wherever the tool
//!   reaches, the island and the wall stock left standing.

use stonepath_core::engagement::engagement;
use stonepath_core::geom::{Join, P2, Ring, offset, point_in_region, tol};
use stonepath_core::model::{Operation, Project};
use stonepath_core::ops::pocket::pocket_region;
use stonepath_core::sim::simulate;
use stonepath_core::{Generated, generate, project_from_json};

fn fixture() -> (Project, Generated) {
    let path = format!(
        "{}/tests/fixtures/m6_adaptive.stonepath.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let project = project_from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
    let g = generate(&project, 0).unwrap();
    (project, g)
}

/// Distance from `q` to a region (0 inside).
fn dist_to(q: P2, region: &[Ring]) -> f64 {
    if point_in_region(q, region) {
        return 0.0;
    }
    let mut d = f64::INFINITY;
    for ring in region {
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let ab = b - a;
            let t = ((q - a).dot(ab) / ab.dot(ab).max(1e-18)).clamp(0.0, 1.0);
            d = d.min(q.dist(a + ab * t));
        }
    }
    d
}

#[test]
fn adaptive_clears_the_pocket_and_leaves_the_island() {
    let (project, g) = fixture();
    assert!(g.issues.is_empty(), "{:#?}", g.issues);
    let Operation::Adaptive2D(op) = &project.setups[0].operations[0] else {
        panic!("fixture op is not adaptive");
    };
    let r = project.tools[0].diameter / 2.0;
    let region = pocket_region(
        &op.common
            .geometry_refs
            .iter()
            .map(|&i| project.profile(i).unwrap().clone())
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let material = offset(&region, -op.common.passes.stock_to_leave_wall, Join::Round);
    let centers = offset(&material, -r, Join::Round);
    let hm = simulate(&project.setups[0], &project.tools, &g.toolpaths, 0.2).unwrap();
    let t = tol::SIM_CHECK_TOL;
    let (mut floor, mut kept) = (0, 0);
    for (q, z) in hm.cells() {
        // Where the tool reaches: the floor; well beyond: untouched.
        let d = dist_to(q, &centers);
        if d < r - 0.05 {
            assert!((z + 6.0).abs() <= t, "floor at {q:?}: {z}");
            floor += 1;
        } else if d > r + 0.05 {
            assert!(z.abs() <= t, "cut at {q:?}: {z}");
            kept += 1;
        }
    }
    assert!(floor > 10_000 && kept > 10_000, "{floor} {kept}");
    // The island top and the wall stock are intact.
    let island = P2::new(38.0, 25.0);
    for (q, z) in hm.cells() {
        if q.dist(island) < 6.0 - 0.05 || (q.x > 10.0 && q.x < 10.15 && q.y > 15.0 && q.y < 35.0) {
            assert!(z.abs() <= t, "{q:?}: {z}");
        }
    }
}

#[test]
fn adaptive_engagement_stays_within_the_load() {
    let (project, g) = fixture();
    assert!(g.issues.is_empty(), "{:#?}", g.issues);
    let Operation::Adaptive2D(op) = &project.setups[0].operations[0] else {
        panic!("fixture op is not adaptive");
    };
    let tool = project
        .tools
        .iter()
        .find(|t| t.id == op.common.tool_id)
        .unwrap();
    let r = tool.diameter / 2.0;
    let region = pocket_region(
        &op.common
            .geometry_refs
            .iter()
            .map(|&i| project.profile(i).unwrap().clone())
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let material = offset(&region, -op.common.passes.stock_to_leave_wall, Join::Round);

    let samples = engagement(&g.toolpaths[0], r, &material, 1.0);
    let cutting: Vec<_> = samples.iter().filter(|s| !s.entry).collect();
    assert!(cutting.len() > 100, "{} samples", cutting.len());
    let limit = 1.1 * op.optimal_load;
    let worst = cutting
        .iter()
        .max_by(|a, b| a.load.total_cmp(&b.load))
        .unwrap();
    assert!(
        worst.load <= limit,
        "load {:.3} > {limit:.3} at {:?} z {}",
        worst.load,
        worst.at,
        worst.z
    );
    // No slotting: nothing outside entries comes near full width.
    assert!(worst.load < 0.5 * tool.diameter);
    // Both depths are cut.
    let mut zs: Vec<f64> = cutting.iter().map(|s| s.z).collect();
    zs.dedup();
    zs.sort_by(f64::total_cmp);
    zs.dedup();
    assert_eq!(zs, vec![-6.0, -3.0]);
    // Most of the path does real work (not air cutting).
    let busy = cutting
        .iter()
        .filter(|s| s.load > 0.5 * op.optimal_load)
        .count();
    assert!(
        busy * 2 > cutting.len(),
        "{busy} of {} samples cut",
        cutting.len()
    );
}
