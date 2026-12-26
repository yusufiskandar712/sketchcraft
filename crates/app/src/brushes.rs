//! The brush library and the editor for all settings of a brush.

use crate::app::App;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{Bar, entry, hint, icon_button_sized, pick, row, title, toggle};
use drawcraft_core::brush::{Brush, MAX_SIZE, from_file, to_file};
use drawcraft_core::compose::picture;
use drawcraft_core::doc::Document;
use drawcraft_core::edit::{Editor, Tool as Kind};
use drawcraft_core::format::write_file;
use drawcraft_core::geom::p2;
use drawcraft_core::presets;
use drawcraft_core::stroke::{Sample, preview};
use drawcraft_core::texture::{Grain, Tip};
use eframe::egui::{
    self, Align2, Color32, ColorImage, Context, Id, Rect, Role, ScrollArea, Sense, StrokeKind, TextureHandle,
    TextureOptions, Ui, WidgetInfo, pos2, vec2,
};
use std::collections::HashMap;

/// Next to the categories of the brushes themselves.
const ALL: &str = "All";
const FAVORITES: &str = "Favorites";

const PICTURE: [u32; 2] = [200, 40];

#[derive(Default)]
pub struct BrushPanel {
    pub editing: bool,
    search: String,
    category: Option<String>,
    /// Pictures of strokes, and the brush that each one shows.
    pictures: HashMap<String, (Brush, bool, TextureHandle)>,
    trial: Option<Trial>,
}

/// A small canvas to try the brush on.
struct Trial {
    editor: Editor,
    texture: TextureHandle,
    drawing: bool,
}

const TRIAL: [u32; 2] = [220, 110];

impl BrushPanel {
    fn picture(&mut self, ctx: &Context, key: &str, b: &Brush) -> TextureHandle {
        let dark = ctx.theme() == egui::Theme::Dark;
        // The size in use does not change the picture, so it must not be made again for it.
        let shown = Brush { size: b.size.min(30.0), name: String::new(), smoothing: 0.0, opacity: 1.0, ..b.clone() };
        if let Some((old, d, t)) = self.pictures.get(key) {
            if *old == shown && *d == dark {
                return t.clone();
            }
        }
        let [w, h] = PICTURE;
        let px = preview(&shown, if dark { [0.92; 3] } else { [0.12; 3] }, w, h);
        let image = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px);
        let t = ctx.load_texture("brush", image, TextureOptions::LINEAR);
        self.pictures.insert(key.into(), (shown, dark, t.clone()));
        t
    }
}

fn trial_image(e: &Editor) -> ColorImage {
    let px = picture(e.doc(), e.doc().rect());
    let px = px.iter().map(|p| {
        let [r, g, b, _] = p.map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
        Color32::from_rgb(r, g, b)
    });
    ColorImage::new(TRIAL.map(|v| v as usize), px.collect())
}

impl App {
    pub fn brush_panel(&mut self, ui: &mut Ui) {
        if self.brush_panel.editing { self.brush_editor(ui) } else { self.brush_list(ui) }
    }

