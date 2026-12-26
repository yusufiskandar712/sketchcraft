//! The color panel: a ring for the hue with a square inside, bars, codes, and saved colors.

use crate::app::App;
use crate::icons::Icon;
use crate::settings::Swatches;
use crate::theme;
use crate::widgets::{Bar, color32, hint, icon_button_sized, swatch};
use drawcraft_core::color::{Harmony, Hsv, hex, parse_hex};
use eframe::egui::{self, Color32, Id, Mesh, Pos2, Rect, Role, Sense, Shape, Stroke, Ui, WidgetInfo, pos2, vec2};
use std::f32::consts::TAU;

fn ring_and_square(ui: &mut Ui, color: &mut Hsv, size: f32) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(size, size), Sense::click_and_drag());
    let old = *color;
    r.widget_info(|| WidgetInfo::labeled(Role::ColorWell, true, format!("Color wheel, {}", hex(old.rgb()))));
    let c = rect.center();
    let (outer, inner) = (size / 2.0 - 1.0, size / 2.0 - 17.0);
    let half = inner * 0.68;
    let square = Rect::from_center_size(c, vec2(half, half) * 2.0);
    let on_ring = Id::unique("color ring");
    if let Some(at) = r.interact_pointer_pos().filter(|_| r.is_pointer_button_down_on() || r.clicked()) {
        // Where the drag began decides, not where it is now.
        let ring = if r.drag_started() || r.clicked() || ui.input(|i| i.pointer.any_pressed()) {
            let on = at.distance(c) > (inner - 4.0).min(half * std::f32::consts::SQRT_2);
            ui.data_mut(|d| d.insert_temp(on_ring, on));
            on
        } else {
            ui.data(|d| d.get_temp(on_ring)).unwrap_or(false)
        };
        if ring {
            color.h = ((at - c).angle() / TAU).rem_euclid(1.0);
        } else {
            color.s = ((at.x - square.left()) / square.width()).clamp(0.0, 1.0);
            color.v = 1.0 - ((at.y - square.top()) / square.height()).clamp(0.0, 1.0);
        }
    }
    let mut mesh = Mesh::default();
    let n = 96;
    for i in 0..=n {
        let a = i as f32 / n as f32;
        let d = egui::Vec2::angled(a * TAU);
        let shade = color32(Hsv { h: a % 1.0, s: 1.0, v: 1.0 }.rgb());
        mesh.colored_vertex(c + d * inner, shade);
        mesh.colored_vertex(c + d * outer, shade);
        if i < n {
            let k = i * 2;
            mesh.add_triangle(k, k + 1, k + 2);
            mesh.add_triangle(k + 1, k + 2, k + 3);
        }
    }
    // Colors between corners are not even with four points, so the square has many.
    let n = 14;
    let start = mesh.vertices.len() as u32;
    for y in 0..=n {
        for x in 0..=n {
            let (s, v) = (x as f32 / n as f32, 1.0 - y as f32 / n as f32);
            let at = pos2(egui::lerp(square.x_range(), s), egui::lerp(square.y_range(), 1.0 - v));
            mesh.colored_vertex(at, color32(Hsv { h: color.h, s, v }.rgb()));
            if x < n && y < n {
                let k = start + y * (n + 1) + x;
                mesh.add_triangle(k, k + 1, k + n + 1);
                mesh.add_triangle(k + 1, k + n + 1, k + n + 2);
            }
        }
    }
    let painter = ui.painter();
    painter.add(Shape::mesh(mesh));
    let mark = |at: Pos2, r: f32, fill: Color32| {
        painter.circle_filled(at, r, fill);
        painter.circle_stroke(at, r, Stroke::new(3.0, Color32::from_black_alpha(120)));
        painter.circle_stroke(at, r, Stroke::new(1.6, Color32::WHITE));
    };
    mark(
        c + egui::Vec2::angled(color.h * TAU) * ((outer + inner) / 2.0),
        6.5,
        color32(Hsv { h: color.h, s: 1.0, v: 1.0 }.rgb()),
    );
    let at = pos2(egui::lerp(square.x_range(), color.s), egui::lerp(square.y_range(), 1.0 - color.v));
    mark(at, 6.5, color32(color.rgb()));
    *color != old
}

