//! Pictures of other programs.

use crate::color::{to_px, unmultiply};
use crate::compose::picture;
use crate::doc::{Document, check_size};
use crate::geom::IRect;
use crate::tiles::{Pixels, at, keys_in, tile_rect};
use image::{DynamicImage, ImageDecoder, ImageEncoder, ImageReader};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::io::Cursor;

/// Endings of files that can be opened.
pub const READABLE: [&str; 8] = ["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Png,
    Jpeg,
    WebP,
    Tiff,
    Bmp,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Png, Kind::Jpeg, Kind::WebP, Kind::Tiff, Kind::Bmp];

    pub fn name(self) -> &'static str {
        ["PNG", "JPEG", "WebP (lossless)", "TIFF", "BMP"][self as usize]
    }
    pub fn extension(self) -> &'static str {
        ["png", "jpg", "webp", "tif", "bmp"][self as usize]
    }
    pub fn has_alpha(self) -> bool {
        matches!(self, Kind::Png | Kind::WebP | Kind::Tiff)
    }
    pub fn has_depth(self) -> bool {
        matches!(self, Kind::Png | Kind::Tiff)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Export {
    pub kind: Kind,
    /// 1 to 100, for JPEG.
    pub quality: u8,
    /// Leaves out the paper.
    pub transparent: bool,
    /// 16 bits for each channel.
    pub deep: bool,
    /// Part of the original size, up to 4.
    pub scale: f32,
}

impl Default for Export {
    fn default() -> Self {
        Self { kind: Kind::Png, quality: 90, transparent: false, deep: false, scale: 1.0 }
    }
}

/// Reads a picture. Colors that are not sRGB are not converted; the second value says so.
pub fn open(data: &[u8]) -> Result<(u32, u32, Pixels, Option<String>), String> {
    let fail = |e: &dyn std::fmt::Display| format!("This picture cannot be read: {e}");
    let mut reader = ImageReader::new(Cursor::new(data)).with_guessed_format().map_err(|e| fail(&e))?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(1 << 30);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|e| fail(&e))?;
    let (w, h) = decoder.dimensions();
    check_size(w, h)?;
    let profile = decoder.icc_profile().ok().flatten().filter(|p| !p.is_empty());
    let turn = decoder.orientation().map_err(|e| fail(&e))?;
    let mut img = DynamicImage::from_decoder(decoder).map_err(|e| fail(&e))?;
    img.apply_orientation(turn);
    // Most profiles are sRGB under one of its names.
    let foreign = profile.filter(|p| !p.windows(4).any(|w| w == b"sRGB" || w == b"s\0R\0"));
    let note = foreign.map(|_| "The picture has its own color profile. Its colors were read as sRGB.".to_owned());
    let img = img.into_rgba16();
    let (w, h) = img.dimensions();
    Ok((w, h, from_straight(w, h, img.as_raw()), note))
}

/// From RGBA that is not multiplied by alpha.
fn from_straight(w: u32, h: u32, raw: &[u16]) -> Pixels {
    let area = IRect::new(0, 0, w as i32, h as i32);
    let mut out = Pixels::default();
    out.update(keys_in(area), |k, tile| {
        let r = tile_rect(k).intersect(area);
        for y in r.y0..r.y1 {
            for x in r.x0..r.x1 {
                let i = (y as usize * w as usize + x as usize) * 4;
                let a = raw[i + 3];
                let m = |v: u16| ((v as u32 * a as u32 + 32767) / 65535) as u16;
                tile[at(x, y)] = [m(raw[i]), m(raw[i + 1]), m(raw[i + 2]), a];
            }
        }
    });
    out
}

/// From RGBA bytes that are not multiplied by alpha.
pub fn from_rgba8(w: u32, h: u32, raw: &[u8]) -> Pixels {
    from_straight(w, h, &raw.iter().map(|v| *v as u16 * 257).collect::<Vec<_>>())
}

