//! Controls that look the same everywhere. All of them have a name for screen readers.

use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Layout, Rect, Response, RichText, Role, Sense, Stroke, StrokeKind, Ui,
    WidgetInfo, pos2, vec2,
};
use std::ops::RangeInclusive;

pub fn icon_button(ui: &mut Ui, icon: Icon, name: &str, chosen: bool) -> Response {
    icon_button_sized(ui, icon, name, chosen, 30.0)
}

pub fn icon_button_sized(ui: &mut Ui, icon: Icon, name: &str, chosen: bool, size: f32) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), chosen, name));
    let p = theme::of(ui);
    let (back, front) = match (ui.is_enabled(), chosen, r.hovered()) {
        (false, ..) => (Color32::TRANSPARENT, p.weak.gamma_multiply(0.45)),
        (_, true, _) => (p.chosen, p.accent),
        (_, _, true) => (p.hover, p.text),
        _ => (Color32::TRANSPARENT, p.text),
    };
    ui.painter().rect_filled(rect, 7.0, back);
    focus_ring(ui, &r, rect);
    icons::paint(ui.painter(), Rect::from_center_size(rect.center(), vec2(size, size) * 0.62), icon, front);
    r.on_hover_text(name)
}

fn focus_ring(ui: &Ui, r: &Response, rect: Rect) {
    if r.has_focus() {
        ui.painter().rect_stroke(rect, 7.0, Stroke::new(1.5, theme::of(ui).accent), StrokeKind::Inside);
    }
}

pub fn primary(ui: &mut Ui, text: &str) -> Response {
    let p = theme::of(ui);
    ui.add(egui::Button::new(RichText::new(text).color(p.on_accent).font(theme::bold(13.0))).fill(p.accent))
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::bold(13.0)));
}
pub fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().color(theme::of(ui).weak));
}

/// A bar that shows its value and can be dragged or typed into.
pub struct Bar<'a> {
    pub name: &'a str,
    pub range: RangeInclusive<f32>,
    pub unit: &'a str,
    /// The value is shown times this.
    pub scale: f32,
    pub decimals: usize,
    /// Small values get more room.
    pub curve: f32,
    pub width: f32,
}

impl<'a> Bar<'a> {
    pub fn percent(name: &'a str) -> Self {
        Self { name, range: 0.0..=1.0, unit: "%", scale: 100.0, decimals: 0, curve: 1.0, width: 0.0 }
    }
    pub fn new(name: &'a str, range: RangeInclusive<f32>, unit: &'a str) -> Self {
        Self { name, range, unit, scale: 1.0, decimals: 0, curve: 1.0, width: 0.0 }
    }
    pub fn range(self, range: RangeInclusive<f32>) -> Self {
        Self { range, ..self }
    }
    pub fn curve(self, curve: f32) -> Self {
        Self { curve, ..self }
    }
    pub fn decimals(self, decimals: usize) -> Self {
        Self { decimals, ..self }
    }
    pub fn width(self, width: f32) -> Self {
        Self { width, ..self }
    }

    pub fn show(self, ui: &mut Ui, value: &mut f32) -> Response {
        let width = if self.width > 0.0 { self.width } else { ui.available_width() };
        let (rect, mut r) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click_and_drag());
        let edit = r.id.with("edit");
        let (lo, hi) = (*self.range.start(), *self.range.end());
        let old = *value;
        if let Some(mut text) = ui.data(|d| d.get_temp::<String>(edit)) {
            let field = ui.put(rect, egui::TextEdit::singleline(&mut text).id(edit).margin(vec2(8.0, 4.0)));
            if field.lost_focus() {
                let typed = text.trim().trim_end_matches(self.unit).trim().replace(',', ".").parse::<f32>();
                if let (Ok(v), false) = (typed, ui.input(|i| i.key_pressed(egui::Key::Escape))) {
                    if v.is_finite() {
                        *value = (v / self.scale).clamp(lo, hi);
                    }
                }
                ui.data_mut(|d| d.remove_temp::<String>(edit));
            } else {
                ui.data_mut(|d| d.insert_temp(edit, text));
            }
        } else {
            let part = |v: f32| ((v - lo) / (hi - lo)).clamp(0.0, 1.0).powf(1.0 / self.curve);
            if let (true, Some(at)) = (r.dragged() || r.clicked(), r.interact_pointer_pos()) {
                let t = ((at.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
                *value = lo + (hi - lo) * t.powf(self.curve);
                let round = 10f32.powi(self.decimals as i32) * self.scale;
                *value = (*value * round).round() / round;
            }
            if r.has_focus() {
                let step = ui.input(|i| {
                    i.num_presses(egui::Key::ArrowRight) as f32 - i.num_presses(egui::Key::ArrowLeft) as f32
                });
                if step != 0.0 {
                    *value = lo + (hi - lo) * (part(*value) + step * 0.01).clamp(0.0, 1.0).powf(self.curve);
                }
                // The arrows change the value, they do not go to the next control.
                ui.memory_mut(|m| {
                    m.set_focus_lock_filter(r.id, egui::EventFilter { horizontal_arrows: true, ..Default::default() });
                });
            }
            let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if r.double_clicked() || r.secondary_clicked() || enter {
                let text = format!("{:.*}", self.decimals, *value * self.scale);
                ui.data_mut(|d| d.insert_temp(edit, text));
                ui.memory_mut(|m| m.request_focus(edit));
            }
            let p = theme::of(ui);
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 6.0, if r.hovered() { p.hover } else { p.raised });
            let mut fill = rect;
            fill.set_width(rect.width() * part(*value));
            painter.rect_filled(fill, 6.0, p.chosen);
            painter.vline(
                fill.right().clamp(rect.left() + 1.0, rect.right() - 1.0),
                rect.shrink(5.0).y_range(),
                Stroke::new(2.0, p.accent),
            );
            let font = egui::TextStyle::Body.resolve(ui.style());
            let color = if ui.is_enabled() { p.text } else { p.weak };
            painter.text(rect.left_center() + vec2(9.0, 0.0), Align2::LEFT_CENTER, self.name, font.clone(), color);
            let text = format!("{:.*}{}", self.decimals, *value * self.scale, self.unit);
            painter.text(rect.right_center() - vec2(9.0, 0.0), Align2::RIGHT_CENTER, text, font, color);
            focus_ring(ui, &r, rect);
        }
        r.widget_info(|| WidgetInfo::slider(ui.is_enabled(), (*value * self.scale) as f64, self.name));
        if *value != old {
            r.mark_changed();
        }
        r.on_hover_text("Drag, or double-click to type a number")
    }
}

