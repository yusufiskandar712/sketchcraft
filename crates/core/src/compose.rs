//! Puts layers together to one picture.

use crate::blend::{Blend, put};
use crate::color::F4;
use crate::doc::{Content, Document, Layer, LayerMask};
use crate::geom::IRect;
use crate::tiles::{Pixels, TileMap, at, keys_in, tile_rect};
use rayon::prelude::*;

const UNIT: f32 = 1.0 / 65535.0;

/// The picture in `r`, multiplied by alpha, with the paper.
pub fn picture(doc: &Document, r: IRect) -> Vec<F4> {
    let mut buf = vec![paper(doc); r.area()];
    stack(&doc.layers, r, &mut buf);
    buf
}

fn paper(doc: &Document) -> F4 {
    doc.paper.map_or([0.0; 4], |c| [c[0], c[1], c[2], 1.0])
}

/// Only what these layers show, on nothing.
pub fn layers_only(layers: &[Layer], r: IRect) -> Vec<F4> {
    let mut buf = vec![[0.0; 4]; r.area()];
    stack(layers, r, &mut buf);
    buf
}

/// The same as [`layers_only`] for a large area, as tiles.
pub fn to_tiles(layers: &[Layer], area: IRect) -> Pixels {
    let mut out = Pixels::default();
    out.update(keys_in(area), |k, tile| {
        let r = tile_rect(k).intersect(area);
        let buf = layers_only(layers, r);
        for y in r.y0..r.y1 {
            let row = ((y - r.y0) * r.w()) as usize;
            for x in r.x0..r.x1 {
                tile[at(x, y)] = crate::color::to_px(buf[row + (x - r.x0) as usize]);
            }
        }
    });
    out
}

fn stack(layers: &[Layer], r: IRect, buf: &mut [F4]) {
    let mut i = 0;
    while i < layers.len() {
        let base = &layers[i];
        let clipped = layers[i + 1..].iter().take_while(|l| l.props.clip).count();
        let clips = &layers[i + 1..i + 1 + clipped];
        i += 1 + clipped;
        if !base.props.visible || base.props.opacity <= 0.0 {
            continue;
        }
        if !clips.iter().any(|l| l.props.visible) {
            one(base, r, buf, base.props.blend, base.props.opacity, false);
            continue;
        }
        // The clipped layers paint on the base alone. The result then goes down as one layer.
        let mut own = vec![[0.0; 4]; buf.len()];
        one(base, r, &mut own, Blend::Normal, 1.0, false);
        for l in clips.iter().filter(|l| l.props.visible) {
            one(l, r, &mut own, l.props.blend, l.props.opacity, true);
        }
        flat(&own, r, buf, base.props.blend, base.props.opacity, None, false);
    }
}

fn one(l: &Layer, r: IRect, buf: &mut [F4], blend: Blend, opacity: f32, keep: bool) {
    let mask = l.mask.as_ref().filter(|m| m.enabled);
    match &l.content {
        Content::Raster(p) => raster(p, r, buf, blend, opacity, mask, keep),
        Content::Group(c) if blend == Blend::PassThrough && !keep => {
            if opacity >= 1.0 && mask.is_none() {
                return stack(c, r, buf);
            }
            let mut with = buf.to_vec();
            stack(c, r, &mut with);
            each_row(r, |x, y, i| {
                let k = opacity * mask.map_or(1.0, |m| m.tiles.px(x, y) as f32 / 255.0);
                for c in 0..4 {
                    buf[i][c] += (with[i][c] - buf[i][c]) * k;
                }
            });
        }
        Content::Group(c) => flat(&layers_only(c, r), r, buf, blend, opacity, mask, keep),
    }
}

fn each_row(r: IRect, mut f: impl FnMut(i32, i32, usize)) {
    let mut i = 0;
    for y in r.y0..r.y1 {
        for x in r.x0..r.x1 {
            f(x, y, i);
            i += 1;
        }
    }
}

