//! Blend modes. Sources of the formulas: W3C Compositing and Blending Level 1 for the modes that it
//! defines, and the commonly published definitions for the others (docs/SOURCE_PROVENANCE.md).

use crate::color::{F4, Rgb};
use crate::geom::hash2;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Blend {
    /// Only for groups: the layers inside blend with what is below the group.
    PassThrough,
    #[default]
    Normal,
    Dissolve,
    Darken,
    Multiply,
    ColorBurn,
    LinearBurn,
    DarkerColor,
    Lighten,
    Screen,
    ColorDodge,
    LinearDodge,
    LighterColor,
    Overlay,
    SoftLight,
    HardLight,
    VividLight,
    LinearLight,
    PinLight,
    HardMix,
    Difference,
    Exclusion,
    Subtract,
    Divide,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

use Blend::*;

impl Blend {
    /// Every mode of a painted layer, in groups that belong together in a menu.
    pub const GROUPS: [&[Blend]; 6] = [
        &[Normal, Dissolve],
        &[Darken, Multiply, ColorBurn, LinearBurn, DarkerColor],
        &[Lighten, Screen, ColorDodge, LinearDodge, LighterColor],
        &[Overlay, SoftLight, HardLight, VividLight, LinearLight, PinLight, HardMix],
        &[Difference, Exclusion, Subtract, Divide],
        &[Hue, Saturation, Color, Luminosity],
    ];

    pub fn name(self) -> &'static str {
        match self {
            PassThrough => "Pass through",
            Normal => "Normal",
            Dissolve => "Dissolve",
            Darken => "Darken",
            Multiply => "Multiply",
            ColorBurn => "Color burn",
            LinearBurn => "Linear burn",
            DarkerColor => "Darker color",
            Lighten => "Lighten",
            Screen => "Screen",
            ColorDodge => "Color dodge",
            LinearDodge => "Linear dodge (add)",
            LighterColor => "Lighter color",
            Overlay => "Overlay",
            SoftLight => "Soft light",
            HardLight => "Hard light",
            VividLight => "Vivid light",
            LinearLight => "Linear light",
            PinLight => "Pin light",
            HardMix => "Hard mix",
            Difference => "Difference",
            Exclusion => "Exclusion",
            Subtract => "Subtract",
            Divide => "Divide",
            Hue => "Hue",
            Saturation => "Saturation",
            Color => "Color",
            Luminosity => "Luminosity",
        }
    }
}

fn lum(c: Rgb) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}
fn min3(c: Rgb) -> f32 {
    c[0].min(c[1]).min(c[2])
}
fn max3(c: Rgb) -> f32 {
    c[0].max(c[1]).max(c[2])
}
fn sat(c: Rgb) -> f32 {
    max3(c) - min3(c)
}
fn set_lum(c: Rgb, l: f32) -> Rgb {
    let d = l - lum(c);
    let c = c.map(|v| v + d);
    let (l, n, x) = (lum(c), min3(c), max3(c));
    if n < 0.0 {
        c.map(|v| l + (v - l) * l / (l - n))
    } else if x > 1.0 {
        c.map(|v| l + (v - l) * (1.0 - l) / (x - l))
    } else {
        c
    }
}
fn set_sat(c: Rgb, s: f32) -> Rgb {
    let (n, d) = (min3(c), sat(c));
    if d <= 0.0 { [0.0; 3] } else { c.map(|v| (v - n) * s / d) }
}

fn burn(b: f32, s: f32) -> f32 {
    if b >= 1.0 {
        1.0
    } else if s <= 0.0 {
        0.0
    } else {
        1.0 - ((1.0 - b) / s).min(1.0)
    }
}
fn dodge(b: f32, s: f32) -> f32 {
    if b <= 0.0 {
        0.0
    } else if s >= 1.0 {
        1.0
    } else {
        (b / (1.0 - s)).min(1.0)
    }
}
fn hard_light(b: f32, s: f32) -> f32 {
    if s <= 0.5 { 2.0 * b * s } else { 1.0 - 2.0 * (1.0 - b) * (1.0 - s) }
}
fn soft_light(b: f32, s: f32) -> f32 {
    if s <= 0.5 {
        b - (1.0 - 2.0 * s) * b * (1.0 - b)
    } else {
        let d = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { b.sqrt() };
        b + (2.0 * s - 1.0) * (d - b)
    }
}
fn vivid(b: f32, s: f32) -> f32 {
    if s <= 0.5 { burn(b, 2.0 * s) } else { dodge(b, 2.0 * s - 1.0) }
}

