//! Areas of similar color, and what they are filled with.

use crate::color::{F4, Rgb, multiply};
use crate::geom::{P2, lerp};
use crate::mask::{Mask, distance};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Search {
    /// From 0 to 1: how different a color may be.
    pub tolerance: f32,
    /// Only what is connected to the point.
    pub contiguous: bool,
    /// Openings in lines up to this many pixels wide count as closed.
    pub gap: f32,
    /// The area grows by this much, to go under the soft edge of a line.
    pub grow: f32,
}

impl Default for Search {
    fn default() -> Self {
        Self { tolerance: 0.12, contiguous: true, gap: 0.0, grow: 1.0 }
    }
}

/// Finds the area around `(x, y)` in a picture of the size `w` * `h`.
pub fn area(picture: &[[u8; 4]], w: u32, h: u32, x: i32, y: i32, how: Search) -> Mask {
    let mut out = Mask::new(w, h, 0);
    if !out.rect().contains(x, y) {
        return out;
    }
    let seed = y as usize * w as usize + x as usize;
    let want = picture[seed];
    let limit = (how.tolerance.clamp(0.0, 1.0) * 255.0).round() as i32;
    // Colors are multiplied by alpha, so all transparent pixels are the same.
    let similar = |p: &[u8; 4]| p.iter().zip(want).all(|(a, b)| (*a as i32 - b as i32).abs() <= limit);
    let open: Vec<bool> = picture.par_iter().map(similar).collect();
    if !how.contiguous {
        out.data.iter_mut().zip(&open).for_each(|(o, v)| *o = if *v { 255 } else { 0 });
    } else {
        let r = how.gap.max(0.0) / 2.0;
        let found = if r < 0.5 {
            flood(&open, w as usize, seed)
        } else {
            // Stay away from every line by half of the gap. Then openings are too narrow to get through.
            let away = distance(w as i32, h as i32, |i| !open[i]);
            let start = if away[seed] > r { Some(seed) } else { roomiest(&away, w as i32, h as i32, x, y, r) };
            match start {
                // No room for the pen: fill without closing gaps, or a click would do nothing.
                None => flood(&open, w as usize, seed),
                Some(start) => {
                    let wide: Vec<bool> = away.par_iter().map(|d| *d > r).collect();
                    let core = flood(&wide, w as usize, start);
                    // Back to the lines, but not through them.
                    let back = distance(w as i32, h as i32, |i| core[i]);
                    open.iter().zip(back).map(|(o, d)| *o && d <= r + 1.0).collect()
                }
            }
        };
        out.data.iter_mut().zip(found).for_each(|(o, v)| *o = if v { 255 } else { 0 });
    }
    if how.grow > 0.0 {
        out.grow(how.grow);
    }
    out
}

/// The place near a click that is farthest from all lines.
fn roomiest(away: &[f32], w: i32, h: i32, x: i32, y: i32, r: f32) -> Option<usize> {
    let n = r.ceil() as i32 + 1;
    let near = (y - n..=y + n).flat_map(|b| (x - n..=x + n).map(move |a| (a, b)));
    near.filter(|(a, b)| *a >= 0 && *b >= 0 && *a < w && *b < h)
        .map(|(a, b)| (b * w + a) as usize)
        .filter(|i| away[*i] > r)
        .max_by(|a, b| away[*a].total_cmp(&away[*b]))
}

