//! Questions and forms in front of everything else.

use crate::app::App;
use crate::commands::{Command, FIXED, Shortcuts, write};
use crate::icons;
use crate::settings::Fingers;
use crate::theme::{self, Look};
use crate::widgets::{Bar, choices, hint, pick, primary, row, title, toggle};
use drawcraft_core::brush::PressureCurve;
use drawcraft_core::doc::{Document, MAX_SIDE, check_size};
use drawcraft_core::image_io::{Export, Kind};
use eframe::egui::{
    self, Align, Context, DragValue, Event, Id, Key, Layout, Modal, Pos2, Rect, RichText, Role, ScrollArea, Sense,
    Shape, Stroke, Ui, WidgetInfo, pos2, vec2,
};
use std::path::PathBuf;

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Unit {
    #[default]
    Pixels,
    Millimeters,
    Inches,
}

impl Unit {
    const ALL: [(Unit, &str); 3] = [(Unit::Pixels, "px"), (Unit::Millimeters, "mm"), (Unit::Inches, "in")];

    fn pixels(self, ppi: f32) -> f64 {
        match self {
            Unit::Pixels => 1.0,
            Unit::Millimeters => ppi as f64 / 25.4,
            Unit::Inches => ppi as f64,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Paper {
    White,
    Color,
    Transparent,
}

pub struct SizeForm {
    w: f64,
    h: f64,
    ppi: f32,
    unit: Unit,
    paper: Paper,
    /// Changing one side changes the other one too.
    keep: bool,
    ratio: f64,
    anchor: (u8, u8),
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Page {
    #[default]
    General,
    Input,
    Shortcuts,
    About,
}

#[derive(Default)]
pub struct SettingsForm {
    page: Page,
    /// The next keys are for this command.
    listening: Option<Command>,
}

pub enum Dialog {
    New(SizeForm),
    CanvasSize(SizeForm),
    ImageSize(SizeForm),
    Export(Export),
    Close(u64),
    Quit,
    DeleteForGood(PathBuf),
    Rename(PathBuf, String),
    Settings(SettingsForm),
}

impl Dialog {
    #[cfg(debug_assertions)]
    pub fn settings_page(page: Page) -> Self {
        Dialog::Settings(SettingsForm { page, listening: None })
    }

    pub fn new_drawing() -> Self {
        Dialog::New(SizeForm {
            w: 2048.0,
            h: 2048.0,
            ppi: 132.0,
            unit: Unit::Pixels,
            paper: Paper::White,
            keep: false,
            ratio: 1.0,
            anchor: (1, 1),
        })
    }

    pub fn size(doc: &Document, canvas: bool) -> Self {
        let form = SizeForm {
            w: doc.width as f64,
            h: doc.height as f64,
            ppi: doc.ppi,
            unit: Unit::Pixels,
            paper: Paper::White,
            keep: !canvas,
            ratio: doc.width as f64 / doc.height as f64,
            anchor: (1, 1),
        };
        if canvas { Dialog::CanvasSize(form) } else { Dialog::ImageSize(form) }
    }
}

impl SizeForm {
    fn pixels(&self) -> (u32, u32) {
        let k = self.unit.pixels(self.ppi);
        ((self.w * k).round() as u32, (self.h * k).round() as u32)
    }

    fn show(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let mut unit = self.unit;
            if choices(ui, &mut unit, &Unit::ALL) {
                let k = self.unit.pixels(self.ppi) / unit.pixels(self.ppi);
                (self.w, self.h, self.unit) = (self.w * k, self.h * k, unit);
            }
        });
        let most = MAX_SIDE as f64 / self.unit.pixels(self.ppi);
        let (decimals, speed) = (if self.unit == Unit::Pixels { 0 } else { 2 }, most / 2000.0);
        let (mut w, mut h) = (false, false);
        ui.horizontal(|ui| {
            w = labeled(
                ui,
                "Width",
                DragValue::new(&mut self.w).range(0.01..=most).max_decimals(decimals).speed(speed),
            );
            h = labeled(
                ui,
                "Height",
                DragValue::new(&mut self.h).range(0.01..=most).max_decimals(decimals).speed(speed),
            );
            labeled(ui, "Pixels per inch", DragValue::new(&mut self.ppi).range(1.0..=2400.0).max_decimals(1));
        });
        if self.keep && w {
            self.h = (self.w / self.ratio).min(most);
        } else if self.keep && h {
            self.w = (self.h * self.ratio).min(most);
        }
        let (w, h) = self.pixels();
        hint(ui, &format!("{w} × {h} pixels, {:.1} megapixels", w as f64 * h as f64 / 1e6));
    }
}

fn labeled(ui: &mut Ui, name: &str, field: DragValue) -> bool {
    ui.vertical(|ui| {
        hint(ui, name);
        let r = ui.add_sized(vec2(104.0, 28.0), field);
        r.widget_info(|| WidgetInfo::labeled(Role::SpinButton, true, name));
        r.changed()
    })
    .inner
}

/// The last line of a dialog. None while nothing was chosen.
fn answers(ui: &mut Ui, yes: &str, on: bool) -> Option<bool> {
    ui.add_space(8.0);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let ok = ui.add_enabled_ui(on, |ui| primary(ui, yes)).inner.clicked();
        let enter = on && ui.input(|i| i.key_pressed(Key::Enter));
        let no = ui.button("Cancel").clicked();
        if ok || enter { Some(true) } else { no.then_some(false) }
    })
    .inner
}