    fn brush_list(&mut self, ui: &mut Ui) {
        let p = theme::of(ui);
        ui.horizontal(|ui| {
            title(ui, "Brushes");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                let more = icon_button_sized(ui, Icon::More, "More for brushes", false, 26.0);
                egui::Popup::menu(&more).show(|ui| self.library_menu(ui));
                if icon_button_sized(ui, Icon::Plus, "New brush from the current one", false, 26.0).clicked() {
                    self.keep_as_new();
                    self.brush_panel.editing = true;
                }
            });
        });
        let field =
            egui::TextEdit::singleline(&mut self.brush_panel.search).hint_text("Search").margin(vec2(26.0, 4.0));
        let r = ui.add_sized(vec2(ui.available_width(), 26.0), field);
        r.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, "Search brushes"));
        icons::paint(
            ui.painter(),
            Rect::from_center_size(r.rect.left_center() + vec2(14.0, 0.0), vec2(15.0, 15.0)),
            Icon::Search,
            p.weak,
        );

        let mut names = vec![ALL.to_owned(), FAVORITES.to_owned()];
        for b in &self.brushes {
            if !names.contains(&b.category) {
                names.push(b.category.clone());
            }
        }
        let chosen = self.brush_panel.category.clone().filter(|c| names.contains(c)).unwrap_or(ALL.into());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
            ui.spacing_mut().button_padding = vec2(6.0, 2.0);
            ui.spacing_mut().interact_size.y = 20.0;
            for n in &names {
                let on = *n == chosen;
                let text = egui::RichText::new(n).small().color(if on { p.accent } else { p.text });
                if ui.add(egui::Button::new(text).fill(if on { p.chosen } else { p.raised })).clicked() {
                    self.brush_panel.category = Some(n.clone());
                }
            }
        });
        let search = self.brush_panel.search.trim().to_lowercase();
        let fits = |b: &Brush| {
            let text = format!("{} {}", b.name, b.category).to_lowercase();
            // A search looks everywhere.
            if !search.is_empty() {
                return text.contains(&search);
            }
            chosen == ALL || b.category == chosen || (chosen == FAVORITES && self.settings.favorites.contains(&b.name))
        };
        let list: Vec<usize> = (0..self.brushes.len()).filter(|i| fits(&self.brushes[*i])).collect();
        if list.is_empty() {
            hint(ui, if chosen == FAVORITES { "Mark brushes with the star." } else { "No brush has this name." });
        }
        const HIGH: f32 = 54.0;
        ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, HIGH, list.len(), |ui, part| {
            for i in &list[part] {
                self.brush_row(ui, *i, HIGH);
            }
        });
    }

    fn brush_row(&mut self, ui: &mut Ui, i: usize, high: f32) {
        let p = theme::of(ui);
        let b = self.brushes[i].clone();
        let chosen = self.settings.options.brush_of(self.tool).name == b.name;
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::click());
        r.widget_info(|| WidgetInfo::selected(Role::Button, true, chosen, format!("Brush {}", b.name)));
        let back = if chosen {
            p.chosen
        } else if r.hovered() {
            p.hover
        } else {
            p.raised
        };
        ui.painter().rect_filled(rect, 7.0, back);
        let picture = self.brush_panel.picture(ui.ctx(), &b.name, &b);
        let at = Rect::from_min_size(rect.min + vec2(6.0, 15.0), vec2(PICTURE[0] as f32, PICTURE[1] as f32));
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        ui.painter_at(rect).image(picture.id(), at, whole, Color32::WHITE);
        let font = egui::TextStyle::Small.resolve(ui.style());
        ui.painter().text(rect.min + vec2(8.0, 4.0), Align2::LEFT_TOP, &b.name, font, p.text);
        let star = Rect::from_min_size(pos2(rect.right() - 24.0, rect.top() + 2.0), vec2(20.0, 20.0));
        let loved = self.settings.favorites.contains(&b.name);
        let s = ui.interact(star, Id::unique(("star", &b.name)), Sense::click());
        s.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, loved, format!("Favorite {}", b.name)));
        if loved || r.hovered() || s.hovered() || s.has_focus() {
            icons::paint(ui.painter(), star.shrink(3.0), Icon::Star, if loved { p.accent } else { p.weak });
        }
        if s.clicked() {
            if !self.settings.favorites.remove(&b.name) {
                self.settings.favorites.insert(b.name.clone());
            }
        } else if r.clicked() {
            *self.settings.options.brush_of(self.tool) = b.clone();
        }
        r.context_menu(|ui| {
            ui.set_width(180.0);
            if entry(ui, "Edit", "") {
                *self.settings.options.brush_of(self.tool) = b.clone();
                self.brush_panel.editing = true;
            }
            if entry(ui, "Duplicate", "") {
                let mut copy = b.clone();
                copy.name = self.free_brush_name(&b.name);
                self.brushes.insert(i + 1, copy);
            }
            if entry(ui, "Export", "") {
                self.export_brushes(&[b.clone()], &b.name);
            }
            if entry(ui, "Delete", "") {
                self.brushes.remove(i);
                self.tell(format!(
                    "Deleted {}. \"Restore original brushes\" brings back brushes that came with DrawCraft.",
                    b.name
                ));
            }
        });
    }

    fn library_menu(&mut self, ui: &mut Ui) {
        ui.set_width(230.0);
        if entry(ui, "Import brushes", "") {
            let files = rfd::FileDialog::new().add_filter("DrawCraft brushes", &["json"]).pick_files();
            for path in files.into_iter().flatten() {
                match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| from_file(&t)) {
                    Ok(list) => {
                        let count = list.len();
                        for mut b in list {
                            b.name = self.free_brush_name(&b.name);
                            self.brushes.push(b);
                        }
                        self.tell(format!("Added {count} brushes"));
                    }
                    Err(problem) => self.complain(problem),
                }
            }
        }
        if entry(ui, "Export all brushes", "") {
            self.export_brushes(&self.brushes.clone(), "Brushes");
        }
        if entry(ui, "Restore original brushes", "") {
            self.restore_brushes();
        }
    }

    /// Brings back what came with the program. Brushes with other names stay.
    pub fn restore_brushes(&mut self) {
        let original = presets::brushes();
        self.brushes.retain(|b| !original.iter().any(|o| o.name == b.name));
        let own = std::mem::replace(&mut self.brushes, original);
        self.brushes.extend(own);
        self.tell("The original brushes are back. Your own are after them.");
    }

    fn export_brushes(&mut self, list: &[Brush], name: &str) {
        let file = format!("{}.json", crate::storage::clean_name(name));
        let dialog = rfd::FileDialog::new().add_filter("DrawCraft brushes", &["json"]).set_file_name(file);
        if let Some(path) = dialog.save_file() {
            match write_file(&path, to_file(list).as_bytes()) {
                Ok(()) => self.tell("Exported brushes"),
                Err(problem) => self.complain(problem),
            }
        }
    }

    pub fn free_brush_name(&self, name: &str) -> String {
        let used = |n: &String| self.brushes.iter().any(|b| b.name == *n);
        let stem = name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end();
        std::iter::once(name.to_owned())
            .chain((2..).map(|i| format!("{stem} {i}")))
            .find(|n| !used(n))
            .expect("there is always another number")
    }

    fn keep_as_new(&mut self) {
        let mut b = self.settings.options.brush_of(self.tool).clone();
        b.name = self.free_brush_name(&b.name);
        if b.category.is_empty() {
            b.category = "Custom".into();
        }
        self.settings.options.brush_of(self.tool).name = b.name.clone();
        self.tell(format!("Added {}", b.name));
        self.brushes.push(b);
    }

    fn brush_editor(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            title(ui, "Brush settings");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button_sized(ui, Icon::Close, "Back to the brushes", false, 26.0).clicked() {
                    self.brush_panel.editing = false;
                }
            });
        });
        self.trial(ui);
        let known = self.settings.options.brush_of(self.tool).name.clone();
        let place = self.brushes.iter().position(|b| b.name == known);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let now = self.settings.options.brush_of(self.tool).clone();
            let changed = place.is_none_or(|i| self.brushes[i] != now);
            if ui
                .add_enabled(changed && place.is_some(), egui::Button::new("Update"))
                .on_hover_text("Changes the brush in the library")
                .clicked()
            {
                if let Some(i) = place {
                    self.brushes[i] = now.clone();
                    self.tell(format!("Updated {}", now.name));
                }
            }
            if ui.button("Save as new").clicked() {
                self.keep_as_new();
            }
            if ui.add_enabled(changed && place.is_some(), egui::Button::new("Reset")).clicked() {
                if let Some(i) = place {
                    *self.settings.options.brush_of(self.tool) = self.brushes[i].clone();
                }
            }
        });
        let tool = self.tool;
        let mut renamed = None;
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            let b = self.settings.options.brush_of(tool);
            // The name belongs to the library, so typing here renames the brush there as well.
            let mut name = b.name.clone();
            let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY).char_limit(60));
            r.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, "Name of the brush"));
            if r.changed() {
                renamed = Some(name);
            }
            settings(ui, b);
        });
        if let Some(name) = renamed.filter(|n| !n.trim().is_empty() && !self.brushes.iter().any(|b| b.name == *n)) {
            if let Some(i) = place {
                if self.settings.favorites.remove(&known) {
                    self.settings.favorites.insert(name.clone());
                }
                self.brushes[i].name = name.clone();
            }
            self.settings.options.brush_of(tool).name = name;
        }
    }

    fn trial(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let brush = self.settings.options.brush_of(self.tool).clone();
        let color = self.color.rgb();
        let t = self.brush_panel.trial.get_or_insert_with(|| {
            let editor = Editor::new(Document::new(TRIAL[0], TRIAL[1], 72.0, Some([1.0; 3])));
            let texture = ctx.load_texture("trial", trial_image(&editor), TextureOptions::LINEAR);
            Trial { editor, texture, drawing: false }
        });
        let (rect, r) = ui.allocate_exact_size(vec2(TRIAL[0] as f32, TRIAL[1] as f32), Sense::click_and_drag());
        r.widget_info(|| WidgetInfo::labeled(Role::Image, true, "Try the brush here"));
        let time = ui.input(|i| i.time);
        // Large brushes would only cover everything here.
        let brush = Brush { size: brush.size.min(60.0), ..brush };
        if let Some(at) = r.interact_pointer_pos().filter(|_| r.is_pointer_button_down_on()) {
            let force = ui.input(|i| {
                i.events.iter().rev().find_map(|e| match e {
                    egui::Event::Touch { force, .. } => *force,
                    _ => None,
                })
            });
            let pressure = self.settings.pressure.apply(force.unwrap_or(1.0));
            let s = Sample { p: p2(at.x - rect.left(), at.y - rect.top()), pressure, t: time };
            if t.drawing {
                t.editor.extend_stroke(&[s]);
            } else {
                let kind = match self.tool {
                    crate::tools::Tool::Eraser => Kind::Erase,
                    crate::tools::Tool::Smudge => Kind::Smudge(self.settings.options.smudge_strength),
                    _ => Kind::Paint,
                };
                t.drawing = t.editor.begin_stroke(kind, &brush, color, s).is_ok();
            }
        } else if t.drawing {
            t.editor.end_stroke();
            t.drawing = false;
        }
        if !t.editor.take_dirty().is_empty() {
            t.texture.set(trial_image(&t.editor), TextureOptions::LINEAR);
        }
        let p = theme::of(ui);
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        ui.painter().image(t.texture.id(), rect, whole, Color32::WHITE);
        ui.painter().rect_stroke(rect, 4.0, egui::Stroke::new(1.0, p.line), StrokeKind::Outside);
        if t.editor.steps().0 == 0 && !t.drawing {
            let font = egui::TextStyle::Body.resolve(ui.style());
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Try the brush here",
                font,
                Color32::from_gray(110),
            );
        } else {
            let clear = Rect::from_min_size(rect.right_top() + vec2(-24.0, 2.0), vec2(22.0, 22.0));
            let c = ui.interact(clear, Id::unique("clear trial"), Sense::click()).on_hover_text("Clear");
            c.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Clear the trial"));
            icons::paint(ui.painter(), clear.shrink(4.0), Icon::Trash, Color32::from_gray(90));
            if c.clicked() {
                self.brush_panel.trial = None;
            }
        }
    }
}

