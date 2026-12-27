//! The brushes and canvas sizes that come with the program. All of them were made for SketchCraft.

use crate::brush::Brush;
use crate::texture::{Grain, Tip};

fn brush(category: &str, name: &str, size: f32, b: Brush) -> Brush {
    Brush { name: name.into(), category: category.into(), size, ..b }.checked()
}

pub fn brushes() -> Vec<Brush> {
    let d = Brush::default;
    vec![
        brush("Basic", "Firm round", 30.0, d()),
        brush("Basic", "Firm round, pressure", 30.0, Brush { pressure_size: 1.0, min_size: 0.08, ..d() }),
        brush("Basic", "Soft round", 90.0, Brush { hardness: 0.0, flow: 0.45, ..d() }),
        brush("Basic", "Soft veil", 160.0, Brush { hardness: 0.0, flow: 0.12, pressure_flow: 0.8, ..d() }),
        brush(
            "Pencil",
            "Sketch pencil",
            7.0,
            Brush {
                tip: Tip::Chalk,
                flow: 0.75,
                spacing: 0.12,
                angle_jitter: 1.0,
                pressure_size: 0.45,
                min_size: 0.35,
                pressure_flow: 0.75,
                grain: Grain::Paper,
                grain_scale: 0.7,
                grain_depth: 0.85,
                ..d()
            },
        ),
        brush(
            "Pencil",
            "Shading pencil",
            38.0,
            Brush {
                tip: Tip::Chalk,
                flow: 0.22,
                spacing: 0.1,
                angle_jitter: 1.0,
                pressure_flow: 0.9,
                grain: Grain::Paper,
                grain_scale: 0.8,
                ..d()
            },
        ),
        brush(
            "Ink",
            "Studio liner",
            9.0,
            Brush {
                pressure_size: 0.7,
                min_size: 0.15,
                spacing: 0.05,
                smoothing: 0.45,
                taper_in: 1.5,
                taper_out: 2.0,
                ..d()
            },
        ),
        brush(
            "Ink",
            "Brush pen",
            34.0,
            Brush {
                pressure_size: 1.0,
                spacing: 0.04,
                smoothing: 0.4,
                speed_size: 0.45,
                taper_in: 2.0,
                taper_out: 4.0,
                ..d()
            },
        ),
        brush(
            "Ink",
            "Dry ink",
            42.0,
            Brush {
                tip: Tip::Bristle,
                follow: true,
                spacing: 0.03,
                pressure_size: 0.6,
                min_size: 0.3,
                smoothing: 0.3,
                grain: Grain::Speckle,
                grain_depth: 0.5,
                ..d()
            },
        ),
        brush(
            "Lettering",
            "Broad nib",
            36.0,
            Brush { angle: -40.0, roundness: 0.14, spacing: 0.04, smoothing: 0.5, ..d() },
        ),
        brush(
            "Lettering",
            "Sign painter",
            48.0,
            Brush {
                tip: Tip::Square,
                follow: true,
                roundness: 0.35,
                spacing: 0.03,
                smoothing: 0.5,
                hardness: 0.95,
                ..d()
            },
        ),
        brush(
            "Charcoal",
            "Willow stick",
            64.0,
            Brush {
                tip: Tip::Chalk,
                flow: 0.4,
                angle_jitter: 1.0,
                size_jitter: 0.15,
                pressure_flow: 0.6,
                grain: Grain::Paper,
                grain_scale: 1.5,
                ..d()
            },
        ),
        brush(
            "Pastel",
            "Soft pastel",
            80.0,
            Brush {
                tip: Tip::Sponge,
                flow: 0.55,
                spacing: 0.07,
                angle_jitter: 1.0,
                pressure_opacity: 0.3,
                brightness_jitter: 0.04,
                grain: Grain::Paper,
                grain_scale: 1.8,
                grain_depth: 0.8,
                ..d()
            },
        ),
        brush(
            "Marker",
            "Layout marker",
            44.0,
            Brush {
                tip: Tip::Square,
                angle: 25.0,
                roundness: 0.55,
                opacity: 0.55,
                spacing: 0.04,
                hardness: 0.9,
                ..d()
            },
        ),
        brush(
            "Marker",
            "Highlighter",
            60.0,
            Brush {
                tip: Tip::Square,
                roundness: 0.3,
                angle: 90.0,
                opacity: 0.5,
                spacing: 0.04,
                blend: crate::blend::Blend::Multiply,
                ..d()
            },
        ),
        brush(
            "Gouache",
            "Flat gouache",
            70.0,
            Brush {
                tip: Tip::Bristle,
                follow: true,
                flow: 0.85,
                spacing: 0.025,
                pressure_flow: 0.4,
                brightness_jitter: 0.015,
                grain: Grain::Canvas,
                grain_scale: 0.8,
                grain_depth: 0.35,
                ..d()
            },
        ),
        brush(
            "Acrylic",
            "Loaded filbert",
            60.0,
            Brush {
                tip: Tip::Bristle,
                follow: true,
                roundness: 0.7,
                spacing: 0.02,
                pressure_size: 0.4,
                min_size: 0.5,
                taper_in: 0.6,
                hue_jitter: 0.01,
                brightness_jitter: 0.03,
                ..d()
            },
        ),
        brush(
            "Airbrush",
            "Fine mist",
            140.0,
            Brush { hardness: 0.0, flow: 0.06, spacing: 0.05, pressure_flow: 0.9, ..d() },
        ),
        brush(
            "Airbrush",
            "Coarse spray",
            110.0,
            Brush {
                tip: Tip::Spatter,
                flow: 0.6,
                spacing: 0.16,
                angle_jitter: 1.0,
                size_jitter: 0.4,
                scatter: 0.12,
                ..d()
            },
        ),
        brush(
            "Comic",
            "Dot screen",
            120.0,
            Brush { hardness: 0.15, spacing: 0.1, pressure_flow: 0.7, flow: 0.35, grain: Grain::Halftone, ..d() },
        ),
        brush(
            "Comic",
            "Line screen",
            120.0,
            Brush { hardness: 0.15, spacing: 0.1, pressure_flow: 0.7, flow: 0.35, grain: Grain::Lines, ..d() },
        ),
        brush(
            "Texture",
            "Sea sponge",
            130.0,
            Brush {
                tip: Tip::Sponge,
                spacing: 0.35,
                angle_jitter: 1.0,
                size_jitter: 0.3,
                flow: 0.7,
                scatter: 0.15,
                ..d()
            },
        ),
        brush(
            "Texture",
            "Woven cloth",
            110.0,
            Brush { hardness: 0.3, flow: 0.3, grain: Grain::Canvas, grain_scale: 1.4, pressure_flow: 0.5, ..d() },
        ),
        brush(
            "Special",
            "Falling leaves",
            46.0,
            Brush {
                tip: Tip::Leaf,
                spacing: 0.55,
                scatter: 1.1,
                size_jitter: 0.6,
                angle_jitter: 1.0,
                hue_jitter: 0.12,
                brightness_jitter: 0.15,
                smoothing: 0.0,
                ..d()
            },
        ),
        brush(
            "Special",
            "Confetti",
            18.0,
            Brush {
                tip: Tip::Square,
                spacing: 0.9,
                scatter: 2.4,
                count: 2,
                roundness: 0.6,
                roundness_jitter: 0.7,
                size_jitter: 0.5,
                angle_jitter: 1.0,
                hue_jitter: 1.0,
                smoothing: 0.0,
                ..d()
            },
        ),
        brush("Mixer", "Wet blender", 70.0, Brush { hardness: 0.25, flow: 0.9, spacing: 0.06, mix: 0.85, ..d() }),
        brush(
            "Mixer",
            "Bristle mixer",
            80.0,
            Brush { tip: Tip::Bristle, follow: true, spacing: 0.035, mix: 0.6, ..d() },
        ),
    ]
}

