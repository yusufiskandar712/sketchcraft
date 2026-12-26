//! Moves pixels to other places: transformations, resizing and distortion.

use crate::color::{F4, from_px, to_px};
use crate::geom::{IRect, Mat3, P2, lerp, p2};
use crate::tiles::{Px, TILE, TileMap, at, keys_in, tile_rect};

/// A value that can be mixed with its neighbours.
pub trait Texel: Copy + PartialEq + Send + Sync {
    fn load(self) -> F4;
    fn store(v: F4) -> Self;
}

impl Texel for Px {
    fn load(self) -> F4 {
        from_px(self)
    }
    fn store(v: F4) -> Self {
        to_px(v)
    }
}

impl Texel for u8 {
    fn load(self) -> F4 {
        [self as f32, 0.0, 0.0, 0.0]
    }
    fn store(v: F4) -> Self {
        (v[0] + 0.5).clamp(0.0, 255.0) as u8
    }
}

/// Reads many pixels that are close to each other, without looking for the tile each time.
struct Reader<'a, P: Texel> {
    map: &'a TileMap<P>,
    key: (i32, i32),
    tile: Option<&'a std::sync::Arc<[P]>>,
}

impl<'a, P: Texel> Reader<'a, P> {
    fn new(map: &'a TileMap<P>) -> Self {
        Self { map, key: (i32::MIN, 0), tile: None }
    }
    fn px(&mut self, x: i32, y: i32) -> P {
        let key = (x.div_euclid(TILE), y.div_euclid(TILE));
        if key != self.key {
            (self.key, self.tile) = (key, self.map.get(key));
        }
        self.tile.map_or(self.map.blank, |t| t[at(x, y)])
    }
    /// `p` counts from the corner of the first pixel, not from its center.
    fn smooth(&mut self, p: P2) -> F4 {
        let (x, y) = (p.x - 0.5, p.y - 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (x0, y0) = (x0 as i32, y0 as i32);
        // Pixels that stay on the grid keep their exact value.
        if fx < 1e-3 && fy < 1e-3 {
            return self.px(x0, y0).load();
        }
        let [a, b, c, d] = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| self.px(x0 + dx, y0 + dy).load());
        std::array::from_fn(|i| lerp(lerp(a[i], b[i], fx), lerp(c[i], d[i], fx), fy))
    }
}

/// Fast is for the moment while something is dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Fast,
    Best,
}

/// The picture after the map `m`. Only `inside` is kept.
pub fn transform<P: Texel>(src: &TileMap<P>, m: &Mat3, inside: IRect, quality: Quality) -> TileMap<P> {
    let mut out = TileMap::new(src.blank);
    let Some(back) = m.inverse() else { return out };
    let from = src.bounds();
    if from.is_empty() {
        return out;
    }
    let target = IRect::around(from.corners().map(|c| m.apply(c))).grow(1).intersect(inside);
    // What is made smaller is an average of all pixels that go into one.
    let step = |p: P2| {
        let o = back.apply(p);
        back.apply(p + p2(1.0, 0.0)).dist(o).max(back.apply(p + p2(0.0, 1.0)).dist(o))
    };
    let center = p2((target.x0 + target.x1) as f32 / 2.0, (target.y0 + target.y1) as f32 / 2.0);
    let n = if quality == Quality::Fast { 1 } else { step(center).round().clamp(1.0, 8.0) as i32 };
    let keep = from.grow(1);
    out.update(keys_in(target), |k, tile| {
        let mut read = Reader::new(src);
        let r = tile_rect(k).intersect(target);
        for y in r.y0..r.y1 {
            for x in r.x0..r.x1 {
                let mut sum = [0.0f32; 4];
                for i in 0..n * n {
                    let sub = |v: i32| (v as f32 + 0.5) / n as f32;
                    let p = back.apply(p2(x as f32 + sub(i % n), y as f32 + sub(i / n)));
                    let near = p.is_finite() && keep.contains(p.x.floor() as i32, p.y.floor() as i32);
                    let v = if !near {
                        src.blank.load()
                    } else if quality == Quality::Fast {
                        read.px(p.x.floor() as i32, p.y.floor() as i32).load()
                    } else {
                        read.smooth(p)
                    };
                    (0..4).for_each(|c| sum[c] += v[c]);
                }
                tile[at(x, y)] = P::store(sum.map(|v| v / (n * n) as f32));
            }
        }
    });
    out
}