impl App {
    pub fn color_panel(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| ring_and_square(ui, &mut self.color, 178.0));
        let c = &mut self.color;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            Bar { scale: 360.0, unit: "°", ..Bar::percent("Hue") }.range(0.0..=0.9999).show(ui, &mut c.h);
            Bar::percent("Saturation").show(ui, &mut c.s);
            Bar::percent("Brightness").show(ui, &mut c.v);
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            self.hex_field(ui);
            let id = Id::unique("harmony");
            let mut kind = ui.data(|d| d.get_temp(id)).unwrap_or(Harmony::Analogous);
            crate::widgets::pick(ui, "harmony", &mut kind, "Harmony", &Harmony::ALL.map(|h| (h, h.name())));
            ui.data_mut(|d| d.insert_temp(id, kind));
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let kind = ui.data(|d| d.get_temp(Id::unique("harmony"))).unwrap_or(Harmony::Analogous);
            for h in kind.colors(self.color) {
                if swatch(ui, h.rgb(), 21.0, &format!("Harmony {}", hex(h.rgb()))).clicked() {
                    self.color = h;
                }
            }
        });
        if !self.settings.recent_colors.is_empty() {
            hint(ui, "Recent");
            let list = self.settings.recent_colors.clone();
            self.color_row(ui, list.iter().take(10).copied(), "Recent color");
        }
        self.saved_colors(ui);
    }

    fn hex_field(&mut self, ui: &mut Ui) {
        let id = Id::unique("hex");
        let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| hex(self.color.rgb()));
        let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(62.0).char_limit(9));
        r.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, "Color code"));
        if r.changed() {
            if let Some(c) = parse_hex(&text) {
                self.color = Hsv::from_rgb(c, self.color);
            }
        }
        // Asked outside: both need the lock of the context.
        let typing = r.has_focus();
        ui.data_mut(|d| {
            if typing {
                d.insert_temp(id, text);
            } else {
                d.remove_temp::<String>(id);
            }
        });
    }

    fn color_row(&mut self, ui: &mut Ui, list: impl Iterator<Item = [f32; 3]>, name: &str) -> Option<usize> {
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
            for (i, c) in list.enumerate() {
                let r = swatch(ui, c, 21.0, &format!("{name} {}", hex(c)));
                if r.clicked() {
                    self.color = Hsv::from_rgb(c, self.color);
                } else if r.secondary_clicked() {
                    remove = Some(i);
                }
            }
        });
        remove
    }

    fn saved_colors(&mut self, ui: &mut Ui) {
        let id = Id::unique("which swatches");
        let mut which =
            ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0).min(self.settings.swatches.len().saturating_sub(1));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let names: Vec<_> = self.settings.swatches.iter().map(|s| s.name.clone()).collect();
            let all: Vec<_> = names.iter().enumerate().map(|(i, n)| (i, n.as_str())).collect();
            crate::widgets::pick(ui, "swatches", &mut which, "Palette", &all);
            if icon_button_sized(ui, Icon::Plus, "Add this color to the palette", false, 24.0).clicked() {
                let c = self.color.rgb();
                match self.settings.swatches.get_mut(which) {
                    Some(s) if !s.colors.contains(&c) => s.colors.push(c),
                    Some(_) => {}
                    None => self.settings.swatches.push(Swatches { name: "Palette 1".into(), colors: vec![c] }),
                }
            }
            let more = icon_button_sized(ui, Icon::More, "More for palettes", false, 24.0);
            egui::Popup::menu(&more).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                ui.set_width(210.0);
                if let Some(s) = self.settings.swatches.get_mut(which) {
                    ui.add(egui::TextEdit::singleline(&mut s.name).desired_width(f32::INFINITY).char_limit(40));
                }
                if crate::widgets::entry(ui, "New palette", "") {
                    let n = self.settings.swatches.len() + 1;
                    self.settings.swatches.push(Swatches { name: format!("Palette {n}"), colors: vec![] });
                    which = n - 1;
                }
                if which < self.settings.swatches.len() && crate::widgets::entry(ui, "Delete palette", "") {
                    self.settings.swatches.remove(which);
                }
                hint(ui, "Right-click a color to remove it.");
            });
        });
        ui.data_mut(|d| d.insert_temp(id, which));
        let list = self.settings.swatches.get(which).map(|s| s.colors.clone()).unwrap_or_default();
        if list.is_empty() {
            ui.colored_label(theme::of(ui).weak, "Add colors with the plus.");
        }
        if let Some(i) = self.color_row(ui, list.into_iter(), "Saved color") {
            self.settings.swatches[which].colors.remove(i);
        }
    }
}
