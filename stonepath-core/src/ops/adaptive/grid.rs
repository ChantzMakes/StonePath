//! Raster of the material being cleared, an exact point-in-region index, and
//! Euclidean distance transforms, for the adaptive planner.

use crate::geom::{P2, Ring};

/// Ring edges bucketed by horizontal bands, for exact even-odd point tests
/// and scanline fills that only look at nearby edges.
pub(super) struct EdgeIndex {
    y0: f64,
    band: f64,
    bands: Vec<Vec<(P2, P2)>>,
}

impl EdgeIndex {
    pub fn new(rings: &[Ring], y0: f64, y1: f64, band: f64) -> Self {
        let n = (((y1 - y0) / band).ceil() as usize).max(1);
        let mut bands = vec![Vec::new(); n];
        for r in rings {
            for i in 0..r.len() {
                let (a, b) = (r[i], r[(i + 1) % r.len()]);
                if a.y == b.y {
                    continue;
                }
                let lo = ((a.y.min(b.y) - y0) / band).floor().max(0.0) as usize;
                let hi = (((a.y.max(b.y) - y0) / band).floor() as usize).min(n - 1);
                for bucket in bands.iter_mut().take(hi + 1).skip(lo) {
                    bucket.push((a, b));
                }
            }
        }
        Self { y0, band, bands }
    }

    fn bucket(&self, y: f64) -> Option<&[(P2, P2)]> {
        let i = ((y - self.y0) / self.band).floor();
        if i < 0.0 || i as usize >= self.bands.len() {
            return None;
        }
        Some(&self.bands[i as usize])
    }

    /// X coordinates where the horizontal line at `y` crosses the rings.
    pub fn crossings(&self, y: f64) -> Vec<f64> {
        let mut xs: Vec<f64> = self
            .bucket(y)
            .unwrap_or(&[])
            .iter()
            .filter(|(a, b)| (a.y > y) != (b.y > y))
            .map(|(a, b)| a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x))
            .collect();
        xs.sort_by(f64::total_cmp);
        xs
    }

    /// Even-odd containment (normalized rings do not overlap).
    pub fn contains(&self, p: P2) -> bool {
        let Some(edges) = self.bucket(p.y) else {
            return false;
        };
        let mut inside = false;
        for (a, b) in edges {
            if (a.y > p.y) != (b.y > p.y) && a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) > p.x {
                inside = !inside;
            }
        }
        inside
    }
}

pub(super) const NONE: u8 = 0;
pub(super) const UNCUT: u8 = 1;
pub(super) const CUT: u8 = 2;

/// Square cells of size `h`; a cell is material if its center is inside the
/// region, and cut once its center comes within the tool radius of the path.
pub(super) struct Grid {
    pub x0: f64,
    pub y0: f64,
    pub h: f64,
    pub nx: usize,
    pub ny: usize,
    pub c: Vec<u8>,
}

impl Grid {
    pub fn new(x0: f64, y0: f64, x1: f64, y1: f64, h: f64) -> Self {
        let nx = ((x1 - x0) / h).ceil() as usize + 1;
        let ny = ((y1 - y0) / h).ceil() as usize + 1;
        Self {
            x0,
            y0,
            h,
            nx,
            ny,
            c: vec![NONE; nx * ny],
        }
    }

    pub fn center(&self, i: usize, j: usize) -> P2 {
        P2::new(
            self.x0 + (i as f64 + 0.5) * self.h,
            self.y0 + (j as f64 + 0.5) * self.h,
        )
    }

    pub fn cell(&self, p: P2) -> Option<(usize, usize)> {
        let i = ((p.x - self.x0) / self.h).floor();
        let j = ((p.y - self.y0) / self.h).floor();
        if i < 0.0 || j < 0.0 || i as usize >= self.nx || j as usize >= self.ny {
            return None;
        }
        Some((i as usize, j as usize))
    }

    /// Set every cell whose center is inside `idx` to `v`.
    pub fn fill(&mut self, idx: &EdgeIndex, v: u8) {
        for j in 0..self.ny {
            let y = self.center(0, j).y;
            let xs = idx.crossings(y);
            for pair in xs.chunks_exact(2) {
                let a = ((pair[0] - self.x0) / self.h - 0.5).ceil().max(0.0) as usize;
                let b = ((pair[1] - self.x0) / self.h - 0.5).floor();
                if b < 0.0 {
                    continue;
                }
                let b = (b as usize).min(self.nx - 1);
                for i in a..=b {
                    self.c[j * self.nx + i] = v;
                }
            }
        }
    }

