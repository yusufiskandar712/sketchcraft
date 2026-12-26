//! Points, pixel rectangles and 3x3 matrices.

use serde::{Deserialize, Serialize};
use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct P2 {
    pub x: f32,
    pub y: f32,
}

pub const fn p2(x: f32, y: f32) -> P2 {
    P2 { x, y }
}

impl Add for P2 {
    type Output = P2;
    fn add(self, o: P2) -> P2 {
        p2(self.x + o.x, self.y + o.y)
    }
}
impl Sub for P2 {
    type Output = P2;
    fn sub(self, o: P2) -> P2 {
        p2(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f32> for P2 {
    type Output = P2;
    fn mul(self, k: f32) -> P2 {
        p2(self.x * k, self.y * k)
    }
}

impl P2 {
    pub fn len(self) -> f32 {
        self.x.hypot(self.y)
    }
    pub fn dist(self, o: P2) -> f32 {
        (self - o).len()
    }
    pub fn lerp(self, o: P2, t: f32) -> P2 {
        self + (o - self) * t
    }
    pub fn angle(self) -> f32 {
        self.y.atan2(self.x)
    }
    pub fn rot(self, a: f32) -> P2 {
        let (s, c) = a.sin_cos();
        p2(self.x * c - self.y * s, self.x * s + self.y * c)
    }
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// `f32::floor` is a slow call into a library on processors without SSE 4.1.
#[inline]
pub fn floor(v: f32) -> i32 {
    let i = v as i32;
    i.wrapping_sub((v < i as f32) as i32)
}

pub fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A rectangle of whole pixels. The right and bottom edges are outside of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl IRect {
    pub const EMPTY: IRect = IRect { x0: 0, y0: 0, x1: 0, y1: 0 };

    pub const fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        Self { x0, y0, x1, y1 }
    }
    pub fn w(self) -> i32 {
        (self.x1 - self.x0).max(0)
    }
    pub fn h(self) -> i32 {
        (self.y1 - self.y0).max(0)
    }
    pub fn area(self) -> usize {
        self.w() as usize * self.h() as usize
    }
    pub fn is_empty(self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }
    pub fn union(self, o: Self) -> Self {
        match (self.is_empty(), o.is_empty()) {
            (true, _) => o,
            (_, true) => self,
            _ => Self::new(self.x0.min(o.x0), self.y0.min(o.y0), self.x1.max(o.x1), self.y1.max(o.y1)),
        }
    }
    pub fn intersect(self, o: Self) -> Self {
        let r = Self::new(self.x0.max(o.x0), self.y0.max(o.y0), self.x1.min(o.x1), self.y1.min(o.y1));
        if r.is_empty() { Self::EMPTY } else { r }
    }
    pub fn grow(self, by: i32) -> Self {
        Self::new(self.x0 - by, self.y0 - by, self.x1 + by, self.y1 + by)
    }
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x0 && x < self.x1 && y >= self.y0 && y < self.y1
    }
    /// The whole pixels that a set of points touches.
    pub fn around(points: impl IntoIterator<Item = P2>) -> Self {
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for p in points {
            b = [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)];
        }
        if b[0] > b[2] {
            return Self::EMPTY;
        }
        // Far outside of any canvas, but safe to calculate with.
        let c = |v: f32| v.clamp(-1e6, 1e6);
        Self::new(c(b[0].floor()) as i32, c(b[1].floor()) as i32, c(b[2].ceil()) as i32, c(b[3].ceil()) as i32)
    }
    pub fn corners(self) -> [P2; 4] {
        let (x0, y0, x1, y1) = (self.x0 as f32, self.y0 as f32, self.x1 as f32, self.y1 as f32);
        [p2(x0, y0), p2(x1, y0), p2(x1, y1), p2(x0, y1)]
    }
}

/// A projective map of the plane, by rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat3(pub [f64; 9]);

impl Mat3 {
    pub const IDENTITY: Mat3 = Mat3([1., 0., 0., 0., 1., 0., 0., 0., 1.]);

