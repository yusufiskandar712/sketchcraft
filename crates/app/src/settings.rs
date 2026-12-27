//! What the program remembers between starts.

use crate::theme::Look;
use crate::tools::Options;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sketchcraft_core::brush::{Brush, PressureCurve};
use sketchcraft_core::color::Rgb;
use sketchcraft_core::format::write_file;
use sketchcraft_core::presets;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fingers {
    /// Fingers paint until a pen is used. After that they move the canvas.
    #[default]
    Auto,
    Paint,
    Move,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Swatches {
    pub name: String,
    pub colors: Vec<Rgb>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dock {
    Color,
    #[default]
    Layers,
    Precision,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub look: Look,
    pub scale: f32,
    pub library: PathBuf,
    pub recovery_minutes: f32,
    pub history_mb: f32,
    pub fingers: Fingers,
    pub left_handed: bool,
    pub touch_button: bool,
    /// Part of the size of the canvas area.
    pub touch_button_at: [f32; 2],
    pub pressure: PressureCurve,
    pub timing: bool,
    pub shortcuts: BTreeMap<String, String>,
    pub options: Options,
    pub color: Rgb,
    pub second: Rgb,
    pub recent_colors: Vec<Rgb>,
    pub swatches: Vec<Swatches>,
    pub recent_files: Vec<PathBuf>,
    pub favorites: BTreeSet<String>,
    pub docks: Vec<Dock>,
    pub brush_panel: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let documents = std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Documents")).unwrap_or_default();
        Self {
            look: Look::Dark,
            scale: 1.0,
            library: std::env::var_os("SKETCHCRAFT_HOME").map_or(documents, PathBuf::from).join("SketchCraft"),
            recovery_minutes: 2.0,
            history_mb: 768.0,
            fingers: Fingers::Auto,
            left_handed: false,
            touch_button: true,
            touch_button_at: [0.06, 0.86],
            pressure: PressureCurve::default(),
            timing: false,
            shortcuts: BTreeMap::new(),
            options: Options::default(),
            color: [0.08, 0.32, 0.36],
            second: [1.0, 1.0, 1.0],
            recent_colors: Vec::new(),
            swatches: vec![Swatches {
                name: "Studio".into(),
                colors: [
                    0x1D1D21, 0x5B5B66, 0xB9B9C2, 0xFFFFFF, 0x7A2E22, 0xC8452F, 0xE98A4B, 0xF3C46B, 0x0B7F68, 0x2BB597,
                    0x9BD3B0, 0x14525C, 0x1E4F8C, 0x5B9BD5, 0x51306E, 0xC86FA0, 0xF2C9B1, 0xC58E6C, 0x7D4E37, 0x3E2720,
                ]
                .map(|v: u32| [16, 8, 0].map(|s| (v >> s & 255) as f32 / 255.0))
                .to_vec(),
            }],
            recent_files: Vec::new(),
            favorites: BTreeSet::new(),
            docks: vec![Dock::Color, Dock::Layers],
            brush_panel: true,
        }
    }
}

/// The folder for settings and brushes.
pub fn folder() -> PathBuf {
    let from = |name: &str| std::env::var_os(name).map(PathBuf::from);
    from("SKETCHCRAFT_HOME")
        .or_else(|| from("APPDATA").map(|p| p.join("SketchCraft")))
        .unwrap_or_else(|| "SketchCraft".into())
}

/// The program was called DrawCraft at first. Its settings and brushes are copied at the first start. The settings also
/// name the folder with the drawings, so these are still found.
pub fn take_over(old: &Path, new: &Path) {
    if new.exists() {
        return;
    }
    for file in ["settings.json", "brushes.json"] {
        if old.join(file).is_file() && std::fs::create_dir_all(new).is_ok() {
            let _ = std::fs::copy(old.join(file), new.join(file));
        }
    }
}

/// A file that cannot be read is kept under another name, so that nothing is lost.
fn load<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok().or_else(|| {
        let _ = std::fs::rename(path, path.with_extension("damaged.json"));
        None
    })
}

fn store(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{} was not made: {e}", dir.display()))?;
    }
    write_file(path, text.as_bytes())
}

impl Settings {
    pub fn load(folder: &Path) -> Self {
        let mut s: Self = load(&folder.join("settings.json")).unwrap_or_default();
        s.scale = s.scale.clamp(0.75, 2.0);
        s.history_mb = s.history_mb.clamp(64.0, 8192.0);
        s.recovery_minutes = s.recovery_minutes.clamp(0.5, 60.0);
        s.touch_button_at = s.touch_button_at.map(|v| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.5 });
        s.options = s.options.checked();
        s
    }
    pub fn text(&self) -> String {
        serde_json::to_string_pretty(self).expect("plain values can be written")
    }
    pub fn save(folder: &Path, text: &str) -> Result<(), String> {
        store(&folder.join("settings.json"), text)
    }
}

pub fn load_brushes(folder: &Path) -> Vec<Brush> {
    let path = folder.join("brushes.json");
    let read = std::fs::read_to_string(&path).ok().and_then(|t| match sketchcraft_core::brush::from_file(&t) {
        Ok(b) if !b.is_empty() => Some(b),
        _ => {
            let _ = std::fs::rename(&path, path.with_extension("damaged.json"));
            None
        }
    });
    read.unwrap_or_else(presets::brushes)
}

pub fn save_brushes(folder: &Path, brushes: &[Brush]) -> Result<(), String> {
    store(&folder.join("brushes.json"), &sketchcraft_core::brush::to_file(brushes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_and_brushes_come_back() {
        let dir = std::env::temp_dir().join(format!("sketchcraft-settings-{}", std::process::id()));
        let mut s = Settings { left_handed: true, ..Settings::default() };
        s.shortcuts.insert("Undo".into(), "F5".into());
        Settings::save(&dir, &s.text()).unwrap();
        assert_eq!(Settings::load(&dir), s);
        std::fs::write(dir.join("settings.json"), r#"{"scale": 99, "unknown": 1}"#).unwrap();
        assert_eq!(Settings::load(&dir).scale, 2.0, "missing values are filled in, wrong ones corrected");
        std::fs::write(dir.join("settings.json"), "{ broken").unwrap();
        assert_eq!(Settings::load(&dir), Settings::default());
        assert!(dir.join("settings.damaged.json").exists());

        let mut brushes = presets::brushes();
        brushes[0].name = "Mine".into();
        save_brushes(&dir, &brushes).unwrap();
        assert_eq!(load_brushes(&dir), brushes);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn settings_of_drawcraft_are_taken_over_once() {
        let dir = std::env::temp_dir().join(format!("sketchcraft-take-over-{}", std::process::id()));
        let (old, new) = (dir.join("DrawCraft"), dir.join("SketchCraft"));
        take_over(&old, &new);
        assert!(!new.exists(), "there is nothing to take over");

        let s = Settings { library: dir.join("My drawings"), ..Settings::default() };
        Settings::save(&old, &s.text()).unwrap();
        save_brushes(&old, &presets::brushes()[..3]).unwrap();
        take_over(&old, &new);
        assert_eq!(Settings::load(&new), s, "also the folder with the drawings");
        assert_eq!(load_brushes(&new).len(), 3);

        Settings::save(&old, &Settings::default().text()).unwrap();
        take_over(&old, &new);
        assert_eq!(Settings::load(&new), s, "only the first time");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