fn flat(src: &[F4], r: IRect, buf: &mut [F4], blend: Blend, opacity: f32, mask: Option<&LayerMask>, keep: bool) {
    each_row(r, |x, y, i| {
        let k = opacity * mask.map_or(1.0, |m| m.tiles.px(x, y) as f32 / 255.0);
        put(blend, keep, &mut buf[i], src[i].map(|v| v * k), x, y);
    });
}

fn raster(p: &Pixels, r: IRect, buf: &mut [F4], blend: Blend, opacity: f32, mask: Option<&LayerMask>, keep: bool) {
    let blend = if blend == Blend::PassThrough { Blend::Normal } else { blend };
    for key in keys_in(r) {
        let Some(tile) = p.get(key) else { continue };
        let part = tile_rect(key).intersect(r);
        let veil: Option<(&TileMap<u8>, _)> = mask.map(|m| (&m.tiles, m.tiles.get(key)));
        for y in part.y0..part.y1 {
            let src = &tile[at(part.x0, y)..][..part.w() as usize];
            let start = ((y - r.y0) * r.w() + part.x0 - r.x0) as usize;
            let dst = &mut buf[start..][..src.len()];
            for (i, (s, d)) in src.iter().zip(dst).enumerate() {
                if s[3] == 0 {
                    continue;
                }
                let mut k = opacity * UNIT;
                if let Some((m, t)) = &veil {
                    let v = t.map_or(m.blank, |t| t[at(part.x0, y) + i]);
                    k *= v as f32 / 255.0;
                }
                let s = [s[0] as f32 * k, s[1] as f32 * k, s[2] as f32 * k, s[3] as f32 * k];
                if blend == Blend::Normal && !keep {
                    let rest = 1.0 - s[3];
                    for c in 0..4 {
                        d[c] = s[c] + d[c] * rest;
                    }
                } else {
                    put(blend, keep, d, s, part.x0 + i as i32, y);
                }
            }
        }
    }
}

/// Side of a picture tile on the screen, without its border.
pub const VIEW: i32 = 256;
/// With a border of one pixel on each side, so that neighbours fit together when they are magnified.
pub const VIEW_FULL: usize = VIEW as usize + 2;
/// At this level one pixel of the view is as large as a tile.
pub const MAX_LEVEL: u32 = 7;

/// The two grays of the pattern that stands for transparency.
pub const CHECKER: [f32; 2] = [1.0, 0.86];

/// The pixels of a tile of the view with its border, counted on the view.
pub fn view_rect(tx: i32, ty: i32) -> IRect {
    let (x, y, full) = (tx * VIEW - 1, ty * VIEW - 1, VIEW_FULL as i32);
    IRect::new(x, y, x + full, y + full)
}

/// The pixels of the view that show something of `r`, which is on the canvas.
pub fn on_view(r: IRect, level: u32) -> IRect {
    if r.is_empty() {
        return IRect::EMPTY;
    }
    IRect::new(r.x0 >> level, r.y0 >> level, ((r.x1 - 1) >> level) + 1, ((r.y1 - 1) >> level) + 1)
}

/// The part `r` of the view, `1 << level` times smaller than the canvas, as opaque RGBA bytes.
/// Pixels outside of the canvas are transparent.
pub fn view(doc: &Document, level: u32, r: IRect) -> Vec<u8> {
    let level = level.min(MAX_LEVEL);
    // In strips, so that one large part also uses all cores.
    let rows = (128 >> level).max(1);
    let mut out = vec![0; r.area() * 4];
    out.par_chunks_mut((r.w().max(1) * rows * 4) as usize).enumerate().for_each(|(i, out)| {
        let y = r.y0 + i as i32 * rows;
        strip(doc, level, IRect::new(r.x0, y, r.x1, (y + rows).min(r.y1)), out);
    });
    out
}

