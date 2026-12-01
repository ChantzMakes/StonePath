//! Face: clear the stock top down to the bottom height.
//!
//! The tool center covers the stock outline grown by `overhang` on every
//! side (with overhang ≥ tool radius the tool leaves the stock at the ends
//! of each pass). Raster runs zigzag lines at `angle`; Spiral runs
//! rectangular rings outside-in and finishes along the center line.

use super::{OpCtx, OpError, resolve_heights, z_levels};
use crate::geom::{Join, P2, Path2, Ring, Seg2, offset, rect, tol};
use crate::link::{Entry, Linker};
use crate::model::{CutDirection, FaceOp, FacePattern, Ramp};
use crate::toolpath::Toolpath;

const EPS: f64 = tol::POINT_EQ_TOL;

pub fn face(ctx: &OpCtx, op: &FaceOp, warnings: &mut Vec<String>) -> Result<Toolpath, OpError> {
    let c = &op.common;
    let tool = ctx
        .project
        .tool(c.tool_id)
        .ok_or(OpError::UnknownTool(c.tool_id))?;
    let p = &c.passes;
    if !(p.stepover > 0.0 && p.stepover <= tool.diameter) {
        return Err(OpError::Invalid(format!(
            "stepover must be > 0 and at most the tool diameter ({:.3})",
            tool.diameter
        )));
    }
    if op.overhang.is_nan() || op.overhang < 0.0 {
        return Err(OpError::Invalid("overhang must be ≥ 0".into()));
    }
    if !c.geometry_refs.is_empty() || !c.model_refs.is_empty() {
        warnings.push("Face follows the stock outline; the selected geometry is ignored".into());
    }
    if !matches!(c.linking.ramp, Ramp::Plunge) {
        warnings.push("ramp entry is used by 2D Pocket only; facing plunges".into());
    }
    let h = resolve_heights(&c.heights, ctx, c)?;
    let floor = h.bottom + p.stock_to_leave_floor;
    if floor >= h.top {
        return Err(OpError::Invalid("floor stock leaves nothing to cut".into()));
    }
    let zs = z_levels(h.top, floor, p.max_stepdown, p.max_stepdown > 0.0)?;

    let s = &ctx.setup.stock;
    let o = op.overhang;
    let area = rect(
        s.min_corner.x - o,
        s.min_corner.y - o,
        s.size.x + 2.0 * o,
        s.size.y + 2.0 * o,
    );
    let path = match op.pattern {
        FacePattern::Raster => raster(&area, op.angle, p.stepover),
        FacePattern::Spiral => spiral(&area, p.stepover, p.direction == CutDirection::Climb),
    };

    let mut linker = Linker::new(h, &tool.feeds, &c.linking, tool.radius());
    let mut z_cleared = h.top;
    for &z in &zs {
        linker.enter(path.start, z, z_cleared, &Entry::Plunge);
        linker.feed_path(&path, z);
        z_cleared = z;
    }
    Ok(Toolpath {
        tool_id: tool.id,
        rpm: tool.feeds.rpm,
        op_id: c.id,
        op_name: c.name.clone(),
        heights: h,
        moves: linker.finish(),
    })
}

/// Zigzag lines across convex `area` at `angle` degrees, evenly spaced at
/// most `stepover` apart, first and last lines on the area's edges.
fn raster(area: &Ring, angle: f64, stepover: f64) -> Path2 {
    let u = P2::from_angle(angle.to_radians());
    let v = u.perp();
    let uv: Vec<(f64, f64)> = area.iter().map(|p| (p.dot(u), p.dot(v))).collect();
    let vmin = uv.iter().map(|q| q.1).fold(f64::INFINITY, f64::min);
    let vmax = uv.iter().map(|q| q.1).fold(f64::NEG_INFINITY, f64::max);
    let n = (((vmax - vmin) / stepover) - 1e-9).ceil().max(1.0) as usize;
    let mut pts = Vec::new();
    for i in 0..=n {
        let vi = vmin + (vmax - vmin) * i as f64 / n as f64;
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for k in 0..uv.len() {
            let (a, b) = (uv[k], uv[(k + 1) % uv.len()]);
            let (v0, v1) = (a.1.min(b.1), a.1.max(b.1));
            if vi < v0 - EPS || vi > v1 + EPS {
                continue;
            }
            if (b.1 - a.1).abs() <= EPS {
                lo = lo.min(a.0.min(b.0));
                hi = hi.max(a.0.max(b.0));
            } else {
                let t = ((vi - a.1) / (b.1 - a.1)).clamp(0.0, 1.0);
                let uu = a.0 + (b.0 - a.0) * t;
                lo = lo.min(uu);
                hi = hi.max(uu);
            }
        }
        if hi - lo <= EPS {
            continue;
        }
        let (s, e) = if pts.len() % 4 == 0 {
            (lo, hi)
        } else {
            (hi, lo)
        };
        pts.push(u * s + v * vi);
        pts.push(u * e + v * vi);
    }
    Path2::from_polyline(&pts)
}

