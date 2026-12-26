//! The first screen: start something new, or go on with a drawing.

use crate::app::App;
use crate::commands::Command;
use crate::dialogs::Dialog;
use crate::icons::{self, Icon};
use crate::storage::{self, Entry};
use crate::theme;
use crate::widgets::{entry, hint, icon_button_sized, primary, title};
use drawcraft_core::presets::{DIGITAL, PRINT, Size, brushes};
use drawcraft_core::stroke::preview;
use eframe::egui::{
    self, Align, Align2, CentralPanel, Color32, ColorImage, Context, Frame, Layout, Margin, Panel, Rect, RichText,
    Role, ScrollArea, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, WidgetInfo, pos2, vec2,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Page {
    #[default]
    Drawings,
    Deleted,
}

type Picture = (SystemTime, Option<(u32, u32, TextureHandle)>);

#[derive(Default)]
pub struct Home {
    page: Page,
    all: Option<Vec<Entry>>,
    deleted: Vec<Entry>,
    pictures: HashMap<PathBuf, Picture>,
    search: String,
    by_name: bool,
    banner: Option<TextureHandle>,
}

impl Home {
    pub fn listed(&mut self, all: Vec<Entry>, deleted: Vec<Entry>) {
        (self.all, self.deleted) = (Some(all), deleted);
    }
    pub fn thumbnail(
        &mut self,
        ctx: &Context,
        path: PathBuf,
        changed: SystemTime,
        image: Option<(u32, u32, ColorImage)>,
    ) {
        let picture = image.map(|(w, h, i)| (w, h, ctx.load_texture("drawing", i, TextureOptions::LINEAR)));
        self.pictures.insert(path, (changed, picture));
    }
    pub fn has(&self, name: &str) -> bool {
        self.all.iter().flatten().any(|e| e.name == name)
    }

    /// Painted with our own brushes, once.
    fn banner(&mut self, ctx: &Context) -> TextureHandle {
        let make = || {
            const W: usize = 1200;
            const H: usize = 150;
            let mut out = vec![[0.043f32, 0.24, 0.2]; W * H];
            let all = brushes();
            // Brush, size, color, and the place: left, top, width, height.
            let strokes: [(&str, f32, [f32; 3], [usize; 4]); 9] = [
                ("Flat gouache", 90.0, [0.05, 0.42, 0.35], [0, 10, 760, 130]),
                ("Willow stick", 80.0, [0.17, 0.71, 0.59], [420, 0, 640, 110]),
                ("Loaded filbert", 60.0, [0.95, 0.77, 0.42], [640, 40, 520, 100]),
                ("Dry ink", 46.0, [0.91, 0.54, 0.29], [760, 0, 430, 80]),
                ("Brush pen", 26.0, [0.95, 0.96, 0.94], [700, 60, 460, 70]),
                ("Studio liner", 7.0, [0.95, 0.96, 0.94], [520, 96, 520, 46]),
                ("Coarse spray", 80.0, [0.95, 0.77, 0.42], [860, 10, 330, 130]),
                ("Falling leaves", 24.0, [0.61, 0.83, 0.69], [560, 0, 600, 90]),
                ("Soft pastel", 60.0, [0.78, 0.27, 0.18], [960, 60, 230, 90]),
            ];
            for (name, size, color, [x0, y0, w, h]) in strokes {
                let Some(b) = all.iter().find(|b| b.name == name) else { continue };
                let px = preview(&drawcraft_core::brush::Brush { size, ..b.clone() }, color, w as u32, h as u32);
                for (i, p) in px.chunks(4).enumerate() {
                    let (x, y) = (x0 + i % w, y0 + i / w);
                    if x < W && y < H {
                        let a = p[3] as f32 / 255.0;
                        let o = &mut out[y * W + x];
                        *o = std::array::from_fn(|c| o[c] * (1.0 - a) + p[c] as f32 / 255.0 * a);
                    }
                }
            }
            let px = out.iter().map(|c| crate::widgets::color32(*c)).collect();
            ctx.load_texture("banner", ColorImage::new([W, H], px), TextureOptions::LINEAR)
        };
        self.banner.get_or_insert_with(make).clone()
    }
}

fn ago(t: SystemTime) -> String {
    let s = t.elapsed().map_or(0, |d| d.as_secs());
    let many = |n: u64, word: &str| if n == 1 { format!("1 {word} ago") } else { format!("{n} {word}s ago") };
    match s {
        0..60 => "Just now".into(),
        60..3600 => many(s / 60, "minute"),
        3600..86400 => many(s / 3600, "hour"),
        86400..2_592_000 => many(s / 86400, "day"),
        2_592_000..31_536_000 => many(s / 2_592_000, "month"),
        _ => many(s / 31_536_000, "year"),
    }
}

impl App {
    pub fn home_screen(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let p = theme::of(ui);
        let side = Frame::new().fill(p.panel).inner_margin(Margin::symmetric(12, 16));
        Panel::left("home").exact_size(196.0).resizable(false).frame(side).show(ui, |ui| self.home_side(ui));
        CentralPanel::default().frame(Frame::new().fill(p.canvas).inner_margin(Margin::symmetric(24, 18))).show(
            ui,
            |ui| {
                ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_max_width(ui.available_width() - 10.0);
                    ui.spacing_mut().item_spacing.y = 10.0;
                    // Fields have the color of the background here. They need another one to be seen.
                    let v = ui.visuals_mut();
                    v.text_edit_bg_color = Some(p.panel);
                    v.widgets.inactive.weak_bg_fill = p.panel;
                    if self.home.page == Page::Drawings {
                        self.start_area(ui, &ctx);
                    }
                    self.drawing_grid(ui);
                });
            },
        );
    }

    fn home_side(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let p = theme::of(ui);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
            icons::logo(ui.painter(), rect, p.accent, p.on_accent);
            ui.label(RichText::new("DrawCraft").font(theme::bold(17.0)));
        });
        ui.add_space(12.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        let item = |ui: &mut Ui, icon: Icon, text: &str, chosen: bool| {
            let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
            r.widget_info(|| WidgetInfo::selected(Role::Button, true, chosen, text));
            let back = if chosen {
                p.chosen
            } else if r.hovered() || r.has_focus() {
                p.hover
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(rect, 8.0, back);
            let color = if chosen { p.accent } else { p.text };
            let at = Rect::from_center_size(rect.left_center() + vec2(18.0, 0.0), vec2(18.0, 18.0));
            icons::paint(ui.painter(), at, icon, color);
            let font = egui::TextStyle::Body.resolve(ui.style());
            ui.painter().text(rect.left_center() + vec2(36.0, 0.0), Align2::LEFT_CENTER, text, font, color);
            r.clicked()
        };
        if item(ui, Icon::Home, "Drawings", self.home.page == Page::Drawings) {
            self.home.page = Page::Drawings;
        }
        if item(ui, Icon::Trash, "Deleted", self.home.page == Page::Deleted) {
            self.home.page = Page::Deleted;
        }
        if item(ui, Icon::Folder, "Open a file", false) {
            self.run(&ctx, Command::Open);
        }
        if item(ui, Icon::Gear, "Settings", false) {
            self.run(&ctx, Command::Settings);
        }
        if !self.sessions.is_empty() {
            ui.add_space(14.0);
            hint(ui, "Open now");
            let names: Vec<_> = self.sessions.iter().map(|s| s.name.clone()).collect();
            for (i, name) in names.iter().enumerate() {
                if item(ui, Icon::Brush, name, false) {
                    self.show(Some(i));
                }
            }
        }
    }

    fn start_area(&mut self, ui: &mut Ui, ctx: &Context) {
        let banner = self.home.banner(ctx);
        let wide = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(wide, 132.0), Sense::hover());
        // The right end of the picture has the most to see.
        let part = (wide / 132.0 / 8.0).min(1.0);
        let cut = Rect::from_min_max(pos2(1.0 - part, 0.0), pos2(1.0, 1.0));
        egui::Image::new(&banner).corner_radius(12).uv(cut).paint_at(ui, rect);
        let inside = rect.shrink2(vec2(22.0, 20.0));
        let mut on = ui.new_child(egui::UiBuilder::new().max_rect(inside).layout(Layout::top_down(Align::Min)));
        on.label(RichText::new("What do you want to draw?").font(theme::bold(22.0)).color(Color32::WHITE));
        on.add_space(10.0);
        on.horizontal(|ui| {
            if primary(ui, "New drawing").clicked() {
                self.dialog = Some(Dialog::new_drawing());
            }
            if ui.button("Open a file").clicked() {
                self.run(ctx, Command::Open);
            }
        });
        title(ui, "Start with a size");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for s in DIGITAL.iter().chain(&PRINT) {
                if size_card(ui, s) {
                    self.new_drawing(s.w, s.h, s.ppi, Some([1.0; 3]));
                }
            }
        });
        ui.add_space(6.0);
    }

    fn drawing_grid(&mut self, ui: &mut Ui) {
        let deleted = self.home.page == Page::Deleted;
        ui.horizontal(|ui| {
            title(ui, if deleted { "Deleted" } else { "Your drawings" });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let field = egui::TextEdit::singleline(&mut self.home.search).hint_text("Search").desired_width(150.0);
                ui.add(field).widget_info(|| WidgetInfo::labeled(Role::TextInput, true, "Search drawings"));
                crate::widgets::choices(ui, &mut self.home.by_name, &[(false, "Newest"), (true, "Name")]);
            });
        });
        if deleted {
            hint(ui, "Drawings stay here until you delete them for good.");
        }
        let search = self.home.search.trim().to_lowercase();
        let source = if deleted { Some(&self.home.deleted) } else { self.home.all.as_ref() };
        let Some(source) = source else {
            ui.spinner();
            return;
        };
        let mut list: Vec<(PathBuf, String, SystemTime, u64)> = source
            .iter()
            .filter(|e| e.name.to_lowercase().contains(&search))
            .map(|e| (e.path.clone(), e.name.clone(), e.changed, e.bytes))
            .collect();
        if self.home.by_name {
            list.sort_by_key(|e| e.1.to_lowercase());
        }
        if list.is_empty() {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                crate::panels::emblem(ui, if deleted { Icon::Trash } else { Icon::Brush });
                let text = match (search.is_empty(), deleted) {
                    (false, _) => "No drawing has this name.",
                    (_, true) => "Nothing was deleted.",
                    _ => "Your drawings will be here after you save them.",
                };
                ui.label(text);
                if !deleted && search.is_empty() {
                    hint(ui, &format!("Folder: {}", self.settings.library.display()));
                }
            });
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(14.0, 14.0);
            for (path, name, changed, bytes) in list {
                self.drawing_card(ui, deleted, path, &name, changed, bytes);
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn drawing_card(&mut self, ui: &mut Ui, deleted: bool, path: PathBuf, name: &str, changed: SystemTime, bytes: u64) {
        let p = theme::of(ui);
        let (rect, r) = ui.allocate_exact_size(vec2(172.0, 176.0), Sense::click());
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Drawing {name}")));
        ui.painter().rect_filled(rect, 10.0, p.panel);
        let picture = Rect::from_min_size(rect.min, vec2(172.0, 128.0)).shrink(8.0);
        let mut size = String::new();
        match self.home.pictures.get(&path) {
            Some((_, Some((w, h, t)))) => {
                size = format!(" · {w} × {h}");
                let s = t.resolution_vec2();
                let fit =
                    Rect::from_center_size(picture.center(), s * (picture.width() / s.x).min(picture.height() / s.y));
                egui::Image::new(t).corner_radius(4).paint_at(ui, fit);
            }
            Some((_, None)) => {
                let font = egui::TextStyle::Small.resolve(ui.style());
                ui.painter().text(picture.center(), Align2::CENTER_CENTER, "No preview", font, p.weak);
            }
            None => {}
        }
        if r.hovered() || r.has_focus() {
            ui.painter().rect_stroke(rect, 10.0, Stroke::new(1.5, p.accent), StrokeKind::Inside);
        }
        let text = ui.painter_at(rect.shrink2(vec2(10.0, 0.0)).with_max_x(rect.right() - 34.0));
        let at = pos2(rect.left() + 10.0, rect.top() + 132.0);
        text.text(at, Align2::LEFT_TOP, name, theme::bold(13.0), p.text);
        let small = egui::TextStyle::Small.resolve(ui.style());
        text.text(at + vec2(0.0, 19.0), Align2::LEFT_TOP, ago(changed), small, p.weak);

        let spot = Rect::from_min_size(rect.right_bottom() - vec2(34.0, 42.0), vec2(28.0, 28.0));
        let mut on = ui.new_child(egui::UiBuilder::new().max_rect(spot).id_salt(&path));
        let more = icon_button_sized(&mut on, Icon::More, &format!("More for {name}"), false, 28.0);
        let menu = |app: &mut App, ui: &mut Ui| {
            ui.set_width(200.0);
            hint(ui, &format!("{:.1} MB{size}", bytes as f64 / 1e6));
            app.drawing_menu(ui, deleted, &path, name);
        };
        egui::Popup::menu(&more).show(|ui| menu(self, ui));
        r.context_menu(|ui| menu(self, ui));
        if r.clicked() {
            if deleted {
                self.tell("Restore the drawing to open it.");
            } else {
                self.open(&path);
            }
        }
    }

    fn drawing_menu(&mut self, ui: &mut Ui, deleted: bool, path: &std::path::Path, name: &str) {
        let library = self.settings.library.clone();
        let open = self.sessions.iter().any(|s| s.path.as_deref() == Some(path));
        let mut done: Option<Result<PathBuf, String>> = None;
        if deleted {
            if entry(ui, "Restore", "") {
                done = Some(storage::move_to(path, &library));
            }
            if entry(ui, "Delete for good", "") {
                self.dialog = Some(Dialog::DeleteForGood(path.into()));
            }
        } else {
            if entry(ui, "Open", "") {
                self.open(path);
            }
            // Names and places of open drawings are changed with "Save as".
            if ui.add_enabled_ui(!open, |ui| entry(ui, "Rename", "")).inner {
                self.dialog = Some(Dialog::Rename(path.into(), name.into()));
            }
            if entry(ui, "Duplicate", "") {
                done = Some(storage::duplicate(path));
            }
            if entry(ui, "Show in folder", "") {
                // Explorer wants the path and its switch as one piece.
                let shown = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
                if let Err(e) = shown {
                    self.complain(format!("The folder was not opened: {e}"));
                }
            }
            if ui.add_enabled_ui(!open, |ui| entry(ui, "Delete", "")).inner {
                done = Some(storage::move_to(path, &storage::deleted_folder(&library)));
                self.settings.recent_files.retain(|p| p != path);
            }
        }
        match done {
            Some(Ok(_)) => self.refresh(),
            Some(Err(problem)) => self.complain(problem),
            None => {}
        }
    }
}