/// A few choices next to each other. True if another one was chosen.
pub fn choices<T: Copy + PartialEq>(ui: &mut Ui, value: &mut T, all: &[(T, &str)]) -> bool {
    let old = *value;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (v, name) in all {
            let p = theme::of(ui);
            let chosen = *value == *v;
            let text = RichText::new(*name).color(if chosen { p.accent } else { p.text });
            let button = egui::Button::new(text).fill(if chosen { p.chosen } else { p.raised });
            let r = ui.add(button);
            r.widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), chosen, *name));
            if r.clicked() {
                *value = *v;
            }
        }
    });
    *value != old
}

/// Choices as symbols.
pub fn icon_choices<T: Copy + PartialEq>(ui: &mut Ui, value: &mut T, all: &[(T, Icon, &str)]) -> bool {
    let old = *value;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (v, icon, name) in all {
            if icon_button(ui, *icon, name, *value == *v).clicked() {
                *value = *v;
            }
        }
    });
    *value != old
}

/// A menu to choose from. True if another one was chosen.
pub fn pick<T: Copy + PartialEq>(ui: &mut Ui, id: &str, value: &mut T, name: &str, all: &[(T, &str)]) -> bool {
    let old = *value;
    let shown = all.iter().find(|(v, _)| v == value).map_or("", |(_, n)| n);
    let r = egui::ComboBox::from_id_salt(id).selected_text(shown).width(ui.spacing().combo_width).show_ui(ui, |ui| {
        all.iter().for_each(|(v, n)| {
            ui.selectable_value(value, *v, *n);
        });
    });
    r.response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, format!("{name}: {shown}")));
    *value != old
}

pub fn toggle(ui: &mut Ui, value: &mut bool, text: &str) -> Response {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(text.into(), font, Color32::PLACEHOLDER);
    let (rect, mut r) = ui.allocate_exact_size(vec2(38.0 + galley.size().x, 24.0), Sense::click());
    if r.clicked() {
        *value = !*value;
        r.mark_changed();
    }
    r.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *value, text));
    let p = theme::of(ui);
    let t = ui.ctx().animate_bool(r.id, *value);
    let track = Rect::from_min_size(pos2(rect.left(), rect.center().y - 8.0), vec2(30.0, 16.0));
    ui.painter().rect_filled(track, 8.0, if *value { p.accent } else { p.hover });
    let knob = pos2(egui::lerp(track.left() + 8.0..=track.right() - 8.0, t), track.center().y);
    ui.painter().circle_filled(knob, 5.5, if *value { p.on_accent } else { p.weak });
    let color = if ui.is_enabled() { p.text } else { p.weak };
    ui.painter().galley(pos2(rect.left() + 38.0, rect.center().y - galley.size().y / 2.0), galley, color);
    focus_ring(ui, &r, rect);
    r
}

/// An entry of a menu, with its shortcut.
pub fn entry(ui: &mut Ui, text: &str, shortcut: &str) -> bool {
    let weak = theme::of(ui).weak;
    let shortcut = RichText::new(shortcut).small().color(weak);
    let button = egui::Button::new(text).right_text(shortcut).fill(Color32::TRANSPARENT);
    let r = ui.add_sized(vec2(ui.available_width().max(190.0), 26.0), button);
    if r.clicked() {
        ui.close();
    }
    r.clicked()
}

/// A line with a name on the left and something to change on the right.
pub fn row<R>(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.label(name);
        ui.with_layout(Layout::right_to_left(Align::Center), add).inner
    })
    .inner
}

pub fn separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, 20.0), Sense::hover());
    ui.painter().vline(rect.center().x, rect.y_range(), Stroke::new(1.0, theme::of(ui).line));
}

pub fn color32(c: [f32; 3]) -> Color32 {
    let [r, g, b] = drawcraft_core::color::to_bytes(c);
    Color32::from_rgb(r, g, b)
}

pub fn swatch(ui: &mut Ui, color: [f32; 3], size: f32, name: &str) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::ColorWell, ui.is_enabled(), name));
    let p = theme::of(ui);
    ui.painter().rect_filled(rect, 5.0, color32(color));
    let line = if r.hovered() || r.has_focus() { p.accent } else { p.line };
    ui.painter().rect_stroke(rect, CornerRadius::same(5), Stroke::new(1.0, line), StrokeKind::Inside);
    r.on_hover_text(name)
}
