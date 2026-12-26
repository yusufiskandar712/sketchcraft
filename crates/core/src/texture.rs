//! Brush tips and grains. All of them are calculated here, none are pictures from elsewhere.

use crate::geom::{Rng, lerp, smoothstep};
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

    /// `u` and `v` go from 0 to 1. `size` is how many pixels the whole picture has on the canvas.
    pub fn sample(&self, u: f32, v: f32, size: f32, wrap: bool) -> f32 {
        let level = self.0.iter().rposition(|(n, _)| *n as f32 >= size).unwrap_or(0);
        let (n, d) = &self.0[level];
        let (x, y) = (u * *n as f32 - 0.5, v * *n as f32 - 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let get = |x: f32, y: f32| {
            let (x, y, n) = (x as i32, y as i32, *n as i32);
            if wrap {
                d[(y.rem_euclid(n) * n + x.rem_euclid(n)) as usize]
            } else if x < 0 || y < 0 || x >= n || y >= n {
                0.0
            } else {
                d[(y * n + x) as usize]
            }
        };
        let (fx, fy) = (x - x0, y - y0);
        lerp(
            lerp(get(x0, y0), get(x0 + 1.0, y0), fx),
            lerp(get(x0, y0 + 1.0), get(x0 + 1.0, y0 + 1.0), fx),
            fy,
        )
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

/// How much of the paper takes paint at a pixel, from 0 to 1. `coverage` is what the brush brings.
pub fn grain(g: Grain, x: f32, y: f32, scale: f32, coverage: f32) -> f32 {
    static PAPER: OnceLock<Mips> = OnceLock::new();
    static CANVAS: OnceLock<Mips> = OnceLock::new();
    static SPECKLE: OnceLock<Mips> = OnceLock::new();
    let scale = scale.max(0.05);
    let look = |m: &Mips| {
        let k = 1.0 / (GRAIN_SIDE as f32 * scale);
        m.sample(x * k, y * k, GRAIN_SIDE as f32 * scale, true)
    };
    // Paint reaches the high parts of the surface first. More of it also fills the low parts.
    let fill = |height: f32| smoothstep((height + coverage * 1.15 - 0.9) / 0.35);
    match g {
        Grain::None => coverage,
        Grain::Paper => {
            let m = PAPER.get_or_init(|| {
                Mips::new(GRAIN_SIDE, layered(GRAIN_SIDE, &[(24, 0.6), (64, 1.0), (128, 0.9)], 5))
            });
            coverage * fill(look(m))
        }
        Grain::Canvas => {
            let m = CANVAS.get_or_init(|| {
                let bumps = layered(GRAIN_SIDE, &[(32, 1.0), (128, 1.0)], 9);
                let thread = |v: usize| (v as f32 * std::f32::consts::TAU / 8.0).sin() * 0.5 + 0.5;
                let weave = |i: usize| {
                    let (x, y) = (i % GRAIN_SIDE, i / GRAIN_SIDE);
                    let over = if (x / 8 + y / 8) % 2 == 0 { thread(x) } else { thread(y) };
                    over * 0.7 + bumps[i] * 0.3
                };
                Mips::new(GRAIN_SIDE, (0..GRAIN_SIDE * GRAIN_SIDE).map(weave).collect())
            });
            coverage * fill(look(m))
        }
        Grain::Speckle => {
            let m = SPECKLE.get_or_init(|| {
                Mips::new(GRAIN_SIDE, layered(GRAIN_SIDE, &[(128, 1.0), (256, 1.4)], 31))
            });
            coverage * smoothstep((look(m) + coverage * 0.5 - 0.75) / 0.12)
        }
        Grain::Halftone | Grain::Lines => {
            // Screens at 45 degrees. The size of the dots shows the strength.
            let k = std::f32::consts::FRAC_1_SQRT_2 / (8.0 * scale);
            let f = |v: f32| (v * std::f32::consts::PI).cos().abs();
            let (u, v) = ((x + y) * k, (x - y) * k);
            let height = if g == Grain::Lines { f(u) } else { (f(u) + f(v)) / 2.0 };
            ((height - (1.0 - coverage)) * 4.0 * scale.max(0.5) + 0.5 * (coverage * 8.0).min(1.0)).clamp(0.0, 1.0)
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
            assert_eq!(m.sample(-0.1, 0.5, 128.0, false), 0.0);
        }
    }

    #[test]
    fn grain_follows_the_strength() {
        for g in Grain::ALL {
            let mean = |c: f32| {
                (0..4096).map(|i| grain(g, (i % 64) as f32, (i / 64) as f32, 1.0, c)).sum::<f32>() / 4096.0
            };
            assert!(mean(0.0) < 0.01, "{g:?} paints without paint: {}", mean(0.0));
            assert!(mean(0.3) < mean(0.6) && mean(0.6) < mean(1.0), "{g:?}");
            assert!(mean(1.0) > 0.7, "{g:?} {}", mean(1.0));
        }
    }
}
