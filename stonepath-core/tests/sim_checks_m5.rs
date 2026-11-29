//! Height-map checks on the M5 fixtures (one per operation): each feature
//! has the expected depth / profile, and nothing else is cut.

use stonepath_core::geom::{P2, tol};
use stonepath_core::sim::{HeightMap, simulate};
use stonepath_core::{generate, project_from_json};

const CELL: f64 = 0.2;
const T: f64 = tol::SIM_CHECK_TOL;

/// Simulates the fixture; `ops` picks which toolpaths (all if `None`).
fn sim(name: &str, ops: Option<std::ops::Range<usize>>) -> HeightMap {
    let path = format!(
        "{}/tests/fixtures/{name}.stonepath.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let project = project_from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
    let g = generate(&project, 0).unwrap();
    assert!(g.issues.is_empty(), "{name}: {:#?}", g.issues);
    let tps = match ops {
        Some(r) => &g.toolpaths[r],
        None => &g.toolpaths[..],
    };
    simulate(&project.setups[0], &project.tools, tps, CELL).unwrap()
}

fn seg_dist(q: P2, a: P2, b: P2) -> f64 {
    let ab = b - a;
    let t = ((q - a).dot(ab) / ab.dot(ab)).clamp(0.0, 1.0);
    q.dist(a + ab * t)
}

fn poly_dist(q: P2, pts: &[(f64, f64)]) -> f64 {
    pts.windows(2)
        .map(|w| seg_dist(q, P2::new(w[0].0, w[0].1), P2::new(w[1].0, w[1].1)))
        .fold(f64::INFINITY, f64::min)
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

/// Checks a feature whose depth depends only on a distance `d(q)`:
/// `expect(d)` is `Some(z)` where the height is known, `None` in boundary
/// bands that are skipped. Returns how many cells were checked.
fn check(
    hm: &HeightMap,
    what: &str,
    d: impl Fn(P2) -> f64,
    expect: impl Fn(f64) -> Option<f64>,
) -> usize {
    let mut n = 0;
    for (q, z) in hm.cells() {
        if let Some(e) = expect(d(q)) {
            assert!((z - e).abs() <= T, "{what} at {q:?}: {z} vs {e}");
            n += 1;
        }
    }
    assert!(n > 100, "{what}: only {n} cells checked");
    n
}

/// Flat tool of radius `r` cutting to `depth` within distance `r` of a line.
fn flat_band(r: f64, depth: f64) -> impl Fn(f64) -> Option<f64> {
    move |d| {
        if d < r - T {
            Some(depth)
        } else if d > r + T {
            Some(0.0)
        } else {
            None
        }
    }
}

#[test]
fn m5_bore_clears_the_hole_to_depth() {
    let hm = sim("m5_bore", None);
    let c = P2::new(15.0, 35.0);
    // Ø12 through the 6 mm tool's helix + finishing ring; flat floor at -5.
    check(&hm, "bore", |q| q.dist(c), flat_band(6.0, -5.0));
}

#[test]
fn m5_slot_is_tool_width_along_its_center_line() {
    let hm = sim("m5_slot", None);
    let (a, b) = (P2::new(35.0, 10.0), P2::new(65.0, 10.0));
    check(&hm, "slot", |q| seg_dist(q, a, b), flat_band(3.0, -3.0));
}

#[test]
fn m5_trace_follows_the_open_path() {
    let hm = sim("m5_trace", None);
    let line = [(35.0, 25.0), (45.0, 35.0), (55.0, 25.0), (65.0, 35.0)];
    check(&hm, "trace", |q| poly_dist(q, &line), flat_band(1.5, -1.0));
}

#[test]
fn m5_engrave_cuts_a_v_groove_of_the_set_width() {
    let hm = sim("m5_engrave", None);
    let line = [(35.0, 50.0), (45.0, 58.0), (55.0, 50.0), (65.0, 58.0)];
    // 90° V-bit, Ø0.2 tip, 1 mm wide → 0.4 deep; walls at 45°.
    let (tip, depth) = (0.1, 0.4);
    let n = check(
        &hm,
        "engrave",
        |q| poly_dist(q, &line),
        |d| Some((-depth + (d - tip).max(0.0)).min(0.0)),
    );
    // The groove is sampled, not just the untouched top.
    let groove = hm
        .cells()
        .filter(|&(q, _)| poly_dist(q, &line) < 0.5 - T)
        .count();
    assert!(groove > 100 && groove < n, "{groove} / {n}");
}

#[test]
fn m5_chamfer_breaks_the_outline_and_bore_edges() {
    let hm = sim("m5_chamfer", None);
    // 1 mm × 45° chamfer: at material depth u from the edge, z = u − 1.
    let chamfer = |u: f64| (u - 1.0).min(0.0);
    let hole = P2::new(15.0, 35.0);
    let mut n = 0;
    for (q, z) in hm.cells() {
        let u_outline = -rect_sd(q, 0.0, 0.0, 120.0, 70.0);
        let u_hole = q.dist(hole) - 6.0;
        if u_outline < T || u_hole < T {
            // Outside the part / inside the bore: not checked here.
            continue;
        }
        let e = chamfer(u_outline.min(u_hole));
        assert!((z - e).abs() <= T, "chamfer at {q:?}: {z} vs {e}");
        n += 1;
    }
    assert!(n > 1000, "{n}");
    // The bore underneath is still cut to depth.
    check(
        &hm,
        "bore",
        |q| q.dist(hole),
        |d| (d < 6.0 - T).then_some(-5.0),
    );
}

/// Pocket 80..110 × 15..55, 3 deep.
const POCKET: (f64, f64, f64, f64) = (80.0, 15.0, 110.0, 55.0);

#[test]
fn m5_rest_pocket_has_small_corner_radii() {
    let hm = sim("m5_rest", None);
    let (x0, y0, x1, y1) = POCKET;
    // After the 3 mm rest pass, everything within reach of the 3 mm tool's
    // centers (the pocket inset by 1.5) is at depth.
    let r = 1.5;
    check(
        &hm,
        "rest pocket",
        |q| rect_sd(q, x0 + r, y0 + r, x1 - r, y1 - r),
        |d| {
            if d < r - T {
                Some(-3.0)
            } else if d > r + T && d < 5.0 {
                Some(0.0)
            } else {
                None
            }
        },
    );
}

#[test]
fn m5_rest_pass_only_cuts_the_corners() {
    // The rest op alone, on fresh stock: it only touches the corners the
    // 6 mm tool (r 3) could not reach.
    let hm = sim("m5_rest", Some(1..2));
    let (x0, y0, x1, y1) = POCKET;
    let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    let mut cut = 0;
    for (q, z) in hm.cells() {
        if z < -T {
            let near = corners
                .iter()
                .any(|&(x, y)| (q.x - x).abs() < 6.0 && (q.y - y).abs() < 6.0);
            assert!(near, "rest pass cut {q:?} ({z}) away from the corners");
            cut += 1;
        }
    }
    assert!(cut > 20, "{cut}");
}