impl App {
    pub fn show_dialog(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.dialog.take() else { return };
        let wide = if matches!(dialog, Dialog::Settings(_)) { 620.0 } else { 380.0 };
        let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(18);
        let shown = Modal::new(Id::unique(("dialog", std::mem::discriminant(&dialog)))).frame(frame).show(ctx, |ui| {
            ui.set_width(wide);
            ui.spacing_mut().item_spacing.y = 9.0;
            self.dialog_content(ui, &mut dialog)
        });
        // While keys are being chosen, Escape only ends that.
        let busy = matches!(&dialog, Dialog::Settings(f) if f.listening.is_some());
        if !shown.inner && (busy || !shown.should_close()) && self.dialog.is_none() {
            self.dialog = Some(dialog);
        }
    }

    /// True when the dialog is done.
    fn dialog_content(&mut self, ui: &mut Ui, dialog: &mut Dialog) -> bool {
        let ctx = ui.ctx().clone();
        let name = match dialog {
            Dialog::New(_) => "New drawing",
            Dialog::CanvasSize(_) => "Canvas size",
            Dialog::ImageSize(_) => "Image size",
            Dialog::Export(_) => "Export",
            Dialog::Close(_) | Dialog::Quit => "Save your work?",
            Dialog::DeleteForGood(_) => "Delete for good?",
            Dialog::Rename(..) => "Rename",
            Dialog::Settings(_) => "Settings",
        };
        ui.label(RichText::new(name).font(theme::bold(17.0)));
        match dialog {
            Dialog::New(form) => {
                form.show(ui);
                row(ui, "Paper", |ui| {
                    let all =
                        [(Paper::Transparent, "Transparent"), (Paper::Color, "Chosen color"), (Paper::White, "White")];
                    choices(ui, &mut form.paper, &all);
                });
                let (w, h) = form.pixels();
                let fits = check_size(w, h);
                problem(ui, &fits);
                let answer = answers(ui, "Create", fits.is_ok());
                if answer == Some(true) {
                    let paper = match form.paper {
                        Paper::White => Some([1.0; 3]),
                        Paper::Color => Some(self.color.rgb()),
                        Paper::Transparent => None,
                    };
                    self.new_drawing(w, h, form.ppi, paper);
                }
                answer.is_some()
            }
            Dialog::CanvasSize(form) => {
                form.show(ui);
                hint(ui, "The drawing stays the same size. It keeps this place:");
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                    egui::Grid::new("anchor").spacing(vec2(3.0, 3.0)).show(ui, |ui| {
                        for y in 0..3u8 {
                            for x in 0..3u8 {
                                let on = form.anchor == (x, y);
                                let p = theme::of(ui);
                                let (rect, r) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
                                let down = ["top", "middle", "bottom"][y as usize];
                                let across = ["left", "center", "right"][x as usize];
                                r.widget_info(|| {
                                    WidgetInfo::selected(Role::RadioButton, true, on, format!("{down} {across}"))
                                });
                                ui.painter().rect_filled(rect, 5.0, if on { p.accent } else { p.raised });
                                if r.clicked() {
                                    form.anchor = (x, y);
                                }
                            }
                            ui.end_row();
                        }
                    });
                });
                let (w, h) = form.pixels();
                let fits = check_size(w, h);
                problem(ui, &fits);
                let answer = answers(ui, "Change", fits.is_ok());
                if answer == Some(true) {
                    let anchor = form.anchor;
                    self.edit(|s| {
                        s.fit = true;
                        s.editor.resize_canvas(w, h, anchor)
                    });
                }
                answer.is_some()
            }
            Dialog::ImageSize(form) => {
                form.show(ui);
                toggle(ui, &mut form.keep, "Keep the proportions");
                let (w, h) = form.pixels();
                let fits = check_size(w, h);
                problem(ui, &fits);
                let answer = answers(ui, "Change", fits.is_ok());
                if answer == Some(true) {
                    let ppi = form.ppi;
                    self.edit(|s| {
                        s.fit = true;
                        s.editor.resize_image(w, h, ppi)
                    });
                }
                answer.is_some()
            }
            Dialog::Export(how) => self.export_form(ui, how),
            Dialog::Close(id) => {
                let id = *id;
                let name = self.sessions.iter().find(|s| s.id == id).map(|s| s.name.clone()).unwrap_or_default();
                ui.label(format!("{name} has changes that are not saved."));
                let answer = save_answers(ui);
                match answer {
                    Some(Some(save)) => self.close_answer(id, save),
                    Some(None) | None => {}
                }
                answer.is_some()
            }
            Dialog::Quit => {
                ui.label("These drawings have changes that are not saved:");
                for s in self.sessions.iter().filter(|s| s.editor.is_modified()) {
                    ui.label(format!("•  {}", s.name));
                }
                let answer = save_answers(ui);
                if let Some(Some(save)) = answer {
                    self.quit_answer(&ctx, save);
                }
                answer.is_some()
            }
            Dialog::DeleteForGood(path) => {
                let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                ui.label(format!("{name} will be gone. This cannot be undone."));
                let answer = answers(ui, "Delete", true);
                if answer == Some(true) {
                    match std::fs::remove_file(&*path) {
                        Ok(()) => self.refresh(),
                        Err(e) => self.complain(format!("{name} was not deleted: {e}")),
                    }
                }
                answer.is_some()
            }
            Dialog::Rename(path, name) => {
                let r = ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY).char_limit(120));
                r.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, "New name"));
                if !r.has_focus() && !r.lost_focus() {
                    r.request_focus();
                }
                let answer = answers(ui, "Rename", !name.trim().is_empty());
                if answer == Some(true) {
                    match crate::storage::rename(path, name) {
                        Ok(_) => self.refresh(),
                        Err(problem) => self.complain(problem),
                    }
                }
                answer.is_some()
            }
            Dialog::Settings(form) => {
                self.settings_form(ui, form);
                ui.add_space(6.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| primary(ui, "Done").clicked()).inner
            }
        }
    }

    fn export_form(&mut self, ui: &mut Ui, how: &mut Export) -> bool {
        let Some((w, h, ppi)) = self.session().map(|s| {
            let d = s.editor.doc();
            (d.width, d.height, d.ppi)
        }) else {
            return true;
        };
        row(ui, "Format", |ui| pick(ui, "format", &mut how.kind, "Format", &Kind::ALL.map(|k| (k, k.name()))));
        if how.kind == Kind::Jpeg {
            let mut q = how.quality as f32;
            Bar::new("Quality", 1.0..=100.0, "").show(ui, &mut q);
            how.quality = q.round() as u8;
        }
        Bar::percent("Size").range(0.05..=4.0).curve(2.0).show(ui, &mut how.scale);
        let size = |v: u32| (v as f32 * how.scale).round().max(1.0) as u32;
        let (w, h) = (size(w), size(h));
        hint(ui, &format!("{w} × {h} pixels, {:.0} ppi", ppi * how.scale));
        ui.add_enabled_ui(how.kind.has_alpha(), |ui| toggle(ui, &mut how.transparent, "Transparent background"));
        ui.add_enabled_ui(how.kind.has_depth(), |ui| toggle(ui, &mut how.deep, "16 bits per channel"));
        if !how.kind.has_alpha() {
            hint(ui, "This format cannot be transparent. Empty places become white.");
        }
        let fits = check_size(w, h);
        problem(ui, &fits);
        let answer = answers(ui, "Export", fits.is_ok());
        if answer == Some(true) {
            self.export(*how);
        }
        answer.is_some()
    }

    fn settings_form(&mut self, ui: &mut Ui, form: &mut SettingsForm) {
        let all = [
            (Page::General, "General"),
            (Page::Input, "Pen and touch"),
            (Page::Shortcuts, "Shortcuts"),
            (Page::About, "About"),
        ];
        if choices(ui, &mut form.page, &all) {
            form.listening = None;
        }
        ui.separator();
        ScrollArea::vertical().max_height(400.0).min_scrolled_height(400.0).auto_shrink([false, false]).show(
            ui,
            |ui| {
                ui.set_max_width(596.0);
                match form.page {
                    Page::General => self.general_page(ui),
                    Page::Input => self.input_page(ui),
                    Page::Shortcuts => self.shortcut_page(ui, form),
                    Page::About => about(ui),
                }
            },
        );
    }

    fn general_page(&mut self, ui: &mut Ui) {
        let s = &mut self.settings;
        row(ui, "Look", |ui| {
            if choices(ui, &mut s.look, &[(Look::System, "Like Windows"), (Look::Light, "Light"), (Look::Dark, "Dark")])
            {
                theme::choose(ui.ctx(), s.look);
            }
        });
        row(ui, "Size of the user interface", |ui| {
            let all = [(1.5, "150%"), (1.25, "125%"), (1.1, "110%"), (1.0, "100%"), (0.9, "90%")];
            if choices(ui, &mut s.scale, &all) {
                ui.ctx().set_zoom_factor(s.scale);
            }
        });
        toggle(ui, &mut s.left_handed, "Left-handed: tools on the right, panels on the left");
        ui.separator();
        let mut library = None;
        row(ui, "Folder for drawings", |ui| {
            if ui.button("Change…").clicked() {
                library = rfd::FileDialog::new().set_directory(&s.library).pick_folder();
            }
        });
        hint(ui, &s.library.display().to_string());
        Bar::new("Copy unsaved drawings every", 0.5..=30.0, " min").decimals(1).show(ui, &mut s.recovery_minutes);
        hint(ui, "After a crash these copies open again.");
        Bar::new("Memory for undo", 64.0..=4096.0, " MB").curve(2.0).show(ui, &mut s.history_mb);
        toggle(ui, &mut s.timing, "Show how long a frame takes");
        let bytes = (s.history_mb as usize) << 20;
        self.sessions.iter_mut().for_each(|s| s.editor.history_bytes = bytes);
        if let Some(folder) = library {
            self.settings.library = folder;
            self.tell("New drawings go to this folder. The old ones stay where they are.");
            self.refresh();
        }
    }

    fn input_page(&mut self, ui: &mut Ui) {
        let s = &mut self.settings;
        row(ui, "Fingers", |ui| {
            let all = [
                (Fingers::Move, "Move the canvas"),
                (Fingers::Paint, "Paint"),
                (Fingers::Auto, "Paint until a pen is used"),
            ];
            choices(ui, &mut s.fingers, &all);
        });
        toggle(ui, &mut s.touch_button, "Show the touch button on the canvas");
        hint(
            ui,
            "Two fingers move, zoom and turn the canvas. Tap with two to undo, three to redo, four to hide the panels.",
        );
        ui.separator();
        title(ui, "Pen pressure");
        ui.horizontal(|ui| {
            pressure_curve(ui, &mut s.pressure);
            ui.vertical(|ui| {
                hint(ui, "To the right: how hard you press.\nUp: how strong the brush gets.\nDrag the two dots.");
                for (name, a, b) in [
                    ("Soft touch", [0.1, 0.45], [0.5, 0.95]),
                    ("Even", [0.33, 0.33], [0.67, 0.67]),
                    ("Firm hand", [0.5, 0.05], [0.9, 0.55]),
                ] {
                    if ui.button(name).clicked() {
                        s.pressure = PressureCurve { a, b };
                    }
                }
            });
        });
    }

    fn shortcut_page(&mut self, ui: &mut Ui, form: &mut SettingsForm) {
        let p = theme::of(ui);
        if let Some(c) = form.listening {
            let keys = ui.input(|i| {
                i.events.iter().find_map(|e| match e {
                    Event::Key { key, pressed: true, modifiers, .. } => Some((*modifiers, *key)),
                    _ => None,
                })
            });
            match keys {
                Some((_, Key::Escape)) => form.listening = None,
                Some((m, Key::Backspace)) if m.is_none() => self.set_shortcut(c, "", form),
                Some((m, key)) => self.set_shortcut(c, &write(m, key), form),
                None => {}
            }
        }
        ui.horizontal(|ui| {
            hint(ui, "Click the keys of a command, then press the new ones. Backspace removes them.");
            if !self.settings.shortcuts.is_empty() && ui.button("Reset all").clicked() {
                self.settings.shortcuts.clear();
                self.shortcuts = Shortcuts::new(&self.settings.shortcuts);
            }
        });
        for c in Command::ALL {
            row(ui, c.name(), |ui| {
                let listening = form.listening == Some(*c);
                let text = match (listening, self.shortcuts.text(*c)) {
                    (true, _) => "Press keys…",
                    (_, "") => "–",
                    (_, t) => t,
                };
                let r = ui.add_sized(
                    vec2(150.0, 24.0),
                    egui::Button::new(text).fill(if listening { p.chosen } else { p.raised }),
                );
                r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Keys for {}: {text}", c.name())));
                if r.clicked() {
                    form.listening = Some(*c);
                }
            });
        }
        for (name, keys) in FIXED {
            row(ui, name, |ui| ui.add_enabled(false, egui::Button::new(keys).min_size(vec2(150.0, 24.0))));
        }
    }

    fn set_shortcut(&mut self, c: Command, keys: &str, form: &mut SettingsForm) {
        form.listening = None;
        if let Some(other) = self.shortcuts.taken(c, keys).filter(|_| !keys.is_empty()) {
            return self.complain(format!("{keys} is already used for {other}."));
        }
        self.settings.shortcuts.insert(c.id().into(), keys.into());
        self.shortcuts = Shortcuts::new(&self.settings.shortcuts);
    }
}