fn strip(doc: &Document, level: u32, part: IRect, out: &mut [u8]) {
    let (n, width) = (1 << level, part.w() as usize);
    let area = IRect::new(part.x0 * n, part.y0 * n, part.x1 * n, part.y1 * n).intersect(doc.rect());
    let mut sum = vec![[0.0f32; 5]; part.area()];
    for key in keys_in(area) {
        let r = tile_rect(key).intersect(area);
        let buf = picture(doc, r);
        each_row(r, |x, y, i| {
            let s = &mut sum[((y >> level) - part.y0) as usize * width + ((x >> level) - part.x0) as usize];
            for c in 0..4 {
                s[c] += buf[i][c];
            }
            s[4] += 1.0;
        });
    }
    for (i, (s, o)) in sum.iter().zip(out.as_chunks_mut::<4>().0).enumerate() {
        if s[4] == 0.0 {
            continue;
        }
        let (x, y) = ((i % width) as i32 + part.x0, (i / width) as i32 + part.y0);
        let behind = CHECKER[(((x >> 3) + (y >> 3)) & 1) as usize] * (1.0 - s[3] / s[4]);
        for c in 0..3 {
            o[c] = ((s[c] / s[4] + behind).min(1.0) * 255.0 + 0.5) as u8;
        }
        o[3] = 255;
    }
}

