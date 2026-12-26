//! Pushes pixels around with a brush. A coarse grid remembers where each place gets its color from, so the
//! picture is only read once and does not get blurry with every touch.

use crate::geom::{IRect, P2, lerp, p2, smoothstep};
use crate::mask::Mask;
use crate::tiles::Pixels;
use crate::warp::displace;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Push,
    TwirlRight,
    TwirlLeft,
    Pucker,
    Bloat,
    Restore,
}

impl Mode {
    pub const ALL: [Mode; 6] =
        [Mode::Push, Mode::TwirlRight, Mode::TwirlLeft, Mode::Pucker, Mode::Bloat, Mode::Restore];

    pub fn name(self) -> &'static str {
        ["Push", "Twirl right", "Twirl left", "Pucker", "Bloat", "Restore"][self as usize]
    }
}

const CELL: i32 = 4;

pub struct Liquify {
    source: Pixels,
    area: IRect,
    w: i32,
    h: i32,
    /// From a corner of the grid to the place where its color comes from.
    offsets: Vec<P2>,
    /// What is not selected stays where it is.
    selection: Option<Arc<Mask>>,
    pub touched: bool,
}

impl Liquify {
    pub fn new(source: Pixels, area: IRect, selection: Option<Arc<Mask>>) -> Self {
        let (w, h) = (area.w() / CELL + 2, area.h() / CELL + 2);
        Self { source, area, w, h, offsets: vec![P2::default(); (w * h) as usize], selection, touched: false }
    }

    fn offset(&self, x: f32, y: f32) -> P2 {
        let gx = ((x - self.area.x0 as f32) / CELL as f32).clamp(0.0, (self.w - 1) as f32);
        let gy = ((y - self.area.y0 as f32) / CELL as f32).clamp(0.0, (self.h - 1) as f32);
        let (ix, iy) = ((gx as i32).min(self.w - 2), (gy as i32).min(self.h - 2));
        let (fx, fy) = (gx - ix as f32, gy - iy as f32);
        let get = |x: i32, y: i32| self.offsets[(y * self.w + x) as usize];
        get(ix, iy).lerp(get(ix + 1, iy), fx).lerp(get(ix, iy + 1).lerp(get(ix + 1, iy + 1), fx), fy)
    }

    /// One touch at `at` that came from `at - moved`. Returns what has to be drawn again.
    pub fn touch(&mut self, mode: Mode, at: P2, moved: P2, radius: f32, strength: f32) -> IRect {
        let reach = IRect::around([at - p2(radius, radius), at + p2(radius, radius)]);
        let cell = |v: i32, from: i32| (v - from).div_euclid(CELL);
        let xs = cell(reach.x0, self.area.x0).max(0)..=(cell(reach.x1, self.area.x0) + 1).min(self.w - 1);
        let ys = cell(reach.y0, self.area.y0).max(0)..=(cell(reach.y1, self.area.y0) + 1).min(self.h - 1);
        let mut new = Vec::new();
        for gy in ys {
            for gx in xs.clone() {
                let p = p2((self.area.x0 + gx * CELL) as f32, (self.area.y0 + gy * CELL) as f32);
                let d = p - at;
                let f = smoothstep(1.0 - d.len() / radius) * strength;
                if f <= 0.0 {
                    continue;
                }
                let i = (gy * self.w + gx) as usize;
                // Where this place looks now, relative to where it looked before.
                let look = match mode {
                    Mode::Push => moved * -f,
                    Mode::TwirlRight => d.rot(-0.12 * f) - d,
                    Mode::TwirlLeft => d.rot(0.12 * f) - d,
                    Mode::Pucker => d * (0.08 * f),
                    Mode::Bloat => d * (-0.08 * f),
                    Mode::Restore => {
                        new.push((i, self.offsets[i] * lerp(1.0, 0.8, f)));
                        continue;
                    }
                };
                new.push((i, look + self.offset(p.x + look.x, p.y + look.y)));
            }
        }
        self.touched |= !new.is_empty();
        new.into_iter().for_each(|(i, v)| self.offsets[i] = v);
        reach.grow(CELL).intersect(self.area)
    }

    /// Draws a part of the changed picture.
    pub fn draw(&self, out: &mut Pixels, part: IRect) {
        displace(out, &self.source, part.intersect(self.area), |x, y| {
            let c = p2(x as f32 + 0.5, y as f32 + 0.5);
            let o = self.offset(c.x, c.y) * self.selection.as_ref().map_or(1.0, |m| m.part(x, y));
            (o.x.abs() + o.y.abs() > 0.01).then(|| c + o)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiles::at;

    /// A dot at 60,60.
    fn dot() -> Pixels {
        let mut p = Pixels::default();
        for y in 56..64 {
            for x in 56..64 {
                p.tile_mut((0, 0))[at(x, y)] = [65535; 4];
            }
        }
        p
    }

    #[test]
    fn push_moves_and_restore_brings_back() {
        let area = IRect::new(0, 0, 200, 200);
        let mut l = Liquify::new(dot(), area, None);
        let mut out = dot();
        for i in 0..10 {
            let r = l.touch(Mode::Push, p2(60.0 + i as f32 * 2.0, 60.0), p2(2.0, 0.0), 40.0, 1.0);
            l.draw(&mut out, r);
        }
        let b = out.bounds();
        let center = (b.x0 + b.x1) / 2;
        assert!((70..85).contains(&center), "{b:?}");
        for _ in 0..200 {
            let r = l.touch(Mode::Restore, p2(70.0, 60.0), P2::default(), 80.0, 1.0);
            l.draw(&mut out, r);
        }
        assert_eq!(out.bounds(), dot().bounds());
    }

    #[test]
    fn bloat_grows_and_pucker_shrinks() {
        for (mode, larger) in [(Mode::Bloat, true), (Mode::Pucker, false)] {
            let mut l = Liquify::new(dot(), IRect::new(0, 0, 128, 128), None);
            let mut out = dot();
            for _ in 0..6 {
                let r = l.touch(mode, p2(60.0, 60.0), P2::default(), 50.0, 1.0);
                l.draw(&mut out, r);
            }
            let sum = |p: &Pixels| p.iter().flat_map(|(_, t)| t.iter().map(|p| p[3] as u64)).sum::<u64>();
            assert_eq!(sum(&out) > sum(&dot()), larger, "{mode:?}");
        }
    }
}
