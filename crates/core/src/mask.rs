//! Selections: how much of each pixel of the canvas is selected.

use crate::geom::{IRect, P2, p2};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    pub w: i32,
    pub h: i32,
    /// 255 is selected completely.
    pub data: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Combine {
    #[default]
    Replace,
    Add,
    Subtract,
    Intersect,
}

impl Mask {
    pub fn new(w: u32, h: u32, value: u8) -> Self {
        Self { w: w as i32, h: h as i32, data: vec![value; w as usize * h as usize] }
    }

    /// From 0 to 1. Outside of the canvas nothing is selected.
    #[inline]
    pub fn part(&self, x: i32, y: i32) -> f32 {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            0.0
        } else {
            self.data[(y * self.w + x) as usize] as f32 * (1.0 / 255.0)
        }
    }

    pub fn rect(&self) -> IRect {
        IRect::new(0, 0, self.w, self.h)
    }

    pub fn is_empty(&self) -> bool {
        self.data.par_iter().all(|v| *v == 0)
    }

    pub fn bounds(&self) -> IRect {
        let mut b = IRect::EMPTY;
        for (y, row) in self.data.chunks_exact(self.w as usize).enumerate() {
            if let Some(first) = row.iter().position(|v| *v > 0) {
                let last = row.iter().rposition(|v| *v > 0).unwrap();
                b = b.union(IRect::new(first as i32, y as i32, last as i32 + 1, y as i32 + 1));
            }
        }
        b
    }

    pub fn combine(&mut self, other: &Mask, how: Combine) {
        assert_eq!((self.w, self.h), (other.w, other.h));
        self.data.par_iter_mut().zip(&other.data).for_each(|(a, b)| {
            *a = match how {
                Combine::Replace => *b,
                Combine::Add => (*a).max(*b),
                Combine::Subtract => (*a).min(255 - *b),
                Combine::Intersect => (*a).min(*b),
            }
        });
    }

    pub fn invert(&mut self) {
        self.data.par_iter_mut().for_each(|v| *v = 255 - *v);
    }

    /// Softens the edge over about `radius` pixels to both sides.
    pub fn feather(&mut self, radius: f32) {
        // Three averages in a row come very close to a Gaussian curve.
        let sigma = (radius / 2.0).max(0.0);
        let r = (((4.0 * sigma * sigma + 1.0).sqrt() - 1.0) / 2.0).round() as usize;
        if r == 0 {
            return;
        }
        let (w, h) = (self.w as usize, self.h as usize);
        let mut a: Vec<f32> = self.data.iter().map(|v| *v as f32).collect();
        for _ in 0..3 {
            a = blur_rows(&a, w, r);
        }
        let mut t = turn(&a, w, h);
        for _ in 0..3 {
            t = blur_rows(&t, h, r);
        }
        self.data = turn(&t, h, w).into_iter().map(|v| (v + 0.5) as u8).collect();
    }

    /// Moves the edge outwards, or inwards if `by` is negative.
    pub fn grow(&mut self, by: f32) {
        if by == 0.0 {
            return;
        }
        // Growing the outside is shrinking the inside. The canvas edge does not shrink a selection.
        let inward = by < 0.0;
        let d = distance(self.w, self.h, |i| (self.data[i] >= 128) != inward);
        self.data.par_iter_mut().zip(d).for_each(|(v, d)| {
            // From pixel to pixel, and half of one more on each side.
            let near = ((by.abs() + 1.0 - d).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            *v = if inward { (*v).min(255 - near) } else { (*v).max(near) };
        });
    }

    /// The edge between selected and not selected pixels as closed lines.
    pub fn outline(&self) -> Vec<Vec<P2>> {
        let on = |x: i32, y: i32| self.part(x, y) >= 0.5;
        // Every piece of edge has the selected side to its right. A corner can have two pieces that start there.
        let mut next: HashMap<(i32, i32), Vec<(i32, i32)>> = HashMap::new();
        let b = self.bounds();
        for y in b.y0..=b.y1 {
            for x in b.x0..=b.x1 {
                let me = on(x, y);
                if me != on(x, y - 1) {
                    let (a, b) = ((x, y), (x + 1, y));
                    let (a, b) = if me { (a, b) } else { (b, a) };
                    next.entry(a).or_default().push(b);
                }
                if me != on(x - 1, y) {
                    let (a, b) = ((x, y + 1), (x, y));
                    let (a, b) = if me { (a, b) } else { (b, a) };
                    next.entry(a).or_default().push(b);
                }
            }
        }
        let mut starts: Vec<_> = next.keys().copied().collect();
        starts.sort_unstable();
        let mut loops = Vec::new();
        for start in starts {
            while let Some(first) = next.get_mut(&start).and_then(Vec::pop) {
                let mut line = vec![start];
                let (mut from, mut to) = (start, first);
                while to != start {
                    let ahead = (to.0 - from.0, to.1 - from.1);
                    let choices = next.get_mut(&to).expect("edges are closed");
                    // Where two areas touch at a corner, turn right and stay with the same area.
                    let right = (to.0 - ahead.1, to.1 + ahead.0);
                    let i = choices.iter().position(|c| *c == right).unwrap_or(choices.len() - 1);
                    let after = choices.swap_remove(i);
                    if (after.0 - to.0, after.1 - to.1) != ahead {
                        line.push(to);
                    }
                    (from, to) = (to, after);
                }
                loops.push(line.into_iter().map(|(x, y)| p2(x as f32, y as f32)).collect());
            }
        }
        loops
    }
}