fn problem(ui: &mut Ui, fits: &Result<(), String>) {
    if let Err(text) = fits {
        ui.colored_label(theme::of(ui).danger, text);
    }
}

/// Save, do not save, or neither.
fn save_answers(ui: &mut Ui) -> Option<Option<bool>> {
    ui.add_space(8.0);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if primary(ui, "Save").clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
            Some(Some(true))
        } else if ui.button("Do not save").clicked() {
            Some(Some(false))
        } else {
            ui.button("Cancel").clicked().then_some(None)
        }
    })
    .inner
}

fn about(ui: &mut Ui) {
    let p = theme::of(ui);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
        icons::logo(ui.painter(), rect, p.accent, p.on_accent);
        ui.vertical(|ui| {
            ui.label(RichText::new("DrawCraft").font(theme::bold(17.0)));
            hint(ui, concat!("Version ", env!("CARGO_PKG_VERSION")));
        });
    });
    ui.label("A program for drawing and painting. Written from scratch in Rust, under the MIT license.");
    ui.label("DrawCraft is not made by Adobe and has nothing to do with Adobe. It contains no code, brushes, symbols or pictures of other painting programs.");
    ui.label(
        "Made with egui, image, rayon and other open libraries. Their licenses are in docs/DEPENDENCY_LICENSES.md.",
    );
    hint(ui, &format!("Settings: {}", crate::settings::folder().display()));
}

