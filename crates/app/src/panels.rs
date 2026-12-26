//! The workspace around the canvas: menus and tabs above, tools at one side, panels at the other, options below.

use crate::app::App;
use crate::commands::{Command, FIXED};
use crate::icons::{self, Icon};
use crate::session::ZOOM;
use crate::settings::Dock;
use crate::theme;
use crate::tools::{FillKind, SELECT_KINDS, SelectKind, Tool, TransformKind};
use crate::widgets::{
    Bar, choices, entry, hint, icon_button, icon_button_sized, icon_choices, pick, primary, separator, swatch, title,
    toggle,
};
use drawcraft_core::brush::MAX_SIZE;
use drawcraft_core::edit::Turn;
use drawcraft_core::geom::p2;
use drawcraft_core::liquify::Mode;
use drawcraft_core::mask::Combine;
use drawcraft_core::precision::{GridKind, SymmetryKind};
use drawcraft_core::shapes::Shape;
use eframe::egui::{
    self, Align, CentralPanel, CornerRadius, Frame, Layout, Margin, Panel, RichText, ScrollArea, Sense, Ui, vec2,
};

const TOOLS: [(Tool, Icon, Command); 9] = [
    (Tool::Brush, Icon::Brush, Command::Brush),
    (Tool::Eraser, Icon::Eraser, Command::Eraser),
    (Tool::Smudge, Icon::Smudge, Command::Smudge),
    (Tool::Transform, Icon::Transform, Command::Transform),
    (Tool::Liquify, Icon::Liquify, Command::Liquify),
    (Tool::Select, Icon::Select, Command::Select),
    (Tool::Fill, Icon::Bucket, Command::Fill),
    (Tool::Shapes, Icon::Shapes, Command::Shapes),
    (Tool::Eyedropper, Icon::Eyedropper, Command::Eyedropper),
];

const DOCKS: [(Dock, Icon, &str); 3] = [
    (Dock::Color, Icon::Palette, "Color"),
    (Dock::Layers, Icon::Layers, "Layers"),
    (Dock::Precision, Icon::Precision, "Precision"),
];

type Menu = (&'static str, &'static [Command]);

const MENUS: [Menu; 4] = [
    (
        "File",
        &[
            Command::New,
            Command::Open,
            Command::Save,
            Command::SaveAs,
            Command::Export,
            Command::PlaceImage,
            Command::CloseDrawing,
            Command::Settings,
        ],
    ),
    (
        "Edit",
        &[
            Command::Undo,
            Command::Redo,
            Command::CopyAll,
            Command::PasteInPlace,
            Command::Clear,
            Command::FillColor,
            Command::SelectAll,
            Command::Deselect,
            Command::InvertSelection,
            Command::SelectLayer,
        ],
    ),
    (
        "Canvas",
        &[
            Command::CanvasSize,
            Command::ImageSize,
            Command::TurnRight,
            Command::TurnLeft,
            Command::TurnHalf,
            Command::FlipHorizontal,
            Command::FlipVertical,
            Command::Flatten,
        ],
    ),
    (
        "View",
        &[
            Command::ZoomIn,
            Command::ZoomOut,
            Command::Fit,
            Command::FullSize,
            Command::MirrorView,
            Command::ResetRotation,
            Command::HidePanels,
            Command::FullScreen,
        ],
    ),
];

fn plain(ui: &Ui, margin: Margin) -> Frame {
    Frame::new().fill(theme::of(ui).panel).inner_margin(margin)
}

impl App {
    pub fn workspace(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if let Some(s) = self.session_mut() {
            s.update_thumbs(&ctx);
        }
        if !self.hidden {
            let bar = plain(ui, Margin::symmetric(8, 5));
            Panel::top("top").exact_size(42.0).resizable(false).frame(bar).show(ui, |ui| self.top_bar(ui));
            let bar = plain(ui, Margin::symmetric(10, 6));
            Panel::bottom("options").exact_size(42.0).resizable(false).frame(bar).show(ui, |ui| self.options_bar(ui));
            let left = self.settings.left_handed;
            let side = |id: &'static str, near: bool| if near != left { Panel::left(id) } else { Panel::right(id) };
            let tools = plain(ui, Margin::symmetric(6, 6));
            side("tools", true).exact_size(46.0).resizable(false).frame(tools).show(ui, |ui| self.toolbar(ui));
            if self.settings.brush_panel && self.tool.paints() {
                let frame = plain(ui, Margin::same(8));
                side("brushes", true)
                    .exact_size(crate::canvas::BRUSHES)
                    .resizable(false)
                    .frame(frame)
                    .show(ui, |ui| self.brush_panel(ui));
            }
            let strip = plain(ui, Margin::symmetric(5, 6));
            side("strip", false).exact_size(42.0).resizable(false).frame(strip).show(ui, |ui| self.dock_strip(ui));
            if !self.settings.docks.is_empty() {
                let frame = plain(ui, Margin::same(0));
                side("docks", false).exact_size(268.0).resizable(false).frame(frame).show(ui, |ui| self.docks(ui));
            }
        }
        CentralPanel::default().frame(Frame::new()).show(ui, |ui| self.canvas(ui));
    }