/// The color of `s` seen through the mode on an opaque `b`.
pub fn mix(mode: Blend, b: Rgb, s: Rgb) -> Rgb {
    let each = |f: fn(f32, f32) -> f32| [f(b[0], s[0]), f(b[1], s[1]), f(b[2], s[2])];
    match mode {
        PassThrough | Normal | Dissolve => s,
        Darken => each(f32::min),
        Multiply => each(|b, s| b * s),
        ColorBurn => each(burn),
        LinearBurn => each(|b, s| (b + s - 1.0).max(0.0)),
        DarkerColor => {
            if lum(s) < lum(b) {
                s
            } else {
                b
            }
        }
        Lighten => each(f32::max),
        Screen => each(|b, s| b + s - b * s),
        ColorDodge => each(dodge),
        LinearDodge => each(|b, s| (b + s).min(1.0)),
        LighterColor => {
            if lum(s) > lum(b) {
                s
            } else {
                b
            }
        }
        Overlay => each(|b, s| hard_light(s, b)),
        SoftLight => each(soft_light),
        HardLight => each(hard_light),
        VividLight => each(vivid),
        LinearLight => each(|b, s| (b + 2.0 * s - 1.0).clamp(0.0, 1.0)),
        PinLight => each(|b, s| if s <= 0.5 { b.min(2.0 * s) } else { b.max(2.0 * s - 1.0) }),
        HardMix => each(|b, s| if vivid(b, s) < 0.5 { 0.0 } else { 1.0 }),
        Difference => each(|b, s| (b - s).abs()),
        Exclusion => each(|b, s| b + s - 2.0 * b * s),
        Subtract => each(|b, s| (b - s).max(0.0)),
        Divide => each(|b, s| if s <= 0.0 { if b <= 0.0 { 0.0 } else { 1.0 } } else { (b / s).min(1.0) }),
        Hue => set_lum(set_sat(s, sat(b)), lum(b)),
        Saturation => set_lum(set_sat(b, sat(s)), lum(b)),
        Color => set_lum(s, lum(b)),
        Luminosity => set_lum(b, lum(s)),
    }
}