/// The picture where every pixel comes from `source(x, y)`, for the tiles in `area`.
pub fn displace<P: Texel>(
    out: &mut TileMap<P>,
    src: &TileMap<P>,
    area: IRect,
    source: impl Fn(i32, i32) -> Option<P2> + Sync,
) {
    out.update(keys_in(area), |k, tile| {
        let mut read = Reader::new(src);
        let r = tile_rect(k).intersect(area);
        for y in r.y0..r.y1 {
            for x in r.x0..r.x1 {
                tile[at(x, y)] = match source(x, y) {
                    None => read.px(x, y),
                    Some(p) => P::store(read.smooth(p)),
                };
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiles::Pixels;

    fn picture() -> Pixels {
        let mut p = Pixels::default();
        displace(&mut p, &Pixels::default(), IRect::new(0, 0, 200, 100), |_, _| None);
        p.update(keys_in(IRect::new(0, 0, 200, 100)), |k, t| {
            let r = tile_rect(k).intersect(IRect::new(0, 0, 200, 100));
            for y in r.y0..r.y1 {
                for x in r.x0..r.x1 {
                    t[at(x, y)] = [(x * 300) as u16, (y * 600) as u16, 0, 65535];
                }
            }
        });
        p
    }
    const ALL: IRect = IRect::new(-1000, -1000, 1000, 1000);

    #[test]
    fn whole_moves_and_flips_lose_nothing() {
        let p = picture();
        let moved = transform(&p, &Mat3::translate(p2(33.0, -7.0)), ALL, Quality::Best);
        assert_eq!(moved.bounds(), IRect::new(33, -7, 233, 93));
        assert_eq!(moved.px(33 + 150, -7 + 60), p.px(150, 60));
        let flip = Mat3::scale(-1.0, 1.0).around(p2(100.0, 50.0));
        let once = transform(&p, &flip, ALL, Quality::Best);
        assert_eq!(once.px(199, 10), p.px(0, 10));
        let twice = transform(&once, &flip, ALL, Quality::Best);
        for (x, y) in [(0, 0), (199, 99), (128, 64), (127, 3)] {
            assert_eq!(twice.px(x, y), p.px(x, y));
        }
        let turn = Mat3::rotate(std::f64::consts::FRAC_PI_2);
        let turned = transform(&p, &turn, ALL, Quality::Best);
        assert_eq!(turned.bounds(), IRect::new(-100, 0, 0, 200));
        assert_eq!(turned.px(-1, 150), p.px(150, 0));
    }

    #[test]
    fn smaller_is_an_average() {
        let mut p = Pixels::default();
        for y in 0..100 {
            for x in 0..100 {
                let v = if (x + y) % 2 == 0 { 65535 } else { 0 };
                p.tile_mut((0, 0))[at(x, y)] = [v, v, v, 65535];
            }
        }
        let small = transform(&p, &Mat3::scale(0.25, 0.25), ALL, Quality::Best);
        let v = small.px(12, 12)[0];
        assert!((30000..36000).contains(&v), "{v}");
    }

    #[test]
    fn stays_inside() {
        let moved = transform(&picture(), &Mat3::translate(p2(150.0, 0.0)), IRect::new(0, 0, 200, 100), Quality::Best);
        assert_eq!(moved.bounds(), IRect::new(150, 0, 200, 100));
    }

    #[test]
    fn masks_too() {
        let mut m = TileMap::new(255u8);
        m.tile_mut((0, 0))[at(5, 5)] = 0;
        let m = transform(&m, &Mat3::translate(p2(10.0, 0.0)), ALL, Quality::Best);
        assert_eq!((m.px(15, 5), m.px(5, 5), m.px(500, 5)), (0, 255, 255));
    }
}