    pub fn translate(d: P2) -> Self {
        Mat3([1., 0., d.x as f64, 0., 1., d.y as f64, 0., 0., 1.])
    }
    pub fn scale(x: f64, y: f64) -> Self {
        Mat3([x, 0., 0., 0., y, 0., 0., 0., 1.])
    }
    pub fn rotate(a: f64) -> Self {
        let (s, c) = a.sin_cos();
        Mat3([c, -s, 0., s, c, 0., 0., 0., 1.])
    }
    /// `self` after `first`.
    pub fn after(self, first: Self) -> Self {
        let (a, b) = (self.0, first.0);
        Mat3(std::array::from_fn(|i| {
            let (r, c) = (i / 3 * 3, i % 3);
            a[r] * b[c] + a[r + 1] * b[c + 3] + a[r + 2] * b[c + 6]
        }))
    }
    /// The same map, applied around `c` instead of the origin.
    pub fn around(self, c: P2) -> Self {
        Self::translate(c).after(self).after(Self::translate(c * -1.0))
    }
    pub fn apply(&self, p: P2) -> P2 {
        let (m, x, y) = (&self.0, p.x as f64, p.y as f64);
        let w = m[6] * x + m[7] * y + m[8];
        p2(((m[0] * x + m[1] * y + m[2]) / w) as f32, ((m[3] * x + m[4] * y + m[5]) / w) as f32)
    }
    pub fn inverse(&self) -> Option<Self> {
        let m = &self.0;
        let c = [
            m[4] * m[8] - m[5] * m[7],
            m[2] * m[7] - m[1] * m[8],
            m[1] * m[5] - m[2] * m[4],
            m[5] * m[6] - m[3] * m[8],
            m[0] * m[8] - m[2] * m[6],
            m[2] * m[3] - m[0] * m[5],
            m[3] * m[7] - m[4] * m[6],
            m[1] * m[6] - m[0] * m[7],
            m[0] * m[4] - m[1] * m[3],
        ];
        let det = m[0] * c[0] + m[1] * c[3] + m[2] * c[6];
        (det.is_finite() && det.abs() > 1e-9).then(|| Mat3(c.map(|v| v / det)))
    }
    /// Maps the corners of `r` (clockwise from the top left) to `q`. None if `q` is flat or folded.
    pub fn rect_to_quad(r: IRect, q: [P2; 4]) -> Option<Self> {
        if r.is_empty() {
            return None;
        }
        let [(x0, y0), (x1, y1), (x2, y2), (x3, y3)] = q.map(|p| (p.x as f64, p.y as f64));
        let (dx1, dx2, sx) = (x1 - x2, x3 - x2, x0 - x1 + x2 - x3);
        let (dy1, dy2, sy) = (y1 - y2, y3 - y2, y0 - y1 + y2 - y3);
        let den = dx1 * dy2 - dx2 * dy1;
        if den.abs() < 1e-6 {
            return None;
        }
        let g = (sx * dy2 - dx2 * sy) / den;
        let h = (dx1 * sy - sx * dy1) / den;
        // All four corners must stay on the same side of the horizon.
        if 1.0 + g <= 1e-6 || 1.0 + h <= 1e-6 || 1.0 + g + h <= 1e-6 {
            return None;
        }
        let unit = Mat3([x1 - x0 + g * x1, x3 - x0 + h * x3, x0, y1 - y0 + g * y1, y3 - y0 + h * y3, y0, g, h, 1.0]);
        let to_unit = Self::scale(1.0 / r.w() as f64, 1.0 / r.h() as f64)
            .after(Self::translate(p2(-r.x0 as f32, -r.y0 as f32)));
        let m = unit.after(to_unit);
        m.inverse().map(|_| m)
    }
}

/// A small, fast and repeatable random number generator (SplitMix64).
#[derive(Clone, Debug)]
pub struct Rng(pub u64);

impl Rng {
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// From 0 up to, but not including, 1.
    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
    /// From -1 to 1.
    pub fn signed(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
}

/// A repeatable value from 0 to 1 for a pixel.
pub fn hash2(x: i32, y: i32) -> f32 {
    Rng((x as u32 as u64) << 32 | y as u32 as u64).unit()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quad_maps_corners_and_back() {
        let r = IRect::new(10, 20, 110, 70);
        let q = [p2(0., 0.), p2(90., 10.), p2(100., 80.), p2(-5., 60.)];
        let m = Mat3::rect_to_quad(r, q).unwrap();
        let back = m.inverse().unwrap();
        for (a, b) in r.corners().into_iter().zip(q) {
            assert!(m.apply(a).dist(b) < 1e-3);
            assert!(back.apply(b).dist(a) < 1e-3);
        }
        assert!(Mat3::rect_to_quad(r, [p2(0., 0.), p2(1., 1.), p2(2., 2.), p2(3., 3.)]).is_none());
    }

    #[test]
    fn rects() {
        let a = IRect::new(0, 0, 10, 10);
        assert!(a.intersect(IRect::new(10, 0, 20, 10)).is_empty());
        assert_eq!(a.union(IRect::EMPTY), a);
        assert_eq!(IRect::around([p2(1.2, 3.0), p2(4.0, 5.5)]), IRect::new(1, 3, 4, 6));
        assert_eq!(IRect::around([]), IRect::EMPTY);
    }
}