fn pressure_curve(ui: &mut Ui, curve: &mut PressureCurve) {
    let p = theme::of(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(170.0, 170.0), Sense::hover());
    let inner = rect.shrink(10.0);
    let at = |x: f32, y: f32| pos2(egui::lerp(inner.x_range(), x), egui::lerp(inner.y_range(), 1.0 - y));
    ui.painter().rect_filled(rect, 8.0, p.raised);
    ui.painter().line_segment([at(0.0, 0.0), at(1.0, 1.0)], Stroke::new(1.0, p.line));
    for (i, handle) in [&mut curve.a, &mut curve.b].into_iter().enumerate() {
        let from = if i == 0 { at(0.0, 0.0) } else { at(1.0, 1.0) };
        let dot = Rect::from_center_size(at(handle[0], handle[1]), vec2(26.0, 26.0));
        let r = ui.interact(dot, Id::unique(("pressure", i)), Sense::drag());
        r.widget_info(|| WidgetInfo::labeled(Role::Slider, true, format!("Pressure dot {}", i + 1)));
        if let Some(to) = r.interact_pointer_pos().filter(|_| r.dragged()) {
            let part = |v: f32, lo: f32, size: f32| ((v - lo) / size).clamp(0.0, 1.0);
            *handle = [part(to.x, inner.left(), inner.width()), 1.0 - part(to.y, inner.top(), inner.height())];
        }
        ui.painter().line_segment([from, dot.center()], Stroke::new(1.0, p.weak));
        ui.painter().circle_filled(dot.center(), if r.hovered() || r.dragged() { 7.0 } else { 5.5 }, p.accent);
    }
    let line: Vec<Pos2> = (0..=40).map(|i| i as f32 / 40.0).map(|x| at(x, curve.apply(x))).collect();
    ui.painter().add(Shape::line(line, Stroke::new(2.0, p.text)));
}

