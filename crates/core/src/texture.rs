//! Brush tips and grains. All of them are calculated here, none are pictures from elsewhere.

use crate::geom::{Rng, floor, lerp, smoothstep};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tip {
    #[default]
    Round,
    Square,
    Bristle,
    Chalk,
    Sponge,
    Spatter,
    Leaf,
}

impl Tip {
    pub const ALL: [Tip; 7] =
        [Tip::Round, Tip::Square, Tip::Bristle, Tip::Chalk, Tip::Sponge, Tip::Spatter, Tip::Leaf];

    pub fn name(self) -> &'static str {
        ["Round", "Square", "Bristle", "Chalk", "Sponge", "Spatter", "Leaf"][self as usize]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Grain {
    #[default]
    None,
    Paper,
    Canvas,
    Speckle,
    Halftone,
    Lines,
}

impl Grain {
    pub const ALL: [Grain; 6] =
        [Grain::None, Grain::Paper, Grain::Canvas, Grain::Speckle, Grain::Halftone, Grain::Lines];

    pub fn name(self) -> &'static str {
        ["None", "Paper", "Canvas", "Speckle", "Halftone dots", "Halftone lines"][self as usize]
    }
}

/// A square picture of one value, with smaller versions of itself.
pub struct Mips(Vec<(usize, Vec<f32>)>);

impl Mips {
    fn new(side: usize, data: Vec<f32>) -> Self {
        let mut all = vec![(side, data)];
        while let Some((n, d)) = all.last().filter(|(n, _)| *n > 4) {
            let (n, half) = (*n, n / 2);
            let small = (0..half * half).map(|i| {
                let (x, y) = (i % half * 2, i / half * 2);
                (d[y * n + x] + d[y * n + x + 1] + d[(y + 1) * n + x] + d[(y + 1) * n + x + 1]) / 4.0
            });
            let small = small.collect();
            all.push((half, small));
        }
        Mips(all)
    }

    /// The version to read from when the whole picture has `size` pixels on the canvas.
    pub fn level(&self, size: f32) -> Level<'_> {
        let (n, d) = &self.0[self.0.iter().rposition(|(n, _)| *n as f32 >= size).unwrap_or(0)];
        assert!(n.is_power_of_two() && d.len() == n * n);
        Level { n: *n as i32, d }
    }
}

#[derive(Clone, Copy)]
pub struct Level<'a> {
    n: i32,
    d: &'a [f32],
}

impl Level<'_> {
    /// `u` and `v` go from 0 to 1. Outside of that is nothing, or the picture again with `wrap`.
    #[inline]
    pub fn sample(&self, u: f32, v: f32, wrap: bool) -> f32 {
        let n = self.n;
        let (x, y) = (u * n as f32 - 0.5, v * n as f32 - 0.5);
        let (x0, y0) = (floor(x), floor(y));
        let get = |x: i32, y: i32| {
            if wrap {
                // The same as the remainder, because `n` is a power of two.
                self.d[((y & (n - 1)) * n + (x & (n - 1))) as usize]
            } else if x < 0 || y < 0 || x >= n || y >= n {
                0.0
            } else {
                self.d[(y * n + x) as usize]
            }
        };
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        lerp(lerp(get(x0, y0), get(x0 + 1, y0), fx), lerp(get(x0, y0 + 1), get(x0 + 1, y0 + 1), fx), fy)
    }
}

/// Smooth noise from 0 to 1 that repeats after `side`.
fn noise(side: usize, cells: usize, seed: u64) -> Vec<f32> {
    let mut rng = Rng(seed);
    let grid: Vec<f32> = (0..cells * cells).map(|_| rng.unit()).collect();
    let g = |x: usize, y: usize| grid[y % cells * cells + x % cells];
    (0..side * side)
        .map(|i| {
            let f = |v: usize| (v as f32 + 0.5) * cells as f32 / side as f32;
            let (x, y) = (f(i % side), f(i / side));
            let (xi, yi) = (x as usize, y as usize);
            let (tx, ty) = (smoothstep(x.fract()), smoothstep(y.fract()));
            lerp(lerp(g(xi, yi), g(xi + 1, yi), tx), lerp(g(xi, yi + 1), g(xi + 1, yi + 1), tx), ty)
        })
        .collect()
}