/// Puts `s` on `d`. With `keep` the alpha of `d` does not change (clipping and locked transparency).
/// The position is for the noise of Dissolve.
#[inline]
pub fn put(mode: Blend, keep: bool, d: &mut F4, mut s: F4, x: i32, y: i32) {
    if s[3] <= 0.0 {
        return;
    }
    if mode == Dissolve {
        if hash2(x, y) >= s[3] {
            return;
        }
        s = [s[0] / s[3], s[1] / s[3], s[2] / s[3], 1.0];
    }
    let (sa, da) = (s[3], d[3]);
    let rest = 1.0 - sa;
    if matches!(mode, Normal | Dissolve | PassThrough) {
        let k = if keep { da } else { 1.0 };
        for c in 0..3 {
            d[c] = s[c] * k + d[c] * rest;
        }
    } else if da <= 0.0 {
        if !keep {
            *d = s;
        }
        return;
    } else {
        let m = mix(mode, [d[0] / da, d[1] / da, d[2] / da], [s[0] / sa, s[1] / sa, s[2] / sa]);
        for c in 0..3 {
            let outside = if keep { 0.0 } else { s[c] * (1.0 - da) };
            d[c] = outside + d[c] * rest + sa * da * m[c];
        }
    }
    if !keep {
        d[3] = sa + da * rest;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Rgb, b: Rgb) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4)
    }

    /// Values worked out by hand from the published formulas, for backdrop 0.6 0.2 0.8 and source 0.3 0.7 0.5.
    #[test]
    fn known_values() {
        let (b, s) = ([0.6, 0.2, 0.8], [0.3, 0.7, 0.5]);
        let cases = [
            (Normal, [0.3, 0.7, 0.5]),
            (Darken, [0.3, 0.2, 0.5]),
            (Multiply, [0.18, 0.14, 0.4]),
            (ColorBurn, [0.0, 0.0, 0.6]),
            (LinearBurn, [0.0, 0.0, 0.3]),
            (Lighten, [0.6, 0.7, 0.8]),
            (Screen, [0.72, 0.76, 0.9]),
            (ColorDodge, [0.857143, 0.666667, 1.0]),
            (LinearDodge, [0.9, 0.9, 1.0]),
            (Overlay, [0.44, 0.28, 0.8]),
            (HardLight, [0.36, 0.52, 0.8]),
            (SoftLight, [0.504, 0.2992, 0.8]),
            (VividLight, [0.333333, 0.333333, 0.8]),
            (LinearLight, [0.2, 0.6, 0.8]),
            (PinLight, [0.6, 0.4, 0.8]),
            (HardMix, [0.0, 0.0, 1.0]),
            (Difference, [0.3, 0.5, 0.3]),
            (Exclusion, [0.54, 0.62, 0.5]),
            (Subtract, [0.3, 0.0, 0.3]),
            (Divide, [1.0, 0.285714, 1.0]),
            // lum(b) = 0.386 and lum(s) = 0.558
            (DarkerColor, [0.6, 0.2, 0.8]),
            (LighterColor, [0.3, 0.7, 0.5]),
            (Color, [0.128, 0.528, 0.328]),
            // Raised by 0.172. Nothing leaves the range, so nothing is clipped.
            (Luminosity, [0.772, 0.372, 0.972]),
        ];
        for (mode, want) in cases {
            let got = mix(mode, b, s);
            assert!(near(got, want), "{mode:?} {got:?} {want:?}");
        }
    }

    #[test]
    fn hue_and_saturation_keep_their_promise() {
        let (b, s) = ([0.6, 0.2, 0.8], [0.3, 0.7, 0.5]);
        for mode in [Hue, Saturation, Color] {
            assert!((lum(mix(mode, b, s)) - lum(b)).abs() < 1e-4, "{mode:?}");
        }
        assert!((lum(mix(Luminosity, b, s)) - lum(s)).abs() < 1e-4);
    }

    #[test]
    fn every_mode_stays_in_range() {
        for mode in Blend::GROUPS.concat() {
            for i in 0..729 {
                let v = |n: i32| (i / n % 3) as f32 / 2.0;
                let out = mix(mode, [v(1), v(3), v(9)], [v(27), v(81), v(243)]);
                assert!(out.iter().all(|v| (-1e-4..=1.0001).contains(v)), "{mode:?} {i} {out:?}");
            }
        }
        assert_eq!(Blend::GROUPS.concat().len(), 27);
    }

    #[test]
    fn alpha() {
        let half_red = [0.5, 0.0, 0.0, 0.5];
        for mode in [Normal, Multiply] {
            let mut d = [0.0; 4];
            put(mode, false, &mut d, half_red, 0, 0);
            assert_eq!(d, half_red);
            let mut d = [0.0; 4];
            put(mode, true, &mut d, half_red, 0, 0);
            assert_eq!(d, [0.0; 4], "locked transparency stays empty");
        }
        let mut d = [1.0; 4];
        put(Normal, false, &mut d, half_red, 0, 0);
        assert_eq!(d, [1.0, 0.5, 0.5, 1.0]);
    }

    #[test]
    fn dissolve_covers_as_much_as_the_opacity() {
        let hits = (0..10000).filter(|i| {
            let mut d = [0.0; 4];
            put(Dissolve, false, &mut d, [0.3, 0.0, 0.0, 0.3], i % 100, i / 100);
            d[3] == 1.0
        });
        assert!((2700..3300).contains(&hits.count()));
    }
}