/// Rectangular rings from `area` inward every `stepover`, then the center
/// line. Climb runs the rings clockwise (material inside, on the right).
fn spiral(area: &Ring, stepover: f64, climb: bool) -> Path2 {
    let mut segs = Vec::new();
    let mut start: Option<P2> = None;
    let mut cur = area[0];
    for k in 0.. {
        let rings = offset(
            std::slice::from_ref(area),
            -(k as f64) * stepover,
            Join::Miter,
        );
        let Some(ring) = rings.into_iter().next() else {
            break;
        };
        let mut ring = ring;
        if climb {
            ring.reverse();
        }
        let i = (0..ring.len())
            .min_by(|&a, &b| ring[a].dist(cur).total_cmp(&ring[b].dist(cur)))
            .unwrap();
        let n = ring.len();
        if start.is_none() {
            start = Some(ring[i]);
        } else {
            segs.push(Seg2::Line { to: ring[i] });
        }
        for j in 1..=n {
            segs.push(Seg2::Line {
                to: ring[(i + j) % n],
            });
        }
        cur = ring[i];
    }
    // Center line: what is left once the rings meet.
    let (x0, y0) = (area[0].x, area[0].y);
    let (w, h) = (area[2].x - x0, area[2].y - y0);
    let (a, b) = if w >= h {
        let y = y0 + h * 0.5;
        (P2::new(x0 + h * 0.5, y), P2::new(x0 + w - h * 0.5, y))
    } else {
        let x = x0 + w * 0.5;
        (P2::new(x, y0 + w * 0.5), P2::new(x, y0 + h - w * 0.5))
    };
    let (a, b) = if cur.dist(a) <= cur.dist(b) {
        (a, b)
    } else {
        (b, a)
    };
    segs.push(Seg2::Line { to: a });
    if a.dist(b) > EPS {
        segs.push(Seg2::Line { to: b });
    }
    Path2 {
        start: start.unwrap_or(area[0]),
        segs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;
    use crate::ops::OpCtx;
    use crate::testutil::*;
    use crate::toolpath::MoveKind;

    fn face_op(pattern: FacePattern, angle: f64) -> FaceOp {
        let mut common = common(vec![], 0.0);
        common.name = "face".into();
        common.heights.top = HeightRef::new(HeightFrom::StockTop, 0.0);
        common.heights.bottom = HeightRef::new(HeightFrom::StockTop, -1.0);
        common.passes.stepover = 4.0;
        common.passes.max_stepdown = 0.5;
        FaceOp {
            common,
            pattern,
            overhang: 3.0,
            angle,
        }
    }

    fn run(op: &FaceOp) -> Toolpath {
        let p = plate_project(vec![]);
        let ctx = OpCtx {
            project: &p,
            setup: &p.setups[0],
        };
        face(&ctx, op, &mut vec![]).unwrap()
    }

    #[test]
    fn raster_covers_stock_plus_overhang() {
        let tp = run(&face_op(FacePattern::Raster, 0.0));
        let feeds: Vec<_> = tp
            .moves
            .iter()
            .filter(|m| m.kind == MoveKind::Feed)
            .map(|m| m.seg.end())
            .collect();
        let zs: Vec<f64> = {
            let mut z: Vec<f64> = feeds.iter().map(|p| p.z).collect();
            z.dedup();
            z
        };
        assert_eq!(zs, vec![-0.5, -1.0]);
        // Stock 60×40 at (-5,-5) grown by 3: X −8..58, Y −8..38; 46/4 → 12
        // gaps of 3.833.
        let xs: Vec<f64> = feeds.iter().map(|p| p.x).collect();
        assert!(
            xs.iter()
                .all(|&x| (x + 8.0).abs() < 1e-9 || (x - 58.0).abs() < 1e-9)
        );
        let mut ys: Vec<i64> = feeds
            .iter()
            .filter(|p| p.z == -0.5)
            .map(|p| (p.y * 1000.0).round() as i64)
            .collect();
        ys.dedup();
        assert_eq!(ys.len(), 13);
        assert_eq!(ys[0], -8000);
        assert_eq!(*ys.last().unwrap(), 38000);
    }

    #[test]
    fn angled_raster_stays_inside_the_area() {
        let tp = run(&face_op(FacePattern::Raster, 30.0));
        for m in tp.moves.iter().filter(|m| m.kind == MoveKind::Feed) {
            let p = m.seg.end();
            assert!(p.x > -8.0 - 1e-6 && p.x < 58.0 + 1e-6, "{p:?}");
            assert!(p.y > -8.0 - 1e-6 && p.y < 38.0 + 1e-6, "{p:?}");
        }
    }

    #[test]
    fn spiral_ends_on_the_center_line() {
        let tp = run(&face_op(FacePattern::Spiral, 0.0));
        let last_feed = tp
            .moves
            .iter()
            .rev()
            .find(|m| m.kind == MoveKind::Feed)
            .unwrap()
            .seg
            .end();
        assert!((last_feed.y - 15.0).abs() < 1e-9, "{last_feed:?}");
        let p = plate_project(vec![Operation::Face(face_op(FacePattern::Spiral, 0.0))]);
        let g = crate::generate(&p, 0).unwrap();
        assert!(g.issues.is_empty(), "{:?}", g.issues);
    }
}