fn layered(side: usize, octaves: &[(usize, f32)], seed: u64) -> Vec<f32> {
    let mut out = vec![0.0; side * side];
    let total: f32 = octaves.iter().map(|(_, w)| w).sum();
    for (i, (cells, weight)) in octaves.iter().enumerate() {
        let n = noise(side, *cells, seed + i as u64);
        out.iter_mut().zip(n).for_each(|(o, v)| *o += v * weight / total);
    }
    // Use the whole range.
    let (lo, hi) = out.iter().fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
    out.iter_mut().for_each(|v| *v = (*v - lo) / (hi - lo));
    out
}

const TIP_SIDE: usize = 128;

/// None for the tips that are calculated directly.
pub fn tip(t: Tip) -> Option<&'static Mips> {
    static ALL: [OnceLock<Mips>; 7] = [const { OnceLock::new() }; 7];
    (!matches!(t, Tip::Round | Tip::Square)).then(|| ALL[t as usize].get_or_init(|| make_tip(t)))
}

fn make_tip(t: Tip) -> Mips {
    let n = TIP_SIDE;
    let mut rng = Rng(0xD7A3 + t as u64);
    // From -1 to 1 in both directions.
    let map = |f: &mut dyn FnMut(f32, f32, usize) -> f32| -> Vec<f32> {
        let c = |v: usize| (v as f32 + 0.5) / n as f32 * 2.0 - 1.0;
        (0..n * n).map(|i| f(c(i % n), c(i / n), i).clamp(0.0, 1.0)).collect()
    };
    let disc = |x: f32, y: f32, soft: f32| smoothstep((1.0 - x.hypot(y)) / soft);
    let data = match t {
        Tip::Bristle => {
            let hairs: Vec<_> = (0..150)
                .map(|_| {
                    let (a, r) = (rng.unit() * std::f32::consts::TAU, rng.unit().sqrt() * 0.92);
                    (a.cos() * r, a.sin() * r, 0.02 + 0.055 * rng.unit(), 0.35 + 0.65 * rng.unit())
                })
                .collect();
            map(&mut |x, y, _| {
                let hair = |(hx, hy, r, k): &(f32, f32, f32, f32)| k * smoothstep(1.6 - (x - hx).hypot(y - hy) / r);
                hairs.iter().map(hair).fold(0.0, f32::max)
            })
        }
        Tip::Chalk => {
            let g = layered(n, &[(12, 1.0), (32, 1.2), (64, 1.0)], 11);
            map(&mut |x, y, i| disc(x, y, 0.35) * smoothstep((g[i] - 0.3) / 0.35))
        }
        Tip::Sponge => {
            let g = layered(n, &[(7, 1.0), (18, 0.8), (40, 0.4)], 23);
            map(&mut |x, y, i| disc(x, y, 0.5) * smoothstep((g[i] - 0.48) / 0.14))
        }
        Tip::Spatter => {
            let drops: Vec<_> = (0..46)
                .map(|_| {
                    let (a, r) = (rng.unit() * std::f32::consts::TAU, rng.unit().powf(0.7) * 0.9);
                    (a.cos() * r, a.sin() * r, 0.015 + 0.1 * rng.unit().powi(4))
                })
                .collect();
            map(&mut |x, y, _| {
                let drop = |(dx, dy, r): &(f32, f32, f32)| (r - (x - dx).hypot(y - dy)) * 40.0 + 0.5;
                drops.iter().map(drop).fold(0.0, f32::max)
            })
        }
        Tip::Leaf => map(&mut |x, y, _| {
            let half = 0.42 * (1.0 - x * x).max(0.0).powf(0.8) * (1.0 - 0.35 * x);
            let vein = smoothstep((y.abs() - 0.015) / 0.03).max(smoothstep((x - 0.7) / 0.1));
            smoothstep((half - y.abs()) * 24.0) * lerp(0.45, 1.0, vein)
        }),
        Tip::Round | Tip::Square => unreachable!("these have no picture"),
    };
    Mips::new(n, data)
}

const GRAIN_SIDE: usize = 256;