    /// Mark material within `r` of segment `a`–`b` cut; returns how many
    /// cells were uncut.
    pub fn cut_capsule(&mut self, a: P2, b: P2, r: f64) -> usize {
        let (lo, hi) = (
            P2::new(a.x.min(b.x) - r, a.y.min(b.y) - r),
            P2::new(a.x.max(b.x) + r, a.y.max(b.y) + r),
        );
        let i0 = ((lo.x - self.x0) / self.h).floor().max(0.0) as usize;
        let j0 = ((lo.y - self.y0) / self.h).floor().max(0.0) as usize;
        let i1 = (((hi.x - self.x0) / self.h).floor().max(0.0) as usize).min(self.nx - 1);
        let j1 = (((hi.y - self.y0) / self.h).floor().max(0.0) as usize).min(self.ny - 1);
        let ab = b - a;
        let len2 = ab.dot(ab);
        let r2 = r * r;
        let mut n = 0;
        for j in j0..=j1 {
            for i in i0..=i1 {
                let k = j * self.nx + i;
                if self.c[k] != UNCUT {
                    continue;
                }
                let q = self.center(i, j);
                let t = if len2 > 0.0 {
                    ((q - a).dot(ab) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let d = q - (a + ab * t);
                if d.dot(d) <= r2 {
                    self.c[k] = CUT;
                    n += 1;
                }
            }
        }
        n
    }

    /// Distance (mm) from every cell center to the nearest cell for which
    /// `site` holds (`f64::INFINITY` if there is none).
    pub fn distance_to(&self, site: impl Fn(usize) -> bool) -> Vec<f64> {
        let (nx, ny) = (self.nx, self.ny);
        const BIG: f64 = 1e20;
        let mut f: Vec<f64> = (0..nx * ny)
            .map(|k| if site(k) { 0.0 } else { BIG })
            .collect();
        let n = nx.max(ny);
        let mut buf = vec![0.0; n];
        let mut out = vec![0.0; n];
        let mut v = vec![0usize; n];
        let mut z = vec![0.0; n + 1];
        // Columns, then rows (Felzenszwalb & Huttenlocher squared EDT).
        for i in 0..nx {
            for j in 0..ny {
                buf[j] = f[j * nx + i];
            }
            edt_1d(&buf[..ny], &mut out[..ny], &mut v, &mut z);
            for j in 0..ny {
                f[j * nx + i] = out[j];
            }
        }
        for j in 0..ny {
            buf[..nx].copy_from_slice(&f[j * nx..(j + 1) * nx]);
            edt_1d(&buf[..nx], &mut out[..nx], &mut v, &mut z);
            f[j * nx..(j + 1) * nx].copy_from_slice(&out[..nx]);
        }
        f.iter()
            .map(|&d2| {
                if d2 >= BIG * 0.5 {
                    f64::INFINITY
                } else {
                    d2.sqrt() * self.h
                }
            })
            .collect()
    }
}

/// One-dimensional squared distance transform of sampled function `f`.
fn edt_1d(f: &[f64], d: &mut [f64], v: &mut [usize], z: &mut [f64]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    let mut k = 0;
    v[0] = 0;
    z[0] = f64::NEG_INFINITY;
    z[1] = f64::INFINITY;
    for q in 1..n {
        // z[0] is −∞, so this never pops past the first parabola.
        let s = loop {
            let p = v[k];
            let s =
                ((f[q] + (q * q) as f64) - (f[p] + (p * p) as f64)) / (2.0 * (q as f64 - p as f64));
            if s <= z[k] {
                k -= 1;
            } else {
                break s;
            }
        };
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f64::INFINITY;
    }
    k = 0;
    for (q, dq) in d.iter_mut().enumerate().take(n) {
        while z[k + 1] < q as f64 {
            k += 1;
        }
        let p = v[k];
        let dx = q as f64 - p as f64;
        *dq = dx * dx + f[p];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::rect;

    #[test]
    fn index_contains_and_fill_match_the_region() {
        let mut hole = rect(4.0, 4.0, 2.0, 2.0);
        hole.reverse();
        let rings = vec![rect(0.0, 0.0, 10.0, 10.0), hole];
        let idx = EdgeIndex::new(&rings, -1.0, 11.0, 0.7);
        assert!(idx.contains(P2::new(1.0, 1.0)));
        assert!(!idx.contains(P2::new(5.0, 5.0)));
        assert!(!idx.contains(P2::new(11.0, 5.0)));
        let mut g = Grid::new(-1.0, -1.0, 11.0, 11.0, 0.1);
        g.fill(&idx, UNCUT);
        let n = g.c.iter().filter(|&&c| c == UNCUT).count();
        assert_eq!(n, 10000 - 400);
        // Cutting a disk counts and marks its cells.
        let cut = g.cut_capsule(P2::new(2.0, 2.0), P2::new(2.0, 2.0), 1.0);
        assert!(
            (cut as f64 * 0.01 - std::f64::consts::PI).abs() < 0.05,
            "{cut}"
        );
        let (i, j) = g.cell(P2::new(2.0, 2.0)).unwrap();
        assert_eq!(g.c[j * g.nx + i], CUT);
    }

    #[test]
    fn distance_transform_is_euclidean() {
        let g = Grid::new(0.0, 0.0, 9.95, 9.95, 0.5);
        let site = g.cell(P2::new(2.2, 3.1)).unwrap();
        let d = g.distance_to(|k| k == site.1 * g.nx + site.0);
        let c0 = g.center(site.0, site.1);
        for j in 0..g.ny {
            for i in 0..g.nx {
                let e = g.center(i, j).dist(c0);
                assert!((d[j * g.nx + i] - e).abs() < 1e-9, "{i},{j}");
            }
        }
        assert!(g.distance_to(|_| false).iter().all(|d| d.is_infinite()));
    }
}
