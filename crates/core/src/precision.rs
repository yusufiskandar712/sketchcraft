//! Help for exact drawing: symmetry and grids.

use crate::geom::{Mat3, P2, p2};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SymmetryKind {
    #[default]
    Off,
    /// Left and right.
    Vertical,
    /// Above and below.
    Horizontal,
    Both,
    /// Turned copies.
    Rotational,
    /// Turned and mirrored copies, like a kaleidoscope.
    Radial,
}

impl SymmetryKind {
    pub const ALL: [Self; 6] =
        [Self::Off, Self::Vertical, Self::Horizontal, Self::Both, Self::Rotational, Self::Radial];

    pub fn name(self) -> &'static str {
        ["Off", "Vertical", "Horizontal", "Both", "Rotational", "Radial"][self as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Symmetry {
    pub kind: SymmetryKind,
    pub center: P2,
    /// Degrees.
    pub angle: f32,
    /// Copies of the rotational and radial kinds.
    pub count: u32,
}

impl Symmetry {
    pub fn new(center: P2) -> Self {
        Self { kind: SymmetryKind::Off, center, angle: 0.0, count: 6 }
    }

    /// The stroke itself is always the first one.
    pub fn copies(&self) -> Vec<Mat3> {
        let base = (self.angle as f64).to_radians();
        // Mirrors at a line through the center.
        let mirror = |a: f64| Mat3::rotate(a).after(Mat3::scale(1.0, -1.0)).after(Mat3::rotate(-a));
        let n = self.count.clamp(2, 32);
        let turn = |i: u32| Mat3::rotate(TAU * i as f64 / n as f64);
        let list = match self.kind {
            SymmetryKind::Off => vec![Mat3::IDENTITY],
            SymmetryKind::Vertical => vec![Mat3::IDENTITY, mirror(base + PI / 2.0)],
            SymmetryKind::Horizontal => vec![Mat3::IDENTITY, mirror(base)],
            SymmetryKind::Both => {
                vec![Mat3::IDENTITY, mirror(base), mirror(base + PI / 2.0), Mat3::rotate(PI)]
            }
            SymmetryKind::Rotational => (0..n).map(turn).collect(),
            SymmetryKind::Radial => {
                (0..n).flat_map(|i| [turn(i), turn(i).after(mirror(base + PI / 2.0))]).collect()
            }
        };
        list.into_iter().map(|m| m.around(self.center)).collect()
    }

    /// Directions of the lines that are shown, in radians.
    pub fn axes(&self) -> Vec<f32> {
        let base = self.angle.to_radians();
        let half = std::f32::consts::PI;
        let n = self.count.clamp(2, 32);
        match self.kind {
            SymmetryKind::Off => vec![],
            SymmetryKind::Vertical => vec![base + half / 2.0, base - half / 2.0],
            SymmetryKind::Horizontal => vec![base, base + half],
            SymmetryKind::Both => (0..4).map(|i| base + half / 2.0 * i as f32).collect(),
            SymmetryKind::Rotational => (0..n).map(|i| base + 2.0 * half * i as f32 / n as f32).collect(),
            SymmetryKind::Radial => (0..2 * n).map(|i| base + half / 2.0 + half * i as f32 / n as f32).collect(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GridKind {
    #[default]
    Off,
    Square,
    Isometric,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Grid {
    pub kind: GridKind,
    /// Pixels of the canvas.
    pub spacing: f32,
    pub opacity: f32,
    /// Shapes, straight lines and moved things stop at the grid.
    pub snap: bool,
}

impl Default for Grid {
    fn default() -> Self {
        Self { kind: GridKind::Off, spacing: 64.0, opacity: 0.35, snap: false }
    }
}

impl Grid {
    /// The directions of the lines, in degrees.
    pub fn directions(&self) -> &'static [f32] {
        match self.kind {
            GridKind::Off => &[],
            GridKind::Square => &[0.0, 90.0],
            GridKind::Isometric => &[90.0, 30.0, -30.0],
        }
    }

    pub fn snap(&self, p: P2) -> P2 {
        let s = self.spacing.max(1.0);
        if !self.snap {
            return p;
        }
        match self.kind {
            GridKind::Off => p,
            GridKind::Square => p2((p.x / s).round() * s, (p.y / s).round() * s),
            GridKind::Isometric => {
                // Columns are `s` apart. Every second one is moved by half of the distance between crossings.
                let high = s / 30f32.to_radians().cos();
                let col = (p.x / s).round();
                let shift = if col.rem_euclid(2.0) == 1.0 { high / 2.0 } else { 0.0 };
                p2(col * s, ((p.y - shift) / high).round() * high + shift)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_of_a_point() {
        let c = p2(100.0, 100.0);
        let at = |kind, count| -> Vec<P2> {
            let s = Symmetry { kind, count, ..Symmetry::new(c) };
            s.copies().iter().map(|m| m.apply(p2(110.0, 95.0))).collect()
        };
        let same = |a: &[P2], b: &[P2]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.dist(*b) < 1e-3);
        assert!(same(&at(SymmetryKind::Vertical, 0), &[p2(110., 95.), p2(90., 95.)]));
        assert!(same(&at(SymmetryKind::Horizontal, 0), &[p2(110., 95.), p2(110., 105.)]));
        assert_eq!(at(SymmetryKind::Both, 0).len(), 4);
        assert!(same(&at(SymmetryKind::Rotational, 2), &[p2(110., 95.), p2(90., 105.)]));
        let radial = at(SymmetryKind::Radial, 6);
        assert_eq!(radial.len(), 12);
        assert!(radial.iter().all(|p| (p.dist(c) - 125f32.sqrt()).abs() < 1e-3));
    }

    #[test]
    fn axes_do_not_move_under_their_mirror() {
        let s = Symmetry { kind: SymmetryKind::Radial, count: 5, angle: 20.0, ..Symmetry::new(p2(7., 9.)) };
        let copies = s.copies();
        for a in s.axes() {
            let p = s.center + p2(50.0, 0.0).rot(a);
            assert!(copies.iter().skip(1).any(|m| m.apply(p).dist(p) < 1e-2), "{a}");
        }
    }

    #[test]
    fn snapping() {
        let g = Grid { kind: GridKind::Square, spacing: 10.0, snap: true, ..Grid::default() };
        assert_eq!(g.snap(p2(14.0, 16.0)), p2(10.0, 20.0));
        let g = Grid { kind: GridKind::Isometric, ..g };
        let p = g.snap(p2(11.0, 7.0));
        // The result is on a line of each direction.
        for d in g.directions() {
            let n = p2(0.0, 1.0).rot(d.to_radians());
            let off = (p.x * n.x + p.y * n.y) / g.spacing;
            assert!((off - off.round()).abs() < 1e-3, "{d} {off}");
        }
        assert_eq!(Grid { snap: false, ..g }.snap(p2(1.5, 2.5)), p2(1.5, 2.5));
    }
}
