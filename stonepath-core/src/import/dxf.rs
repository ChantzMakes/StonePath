//! Minimal ASCII DXF reader: LINE, ARC, CIRCLE, ELLIPSE, LWPOLYLINE,
//! POLYLINE/VERTEX, SPLINE. Everything is projected onto XY (Z ignored).
//! Unsupported entities are counted and reported as warnings.

use super::{ImportError, Piece, RawShape};
use crate::geom::{P2, flatten_arc};
use std::collections::BTreeMap;
use std::f64::consts::TAU;

#[derive(Debug, Clone)]
struct Pair {
    code: i32,
    value: String,
}

struct Entity {
    kind: String,
    pairs: Vec<Pair>,
}

impl Entity {
    fn f(&self, code: i32) -> Option<f64> {
        self.pairs
            .iter()
            .find(|p| p.code == code)
            .and_then(|p| p.value.trim().parse().ok())
    }
    fn fd(&self, code: i32, default: f64) -> f64 {
        self.f(code).unwrap_or(default)
    }
    fn i(&self, code: i32) -> i64 {
        self.pairs
            .iter()
            .find(|p| p.code == code)
            .and_then(|p| p.value.trim().parse().ok())
            .unwrap_or(0)
    }
    fn all_f(&self, code: i32) -> Vec<f64> {
        self.pairs
            .iter()
            .filter(|p| p.code == code)
            .filter_map(|p| p.value.trim().parse().ok())
            .collect()
    }
    fn layer(&self) -> String {
        self.pairs
            .iter()
            .find(|p| p.code == 8)
            .map(|p| p.value.trim().to_string())
            .unwrap_or_default()
    }
    /// Entity uses an OCS with extrusion (0,0,-1): mirror X.
    fn mirrored(&self) -> bool {
        self.fd(230, 1.0) < 0.0
    }
    /// Point list from repeated (xc, yc) codes, in file order.
    fn points(&self, xc: i32, yc: i32) -> Vec<P2> {
        let mut pts: Vec<P2> = Vec::new();
        for p in &self.pairs {
            let v: f64 = p.value.trim().parse().unwrap_or(0.0);
            if p.code == xc {
                pts.push(P2::new(v, 0.0));
            } else if p.code == yc
                && let Some(last) = pts.last_mut()
            {
                last.y = v;
            }
        }
        pts
    }
}

/// Output of the raw DXF pass, before chaining / unit scaling.
pub(super) struct RawDxf {
    pub insunits: Option<i64>,
    pub pieces: Vec<Piece>,
    pub warnings: Vec<String>,
}

fn parse_pairs(text: &str) -> Result<Vec<Pair>, ImportError> {
    let mut out = Vec::new();
    let mut lines = text.lines().enumerate();
    while let Some((ln, code_line)) = lines.next() {
        let code_line = code_line.trim();
        if code_line.is_empty() {
            continue;
        }
        let code: i32 = code_line.parse().map_err(|_| ImportError::Parse {
            line: ln + 1,
            msg: format!("expected group code, found {code_line:?}"),
        })?;
        let (_, value) = lines.next().ok_or(ImportError::Parse {
            line: ln + 2,
            msg: "file ends after a group code".into(),
        })?;
        out.push(Pair {
            code,
            value: value.trim_end_matches('\r').to_string(),
        });
    }
    Ok(out)
}

