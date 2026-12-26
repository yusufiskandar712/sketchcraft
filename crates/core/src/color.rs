//! Colors as people choose them, and their conversion to pixels.

use crate::tiles::Px;
use serde::{Deserialize, Serialize};

pub const MAX: f32 = 65535.0;

/// Red, green and blue from 0 to 1, sRGB encoded, not multiplied by alpha.
pub type Rgb = [f32; 3];
/// The same with alpha, multiplied by alpha.
pub type F4 = [f32; 4];

pub fn to_px(c: F4) -> Px {
    c.map(|v| (v.clamp(0.0, 1.0) * MAX + 0.5) as u16)
}
pub fn from_px(p: Px) -> F4 {
    p.map(|v| v as f32 * (1.0 / MAX))
}
/// The color of a pixel without alpha. Black where nothing is painted.
pub fn unmultiply(c: F4) -> Rgb {
    if c[3] <= 0.0 { [0.0; 3] } else { [c[0] / c[3], c[1] / c[3], c[2] / c[3]].map(|v| v.min(1.0)) }
}
pub fn multiply(c: Rgb, a: f32) -> F4 {
    [c[0] * a, c[1] * a, c[2] * a, a]
}
pub fn to_bytes(c: Rgb) -> [u8; 3] {
    c.map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)
}

/// Hue, saturation and brightness, each from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

impl Hsv {
    pub fn rgb(self) -> Rgb {
        let h = self.h.rem_euclid(1.0) * 6.0;
        let f = |n: f32| {
            let k = (n + h) % 6.0;
            self.v - self.v * self.s * k.min(4.0 - k).clamp(0.0, 1.0)
        };
        [f(5.0), f(3.0), f(1.0)]
    }

    /// `old` supplies the hue of grays and the saturation of black, which the color itself does not have.
    pub fn from_rgb(c: Rgb, old: Hsv) -> Self {
        let v = c[0].max(c[1]).max(c[2]);
        let d = v - c[0].min(c[1]).min(c[2]);
        if v <= 0.0 {
            return Hsv { v: 0.0, ..old };
        }
        if d <= 0.0 {
            return Hsv { h: old.h, s: 0.0, v };
        }
        let h = if v == c[0] {
            ((c[1] - c[2]) / d).rem_euclid(6.0)
        } else if v == c[1] {
            (c[2] - c[0]) / d + 2.0
        } else {
            (c[0] - c[1]) / d + 4.0
        };
        Hsv { h: h / 6.0, s: d / v, v }
    }
}

pub fn hex(c: Rgb) -> String {
    let [r, g, b] = to_bytes(c);
    format!("{r:02X}{g:02X}{b:02X}")
}

/// Accepts `RGB` and `RRGGBB`, with or without `#`.
pub fn parse_hex(text: &str) -> Option<Rgb> {
    let t = text.trim().trim_start_matches('#');
    if !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let long = match t.len() {
        3 => t.chars().flat_map(|c| [c, c]).collect(),
        6 => t.to_owned(),
        _ => return None,
    };
    let n = u32::from_str_radix(&long, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8].map(|v| v as f32 / 255.0))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Harmony {
    Complementary,
    Analogous,
    Triadic,
    Split,
}

impl Harmony {
    pub const ALL: [Self; 4] = [Self::Complementary, Self::Analogous, Self::Triadic, Self::Split];

    pub fn name(self) -> &'static str {
        ["Complementary", "Analogous", "Triadic", "Split complementary"][self as usize]
    }
    pub fn colors(self, c: Hsv) -> Vec<Hsv> {
        let turns: &[f32] = match self {
            Self::Complementary => &[0.0, 0.5],
            Self::Analogous => &[-1.0 / 6.0, -1.0 / 12.0, 0.0, 1.0 / 12.0, 1.0 / 6.0],
            Self::Triadic => &[0.0, 1.0 / 3.0, 2.0 / 3.0],
            Self::Split => &[0.0, 5.0 / 12.0, 7.0 / 12.0],
        };
        turns.iter().map(|t| Hsv { h: (c.h + t).rem_euclid(1.0), ..c }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_round_trip() {
        for i in 0..512 {
            let c = [i & 7, i >> 3 & 7, i >> 6].map(|v| v as f32 / 7.0);
            let back = Hsv::from_rgb(c, Hsv { h: 0.3, s: 0.2, v: 0.1 }).rgb();
            assert!(c.iter().zip(back).all(|(a, b)| (a - b).abs() < 1e-5), "{c:?} {back:?}");
        }
    }

    #[test]
    fn gray_keeps_the_hue() {
        let old = Hsv { h: 0.6, s: 0.5, v: 0.5 };
        assert_eq!(Hsv::from_rgb([0.5; 3], old), Hsv { h: 0.6, s: 0.0, v: 0.5 });
        assert_eq!(Hsv::from_rgb([0.0; 3], old), Hsv { h: 0.6, s: 0.5, v: 0.0 });
    }

    #[test]
    fn hex_text() {
        assert_eq!(hex(parse_hex("#1fa88e").unwrap()), "1FA88E");
        assert_eq!(parse_hex("f00"), Some([1.0, 0.0, 0.0]));
        for bad in ["", "12", "GGGGGG", "1234567", "€€"] {
            assert_eq!(parse_hex(bad), None);
        }
    }
}