/// Used by the title bar of the window as well.
pub fn window_icon() -> egui::IconData {
    let side = 64usize;
    let quads = icons::d_shape();
    let inside = |q: &[(f32, f32); 4], x: f32, y: f32| {
        let turn = |i: usize| {
            let (a, b) = (q[i], q[(i + 1) % 4]);
            (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0)
        };
        (0..4).all(|i| turn(i) >= 0.0) || (0..4).all(|i| turn(i) <= 0.0)
    };
    let mut rgba = Vec::with_capacity(side * side * 4);
    for i in 0..side * side {
        // Sixteen places in each pixel make smooth edges.
        let (mut back, mut front) = (0.0f32, 0.0f32);
        for k in 0..16 {
            let x = ((i % side) as f32 + (k % 4) as f32 / 4.0 + 0.125) / side as f32;
            let y = ((i / side) as f32 + (k / 4) as f32 / 4.0 + 0.125) / side as f32;
            let r = 0.24f32;
            let (dx, dy) = ((r - x).max(x - 1.0 + r).max(0.0), (r - y).max(y - 1.0 + r).max(0.0));
            if dx.hypot(dy) <= r {
                back += 1.0;
                front += quads.iter().any(|q| inside(q, x, y)) as u8 as f32;
            }
        }
        let t = if back > 0.0 { front / back } else { 0.0 };
        let mix = |a: f32, b: f32| (a + (b - a) * t) as u8;
        rgba.extend([mix(11.0, 233.0), mix(127.0, 250.0), mix(104.0, 245.0), (back / 16.0 * 255.0) as u8]);
    }
    egui::IconData { rgba, width: side as u32, height: side as u32 }
}