/// The whole canvas made smaller to fit in `side`, as RGBA bytes that are not multiplied by alpha.
pub fn thumbnail(doc: &Document, layers: Option<&[Layer]>, side: u32) -> (u32, u32, Vec<u8>) {
    let k = (doc.width.max(doc.height) as f32 / side as f32).max(1.0);
    let (w, h) = (((doc.width as f32 / k) as u32).max(1), ((doc.height as f32 / k) as u32).max(1));
    // A few samples for each pixel are enough for a small picture.
    let steps = (k.ceil() as i32).min(4);
    let rows: Vec<u8> = (0..h)
        .into_par_iter()
        .flat_map_iter(|y| {
            let mut sum = vec![[0.0f32; 4]; w as usize];
            for step in 0..steps {
                let sy = ((y as f32 + (step as f32 + 0.5) / steps as f32) * k) as i32;
                let r = IRect::new(0, sy, doc.width as i32, sy + 1).intersect(doc.rect());
                if r.is_empty() {
                    continue;
                }
                let row = layers.map_or_else(|| picture(doc, r), |l| layers_only(l, r));
                for (x, s) in sum.iter_mut().enumerate() {
                    for step in 0..steps {
                        let sx = ((x as f32 + (step as f32 + 0.5) / steps as f32) * k) as usize;
                        let p = row[sx.min(row.len() - 1)];
                        (0..4).for_each(|c| s[c] += p[c]);
                    }
                }
            }
            sum.into_iter().flat_map(move |s| {
                let a = s[3] / (steps * steps) as f32;
                let [r, g, b] = crate::color::to_bytes(crate::color::unmultiply(s));
                [r, g, b, (a.min(1.0) * 255.0 + 0.5) as u8]
            })
        })
        .collect();
    (w, h, rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(doc: &mut Document, name: &str, r: IRect, c: [u16; 4]) -> Layer {
        let mut l = doc.raster(name);
        l.pixels_mut().unwrap().update(keys_in(r), |k, t| {
            let part = tile_rect(k).intersect(r);
            each_row(part, |x, y, _| t[at(x, y)] = c);
        });
        l
    }
    const RED: [u16; 4] = [65535, 0, 0, 65535];
    const BLUE: [u16; 4] = [0, 0, 65535, 65535];

    fn pixel(d: &Document, x: i32, y: i32) -> F4 {
        picture(d, IRect::new(x, y, x + 1, y + 1))[0]
    }

    #[test]
    fn clipping_masks_groups() {
        let mut d = Document::new(200, 200, 72.0, Some([1.0; 3]));
        let base = solid(&mut d, "base", IRect::new(0, 0, 100, 200), RED);
        let mut clip = solid(&mut d, "clip", IRect::new(0, 0, 200, 100), BLUE);
        clip.props.clip = true;
        d.layers = vec![base, clip];
        assert_eq!(pixel(&d, 10, 10), [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(pixel(&d, 10, 150), [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(pixel(&d, 150, 10), [1.0; 4], "the clipped layer does not show outside of its base");
        d.layers[0].props.opacity = 0.5;
        assert_eq!(pixel(&d, 10, 10), [0.5, 0.5, 1.0, 1.0], "the opacity of the base counts for both");
        d.layers[0].props.visible = false;
        assert_eq!(pixel(&d, 10, 10), [1.0; 4]);
    }

    #[test]
    fn layer_mask_hides() {
        let mut d = Document::new(200, 200, 72.0, Some([1.0; 3]));
        let all = d.rect();
        let mut l = solid(&mut d, "l", all, RED);
        let mut tiles = TileMap::new(255);
        tiles.tile_mut((0, 0)).fill(0);
        l.mask = Some(LayerMask { tiles, enabled: true });
        d.layers = vec![l];
        assert_eq!(pixel(&d, 5, 5), [1.0; 4]);
        assert_eq!(pixel(&d, 150, 5), [1.0, 0.0, 0.0, 1.0]);
        d.layers[0].mask.as_mut().unwrap().enabled = false;
        assert_eq!(pixel(&d, 5, 5), [1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn groups_pass_through_or_stand_alone() {
        let mut d = Document::new(50, 50, 72.0, Some([1.0, 1.0, 0.0]));
        let all = d.rect();
        let mut l = solid(&mut d, "l", all, BLUE);
        l.props.blend = Blend::Multiply;
        let g = d.layer("g", Content::Group(vec![l]));
        d.layers = vec![g];
        assert_eq!(pixel(&d, 5, 5), [0.0, 0.0, 0.0, 1.0], "blue times yellow");
        d.layers[0].props.opacity = 0.5;
        assert_eq!(pixel(&d, 5, 5), [0.5, 0.5, 0.0, 1.0]);
        d.layers[0].props = crate::doc::Props { blend: Blend::Normal, ..Default::default() };
        assert_eq!(pixel(&d, 5, 5), [0.0, 0.0, 1.0, 1.0], "alone in its group there is nothing to multiply with");
    }

    #[test]
    fn view_is_the_same_at_every_level() {
        let mut d = Document::new(600, 300, 72.0, None);
        let l = solid(&mut d, "l", IRect::new(0, 0, 256, 256), RED);
        d.layers = vec![l];
        for level in 0..=MAX_LEVEL {
            let t = view(&d, level, view_rect(0, 0));
            let first = (VIEW_FULL + 1) * 4;
            assert_eq!(&t[first..first + 4], [255, 0, 0, 255], "level {level}");
            assert_eq!(&t[..4], [0; 4], "the border outside of the canvas is transparent");
        }
        // Next to the painted square the pattern of transparency shows.
        let t = view(&d, 0, view_rect(1, 0));
        let first = (VIEW_FULL + 1) * 4;
        assert!(t[first] == t[first + 1] && t[first + 3] == 255);
        assert_eq!(&t[first - 4..first], [255, 0, 0, 255], "the border repeats the neighbour");
    }

    #[test]
    fn a_part_of_the_view_fits_into_the_whole() {
        let mut d = Document::new(900, 700, 72.0, None);
        let l = solid(&mut d, "l", IRect::new(130, 90, 611, 433), RED);
        d.layers = vec![l];
        for level in 0..4 {
            let whole = view_rect(0, 0);
            let all = view(&d, level, whole);
            // What a change of these pixels touches, and nothing else.
            let part = on_view(IRect::new(101, 77, 340, 205), level).intersect(whole);
            let some = view(&d, level, part);
            each_row(part, |x, y, i| {
                let at = ((y - whole.y0) * whole.w() + x - whole.x0) as usize;
                assert_eq!(some[i * 4..][..4], all[at * 4..][..4], "level {level}, {x} {y}");
            });
        }
        assert_eq!(on_view(IRect::new(-3, 4, 1, 8), 2), IRect::new(-1, 1, 1, 2));
    }

    #[test]
    fn thumbnails() {
        let mut d = Document::new(1000, 500, 72.0, None);
        let l = solid(&mut d, "l", IRect::new(0, 0, 500, 500), RED);
        d.layers = vec![l];
        let (w, h, px) = thumbnail(&d, None, 100);
        assert_eq!((w, h, px.len()), (100, 50, 20000));
        assert_eq!((&px[..4], &px[99 * 4..100 * 4]), (&[255, 0, 0, 255][..], &[0, 0, 0, 0][..]));
    }
}
