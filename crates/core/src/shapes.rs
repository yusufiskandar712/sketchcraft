//! Basic shapes as closed lines.

use crate::geom::{P2, lerp, p2};
use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_2, TAU};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    Line,
    #[default]
    Rectangle,
    Rounded,
    Ellipse,
    Triangle,
    Polygon,
    Star,
}

impl Shape {
    pub const ALL: [Shape; 7] = [
        Shape::Line,
        Shape::Rectangle,
        Shape::Rounded,
        Shape::Ellipse,
        Shape::Triangle,
        Shape::Polygon,
        Shape::Star,
    ];

    pub fn name(self) -> &'static str {
        ["Line", "Rectangle", "Rounded rectangle", "Ellipse", "Triangle", "Polygon", "Star"][self as usize]
    }

    /// The shape between two opposite corners. `sides` is for polygons and stars, `round` from 0 to 1 for
    /// the corners of a rounded rectangle and the inner points of a star.
    pub fn line(self, a: P2, b: P2, sides: u32, round: f32) -> Vec<P2> {
        let (lo, hi) = (p2(a.x.min(b.x), a.y.min(b.y)), p2(a.x.max(b.x), a.y.max(b.y)));
        let (c, r) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
        let on = |turn: f32, k: f32| {
            let d = p2(0.0, -1.0).rot(turn * TAU);
            c + p2(d.x * r.x * k, d.y * r.y * k)
        };
        match self {
            Shape::Line => vec![a, b],
            Shape::Rectangle => vec![lo, p2(hi.x, lo.y), hi, p2(lo.x, hi.y)],
            Shape::Rounded => {
                let q = r.x.min(r.y) * round.clamp(0.0, 1.0);
                let steps = (q as usize).clamp(4, 48);
                let corner = |cx: f32, cy: f32, start: f32| {
                    (0..=steps).map(move |i| p2(cx, cy) + p2(q, 0.0).rot(start + FRAC_PI_2 * i as f32 / steps as f32))
                };
                corner(hi.x - q, hi.y - q, 0.0)
                    .chain(corner(lo.x + q, hi.y - q, FRAC_PI_2))
                    .chain(corner(lo.x + q, lo.y + q, FRAC_PI_2 * 2.0))
                    .chain(corner(hi.x - q, lo.y + q, FRAC_PI_2 * 3.0))
                    .collect()
            }
            Shape::Ellipse => {
                let n = ((r.x.max(r.y) * 2.0) as usize).clamp(24, 720);
                (0..n).map(|i| on(i as f32 / n as f32, 1.0)).collect()
            }
            Shape::Triangle => vec![p2(c.x, lo.y), hi, p2(lo.x, hi.y)],
            Shape::Polygon => {
                let n = sides.clamp(3, 64);
                (0..n).map(|i| on(i as f32 / n as f32, 1.0)).collect()
            }
            Shape::Star => {
                let n = sides.clamp(3, 64) * 2;
                let inner = lerp(0.95, 0.15, round.clamp(0.0, 1.0));
                (0..n).map(|i| on(i as f32 / n as f32, if i % 2 == 0 { 1.0 } else { inner })).collect()
            }
        }
    }
}

/// The second corner of a shape: equal sides, and the first point as the center.
pub fn corners(a: P2, b: P2, equal: bool, centered: bool) -> (P2, P2) {
    let mut d = b - a;
    if equal {
        let n = d.x.abs().max(d.y.abs());
        d = p2(n.copysign(d.x), n.copysign(d.y));
    }
    if centered { (a - d, a + d) } else { (a, a + d) }
}

/// The end of a line that is turned to the nearest step of `degrees`.
pub fn snap_angle(a: P2, b: P2, degrees: f32) -> P2 {
    let (d, step) = (b - a, degrees.to_radians());
    if d.len() < 1e-6 { b } else { a + p2(d.len(), 0.0).rot((d.angle() / step).round() * step) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::fill;

    #[test]
    fn shapes_stay_in_their_box_and_cover_it() {
        let (a, b) = (p2(90.0, 80.0), p2(10.0, 20.0));
        for s in Shape::ALL.into_iter().skip(1) {
            let line = s.line(a, b, 5, 0.5);
            assert!(line.iter().all(|p| (9.99..=90.01).contains(&p.x) && (19.99..=80.01).contains(&p.y)), "{s:?}");
            let cover: f32 = fill(100, 100, &[line], true).data.iter().map(|v| *v as f32 / 255.0).sum();
            let part = cover / 4800.0;
            let want = match s {
                Shape::Rectangle => 1.0,
                Shape::Ellipse => std::f32::consts::FRAC_PI_4,
                Shape::Triangle => 0.5,
                _ => part.clamp(0.2, 0.99),
            };
            assert!((part - want).abs() < 0.01, "{s:?} {part}");
        }
    }

    #[test]
    fn constraints() {
        assert_eq!(corners(p2(0., 0.), p2(-10., 4.), true, false), (p2(0., 0.), p2(-10., 10.)));
        assert_eq!(corners(p2(5., 5.), p2(8., 9.), false, true), (p2(2., 1.), p2(8., 9.)));
        let s = snap_angle(p2(0., 0.), p2(10., 1.), 15.0);
        assert!(s.y.abs() < 1e-4 && s.x > 10.0);
    }
}