fn settings(ui: &mut Ui, b: &mut Brush) {
    let section = |ui: &mut Ui, name: &str, open: bool, add: &mut dyn FnMut(&mut Ui)| {
        egui::CollapsingHeader::new(egui::RichText::new(name).font(theme::bold(12.5))).default_open(open).show(
            ui,
            |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                add(ui);
            },
        );
    };
    section(ui, "Tip", true, &mut |ui| {
        row(ui, "Shape", |ui| pick(ui, "tip", &mut b.tip, "Tip", &Tip::ALL.map(|t| (t, t.name()))));
        Bar::new("Size", 1.0..=MAX_SIZE, " px").curve(3.0).show(ui, &mut b.size);
        if b.tip == Tip::Round {
            Bar::percent("Hardness").show(ui, &mut b.hardness);
        }
        Bar::percent("Roundness").range(0.05..=1.0).show(ui, &mut b.roundness);
        Bar::new("Angle", -180.0..=180.0, "°").show(ui, &mut b.angle);
        toggle(ui, &mut b.follow, "Turn with the stroke");
    });
    section(ui, "Stroke", true, &mut |ui| {
        Bar::percent("Opacity").show(ui, &mut b.opacity);
        Bar::percent("Flow").show(ui, &mut b.flow);
        Bar::percent("Spacing").range(0.01..=3.0).curve(2.5).show(ui, &mut b.spacing);
        Bar::percent("Smoothing").show(ui, &mut b.smoothing);
        row(ui, "Blend mode", |ui| crate::layers::blend_menu(ui, "editor blend", &mut b.blend, false));
    });
    section(ui, "Pen pressure", false, &mut |ui| {
        Bar::percent("Size").show(ui, &mut b.pressure_size);
        Bar::percent("Smallest size").show(ui, &mut b.min_size);
        Bar::percent("Opacity").show(ui, &mut b.pressure_opacity);
        Bar::percent("Flow").show(ui, &mut b.pressure_flow);
    });
    section(ui, "Speed", false, &mut |ui| {
        Bar::percent("Thinner when fast").range(-1.0..=1.0).show(ui, &mut b.speed_size);
        Bar::percent("Lighter when fast").range(-1.0..=1.0).show(ui, &mut b.speed_opacity);
    });
    section(ui, "Taper", false, &mut |ui| {
        Bar::new("Start", 0.0..=20.0, " ×").decimals(1).curve(2.0).show(ui, &mut b.taper_in);
        Bar::new("End", 0.0..=20.0, " ×").decimals(1).curve(2.0).show(ui, &mut b.taper_out);
        hint(ui, "Length as a multiple of the size");
    });
    section(ui, "Variation", false, &mut |ui| {
        Bar::percent("Size").show(ui, &mut b.size_jitter);
        Bar::percent("Angle").show(ui, &mut b.angle_jitter);
        Bar::percent("Roundness").show(ui, &mut b.roundness_jitter);
        Bar::percent("Opacity").show(ui, &mut b.opacity_jitter);
        Bar::percent("Flow").show(ui, &mut b.flow_jitter);
        Bar::percent("Scatter").range(0.0..=5.0).curve(2.0).show(ui, &mut b.scatter);
        let mut count = b.count as f32;
        Bar::new("Prints at once", 1.0..=16.0, "").show(ui, &mut count);
        b.count = count.round() as u32;
    });
    section(ui, "Grain", false, &mut |ui| {
        row(ui, "Texture", |ui| pick(ui, "grain", &mut b.grain, "Grain", &Grain::ALL.map(|g| (g, g.name()))));
        if b.grain != Grain::None {
            Bar::percent("Scale").range(0.1..=10.0).curve(2.5).show(ui, &mut b.grain_scale);
            Bar::percent("Depth").show(ui, &mut b.grain_depth);
        }
    });
    section(ui, "Color", false, &mut |ui| {
        Bar::percent("Hue variation").show(ui, &mut b.hue_jitter);
        Bar::percent("Saturation variation").show(ui, &mut b.saturation_jitter);
        Bar::percent("Brightness variation").show(ui, &mut b.brightness_jitter);
        Bar::percent("Mix with canvas").show(ui, &mut b.mix);
    });
}