pub(super) fn read(bytes: &[u8], chord_tol: f64) -> Result<RawDxf, ImportError> {
    if bytes.starts_with(b"AutoCAD Binary DXF") {
        return Err(ImportError::Unsupported(
            "binary DXF; save as ASCII DXF".into(),
        ));
    }
    let text = String::from_utf8_lossy(bytes);
    let pairs = parse_pairs(&text)?;

    // Split into sections → entities.
    let mut insunits = None;
    let mut entities: Vec<Entity> = Vec::new();
    let mut section: Option<String> = None;
    let mut i = 0;
    while i < pairs.len() {
        let p = &pairs[i];
        if p.code == 0 && p.value.trim() == "SECTION" {
            section = pairs.get(i + 1).map(|n| n.value.trim().to_string());
            i += 2;
            continue;
        }
        if p.code == 0 && p.value.trim() == "ENDSEC" {
            section = None;
            i += 1;
            continue;
        }
        match section.as_deref() {
            Some("HEADER") if p.code == 9 && p.value.trim() == "$INSUNITS" => {
                insunits = pairs.get(i + 1).and_then(|v| v.value.trim().parse().ok());
                i += 2;
                continue;
            }
            Some("ENTITIES") if p.code == 0 => {
                let mut e = Entity {
                    kind: p.value.trim().to_string(),
                    pairs: Vec::new(),
                };
                i += 1;
                while i < pairs.len() && pairs[i].code != 0 {
                    e.pairs.push(pairs[i].clone());
                    i += 1;
                }
                entities.push(e);
                continue;
            }
            _ => {}
        }
        i += 1;
    }

    let mut pieces = Vec::new();
    let mut warnings = Vec::new();
    let mut ignored: BTreeMap<String, usize> = BTreeMap::new();
    let mut k = 0;
    while k < entities.len() {
        let e = &entities[k];
        k += 1;
        let layer = e.layer();
        let shape = match e.kind.as_str() {
            "LINE" => {
                let a = P2::new(e.fd(10, 0.0), e.fd(20, 0.0));
                let b = P2::new(e.fd(11, 0.0), e.fd(21, 0.0));
                Some(RawShape::Chain(vec![a, b], false))
            }
            "ARC" => {
                let c = P2::new(e.fd(10, 0.0), e.fd(20, 0.0));
                let r = e.fd(40, 0.0);
                let a0 = e.fd(50, 0.0).to_radians();
                let mut a1 = e.fd(51, 360.0).to_radians();
                while a1 <= a0 {
                    a1 += TAU;
                }
                let from = c + P2::from_angle(a0) * r;
                let to = c + P2::from_angle(a1) * r;
                let mut pts = vec![from];
                if (a1 - a0 - TAU).abs() < 1e-12 {
                    // Full-circle arc: go via the opposite point.
                    let mid = c + P2::from_angle(a0 + TAU / 2.0) * r;
                    flatten_arc(from, mid, c, false, chord_tol, &mut pts);
                    flatten_arc(mid, from, c, false, chord_tol, &mut pts);
                } else {
                    flatten_arc(from, to, c, false, chord_tol, &mut pts);
                }
                Some(RawShape::Chain(mirror(pts, e.mirrored()), false))
            }
            "CIRCLE" => {
                let mut c = P2::new(e.fd(10, 0.0), e.fd(20, 0.0));
                if e.mirrored() {
                    c.x = -c.x;
                }
                Some(RawShape::Circle(c, e.fd(40, 0.0)))
            }
            "ELLIPSE" => Some(ellipse(e, chord_tol)),
            "LWPOLYLINE" => {
                let verts = lw_vertices(e);
                let closed = e.i(70) & 1 == 1;
                Some(bulge_chain(&verts, closed, chord_tol, e.mirrored()))
            }
            "POLYLINE" => {
                let flags = e.i(70);
                let mut verts = Vec::new();
                while k < entities.len() && entities[k].kind == "VERTEX" {
                    let v = &entities[k];
                    let vf = v.i(70);
                    // Skip spline-frame control points and mesh/polyface vertices.
                    if vf & (16 | 64 | 128) == 0 {
                        verts.push((P2::new(v.fd(10, 0.0), v.fd(20, 0.0)), v.fd(42, 0.0)));
                    }
                    k += 1;
                }
                if k < entities.len() && entities[k].kind == "SEQEND" {
                    k += 1;
                }
                if flags & (16 | 64) != 0 {
                    warnings.push(format!(
                        "skipped a polygon-mesh POLYLINE on layer {layer:?}"
                    ));
                    None
                } else {
                    Some(bulge_chain(&verts, flags & 1 == 1, chord_tol, e.mirrored()))
                }
            }
            "SPLINE" => match spline(e, chord_tol) {
                Ok(s) => Some(s),
                Err(msg) => {
                    warnings.push(format!("skipped SPLINE on layer {layer:?}: {msg}"));
                    None
                }
            },
            other => {
                *ignored.entry(other.to_string()).or_default() += 1;
                None
            }
        };
        if let Some(shape) = shape {
            pieces.push(Piece { layer, shape });
        }
    }
    for (kind, n) in ignored {
        warnings.push(format!(
            "ignored {n} unsupported {kind} entit{}",
            if n == 1 { "y" } else { "ies" }
        ));
    }
    Ok(RawDxf {
        insunits,
        pieces,
        warnings,
    })
}

