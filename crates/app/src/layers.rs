//! The list of layers, from the top of the picture to the bottom.

use crate::app::App;
use crate::commands::Command;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{Bar, entry, hint, icon_button, icon_button_sized, swatch, title};
use drawcraft_core::blend::Blend;
use drawcraft_core::doc::{Layer, LayerId, LayerMask, Props};
use drawcraft_core::edit::{Editor, Place};
use eframe::egui::{
    self, Align, Align2, Color32, Id, Layout, Rect, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2,
    vec2,
};

pub fn blend_menu(ui: &mut Ui, id: &str, value: &mut Blend, group: bool) -> bool {
    let old = *value;
    let r = egui::ComboBox::from_id_salt(id).selected_text(value.name()).width(112.0).height(420.0).show_ui(ui, |ui| {
        if group {
            ui.selectable_value(value, Blend::PassThrough, Blend::PassThrough.name());
        }
        for (i, list) in Blend::GROUPS.iter().enumerate() {
            if i > 0 || group {
                ui.separator();
            }
            for b in *list {
                ui.selectable_value(value, *b, b.name());
            }
        }
    });
    r.response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, format!("Blend mode: {}", old.name())));
    *value != old
}

/// What a row needs, without holding on to the drawing.
struct Row {
    id: LayerId,
    depth: usize,
    props: Props,
    mask: Option<bool>,
    group: bool,
    /// It or a group around it is not shown.
    hidden: bool,
}

fn rows(layers: &[Layer], depth: usize, hidden: bool, closed: &impl Fn(LayerId) -> bool, out: &mut Vec<Row>) {
    for l in layers.iter().rev() {
        let hidden = hidden || !l.props.visible;
        out.push(Row {
            id: l.id,
            depth,
            props: l.props.clone(),
            mask: l.mask.as_ref().map(|m: &LayerMask| m.enabled),
            group: l.is_group(),
            hidden,
        });
        if !closed(l.id) {
            rows(l.children(), depth + 1, hidden, closed, out);
        }
    }
}

const ROW: f32 = 40.0;

