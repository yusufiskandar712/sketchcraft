//! Colors, type and spacing. The reasons are in docs/DESIGN_SYSTEM.md.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Shadow, Stroke, TextStyle, Theme, vec2};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Look {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub panel: Color32,
    /// Around the drawing. Neutral, so that it does not change how colors look.
    pub canvas: Color32,
    /// Fields and buttons on a panel.
    pub raised: Color32,
    pub hover: Color32,
    pub line: Color32,
    pub text: Color32,
    pub weak: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    /// Behind chosen things.
    pub chosen: Color32,
    pub danger: Color32,
}

const fn c(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

const DARK: Palette = Palette {
    panel: c(0x1E1E21),
    canvas: c(0x2B2B2E),
    raised: c(0x2A2A2E),
    hover: c(0x36363B),
    line: c(0x37373C),
    text: c(0xE9E9EC),
    weak: c(0x9C9CA6),
    accent: c(0x2BB597),
    on_accent: c(0x06231C),
    chosen: c(0x1F443C),
    danger: c(0xF0776C),
};

const LIGHT: Palette = Palette {
    panel: c(0xF6F6F7),
    canvas: c(0xD9D9DC),
    raised: c(0xE9E9EC),
    hover: c(0xDEDEE2),
    line: c(0xD4D4D9),
    text: c(0x1D1D21),
    weak: c(0x62626C),
    accent: c(0x0B7F68),
    on_accent: c(0xFFFFFF),
    chosen: c(0xCBE7E0),
    danger: c(0xB3261E),
};

pub fn of(ui: &egui::Ui) -> Palette {
    if ui.visuals().dark_mode { DARK } else { LIGHT }
}
pub fn at(ctx: &egui::Context) -> Palette {
    if ctx.theme() == Theme::Dark { DARK } else { LIGHT }
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

/// Uses the fonts of Windows. They are read where they are and never copied into this program.
pub fn fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let dir = std::env::var_os("WINDIR").map(|d| std::path::PathBuf::from(d).join("Fonts")).unwrap_or_default();
    let mut bold = fonts.families[&FontFamily::Proportional].clone();
    let mut add = |file: &str, list: &mut Vec<String>| {
        if let Ok(data) = std::fs::read(dir.join(file)) {
            fonts.font_data.insert(file.into(), Arc::new(egui::FontData::from_owned(data)));
            list.insert(0, file.into());
        }
    };
    let mut normal = bold.clone();
    add("segoeui.ttf", &mut normal);
    add("seguisb.ttf", &mut bold);
    fonts.families.insert(FontFamily::Proportional, normal);
    fonts.families.insert(FontFamily::Name("bold".into()), bold);
    ctx.set_fonts(fonts);
}

pub fn choose(ctx: &egui::Context, look: Look) {
    ctx.set_theme(match look {
        Look::Dark => egui::ThemePreference::Dark,
        Look::Light => egui::ThemePreference::Light,
        Look::System => egui::ThemePreference::System,
    });
}

pub fn install(ctx: &egui::Context) {
    fonts(ctx);
    for (theme, p) in [(Theme::Dark, DARK), (Theme::Light, LIGHT)] {
        ctx.style_mut_of(theme, |s| {
            let size = |v| FontId::new(v, FontFamily::Proportional);
            s.text_styles.insert(TextStyle::Body, size(13.0));
            s.text_styles.insert(TextStyle::Button, size(13.0));
            s.text_styles.insert(TextStyle::Small, size(11.0));
            s.text_styles.insert(TextStyle::Heading, bold(20.0));
            s.spacing.item_spacing = vec2(6.0, 6.0);
            s.spacing.button_padding = vec2(10.0, 5.0);
            s.spacing.interact_size = vec2(28.0, 26.0);
            s.spacing.slider_width = 120.0;
            s.spacing.combo_width = 90.0;
            s.spacing.menu_margin = egui::Margin::same(6);
            s.spacing.scroll = egui::style::ScrollStyle::thin();
            s.interaction.selectable_labels = false;
            s.interaction.tooltip_delay = 0.35;
            let v = &mut s.visuals;
            v.panel_fill = p.panel;
            v.window_fill = p.panel;
            v.window_stroke = Stroke::new(1.0, p.line);
            v.window_corner_radius = CornerRadius::same(10);
            v.menu_corner_radius = CornerRadius::same(8);
            let shadow = Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_black_alpha(70) };
            (v.window_shadow, v.popup_shadow) = (shadow, shadow);
            v.extreme_bg_color = p.raised;
            v.faint_bg_color = p.raised;
            v.hyperlink_color = p.accent;
            v.error_fg_color = p.danger;
            v.weak_text_color = Some(p.weak);
            v.selection.bg_fill = p.chosen;
            v.selection.stroke = Stroke::new(1.0, p.accent);
            v.slider_trailing_fill = true;
            let w = &mut v.widgets;
            let round = CornerRadius::same(6);
            for (state, fill, line) in [
                (&mut w.noninteractive, p.panel, p.line),
                (&mut w.inactive, p.raised, Color32::TRANSPARENT),
                (&mut w.hovered, p.hover, Color32::TRANSPARENT),
                (&mut w.active, p.hover, p.accent),
                (&mut w.open, p.hover, Color32::TRANSPARENT),
            ] {
                state.bg_fill = fill;
                state.weak_bg_fill = fill;
                state.bg_stroke = Stroke::new(1.0, line);
                state.fg_stroke = Stroke::new(1.0, p.text);
                state.corner_radius = round;
                state.expansion = 0.0;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color32, b: Color32) -> f32 {
        let light = |c: Color32| {
            let l = egui::Rgba::from(c);
            0.2126 * l.r() + 0.7152 * l.g() + 0.0722 * l.b() + 0.05
        };
        light(a).max(light(b)) / light(a).min(light(b))
    }

    /// WCAG 2.1 AA: 4.5 for text, 3 for symbols.
    #[test]
    fn text_can_be_read() {
        for p in [DARK, LIGHT] {
            for back in [p.panel, p.raised, p.hover, p.chosen] {
                assert!(contrast(p.text, back) >= 4.5);
            }
            assert!(contrast(p.weak, p.panel) >= 4.5 && contrast(p.weak, p.raised) >= 4.5);
            assert!(contrast(p.on_accent, p.accent) >= 4.5);
            assert!(contrast(p.danger, p.panel) >= 4.5);
            assert!(contrast(p.accent, p.panel) >= 3.0);
        }
    }
}