fn size_card(ui: &mut Ui, s: &Size) -> bool {
    let p = theme::of(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(84.0, 106.0), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("New {} {} by {}", s.name, s.w, s.h)));
    ui.painter().rect_filled(rect, 10.0, if r.hovered() { p.hover } else { p.panel });
    let long = s.w.max(s.h) as f32;
    let sheet =
        Rect::from_center_size(rect.center_top() + vec2(0.0, 36.0), vec2(s.w as f32, s.h as f32) * (48.0 / long));
    let line = if r.hovered() || r.has_focus() { p.accent } else { p.weak };
    ui.painter().rect(sheet, 2.0, p.canvas, Stroke::new(1.3, line), StrokeKind::Inside);
    let small = egui::TextStyle::Small.resolve(ui.style());
    ui.painter().text(rect.center_bottom() - vec2(0.0, 32.0), Align2::CENTER_CENTER, s.name, theme::bold(12.0), p.text);
    let text = format!("{} × {}", s.w, s.h);
    ui.painter().text(rect.center_bottom() - vec2(0.0, 15.0), Align2::CENTER_CENTER, text, small, p.weak);
    r.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn times() {
        let t = |s| ago(SystemTime::now() - Duration::from_secs(s));
        assert_eq!([t(5), t(70), t(7300), t(90_000)], ["Just now", "1 minute ago", "2 hours ago", "1 day ago"]);
    }
}