fn mirror(mut pts: Vec<P2>, m: bool) -> Vec<P2> {
    if m {
        for p in &mut pts {
            p.x = -p.x;
        }
    }
    pts
}

fn lw_vertices(e: &Entity) -> Vec<(P2, f64)> {
    let mut v: Vec<(P2, f64)> = Vec::new();
    for p in &e.pairs {
        let x: f64 = p.value.trim().parse().unwrap_or(0.0);
        match p.code {
            10 => v.push((P2::new(x, 0.0), 0.0)),
            20 => {
                if let Some(l) = v.last_mut() {
                    l.0.y = x;
                }
            }
            42 => {
                if let Some(l) = v.last_mut() {
                    l.1 = x;
                }
            }
            _ => {}
        }
    }
    v
}

/// Polyline with bulges (bulge = tan(θ/4), positive = CCW) → flattened chain.
fn bulge_chain(verts: &[(P2, f64)], closed: bool, chord_tol: f64, mirrored: bool) -> RawShape {
    let mut pts = Vec::new();
    let n = verts.len();
    if n > 0 {
        pts.push(verts[0].0);
    }
    let seg_count = if closed { n } else { n.saturating_sub(1) };
    for i in 0..seg_count {
        let (a, bulge) = verts[i];
        let b = verts[(i + 1) % n].0;
        if bulge.abs() < 1e-12 || a.dist(b) < 1e-12 {
            pts.push(b);
        } else {
            let chord = b - a;
            let mid = (a + b) * 0.5;
            let offset = chord.len() * 0.5 * (1.0 - bulge * bulge) / (2.0 * bulge);
            let center = mid + chord.normalized().perp() * offset;
            flatten_arc(a, b, center, bulge < 0.0, chord_tol, &mut pts);
        }
    }
    if closed && pts.len() > 1 {
        pts.pop(); // closing point is implicit
    }
    RawShape::Chain(mirror(pts, mirrored), closed)
}

fn ellipse(e: &Entity, chord_tol: f64) -> RawShape {
    let c = P2::new(e.fd(10, 0.0), e.fd(20, 0.0));
    let major = P2::new(e.fd(11, 1.0), e.fd(21, 0.0));
    let ratio = e.fd(40, 1.0);
    let t0 = e.fd(41, 0.0);
    let mut t1 = e.fd(42, TAU);
    while t1 <= t0 {
        t1 += TAU;
    }
    let minor = if e.fd(230, 1.0) < 0.0 {
        -major.perp() * ratio
    } else {
        major.perp() * ratio
    };
    let a = major.len();
    let b = a * ratio;
    // Worst case: smallest radius of curvature b²/a, where the tangent also
    // turns fastest (a/b radians per unit of parameter).
    let rc = if a > 0.0 { (b * b / a).max(1e-6) } else { 1e-6 };
    let sweep = t1 - t0;
    let turn = if b > 0.0 { a / b } else { 1.0 };
    let n = crate::geom::arc_chord_count(rc, sweep * turn, chord_tol).max(8);
    let full = (sweep - TAU).abs() < 1e-9;
    let count = if full { n } else { n + 1 };
    let pts = (0..count)
        .map(|i| {
            let t = t0 + sweep * (i as f64) / (n as f64);
            c + major * t.cos() + minor * t.sin()
        })
        .collect();
    RawShape::Chain(pts, full)
}

