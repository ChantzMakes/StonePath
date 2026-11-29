//! 2D geometry primitives and Clipper2-backed offsetting / booleans.
//!
//! Conventions:
//! - Units are millimetres, Y up.
//! - A [`Ring`] is a closed polygon; the closing edge is implicit
//!   (last point is *not* repeated).
//! - Normalized orientation: outer boundaries CCW (positive area), holes CW.

mod clip;
mod fit;
mod path;
mod region;
pub mod tol;

pub use clip::{BoolOp, Join, boolean, offset, sweep};
pub use fit::{fit_polyline, fit_ring};
pub use path::*;
pub use region::*;

use serde::{Deserialize, Serialize};

/// 2D point / vector in mm.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct P2 {
    pub x: f64,
    pub y: f64,
}

impl P2 {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn dist(self, o: P2) -> f64 {
        (self.x - o.x).hypot(self.y - o.y)
    }

    pub fn len(self) -> f64 {
        self.x.hypot(self.y)
    }

    /// Unit vector; returns zero for a zero vector.
    pub fn normalized(self) -> P2 {
        let l = self.len();
        if l == 0.0 { self } else { self * (1.0 / l) }
    }

    /// Rotated +90 degrees (to the left).
    pub fn perp(self) -> P2 {
        P2::new(-self.y, self.x)
    }

    pub fn dot(self, o: P2) -> f64 {
        self.x * o.x + self.y * o.y
    }

    /// z of the 3D cross product; > 0 when `o` is left of `self`.
    pub fn cross(self, o: P2) -> f64 {
        self.x * o.y - self.y * o.x
    }

    pub fn angle(self) -> f64 {
        self.y.atan2(self.x)
    }

    pub fn from_angle(a: f64) -> P2 {
        P2::new(a.cos(), a.sin())
    }

    pub fn with_z(self, z: f64) -> P3 {
        P3::new(self.x, self.y, z)
    }
}

impl std::ops::Add for P2 {
    type Output = P2;
    fn add(self, o: P2) -> P2 {
        P2::new(self.x + o.x, self.y + o.y)
    }
}

impl std::ops::Sub for P2 {
    type Output = P2;
    fn sub(self, o: P2) -> P2 {
        P2::new(self.x - o.x, self.y - o.y)
    }
}

impl std::ops::Mul<f64> for P2 {
    type Output = P2;
    fn mul(self, k: f64) -> P2 {
        P2::new(self.x * k, self.y * k)
    }
}

impl std::ops::Neg for P2 {
    type Output = P2;
    fn neg(self) -> P2 {
        P2::new(-self.x, -self.y)
    }
}

/// 3D point in mm.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct P3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl P3 {
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    pub fn xy(self) -> P2 {
        P2::new(self.x, self.y)
    }

    pub fn dist3(self, o: P3) -> f64 {
        ((self.x - o.x).powi(2) + (self.y - o.y).powi(2) + (self.z - o.z).powi(2)).sqrt()
    }
}

/// Closed polygon; closing edge implicit.
pub type Ring = Vec<P2>;

/// Signed area (shoelace). Positive = CCW.
pub fn signed_area(ring: &[P2]) -> f64 {
    let n = ring.len();
    if n < 3 {
        return 0.0;
    }
    let mut a = 0.0;
    for i in 0..n {
        let p = ring[i];
        let q = ring[(i + 1) % n];
        a += p.x * q.y - q.x * p.y;
    }
    a * 0.5
}

/// Even-odd point-in-polygon test (points exactly on an edge may go either way).
pub fn point_in_ring(p: P2, ring: &[P2]) -> bool {
    let n = ring.len();
    let mut inside = false;
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (ring[i], ring[j]);
        if (a.y > p.y) != (b.y > p.y) {
            let x = a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y);
            if p.x < x {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// Total signed area of a ring set (holes subtract).
pub fn region_area(rings: &[Ring]) -> f64 {
    rings.iter().map(|r| signed_area(r)).sum()
}

/// Axis-aligned bounding box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BBox {
    pub min: P2,
    pub max: P2,
}

impl BBox {
    pub fn width(&self) -> f64 {
        self.max.x - self.min.x
    }
    pub fn height(&self) -> f64 {
        self.max.y - self.min.y
    }
}

/// Bounding box of all points in all rings; `None` if there are no points.
pub fn bbox<'a>(rings: impl IntoIterator<Item = &'a Ring>) -> Option<BBox> {
    let mut it = rings.into_iter().flatten();
    let first = *it.next()?;
    let mut b = BBox {
        min: first,
        max: first,
    };
    for p in it {
        b.min.x = b.min.x.min(p.x);
        b.min.y = b.min.y.min(p.y);
        b.max.x = b.max.x.max(p.x);
        b.max.y = b.max.y.max(p.y);
    }
    Some(b)
}

/// Axis-aligned rectangle as a CCW ring starting at (x, y).
pub fn rect(x: f64, y: f64, w: f64, h: f64) -> Ring {
    vec![
        P2::new(x, y),
        P2::new(x + w, y),
        P2::new(x + w, y + h),
        P2::new(x, y + h),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_is_ccw_with_correct_area() {
        let r = rect(0.0, 0.0, 20.0, 10.0);
        assert_eq!(signed_area(&r), 200.0);
    }

    #[test]
    fn reversed_ring_has_negative_area() {
        let mut r = rect(0.0, 0.0, 2.0, 3.0);
        r.reverse();
        assert_eq!(signed_area(&r), -6.0);
    }

    #[test]
    fn bbox_of_rings() {
        let a = rect(-1.0, 2.0, 3.0, 4.0);
        let b = rect(5.0, -6.0, 1.0, 1.0);
        let bb = bbox([&a, &b]).unwrap();
        assert_eq!(bb.min, P2::new(-1.0, -6.0));
        assert_eq!(bb.max, P2::new(6.0, 6.0));
        assert!(bbox(std::iter::empty()).is_none());
    }

    #[test]
    fn point_in_ring_square() {
        let r = rect(0.0, 0.0, 10.0, 10.0);
        assert!(point_in_ring(P2::new(5.0, 5.0), &r));
        assert!(!point_in_ring(P2::new(15.0, 5.0), &r));
        assert!(!point_in_ring(P2::new(-0.1, 9.0), &r));
    }

    #[test]
    fn vector_ops() {
        let a = P2::new(3.0, 4.0);
        assert_eq!(a.len(), 5.0);
        assert_eq!(a.perp(), P2::new(-4.0, 3.0));
        assert!(a.cross(a.perp()) > 0.0);
        assert_eq!(a - a, P2::default());
    }
}
