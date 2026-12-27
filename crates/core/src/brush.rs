//! What a brush is: numbers that can be saved, shared and edited.

use crate::blend::Blend;
use crate::texture::{Grain, Tip};
use serde::{Deserialize, Serialize};

pub const MIN_SIZE: f32 = 0.5;
pub const MAX_SIZE: f32 = 1000.0;

/// Parts and amounts go from 0 to 1 unless it says otherwise. Sizes are pixels of the canvas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Brush {
    pub name: String,
    pub category: String,

    pub size: f32,
    /// The most that one stroke can cover.
    pub opacity: f32,
    /// What each print of the tip adds.
    pub flow: f32,
    pub hardness: f32,
    /// Distance between prints as a part of the size.
    pub spacing: f32,
    pub smoothing: f32,
    pub blend: Blend,

    pub tip: Tip,
    /// Degrees.
    pub angle: f32,
    pub roundness: f32,
    /// The tip turns with the direction of the stroke.
    pub follow: bool,

    pub size_jitter: f32,
    pub angle_jitter: f32,
    pub roundness_jitter: f32,
    pub opacity_jitter: f32,
    pub flow_jitter: f32,
    /// How far prints stray from the stroke, as a part of the size. Up to 5.
    pub scatter: f32,
    /// Prints at each step.
    pub count: u32,

    pub pressure_size: f32,
    pub pressure_opacity: f32,
    pub pressure_flow: f32,
    /// The size without pressure, as a part of the full size.
    pub min_size: f32,
    /// How much a fast stroke gets thinner. Negative: thicker. From -1 to 1.
    pub speed_size: f32,
    pub speed_opacity: f32,

    /// Length of the thin start and end, in sizes of the brush. Up to 20.
    pub taper_in: f32,
    pub taper_out: f32,

    pub grain: Grain,
    pub grain_scale: f32,
    pub grain_depth: f32,

    pub hue_jitter: f32,
    pub saturation_jitter: f32,
    pub brightness_jitter: f32,

    /// How much paint is picked up from the canvas and carried along. Above 0 this is a mixer brush.
    pub mix: f32,
}

impl Default for Brush {
    fn default() -> Self {
        Self {
            name: "Brush".into(),
            category: "Custom".into(),
            size: 24.0,
            opacity: 1.0,
            flow: 1.0,
            hardness: 1.0,
            spacing: 0.08,
            smoothing: 0.2,
            blend: Blend::Normal,
            tip: Tip::Round,
            angle: 0.0,
            roundness: 1.0,
            follow: false,
            size_jitter: 0.0,
            angle_jitter: 0.0,
            roundness_jitter: 0.0,
            opacity_jitter: 0.0,
            flow_jitter: 0.0,
            scatter: 0.0,
            count: 1,
            pressure_size: 0.0,
            pressure_opacity: 0.0,
            pressure_flow: 0.0,
            min_size: 0.0,
            speed_size: 0.0,
            speed_opacity: 0.0,
            taper_in: 0.0,
            taper_out: 0.0,
            grain: Grain::None,
            grain_scale: 1.0,
            grain_depth: 1.0,
            hue_jitter: 0.0,
            saturation_jitter: 0.0,
            brightness_jitter: 0.0,
            mix: 0.0,
        }
    }
}

impl Brush {
    /// Brushes also come from files, so every value is brought into its range.
    pub fn checked(mut self) -> Self {
        let d = Self::default();
        let fix = |v: &mut f32, lo: f32, hi: f32, or: f32| *v = if v.is_finite() { v.clamp(lo, hi) } else { or };
        fix(&mut self.size, MIN_SIZE, MAX_SIZE, d.size);
        fix(&mut self.spacing, 0.01, 5.0, d.spacing);
        fix(&mut self.roundness, 0.02, 1.0, 1.0);
        fix(&mut self.angle, -360.0, 360.0, 0.0);
        fix(&mut self.scatter, 0.0, 5.0, 0.0);
        fix(&mut self.speed_size, -1.0, 1.0, 0.0);
        fix(&mut self.taper_in, 0.0, 20.0, 0.0);
        fix(&mut self.taper_out, 0.0, 20.0, 0.0);
        fix(&mut self.grain_scale, 0.1, 10.0, 1.0);
        for v in [
            &mut self.opacity,
            &mut self.flow,
            &mut self.hardness,
            &mut self.smoothing,
            &mut self.size_jitter,
            &mut self.angle_jitter,
            &mut self.roundness_jitter,
            &mut self.opacity_jitter,
            &mut self.flow_jitter,
            &mut self.pressure_size,
            &mut self.pressure_opacity,
            &mut self.pressure_flow,
            &mut self.min_size,
            &mut self.speed_opacity,
            &mut self.grain_depth,
            &mut self.hue_jitter,
            &mut self.saturation_jitter,
            &mut self.brightness_jitter,
            &mut self.mix,
        ] {
            fix(v, 0.0, 1.0, 0.0);
        }
        self.count = self.count.clamp(1, 16);
        if self.blend == Blend::PassThrough {
            self.blend = Blend::Normal;
        }
        let short = |s: &str, or: &str| match s.trim() {
            "" => or.to_owned(),
            s => s.chars().filter(|c| !c.is_control()).take(60).collect(),
        };
        (self.name, self.category) = (short(&self.name, "Brush"), short(&self.category, "Custom"));
        self
    }
}