impl App {
    pub fn layers_panel(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            title(ui, "Layers");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                let more = icon_button_sized(ui, Icon::More, "More for this layer", false, 26.0);
                egui::Popup::menu(&more).show(|ui| self.layer_menu(ui));
                for (icon, c) in [
                    (Icon::Trash, Command::DeleteLayer),
                    (Icon::Mask, Command::AddMask),
                    (Icon::Folder, Command::GroupLayers),
                    (Icon::Copy, Command::DuplicateLayer),
                    (Icon::Plus, Command::AddLayer),
                ] {
                    if icon_button_sized(ui, icon, c.name(), false, 26.0).clicked() {
                        self.run(&ctx, c);
                    }
                }
            });
        });
        self.layer_settings(ui);
        let Some(s) = self.session() else { return };
        let mut list = Vec::new();
        rows(&s.editor.doc().layers, 0, false, &|id| s.closed.contains(&id), &mut list);
        ScrollArea::vertical().id_salt("layers").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for row in &list {
                self.layer_row(ui, row);
            }
            self.paper_row(ui);
        });
    }

    fn layer_settings(&mut self, ui: &mut Ui) {
        let Some(s) = self.session() else { return };
        let Some(l) = s.editor.active() else { return };
        let (id, group, mut p) = (l.id, l.is_group(), l.props.clone());
        let mut change: Option<(&str, bool)> = None;
        ui.horizontal(|ui| {
            if blend_menu(ui, "layer blend", &mut p.blend, group) {
                change = Some(("Blend mode", false));
            }
            if Bar::percent("Opacity").show(ui, &mut p.opacity).changed() {
                change = Some(("Layer opacity", true));
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let all = [
                (Icon::Lock, "Lock layer", &mut p.locked),
                (Icon::Alpha, "Lock transparency", &mut p.alpha_lock),
                (Icon::Clip, "Clip to layer below", &mut p.clip),
                (Icon::Reference, "Reference for fills and selections", &mut p.reference),
            ];
            for (icon, name, value) in all {
                if icon_button(ui, icon, name, *value).clicked() {
                    *value = !*value;
                    change = Some((name, false));
                }
            }
        });
        if let Some((name, merge)) = change {
            self.edit(|s| s.editor.set_props(id, name, merge, |old| *old = p));
        }
        // The next drag of the bar is another step.
        if ui.input(|i| i.pointer.any_released()) {
            if let Some(s) = self.session_mut() {
                s.editor.seal();
            }
        }
    }

    fn layer_row(&mut self, ui: &mut Ui, row: &Row) {
        let p = theme::of(ui);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
        let r = ui.interact(rect, Id::unique(("layer", row.id)), Sense::click_and_drag());
        let Some(s) = self.current.and_then(|i| self.sessions.get(i)) else { return };
        let state = s.editor.state();
        let (active, chosen, on_mask) = (state.active == row.id, state.chosen.contains(&row.id), state.on_mask);
        let name = &row.props.name;
        r.widget_info(|| WidgetInfo::selected(Role::Button, true, chosen, format!("Layer {name}")));
        let painter = ui.painter_at(rect);
        let back = if chosen {
            p.chosen
        } else if r.hovered() {
            p.hover
        } else {
            Color32::TRANSPARENT
        };
        painter.rect_filled(rect, 7.0, back);
        let weak = if row.hidden { p.weak.gamma_multiply(0.6) } else { p.weak };
        let text = if row.hidden { p.weak } else { p.text };
        let mut x = rect.left() + 2.0;
        let square = |x: f32, size: f32| Rect::from_min_size(pos2(x, rect.center().y - size / 2.0), vec2(size, size));
        let button = |ui: &mut Ui, at: Rect, what: &str, name: String, on: Option<bool>| {
            let r = ui.interact(at, Id::unique((what, row.id)), Sense::click());
            r.widget_info(|| match on {
                Some(on) => WidgetInfo::selected(Role::CheckBox, true, on, &name),
                None => WidgetInfo::labeled(Role::Button, true, &name),
            });
            r
        };

        let eye = square(x, 26.0);
        if button(ui, eye, "eye", format!("Show {name}"), Some(row.props.visible)).clicked() {
            let id = row.id;
            self.edit(|s| s.editor.set_props(id, "Show or hide layer", false, |p| p.visible = !p.visible));
        }
        icons::paint(&painter, eye.shrink(5.0), if row.props.visible { Icon::Eye } else { Icon::EyeOff }, weak);
        x += 28.0 + row.depth.min(6) as f32 * 12.0;
        if row.props.clip {
            icons::paint(&painter, square(x, 14.0), Icon::Clip, p.accent);
            x += 15.0;
        }
        if row.group {
            let caret = square(x, 18.0);
            let closed = self.session().is_some_and(|s| s.closed.contains(&row.id));
            if button(ui, caret, "caret", format!("Open {name}"), Some(!closed)).clicked() {
                if let Some(s) = self.session_mut() {
                    if !s.closed.remove(&row.id) {
                        s.closed.insert(row.id);
                    }
                }
            }
            icons::paint(&painter, caret.shrink(1.0), if closed { Icon::Right } else { Icon::Down }, weak);
            x += 19.0;
        }

        let picture = square(x, 32.0);
        let Some(s) = self.current.and_then(|i| self.sessions.get(i)) else { return };
        let line = |on: bool| if on { Stroke::new(2.0, p.accent) } else { Stroke::new(1.0, p.line) };
        let white = |at: Rect| {
            painter.rect_filled(at, 4.0, Color32::from_gray(236));
        };
        white(picture);
        let show = |at: Rect, t: &egui::TextureHandle| {
            let size = t.resolution_vec2();
            let fit = Rect::from_center_size(at.center(), size * (at.width() / size.x.max(size.y)));
            painter.image(t.id(), fit, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        };
        let thumbs = s.thumbs.get(&row.id);
        if let Some(t) = thumbs {
            show(picture.shrink(1.0), &t.picture);
        }
        painter.rect_stroke(picture, 4.0, line(active && !on_mask && row.mask.is_some()), StrokeKind::Outside);
        x += 38.0;
        if let Some(enabled) = row.mask {
            let at = square(x, 32.0);
            white(at);
            if let Some(m) = thumbs.and_then(|t| t.mask.as_ref()) {
                show(at.shrink(1.0), m);
            }
            painter.rect_stroke(at, 4.0, line(active && on_mask), StrokeKind::Outside);
            if !enabled {
                painter.line_segment([at.left_bottom(), at.right_top()], Stroke::new(2.0, p.danger));
            }
            let m = button(ui, at, "mask", format!("Mask of {name}"), Some(active && on_mask));
            let m = m.on_hover_text("Click to paint on the mask: the brush hides, the eraser shows");
            let pic = button(ui, picture, "picture", format!("Picture of {name}"), Some(active && !on_mask));
            if m.clicked() || pic.clicked() {
                let (id, mask) = (row.id, m.clicked());
                if let Some(s) = self.session_mut() {
                    s.editor.choose(id, false);
                    s.editor.paint_on_mask(mask);
                }
            }
            x += 38.0;
        }

        let mut right = rect.right() - 6.0;
        for (on, icon) in [
            (row.props.locked, Icon::Lock),
            (row.props.alpha_lock, Icon::Alpha),
            (row.props.reference, Icon::Reference),
        ] {
            if on {
                right -= 15.0;
                icons::paint(&painter, square(right, 14.0), icon, weak);
            }
        }
        let place = Rect::from_min_max(pos2(x, rect.top()), pos2(right - 4.0, rect.bottom()));
        if let Some((id, mut typed)) = self.renaming.take_if(|(id, _)| *id == row.id) {
            let edit = Id::unique(("rename", id));
            let field = ui.put(place.shrink2(vec2(0.0, 7.0)), egui::TextEdit::singleline(&mut typed).id(edit));
            if ui.data(|d| d.get_temp::<bool>(edit)).is_none() {
                ui.data_mut(|d| d.insert_temp(edit, true));
                field.request_focus();
            } else if field.lost_focus() || !field.has_focus() {
                ui.data_mut(|d| d.remove_temp::<bool>(edit));
                let typed = typed.trim().to_owned();
                if !typed.is_empty() && typed != *name && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.edit(|s| s.editor.set_props(id, "Rename layer", false, |p| p.name = typed));
                }
                return;
            }
            self.renaming = Some((id, typed));
            return;
        }
        let small =
            row.props.blend != Blend::Normal && row.props.blend != Blend::PassThrough || row.props.opacity < 0.995;
        let font = egui::TextStyle::Body.resolve(ui.style());
        let names = ui.painter_at(place);
        let y = rect.center().y - if small { 7.0 } else { 0.0 };
        names.text(pos2(x, y), Align2::LEFT_CENTER, name, font, text);
        if small {
            let detail = format!("{} {:.0}%", row.props.blend.name(), row.props.opacity * 100.0);
            let font = egui::TextStyle::Small.resolve(ui.style());
            names.text(pos2(x, rect.center().y + 8.0), Align2::LEFT_CENTER, detail, font, weak);
        }

        if r.double_clicked() {
            self.renaming = Some((row.id, name.clone()));
        } else if r.clicked() || (r.secondary_clicked() && !chosen) {
            let add = ui.input(|i| i.modifiers.command || i.modifiers.shift);
            if let Some(s) = self.session_mut() {
                s.editor.choose(row.id, add);
            }
        }
        r.context_menu(|ui| self.layer_menu(ui));
        r.dnd_set_drag_payload(row.id);
        if r.dragged() {
            if let Some(at) = ui.ctx().pointer_latest_pos() {
                let top = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("dragged layer")));
                let font = egui::TextStyle::Body.resolve(ui.style());
                let galley = top.layout_no_wrap(name.clone(), font, p.text);
                let back = Rect::from_min_size(at + vec2(12.0, 4.0), galley.size() + vec2(16.0, 8.0));
                top.rect(back, 6.0, p.raised, Stroke::new(1.0, p.accent), StrokeKind::Inside);
                top.galley(back.min + vec2(8.0, 4.0), galley, p.text);
            }
        }
        if let (Some(dragged), Some(at)) = (r.dnd_hover_payload::<LayerId>(), ui.ctx().pointer_latest_pos()) {
            if *dragged == row.id {
                return;
            }
            let part = (at.y - rect.top()) / rect.height();
            let to = match part {
                v if row.group && (0.3..0.75).contains(&v) => Place::Into(row.id),
                v if v < 0.5 => Place::Above(row.id),
                _ => Place::Below(row.id),
            };
            let line = Stroke::new(2.0, p.accent);
            match to {
                Place::Into(_) => {
                    painter.rect_stroke(rect, 7.0, line, StrokeKind::Inside);
                }
                Place::Above(_) => {
                    painter.hline(rect.x_range(), rect.top() + 1.0, line);
                }
                Place::Below(_) => {
                    painter.hline(rect.x_range(), rect.bottom() - 1.0, line);
                }
            }
            if let Some(id) = r.dnd_release_payload::<LayerId>() {
                self.edit(|s| s.editor.move_layer(*id, to));
            }
        }
    }

    fn paper_row(&mut self, ui: &mut Ui) {
        let Some(s) = self.session() else { return };
        let paper = s.editor.doc().paper;
        ui.horizontal(|ui| {
            ui.set_height(34.0);
            let icon = if paper.is_some() { Icon::Eye } else { Icon::EyeOff };
            if icon_button_sized(ui, icon, "Show paper", paper.is_some(), 26.0).clicked() {
                let new = if paper.is_some() { None } else { Some([1.0; 3]) };
                self.edit(|s| s.editor.set_paper(new));
                if let Some(s) = self.session_mut() {
                    s.editor.seal();
                }
            }
            if let Some(c) = paper {
                if swatch(ui, c, 24.0, "Set the paper to the chosen color").clicked() {
                    let new = self.color.rgb();
                    self.edit(|s| s.editor.set_paper(Some(new)));
                    if let Some(s) = self.session_mut() {
                        s.editor.seal();
                    }
                }
            }
            hint(ui, if paper.is_some() { "Paper" } else { "Transparent" });
        });
    }

    fn layer_menu(&mut self, ui: &mut Ui) {
        ui.set_width(230.0);
        let ctx = ui.ctx().clone();
        let Some(l) = self.session().and_then(|s| s.editor.active()) else { return };
        let (id, name, group, mask) = (l.id, l.props.name.clone(), l.is_group(), l.mask.is_some());
        if entry(ui, "Rename", "") {
            self.renaming = Some((id, name));
        }
        let mut list = vec![Command::DuplicateLayer, Command::GroupLayers];
        if group {
            list.push(Command::Ungroup);
        }
        list.extend([Command::MergeLayers, Command::LayerUp, Command::LayerDown, Command::SelectLayer, Command::Clear]);
        for c in list {
            if entry(ui, c.name(), self.shortcuts.text(c)) {
                self.run(&ctx, c);
            }
        }
        ui.separator();
        if mask {
            type Change = fn(&mut Editor) -> Result<(), String>;
            let all: [(&str, Change); 4] = [
                ("Invert mask", Editor::invert_mask),
                ("Turn mask on or off", Editor::toggle_mask),
                ("Apply mask", Editor::apply_mask),
                ("Delete mask", Editor::delete_mask),
            ];
            for (name, change) in all {
                if entry(ui, name, "") {
                    self.edit(|s| change(&mut s.editor));
                }
            }
        } else if entry(ui, "Add mask", self.shortcuts.text(Command::AddMask)) {
            self.run(&ctx, Command::AddMask);
        }
        ui.separator();
        if entry(ui, "Delete layer", self.shortcuts.text(Command::DeleteLayer)) {
            self.run(&ctx, Command::DeleteLayer);
        }
    }
}