fn spline(e: &Entity, chord_tol: f64) -> Result<RawShape, String> {
    let degree = e.i(71) as usize;
    let knots = e.all_f(40);
    let mut weights = e.all_f(41);
    let ctrl = e.points(10, 20);
    let closed = e.i(70) & 1 == 1;
    let n = ctrl.len();
    if n >= 2 && degree >= 1 && knots.len() == n + degree + 1 {
        if weights.len() != n {
            weights = vec![1.0; n];
        }
        let nurbs = Nurbs {
            p: degree,
            knots: &knots,
            w: &weights,
            ctrl: &ctrl,
        };
        let (u0, u1) = (knots[degree], knots[n]);
        if u1 <= u0 {
            return Err("degenerate knot vector".into());
        }
        // Start uniform (catches inflections), then subdivide to tolerance.
        let base = (n * 4).max(8);
        let mut pts = vec![nurbs.eval(u0)];
        for i in 0..base {
            let a = u0 + (u1 - u0) * (i as f64) / (base as f64);
            let b = u0 + (u1 - u0) * ((i + 1) as f64) / (base as f64);
            nurbs.subdivide(a, b, chord_tol, 0, &mut pts);
        }
        let is_closed = closed || pts[0].dist(*pts.last().unwrap()) < 1e-9;
        if is_closed && pts.len() > 1 {
            pts.pop();
        }
        return Ok(RawShape::Chain(pts, is_closed));
    }
    let fit = e.points(11, 21);
    if fit.len() >= 2 {
        // No usable control net: fall back to straight segments through fit points.
        return Ok(RawShape::Chain(fit, closed));
    }
    Err(format!(
        "{n} control points, {} knots, degree {degree}",
        knots.len()
    ))
}

struct Nurbs<'a> {
    p: usize,
    knots: &'a [f64],
    w: &'a [f64],
    ctrl: &'a [P2],
}

impl Nurbs<'_> {
    /// de Boor evaluation in homogeneous coordinates.
    fn eval(&self, u: f64) -> P2 {
        let n = self.ctrl.len();
        let p = self.p;
        let mut k = p;
        while k < n - 1 && u >= self.knots[k + 1] {
            k += 1;
        }
        let mut d: Vec<(f64, f64, f64)> = (0..=p)
            .map(|j| {
                let i = j + k - p;
                let w = self.w[i];
                (self.ctrl[i].x * w, self.ctrl[i].y * w, w)
            })
            .collect();
        for r in 1..=p {
            for j in (r..=p).rev() {
                let i = j + k - p;
                let den = self.knots[i + p + 1 - r] - self.knots[i];
                let a = if den.abs() < 1e-300 {
                    0.0
                } else {
                    (u - self.knots[i]) / den
                };
                d[j] = (
                    (1.0 - a) * d[j - 1].0 + a * d[j].0,
                    (1.0 - a) * d[j - 1].1 + a * d[j].1,
                    (1.0 - a) * d[j - 1].2 + a * d[j].2,
                );
            }
        }
        let (x, y, w) = d[p];
        P2::new(x / w, y / w)
    }

    fn subdivide(&self, a: f64, b: f64, tol: f64, depth: u32, out: &mut Vec<P2>) {
        let pa = self.eval(a);
        let pb = self.eval(b);
        let m = 0.5 * (a + b);
        let pm = self.eval(m);
        let chord = pb - pa;
        let dev = if chord.len() < 1e-12 {
            pm.dist(pa)
        } else {
            (pm - pa).cross(chord).abs() / chord.len()
        };
        if dev > tol && depth < 16 {
            self.subdivide(a, m, tol, depth + 1, out);
            self.subdivide(m, b, tol, depth + 1, out);
        } else {
            out.push(pb);
        }
    }
}