fn turn(a: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0.0; a.len()];
    out.par_chunks_exact_mut(h).enumerate().for_each(|(x, col)| {
        col.iter_mut().enumerate().for_each(|(y, v)| *v = a[y * w + x]);
    });
    out
}

fn blur_rows(a: &[f32], w: usize, r: usize) -> Vec<f32> {
    let mut out = vec![0.0; a.len()];
    let k = 1.0 / (2 * r + 1) as f32;
    a.par_chunks_exact(w).zip(out.par_chunks_exact_mut(w)).for_each(|(a, o)| {
        // The edge of the canvas continues outwards.
        let get = |i: isize| a[i.clamp(0, w as isize - 1) as usize] as f64;
        let mut sum: f64 = (-(r as isize)..=r as isize).map(get).sum();
        for i in 0..w as isize {
            o[i as usize] = sum as f32 * k;
            sum += get(i + r as isize + 1) - get(i - r as isize);
        }
    });
    out
}

/// How far each pixel is from the nearest one that is `inside`, in pixels between their centers.
/// Method: exact distance transform with parabolas (Felzenszwalb and Huttenlocher, 2012).
pub fn distance(w: i32, h: i32, inside: impl Fn(usize) -> bool + Sync) -> Vec<f32> {
    const FAR: f32 = 1e12;
    let (w, h) = (w as usize, h as usize);
    let mut a: Vec<f32> = (0..w * h).into_par_iter().map(|i| if inside(i) { 0.0 } else { FAR }).collect();
    let line = |f: &mut [f32]| {
        let n = f.len();
        let src = f.to_vec();
        let (mut v, mut z, mut k) = (vec![0usize; n], vec![0.0f32; n + 1], 0);
        (z[0], z[1]) = (f32::MIN, f32::MAX);
        for q in 1..n {
            loop {
                let p = v[k];
                // In f64, because squares of positions are added to very large values.
                let s = ((src[q] as f64 + (q * q) as f64) - (src[p] as f64 + (p * p) as f64)) / (2 * (q - p)) as f64;
                if s as f32 <= z[k] && k > 0 {
                    k -= 1;
                    continue;
                }
                k += 1;
                (v[k], z[k], z[k + 1]) = (q, s as f32, f32::MAX);
                break;
            }
        }
        k = 0;
        for (q, out) in f.iter_mut().enumerate() {
            while z[k + 1] < q as f32 {
                k += 1;
            }
            let d = q as f32 - v[k] as f32;
            *out = d * d + src[v[k]];
        }
    };
    a.par_chunks_exact_mut(w).for_each(line);
    let mut t = turn(&a, w, h);
    t.par_chunks_exact_mut(h).for_each(line);
    let mut out = turn(&t, h, w);
    out.par_iter_mut().for_each(|v| *v = v.sqrt());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Mask {
        let mut m = Mask::new(40, 30, 0);
        (10..20).for_each(|y| (10..20).for_each(|x| m.data[y * 40 + x] = 255));
        m
    }

    #[test]
    fn combine_and_bounds() {
        let mut m = square();
        assert_eq!(m.bounds(), IRect::new(10, 10, 20, 20));
        let mut left = Mask::new(40, 30, 0);
        (0..30).for_each(|y| (0..15).for_each(|x| left.data[y * 40 + x] = 255));
        m.combine(&left, Combine::Subtract);
        assert_eq!(m.bounds(), IRect::new(15, 10, 20, 20));
        m.combine(&left, Combine::Intersect);
        assert!(m.is_empty());
        m.invert();
        assert_eq!(m.bounds(), m.rect());
    }

    #[test]
    fn growing_has_round_corners() {
        let mut m = square();
        m.grow(5.0);
        assert_eq!(m.bounds(), IRect::new(5, 5, 25, 25));
        assert_eq!((m.part(5, 15), m.part(5, 5)), (1.0, 0.0));
        let mut m = square();
        m.grow(-3.0);
        assert_eq!(m.bounds(), IRect::new(13, 13, 17, 17));
        let mut all = Mask::new(8, 8, 255);
        all.grow(-2.0);
        assert!(all.data.iter().all(|v| *v == 255));
    }

    #[test]
    fn feather_keeps_the_amount() {
        let mut m = square();
        m.feather(6.0);
        let sum: i32 = m.data.iter().map(|v| *v as i32).sum();
        assert!((sum - 25500).abs() < 400, "{sum}");
        assert!(m.part(9, 15) > 0.2 && m.part(9, 15) < 0.5 && m.part(15, 15) > 0.7);
    }

    #[test]
    fn distances_are_exact() {
        let d = distance(20, 10, |i| i == 3 * 20 + 4);
        for (x, y) in [(4, 3), (0, 0), (19, 9), (4, 9)] {
            let want = ((x as f32 - 4.0).powi(2) + (y as f32 - 3.0).powi(2)).sqrt();
            assert!((d[y * 20 + x] - want).abs() < 1e-3);
        }
    }

    #[test]
    fn outlines() {
        let lines = square().outline();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].len(), 4);
        // Two squares that touch at one corner stay two lines.
        let mut m = Mask::new(4, 4, 0);
        for i in [0, 5] {
            m.data[i] = 255;
        }
        let lines = m.outline();
        assert_eq!(lines.iter().map(Vec::len).collect::<Vec<_>>(), [4, 4]);
        assert!(Mask::new(4, 4, 0).outline().is_empty());
        assert_eq!(Mask::new(4, 4, 255).outline().len(), 1);
    }
}