/// The file for a drawing. The drawing itself does not change.
pub fn export(doc: &Document, how: Export) -> Result<Vec<u8>, String> {
    let scale = if how.scale.is_finite() { how.scale.clamp(0.01, 4.0) } else { 1.0 };
    let mut doc = doc.clone();
    if how.transparent && how.kind.has_alpha() {
        doc.paper = None;
    } else if !how.kind.has_alpha() && doc.paper.is_none() {
        // These files cannot be transparent.
        doc.paper = Some([1.0; 3]);
    }
    let size = |v: u32| ((v as f32 * scale).round() as u32).max(1);
    let (w, h) = (size(doc.width), size(doc.height));
    check_size(w, h)?;
    if (w, h) != (doc.width, doc.height) {
        let mut flat = Document::new(doc.width, doc.height, doc.ppi, None);
        let tiles = crate::compose::to_tiles(&doc.layers, doc.rect());
        *flat.layers[0].pixels_mut().expect("a new layer can be painted on") = tiles;
        flat.paper = doc.paper;
        doc = crate::edit::resized(&flat, w, h);
    }
    let ppi = doc.ppi * scale;
    let rows = |alpha: bool, deep: bool| -> Vec<u8> {
        let one = |y: i32| {
            let line = picture(&doc, IRect::new(0, y, w as i32, y + 1));
            let mut out = Vec::with_capacity(w as usize * 8);
            for p in line {
                let c = unmultiply(p);
                let all = [c[0], c[1], c[2], p[3]];
                for v in &all[..if alpha { 4 } else { 3 }] {
                    if deep {
                        out.extend(to_px([*v; 4])[0].to_ne_bytes());
                    } else {
                        out.push((v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
                    }
                }
            }
            out
        };
        (0..h as i32).into_par_iter().flat_map_iter(one).collect()
    };
    let deep = how.deep && how.kind.has_depth();
    let fail = |e: image::ImageError| format!("The picture could not be made: {e}");
    let mut out = Vec::new();
    match how.kind {
        Kind::Png => return png(&rows(true, deep), w, h, ppi, deep),
        Kind::Jpeg => {
            let mut e = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, how.quality.clamp(1, 100));
            e.set_pixel_density(image::codecs::jpeg::PixelDensity::dpi(ppi.round().clamp(1.0, 65535.0) as u16));
            e.write_image(&rows(false, false), w, h, image::ExtendedColorType::Rgb8).map_err(fail)?;
        }
        Kind::WebP => image::codecs::webp::WebPEncoder::new_lossless(&mut out)
            .write_image(&rows(true, false), w, h, image::ExtendedColorType::Rgba8)
            .map_err(fail)?,
        Kind::Tiff => {
            let kind = if deep { image::ExtendedColorType::Rgba16 } else { image::ExtendedColorType::Rgba8 };
            image::codecs::tiff::TiffEncoder::new(Cursor::new(&mut out))
                .write_image(&rows(true, deep), w, h, kind)
                .map_err(fail)?;
        }
        Kind::Bmp => image::codecs::bmp::BmpEncoder::new(&mut out)
            .write_image(&rows(false, false), w, h, image::ExtendedColorType::Rgb8)
            .map_err(fail)?,
    }
    Ok(out)
}

/// RGBA bytes that are not multiplied by alpha.
pub fn png8(rgba: &[u8], w: u32, h: u32, ppi: f32) -> Result<Vec<u8>, String> {
    png(rgba, w, h, ppi, false)
}

/// `deep` pixels are in the byte order of this computer.
fn png(rgba: &[u8], w: u32, h: u32, ppi: f32, deep: bool) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(if deep { png::BitDepth::Sixteen } else { png::BitDepth::Eight });
    e.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let per_meter = (ppi / 0.0254).round().max(1.0) as u32;
    e.set_pixel_dims(Some(png::PixelDimensions { xppu: per_meter, yppu: per_meter, unit: png::Unit::Meter }));
    let swapped: Vec<u8>;
    let data = if deep {
        swapped = rgba.as_chunks::<2>().0.iter().flat_map(|b| u16::from_ne_bytes([b[0], b[1]]).to_be_bytes()).collect();
        &swapped
    } else {
        rgba
    };
    let mut writer = e.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(data).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn half_red() -> Document {
        let mut d = Document::new(140, 20, 300.0, Some([1.0; 3]));
        d.layers[0].pixels_mut().unwrap().tile_mut((0, 0)).fill([32768, 0, 0, 32768]);
        d
    }

    #[test]
    fn every_kind_can_be_read_again() {
        for kind in Kind::ALL {
            for deep in [false, true] {
                let data = export(&half_red(), Export { kind, deep, ..Export::default() }).unwrap();
                let (w, h, p, note) = open(&data).unwrap();
                assert_eq!((w, h, note), (140, 20, None), "{kind:?}");
                let c = p.px(5, 5);
                assert!(c[0] > 64000 && (c[1] as i32 - 32768).abs() < 700, "{kind:?} {c:?}");
                assert!(p.px(135, 5).iter().all(|v| *v > 64500), "{kind:?}");
            }
        }
    }

    #[test]
    fn transparency_and_scale() {
        let how = Export { transparent: true, deep: true, ..Export::default() };
        let (_, _, p, _) = open(&export(&half_red(), how).unwrap()).unwrap();
        assert_eq!(p.px(135, 5), [0; 4]);
        assert_eq!(p.px(5, 5), [32768, 0, 0, 32768]);
        let (w, h, p, _) = open(&export(&half_red(), Export { scale: 0.5, ..how }).unwrap()).unwrap();
        assert_eq!((w, h), (70, 10));
        assert_eq!(p.px(5, 5)[3], 32768);
        // Without paper and without alpha the background is white.
        let mut d = half_red();
        d.paper = None;
        let (_, _, p, _) = open(&export(&d, Export { kind: Kind::Bmp, ..Export::default() }).unwrap()).unwrap();
        assert_eq!(p.px(135, 5), [65535; 4]);
    }

    #[test]
    fn png_knows_its_resolution() {
        let data = export(&half_red(), Export::default()).unwrap();
        let reader = png::Decoder::new(Cursor::new(&data)).read_info().unwrap();
        assert_eq!(reader.info().pixel_dims.unwrap().xppu, 11811);
    }

    #[test]
    fn broken_pictures() {
        assert!(open(b"").is_err() && open(b"hello").is_err());
        let good = export(&half_red(), Export::default()).unwrap();
        assert!(open(&good[..good.len() / 2]).is_err());
    }
}