/// The surface that is painted on.
#[derive(Clone, Copy)]
pub struct Surface {
    grain: Grain,
    scale: f32,
    /// From pixels to the picture of the surface.
    k: f32,
    level: Option<Level<'static>>,
}

impl Surface {
    pub fn new(grain: Grain, scale: f32) -> Self {
        static PAPER: OnceLock<Mips> = OnceLock::new();
        static CANVAS: OnceLock<Mips> = OnceLock::new();
        static SPECKLE: OnceLock<Mips> = OnceLock::new();
        let n = GRAIN_SIDE;
        let picture = match grain {
            Grain::None | Grain::Halftone | Grain::Lines => None,
            Grain::Paper => {
                Some(PAPER.get_or_init(|| Mips::new(n, layered(n, &[(24, 0.6), (64, 1.0), (128, 0.9)], 5))))
            }
            Grain::Canvas => Some(CANVAS.get_or_init(|| {
                let bumps = layered(n, &[(32, 1.0), (128, 1.0)], 9);
                let thread = |v: usize| (v as f32 * std::f32::consts::TAU / 8.0).sin() * 0.5 + 0.5;
                let weave = |i: usize| {
                    let (x, y) = (i % n, i / n);
                    let over = if (x / 8 + y / 8) % 2 == 0 { thread(x) } else { thread(y) };
                    over * 0.7 + bumps[i] * 0.3
                };
                Mips::new(n, (0..n * n).map(weave).collect())
            })),
            Grain::Speckle => {
                Some(SPECKLE.get_or_init(|| Mips::new(n, layered(n, &[(128, 1.0), (256, 1.4)], 31))))
            }
        };
        let scale = scale.max(0.05);
        let size = n as f32 * scale;
        Self { grain, scale, k: 1.0 / size, level: picture.map(|m| m.level(size)) }
    }

    /// How much paint stays at a pixel, from 0 to 1. `coverage` is what the brush brings.
    #[inline]
    pub fn takes(&self, x: f32, y: f32, coverage: f32) -> f32 {
        let height = || self.level.map_or(0.0, |l| l.sample(x * self.k, y * self.k, true));
        match self.grain {
            Grain::None => coverage,
            // Paint reaches the high parts of the surface first. More of it also fills the low parts.
            Grain::Paper | Grain::Canvas => coverage * smoothstep((height() + coverage * 1.15 - 0.9) / 0.35),
            Grain::Speckle => coverage * smoothstep((height() + coverage * 0.5 - 0.75) / 0.12),
            Grain::Halftone | Grain::Lines => {
                // Screens at 45 degrees. The size of the dots shows the strength.
                let k = std::f32::consts::FRAC_1_SQRT_2 / (8.0 * self.scale);
                let f = |v: f32| (v * std::f32::consts::PI).cos().abs();
                let (u, v) = ((x + y) * k, (x - y) * k);
                let height = if self.grain == Grain::Lines { f(u) } else { (f(u) + f(v)) / 2.0 };
                let dots = (height - (1.0 - coverage)) * 4.0 * self.scale.max(0.5);
                (dots + 0.5 * (coverage * 8.0).min(1.0)).clamp(0.0, 1.0)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tips_fill_their_square_and_nothing_else() {
        for t in Tip::ALL {
            let Some(m) = tip(t) else { continue };
            let (_, d) = &m.0[0];
            let mean = d.iter().sum::<f32>() / d.len() as f32;
            assert!((0.02..0.8).contains(&mean), "{t:?} {mean}");
            assert!(d.iter().any(|v| *v > 0.9), "{t:?} is too weak");
            assert_eq!(m.level(128.0).sample(-0.1, 0.5, false), 0.0);
        }
    }

    #[test]
    fn grain_follows_the_strength() {
        for g in Grain::ALL {
            let s = Surface::new(g, 1.0);
            let mean =
                |c: f32| (0..4096).map(|i| s.takes((i % 64) as f32, (i / 64) as f32, c)).sum::<f32>() / 4096.0;
            assert!(mean(0.0) < 0.01, "{g:?} paints without paint: {}", mean(0.0));
            assert!(mean(0.3) < mean(0.6) && mean(0.6) < mean(1.0), "{g:?}");
            assert!(mean(1.0) > 0.7, "{g:?} {}", mean(1.0));
        }
    }
}