/// How hard someone has to press. Two handles bend the line from 0,0 to 1,1.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PressureCurve {
    pub a: [f32; 2],
    pub b: [f32; 2],
}

impl Default for PressureCurve {
    fn default() -> Self {
        Self { a: [0.33, 0.33], b: [0.67, 0.67] }
    }
}

impl PressureCurve {
    pub fn apply(&self, p: f32) -> f32 {
        let p = p.clamp(0.0, 1.0);
        let bez = |t: f32, a: f32, b: f32| {
            let u = 1.0 - t;
            3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
        };
        // The horizontal part never goes back, so halving finds the place.
        let (ax, bx) = (self.a[0].clamp(0.0, 1.0), self.b[0].clamp(0.0, 1.0));
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        for _ in 0..18 {
            let mid = (lo + hi) / 2.0;
            if bez(mid, ax, bx) < p { lo = mid } else { hi = mid }
        }
        bez((lo + hi) / 2.0, self.a[1].clamp(0.0, 1.0), self.b[1].clamp(0.0, 1.0)).clamp(0.0, 1.0)
    }
}

/// Several brushes in one file.
#[derive(Serialize, Deserialize)]
struct BrushFile {
    /// Files from the time when the program was called DrawCraft have the old name here.
    #[serde(alias = "drawcraft_brushes")]
    sketchcraft_brushes: u32,
    brushes: Vec<Brush>,
}

pub fn to_file(brushes: &[Brush]) -> String {
    let file = BrushFile { sketchcraft_brushes: 1, brushes: brushes.to_vec() };
    serde_json::to_string_pretty(&file).expect("plain values can be written")
}

pub fn from_file(text: &str) -> Result<Vec<Brush>, String> {
    let file: BrushFile =
        serde_json::from_str(text).map_err(|e| format!("This is not a file with SketchCraft brushes: {e}"))?;
    if file.sketchcraft_brushes != 1 {
        return Err("These brushes were made with a newer version of SketchCraft.".into());
    }
    Ok(file.brushes.into_iter().map(Brush::checked).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files() {
        let b = Brush { name: "A".into(), size: 80.0, tip: Tip::Chalk, ..Brush::default() };
        assert_eq!(from_file(&to_file(std::slice::from_ref(&b))).unwrap(), [b]);
        let wild = r#"{"sketchcraft_brushes":1,"brushes":[{"name":" ","size":1e30,"count":4000,"flow":-3}]}"#;
        let b = &from_file(wild).unwrap()[0];
        assert_eq!((b.name.as_str(), b.size, b.count, b.flow), ("Brush", MAX_SIZE, 16, 0.0));
        assert_eq!(
            from_file(&wild.replace("sketchcraft", "drawcraft")).unwrap(),
            std::slice::from_ref(b),
            "the old name"
        );
        assert!(from_file("{}").is_err() && from_file("").is_err());
        assert!(from_file(r#"{"sketchcraft_brushes":2,"brushes":[]}"#).unwrap_err().contains("newer"));
    }

    #[test]
    fn curve() {
        let c = PressureCurve::default();
        for i in 0..=10 {
            let p = i as f32 / 10.0;
            assert!((c.apply(p) - p).abs() < 0.01, "{p} {}", c.apply(p));
        }
        let soft = PressureCurve { a: [0.1, 0.6], b: [0.4, 1.0] };
        assert!(soft.apply(0.3) > 0.6);
        assert_eq!((soft.apply(0.0), soft.apply(2.0)), (soft.apply(-1.0), soft.apply(1.0)));
    }
}