/// Everything that is connected to `seed` in the four directions, row by row.
fn flood(open: &[bool], w: usize, seed: usize) -> Vec<bool> {
    let mut found = vec![false; open.len()];
    let mut todo = vec![seed];
    while let Some(i) = todo.pop() {
        if found[i] || !open[i] {
            continue;
        }
        let row = i / w * w;
        let mut a = i;
        while a > row && open[a - 1] && !found[a - 1] {
            a -= 1;
        }
        let mut b = i;
        while b + 1 < row + w && open[b + 1] && !found[b + 1] {
            b += 1;
        }
        found[a..=b].fill(true);
        for next in [row.checked_sub(w), Some(row + w).filter(|r| *r < open.len())].into_iter().flatten() {
            let line = next + a - row..=next + b - row;
            // One start for each connected piece.
            let mut inside = false;
            for j in line {
                let good = open[j] && !found[j];
                if good && !inside {
                    todo.push(j);
                }
                inside = good;
            }
        }
    }
    found
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GradientKind {
    #[default]
    Linear,
    Radial,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    Solid(Rgb, f32),
    Gradient { kind: GradientKind, from: P2, to: P2, start: (Rgb, f32), end: (Rgb, f32) },
}

impl Paint {
    /// Multiplied by alpha.
    pub fn at(&self, p: P2) -> F4 {
        match *self {
            Paint::Solid(c, a) => multiply(c, a),
            Paint::Gradient { kind, from, to, start, end } => {
                let d = to - from;
                let l = d.len().max(1e-3);
                let q = p - from;
                let t = match kind {
                    GradientKind::Linear => (q.x * d.x + q.y * d.y) / (l * l),
                    GradientKind::Radial => q.len() / l,
                };
                let (a, b) = (multiply(start.0, start.1), multiply(end.0, end.1));
                std::array::from_fn(|i| lerp(a[i], b[i], t.clamp(0.0, 1.0)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::p2;

    /// A white picture with a black box from 10 to 40. Its top side has an opening of `gap` pixels.
    fn boxed(gap: usize) -> Vec<[u8; 4]> {
        let mut p = vec![[255; 4]; 50 * 50];
        for i in 10..=40 {
            for (x, y) in [(i, 10), (i, 40), (10, i), (40, i)] {
                if !(y == 10 && (24..24 + gap).contains(&x)) {
                    p[y * 50 + x] = [0, 0, 0, 255];
                }
            }
        }
        p
    }
    const PLAIN: Search = Search { tolerance: 0.1, contiguous: true, gap: 0.0, grow: 0.0 };

    #[test]
    fn stays_inside_lines() {
        let m = area(&boxed(0), 50, 50, 25, 25, PLAIN);
        assert_eq!(m.data.iter().filter(|v| **v == 255).count(), 29 * 29);
        let m = area(&boxed(0), 50, 50, 25, 25, Search { contiguous: false, ..PLAIN });
        assert_eq!(m.data.iter().filter(|v| **v == 255).count(), 2500 - 120);
        let m = area(&boxed(0), 50, 50, 25, 25, Search { grow: 1.0, ..PLAIN });
        assert_eq!((m.part(10, 25), m.part(9, 25)), (1.0, 0.0), "it goes under the line, not beyond it");
        assert!(area(&boxed(0), 50, 50, -1, 0, PLAIN).is_empty());
    }

    #[test]
    fn closes_gaps() {
        let leak = area(&boxed(4), 50, 50, 25, 25, PLAIN);
        assert_eq!(leak.part(2, 2), 1.0, "without help it leaks");
        let m = area(&boxed(4), 50, 50, 25, 25, Search { gap: 6.0, ..PLAIN });
        assert_eq!(m.part(2, 2), 0.0);
        assert!(m.data.iter().filter(|v| **v == 255).count() > 29 * 29 - 20, "corners are filled as well");
        // A click close to a line still works.
        let m = area(&boxed(4), 50, 50, 11, 25, Search { gap: 6.0, ..PLAIN });
        assert_eq!((m.part(25, 25), m.part(2, 2)), (1.0, 0.0));
    }

    #[test]
    fn gradients() {
        let g = |kind| Paint::Gradient {
            kind,
            from: p2(0., 0.),
            to: p2(10., 0.),
            start: ([1.0; 3], 1.0),
            end: ([0.0; 3], 1.0),
        };
        assert_eq!(g(GradientKind::Linear).at(p2(5., 99.)), [0.5, 0.5, 0.5, 1.0]);
        assert_eq!(g(GradientKind::Linear).at(p2(-5., 0.)), [1.0; 4]);
        assert_eq!(g(GradientKind::Radial).at(p2(0., 20.)), [0.0, 0.0, 0.0, 1.0]);
    }
}