/// Brushes for the smudge tool. Any other brush works there as well.
pub fn smudge_brush() -> Brush {
    brush("Basic", "Smudge", 60.0, Brush { hardness: 0.3, spacing: 0.06, ..Brush::default() })
}
pub fn eraser_brush() -> Brush {
    brush("Basic", "Eraser", 60.0, Brush { hardness: 0.95, ..Brush::default() })
}

pub struct Size {
    pub name: &'static str,
    pub w: u32,
    pub h: u32,
    pub ppi: f32,
}

const fn size(name: &'static str, w: u32, h: u32, ppi: f32) -> Size {
    Size { name, w, h, ppi }
}

pub const DIGITAL: [Size; 6] = [
    size("Square", 2048, 2048, 132.0),
    size("Full HD", 1920, 1080, 72.0),
    size("4K", 3840, 2160, 72.0),
    size("Portrait post", 1080, 1350, 72.0),
    size("Story", 1080, 1920, 72.0),
    size("Tablet", 2732, 2048, 264.0),
];

pub const PRINT: [Size; 6] = [
    size("A5", 1748, 2480, 300.0),
    size("A4", 2480, 3508, 300.0),
    size("A3", 3508, 4961, 300.0),
    size("Letter", 2550, 3300, 300.0),
    size("Postcard", 1748, 1240, 300.0),
    size("Comic page", 1988, 3075, 300.0),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stroke::preview;
    use std::collections::HashSet;

    #[test]
    fn every_brush_paints_and_no_two_look_the_same() {
        let mut names = HashSet::new();
        let mut looks = HashSet::new();
        for b in brushes() {
            assert!(names.insert(b.name.clone()), "two brushes are called {}", b.name);
            assert_eq!(b, b.clone().checked(), "{} has values out of range", b.name);
            let p = preview(&b, [0.1; 3], 240, 60);
            let cover = p.chunks(4).map(|p| p[3] as f32 / 255.0).sum::<f32>() / (240.0 * 60.0);
            assert!((0.01..0.7).contains(&cover), "{} covers {cover}", b.name);
            assert!(looks.insert(p), "{} looks like another brush", b.name);
        }
    }

    #[test]
    fn sizes_are_allowed() {
        for s in DIGITAL.iter().chain(&PRINT) {
            assert!(crate::doc::check_size(s.w, s.h).is_ok());
        }
    }
}