    fn top_bar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            if icon_button(ui, Icon::Home, "Home", false).clicked() {
                self.run(&ctx, Command::Home);
            }
            for (name, commands) in MENUS {
                let r = ui.add(egui::Button::new(name).fill(egui::Color32::TRANSPARENT));
                egui::Popup::menu(&r).show(|ui| {
                    ui.set_width(236.0);
                    for c in commands {
                        if entry(ui, c.name(), self.shortcuts.text(*c)) {
                            self.run(&ctx, *c);
                        }
                        if *c == Command::Redo {
                            // The system brings these three, so they cannot be changed.
                            self.clipboard_entries(ui);
                        }
                    }
                });
            }
            separator(ui);
            let names = self.session().map(|s| {
                (s.editor.undo_name().map(str::to_owned), s.editor.redo_name().map(str::to_owned), s.editor.is_live())
            });
            let (undo, redo, live) = names.unwrap_or_default();
            for (icon, c, step, on) in [
                (Icon::Undo, Command::Undo, &undo, undo.is_some() || live),
                (Icon::Redo, Command::Redo, &redo, redo.is_some()),
            ] {
                let name = step.as_ref().map_or(c.name().into(), |s| format!("{}: {s}", c.name()));
                if ui.add_enabled_ui(on, |ui| icon_button(ui, icon, &name, false)).inner.clicked() {
                    self.run(&ctx, c);
                }
            }
            separator(ui);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                if icon_button(ui, Icon::Gear, "Settings", false).clicked() {
                    self.run(&ctx, Command::Settings);
                }
                if icon_button(ui, Icon::Export, "Export", false).clicked() {
                    self.run(&ctx, Command::Export);
                }
                if icon_button(ui, Icon::Save, "Save", false).clicked() {
                    self.run(&ctx, Command::Save);
                }
                self.zoom_menu(ui);
                separator(ui);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| self.tabs(ui));
            });
        });
    }

    fn clipboard_entries(&mut self, ui: &mut Ui) {
        for (name, keys) in FIXED {
            if entry(ui, name, keys) {
                ui.ctx().send_viewport_cmd(match name {
                    "Cut" => egui::ViewportCommand::RequestCut,
                    "Copy" => egui::ViewportCommand::RequestCopy,
                    _ => egui::ViewportCommand::RequestPaste,
                });
            }
        }
    }

    fn zoom_menu(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let Some(s) = self.session() else { return };
        let mut zoom = s.view.zoom;
        let turned = s.view.angle.to_degrees().round() as i32 % 360;
        let mark = if s.view.mirror { " ⇋" } else { "" };
        let text = if turned == 0 {
            format!("{:.0}%{mark}", zoom * 100.0)
        } else {
            format!("{:.0}%  {turned}°{mark}", zoom * 100.0)
        };
        let r = ui.add_sized(vec2(74.0, 26.0), egui::Button::new(text).fill(egui::Color32::TRANSPARENT));
        egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_width(236.0);
            if Bar::percent("Zoom").range(ZOOM).curve(4.0).show(ui, &mut zoom).changed() {
                if let Some(s) = self.session_mut() {
                    s.view.zoom = zoom;
                }
            }
            for c in [Command::Fit, Command::FullSize, Command::MirrorView, Command::ResetRotation] {
                if entry(ui, c.name(), self.shortcuts.text(c)) {
                    self.run(&ctx, c);
                }
            }
        });
    }

    fn tabs(&mut self, ui: &mut Ui) {
        let p = theme::of(ui);
        let (mut show, mut close) = (None, None);
        ScrollArea::horizontal().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(
            ui,
            |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for (i, s) in self.sessions.iter().enumerate() {
                    let chosen = self.current == Some(i);
                    let text = format!("{}{}", s.name, if s.editor.is_modified() { " •" } else { "" });
                    let r = ui.add(
                        egui::Button::selectable(
                            chosen,
                            RichText::new(text).color(if chosen { p.text } else { p.weak }),
                        )
                        .fill(if chosen { p.raised } else { p.panel })
                        .truncate(),
                    );
                    if r.clicked() {
                        show = Some(i);
                    }
                    if r.middle_clicked()
                        || icon_button_sized(ui, Icon::Close, &format!("Close {}", s.name), false, 22.0).clicked()
                    {
                        close = Some(i);
                    }
                }
            },
        );
        if let Some(i) = show {
            self.show(Some(i));
        }
        if let Some(i) = close {
            self.close(i);
        }
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ScrollArea::vertical().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(
            ui,
            |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                for (tool, icon, c) in TOOLS {
                    let name = format!("{} ({})", c.name(), self.shortcuts.text(c));
                    let r = icon_button_sized(ui, icon, &name, self.tool == tool, 34.0);
                    if r.clicked() {
                        // A second click shows or hides the brushes.
                        if self.tool == tool && tool.paints() {
                            self.settings.brush_panel = !self.settings.brush_panel;
                        } else if self.tool != tool {
                            self.run(&ctx, c);
                        }
                    }
                }
                if icon_button_sized(ui, Icon::Image, "Place image as layer", false, 34.0).clicked() {
                    self.run(&ctx, Command::PlaceImage);
                }
                ui.add_space(6.0);
                let (first, second) = (self.color.rgb(), self.settings.second);
                if swatch(ui, first, 34.0, "Color").clicked() {
                    toggle_dock(&mut self.settings.docks, Dock::Color);
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    if swatch(ui, second, 16.0, "Second color, for gradients. Click to swap.").clicked()
                        | icon_button_sized(ui, Icon::Swap, "Swap colors", false, 17.0).clicked()
                    {
                        self.run(&ctx, Command::SwapColors);
                    }
                });
            },
        );
    }

    fn dock_strip(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 4.0;
        for (dock, icon, name) in DOCKS {
            if icon_button_sized(ui, icon, name, self.settings.docks.contains(&dock), 32.0).clicked() {
                toggle_dock(&mut self.settings.docks, dock);
            }
        }
    }

    fn docks(&mut self, ui: &mut Ui) {
        /// The least height of the layers.
        const LAYERS: f32 = 300.0;
        let p = theme::of(ui);
        let all: Vec<_> = DOCKS.iter().filter(|d| self.settings.docks.contains(&d.0)).collect();
        let room = ui.max_rect();
        let layers = self.settings.docks.contains(&Dock::Layers);
        // The others scroll, so that some layers can always be seen.
        let most = if layers { room.height() - LAYERS } else { room.height() };
        ScrollArea::vertical().id_salt("docks").max_height(most).auto_shrink([false, layers]).show(ui, |ui| {
            for (dock, _, name) in all.iter().filter(|d| d.0 != Dock::Layers) {
                Frame::new().inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| {
                    title(ui, name);
                    match dock {
                        Dock::Color => self.color_panel(ui),
                        _ => self.precision_panel(ui),
                    }
                });
                ui.painter().hline(room.x_range(), ui.cursor().top(), egui::Stroke::new(1.0, p.line));
            }
        });
        if layers {
            Frame::new().inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| self.layers_panel(ui));
        }
    }

    fn precision_panel(&mut self, ui: &mut Ui) {
        let Some(s) = self.current.and_then(|i| self.sessions.get_mut(i)) else { return };
        let o = &mut self.settings.options;
        let doc = s.editor.doc();
        let middle = p2(doc.width as f32 / 2.0, doc.height as f32 / 2.0);
        let sy = &mut s.editor.symmetry;
        crate::widgets::row(ui, "Symmetry", |ui| {
            pick(ui, "symmetry", &mut sy.kind, "Symmetry", &SymmetryKind::ALL.map(|k| (k, k.name())));
        });
        if sy.kind != SymmetryKind::Off {
            let mut angle = sy.angle;
            Bar::new("Angle", -90.0..=90.0, "°").show(ui, &mut angle);
            sy.angle = angle;
            if matches!(sy.kind, SymmetryKind::Rotational | SymmetryKind::Radial) {
                let mut count = sy.count as f32;
                Bar::new("Copies", 2.0..=24.0, "").show(ui, &mut count);
                sy.count = count.round() as u32;
            }
            ui.horizontal(|ui| {
                if ui.button("Put in the middle").clicked() {
                    sy.center = middle;
                }
                hint(ui, "or drag the dot");
            });
        }
        crate::widgets::row(ui, "Grid", |ui| {
            let all = [(GridKind::Off, "Off"), (GridKind::Square, "Square"), (GridKind::Isometric, "Isometric")];
            pick(ui, "grid", &mut o.grid.kind, "Grid", &all);
        });
        if o.grid.kind != GridKind::Off {
            Bar::new("Spacing", 4.0..=1000.0, " px").curve(2.5).show(ui, &mut o.grid.spacing);
            Bar::percent("Visibility").show(ui, &mut o.grid.opacity);
            toggle(ui, &mut o.grid.snap, "Snap shapes and lines");
            toggle(ui, &mut o.follow_grid, "Strokes follow the grid");
        }
    }

    fn options_bar(&mut self, ui: &mut Ui) {
        let info = self.session().map(|s| {
            let d = s.editor.doc();
            format!("{} × {} px, {:.0} ppi", d.width, d.height, d.ppi)
        });
        let info = info.unwrap_or_default();
        let info = if self.settings.timing { format!("{info}   {:.1} ms", self.frame_ms) } else { info };
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            hint(ui, &info);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ScrollArea::horizontal().show(ui, |ui| {
                    ui.horizontal_centered(|ui| self.tool_options(ui));
                });
            });
        });
    }

    fn tool_options(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        const W: f32 = 138.0;
        let has_selection = self.session().is_some_and(|s| s.editor.state().selection.is_some());
        let o = &mut self.settings.options;
        match self.tool {
            Tool::Brush | Tool::Eraser | Tool::Smudge => {
                let smudge = self.tool == Tool::Smudge;
                let b = o.brush_of(self.tool);
                Bar::new("Size", 1.0..=MAX_SIZE, " px").curve(3.0).width(W + 20.0).show(ui, &mut b.size);
                if smudge {
                    Bar::percent("Strength").width(W).show(ui, &mut o.smudge_strength);
                } else {
                    Bar::percent("Opacity").width(W).show(ui, &mut b.opacity);
                    Bar::percent("Flow").width(W).show(ui, &mut b.flow);
                }
                let b = o.brush_of(self.tool);
                Bar::percent("Smoothing").width(W + 10.0).show(ui, &mut b.smoothing);
                if self.tool == Tool::Brush {
                    crate::layers::blend_menu(ui, "brush blend", &mut b.blend, false);
                }
                if icon_button(ui, Icon::Sliders, "Edit brush", self.brush_panel.editing).clicked() {
                    self.brush_panel.editing = !self.brush_panel.editing;
                    self.settings.brush_panel = true;
                }
            }
            Tool::Select => {
                icon_choices(ui, &mut o.select, &SELECT_KINDS);
                separator(ui);
                let all = [
                    (Combine::Replace, "New"),
                    (Combine::Add, "Add"),
                    (Combine::Subtract, "Subtract"),
                    (Combine::Intersect, "Overlap"),
                ];
                choices(ui, &mut o.combine, &all);
                if o.select == SelectKind::Wand {
                    Bar::percent("Tolerance").width(W).show(ui, &mut o.wand.tolerance);
                    toggle(ui, &mut o.wand.contiguous, "Connected");
                    toggle(ui, &mut o.wand_all, "All layers");
                }
                if has_selection {
                    separator(ui);
                    self.selection_actions(ui);
                }
            }
            Tool::Fill => {
                let all = [
                    (FillKind::Area, "Area"),
                    (FillKind::Linear, "Linear gradient"),
                    (FillKind::Radial, "Radial gradient"),
                ];
                choices(ui, &mut o.fill, &all);
                Bar::percent("Opacity").width(W).show(ui, &mut o.fill_opacity);
                if o.fill == FillKind::Area {
                    Bar::percent("Tolerance").width(W).show(ui, &mut o.bucket.tolerance);
                    Bar::new("Close gaps", 0.0..=40.0, " px").width(W + 14.0).show(ui, &mut o.bucket.gap);
                    Bar::new("Grow", 0.0..=20.0, " px").width(W - 24.0).show(ui, &mut o.bucket.grow);
                    toggle(ui, &mut o.bucket.contiguous, "Connected");
                    toggle(ui, &mut o.bucket_all, "All layers");
                } else {
                    hint(ui, "From the color to the second color");
                }
            }
            Tool::Shapes => {
                pick(ui, "shape", &mut o.shape, "Shape", &Shape::ALL.map(|s| (s, s.name())));
                if o.shape != Shape::Line {
                    choices(ui, &mut o.shape_filled, &[(true, "Filled"), (false, "Outline")]);
                }
                if o.shape == Shape::Line || !o.shape_filled {
                    Bar::new("Width", 1.0..=500.0, " px").curve(2.5).width(W).show(ui, &mut o.shape_width);
                }
                if matches!(o.shape, Shape::Polygon | Shape::Star) {
                    let name = if o.shape == Shape::Star { "Points" } else { "Sides" };
                    Bar::new(name, 3.0..=24.0, "").width(W - 20.0).show(ui, &mut o.shape_sides);
                }
                if matches!(o.shape, Shape::Rounded | Shape::Star) {
                    let name = if o.shape == Shape::Star { "Depth" } else { "Roundness" };
                    Bar::percent(name).width(W).show(ui, &mut o.shape_round);
                }
                Bar::percent("Opacity").width(W).show(ui, &mut o.fill_opacity);
            }
            Tool::Transform => {
                let all = [
                    (TransformKind::Uniform, "Uniform"),
                    (TransformKind::Free, "Free"),
                    (TransformKind::Distort, "Distort"),
                ];
                choices(ui, &mut o.transform, &all);
                separator(ui);
                let turns = [
                    (Icon::Flip, "Flip left to right", Turn::FlipHorizontal),
                    (Icon::Rotate, "Turn by 90°", Turn::Right),
                ];
                for (icon, name, how) in turns {
                    if icon_button(ui, icon, name, false).clicked() {
                        self.turn_box(how);
                    }
                }
                if ui.button("Flip top to bottom").clicked() {
                    self.turn_box(Turn::FlipVertical);
                }
                if ui.button("Reset").clicked() {
                    if let Some(b) = self.frame_box {
                        self.set_box(b.from.corners());
                    }
                }
                self.keep_or_not(ui);
            }
            Tool::Liquify => {
                pick(ui, "liquify", &mut o.liquify, "Effect", &Mode::ALL.map(|m| (m, m.name())));
                Bar::new("Size", 10.0..=2000.0, " px").curve(2.5).width(W + 20.0).show(ui, &mut o.liquify_size);
                Bar::percent("Strength").width(W).show(ui, &mut o.liquify_strength);
                self.keep_or_not(ui);
            }
            Tool::Eyedropper => {
                choices(ui, &mut o.pick_all, &[(true, "All layers"), (false, "This layer")]);
                Bar::new("Average", 0.0..=20.0, " px").width(W).show(ui, &mut o.pick_radius);
            }
        }
        if has_selection && !matches!(self.tool, Tool::Select | Tool::Transform | Tool::Liquify) {
            separator(ui);
            if ui.button("Deselect").clicked() {
                self.run(&ctx, Command::Deselect);
            }
        }
    }

    fn keep_or_not(&mut self, ui: &mut Ui) {
        separator(ui);
        if ui.button("Cancel").on_hover_text("Escape").clicked() {
            self.give_up_tool();
        }
        if primary(ui, "Done").on_hover_text("Enter").clicked() {
            self.choose_tool(self.tool_before);
        }
    }

    fn selection_actions(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        for (text, c) in [
            ("Transform", Command::Transform),
            ("Mask", Command::AddMask),
            ("Clear", Command::Clear),
            ("Invert", Command::InvertSelection),
        ] {
            if ui.button(text).on_hover_text(c.name()).clicked() {
                self.run(&ctx, c);
            }
        }
        let r = ui.button("Edge");
        egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_width(210.0);
            let id = ui.scope_id().with("amount");
            let mut amount = ui.data(|d| d.get_temp(id)).unwrap_or(8.0f32);
            Bar::new("Amount", 1.0..=250.0, " px").curve(2.0).show(ui, &mut amount);
            ui.data_mut(|d| d.insert_temp(id, amount));
            for name in ["Soften edge", "Grow", "Shrink"] {
                if entry(ui, name, "") {
                    self.edit(|s| {
                        s.editor.change_selection(name, |m| match name {
                            "Soften edge" => m.feather(amount),
                            "Grow" => m.grow(amount),
                            _ => m.grow(-amount),
                        })
                    });
                }
            }
        });
        if ui.button("Deselect").clicked() {
            self.run(&ctx, Command::Deselect);
        }
    }
}

fn toggle_dock(docks: &mut Vec<Dock>, dock: Dock) {
    if docks.contains(&dock) { docks.retain(|d| *d != dock) } else { docks.push(dock) }
}

/// A round symbol on a colored ground, for empty places.
pub fn emblem(ui: &mut Ui, icon: Icon) {
    let p = theme::of(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(16), p.raised);
    icons::paint(ui.painter(), rect.shrink(15.0), icon, p.weak);
}
