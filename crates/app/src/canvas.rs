//! The place where the drawing is: pen, mouse and fingers come in, the picture and all helping lines go out.

use crate::app::App;
use crate::commands::Command;
use crate::session::{Frame, View};
use crate::settings::Fingers;
use crate::theme;
use crate::tools::{Drag, FillKind, Held, Point, Tool, knob, selection_line, shape_line};
use crate::widgets::color32;
use drawcraft_core::geom::{IRect, P2, p2};
use drawcraft_core::precision::GridKind;
use drawcraft_core::shapes::Shape as Form;
use eframe::egui::{
    self, Align2, Color32, CursorIcon, Event, Id, Key, Mesh, Modifiers, MouseWheelUnit, Painter, PointerButton, Pos2,
    Rect, Role, Sense, Shape, Stroke, StrokeKind, TouchPhase, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Duty {
    Paint,
    Move,
    Button,
    /// Began on a panel, or is the palm next to a pen.
    Nothing,
}

struct Touch {
    start: Pos2,
    at: Pos2,
    began: f64,
    role: Duty,
}

#[derive(Clone, Copy, PartialEq)]
enum Mouse {
    Paint,
    Pan,
    Turn,
    /// Moves the touch button.
    Button(Pos2, bool),
}

/// Which way the touch button is held.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Hold {
    #[default]
    None,
    First,
    Second,
}

#[derive(Default)]
pub struct Input {
    touches: BTreeMap<u64, Touch>,
    mouse: Option<Mouse>,
    last: Pos2,
    /// Where a pen or mouse is above the canvas.
    pub hover: Option<Pos2>,
    pen_seen: bool,
    pen_down: bool,
    /// The most fingers at once, when it began, and whether they moved.
    taps: Option<(usize, f64, bool)>,
    pub hold: Hold,
    /// The mouse cannot hold the button and paint. It turns it on until the next click.
    pub locked: bool,
    time: f64,
    batch: Vec<Point>,
}

const BUTTON: f32 = 27.0;
/// How wide the panel with the brushes is.
pub const BRUSHES: f32 = 236.0;

impl App {
    pub fn canvas(&mut self, ui: &mut Ui) {
        let rect = ui.available_rect_before_wrap();
        let r = ui.interact(rect, Id::unique("canvas"), Sense::click_and_drag());
        r.widget_info(|| WidgetInfo::labeled(Role::Image, true, "Canvas"));
        let dense = ui.ctx().pixels_per_point();
        let Some(s) = self.current.and_then(|i| self.sessions.get_mut(i)) else { return };
        let mut old = self.canvas_rect;
        if std::mem::take(&mut s.fit) {
            // Leaves room for the brushes when only the tool of the moment hides them.
            old = rect;
            if self.settings.brush_panel && !self.tool.paints() && !self.hidden {
                let side = if self.settings.left_handed { &mut old.max.x } else { &mut old.min.x };
                *side += if self.settings.left_handed { -BRUSHES } else { BRUSHES };
            }
            s.view = View::fit(s.editor.doc(), old, dense);
        } else if self.window != ui.ctx().content_rect() {
            old = rect;
        }
        // Panels come and go, but the drawing stays where it is on the screen.
        if old != rect {
            for s in &mut self.sessions {
                s.view.center = Frame { view: s.view, rect: old, dense }.to_doc(rect.center());
            }
        }
        (self.canvas_rect, self.window) = (rect, ui.ctx().content_rect());
        self.canvas_input(ui, rect);
        let Some(s) = self.current.and_then(|i| self.sessions.get_mut(i)) else { return };
        let frame = Frame { view: s.view, rect, dense };
        let painter = ui.painter_at(rect);
        let p = theme::of(ui);
        painter.rect_filled(rect, 0.0, p.canvas);
        let doc = s.editor.doc().rect();
        let edge: Vec<_> = doc.corners().iter().map(|c| frame.to_screen(*c)).collect();
        painter.add(Shape::closed_line(edge, Stroke::new(1.0, p.line)));
        if s.draw(&painter, frame) {
            ui.ctx().request_repaint();
        }
        let held = self.held(ui);
        self.overlays(ui, &painter, frame, held);
        self.touch_button(ui, &painter, rect);
        self.cursor(ui, &painter, frame, held);
        r.context_menu(|ui| self.canvas_menu(ui));
    }

    pub fn frame(&self, ctx: &egui::Context) -> Option<Frame> {
        let s = self.current.and_then(|i| self.sessions.get(i))?;
        Some(Frame { view: s.view, rect: self.canvas_rect, dense: ctx.pixels_per_point() })
    }

    pub fn held(&self, ui: &Ui) -> Held {
        let m = ui.input(|i| i.modifiers);
        let hold = self.input.hold;
        Held {
            first: m.shift || hold == Hold::First,
            second: m.alt || hold == Hold::Second,
            ctrl: m.ctrl || m.command,
            by_touch: hold != Hold::None,
        }
    }

    fn button_at(&self, rect: Rect) -> Pos2 {
        let [x, y] = self.settings.touch_button_at;
        let room = rect.shrink(BUTTON + 8.0);
        pos2(egui::lerp(room.left()..=room.right(), x), egui::lerp(room.top()..=room.bottom(), y))
    }

    fn canvas_input(&mut self, ui: &Ui, rect: Rect) {
        let ctx = ui.ctx().clone();
        let (events, time, keys_down) = ui.input(|i| (i.events.clone(), i.time, i.key_down(Key::Space)));
        let before = std::mem::replace(&mut self.input.time, time);
        let since = (time - before).clamp(0.0, 0.1);
        // The first finger also arrives as a mouse. Only one of the two may count.
        let by_touch = !self.input.touches.is_empty() || events.iter().any(|e| matches!(e, Event::Touch { .. }));
        let menu = egui::Popup::is_any_open(&ctx);
        let layer = ui.layer_id();
        let free = |at: Pos2| rect.contains(at) && !menu && ctx.layer_id_at(at).is_none_or(|l| l == layer);
        let count = events.len();
        for (n, event) in events.into_iter().enumerate() {
            let t = time - since + since * (n + 1) as f64 / count as f64;
            match event {
                Event::Touch { id, phase, pos, force, .. } => {
                    self.touch(ui, id.0, phase, pos, force, t, free(pos));
                }
                Event::PointerMoved(at) if !by_touch => {
                    self.input.hover = free(at).then_some(at);
                    self.mouse_moved(ui, at, t);
                }
                Event::PointerButton { pos, button, pressed, .. } if !by_touch => {
                    if !pressed {
                        self.flush(ui);
                        if self.input.mouse.is_some() {
                            self.mouse_up(ui);
                        }
                    } else if free(pos) && self.input.mouse.is_none() {
                        let held = self.held(ui);
                        self.input.last = pos;
                        let turns = held.first && !held.by_touch;
                        let on_button = self.settings.touch_button && self.button_at(rect).distance(pos) < BUTTON;
                        self.input.mouse = match button {
                            PointerButton::Primary if on_button => Some(Mouse::Button(pos, false)),
                            PointerButton::Primary if !keys_down => {
                                self.begin(ui, pos, 1.0, t, false);
                                Some(Mouse::Paint)
                            }
                            PointerButton::Primary | PointerButton::Middle => {
                                Some(if turns { Mouse::Turn } else { Mouse::Pan })
                            }
                            _ => None,
                        };
                    }
                }
                Event::PointerGone if !by_touch => self.input.hover = None,
                Event::WindowFocused(false) => {
                    // Nobody tells when the pen goes up in another window.
                    self.flush(ui);
                    if self.input.mouse.take() == Some(Mouse::Paint) || self.input.pen_down {
                        let held = self.held(ui);
                        self.release(held);
                    }
                    (self.input.pen_down, self.input.taps) = (false, None);
                    self.input.touches.clear();
                    if !self.input.locked {
                        self.input.hold = Hold::None;
                    }
                }
                Event::MouseWheel { unit, delta, modifiers, .. } => {
                    if let Some(at) = ctx.pointer_hover_pos().filter(|p| free(*p)) {
                        self.wheel(&ctx, at, unit, delta, modifiers);
                    }
                }
                Event::Zoom(by) => {
                    if let Some(at) = ctx.pointer_hover_pos().filter(|p| free(*p)) {
                        self.turn_view(&ctx, at, at, by, 0.0);
                    }
                }
                _ => {}
            }
        }
        self.flush(ui);
    }

    fn point(&self, ui: &Ui, at: Pos2, pressure: f32, t: f64) -> Option<Point> {
        self.frame(ui.ctx()).map(|f| Point { at: f.to_doc(at), pressure, t })
    }

    fn begin(&mut self, ui: &Ui, at: Pos2, pressure: f32, t: f64, touch: bool) {
        let held = self.held(ui);
        if let (Some(p), Some(f)) = (self.point(ui, at, pressure, t), self.frame(ui.ctx())) {
            self.press(p, held, f, touch);
        }
    }

    /// Hands on all points since the last time.
    fn flush(&mut self, ui: &Ui) {
        let batch = std::mem::take(&mut self.input.batch);
        if !batch.is_empty() {
            let held = self.held(ui);
            self.moved(&batch, held);
        }
    }

    fn mouse_moved(&mut self, ui: &Ui, at: Pos2, t: f64) {
        let last = std::mem::replace(&mut self.input.last, at);
        match self.input.mouse {
            Some(Mouse::Paint) => {
                let p = self.point(ui, at, 1.0, t);
                self.input.batch.extend(p);
            }
            Some(Mouse::Pan) => self.turn_view(ui.ctx(), last, at, 1.0, 0.0),
            Some(Mouse::Turn) => {
                let c = self.canvas_rect.center();
                let a = (at - c).angle() - (last - c).angle();
                self.turn_view(ui.ctx(), c, c, 1.0, a);
            }
            Some(Mouse::Button(from, moved)) => {
                let moved = moved || from.distance(at) > 5.0;
                self.input.mouse = Some(Mouse::Button(from, moved));
                if moved {
                    let room = self.canvas_rect.shrink(BUTTON + 8.0);
                    let part = |v: f32, lo: f32, size: f32| ((v - lo) / size.max(1.0)).clamp(0.0, 1.0);
                    self.settings.touch_button_at =
                        [part(at.x, room.left(), room.width()), part(at.y, room.top(), room.height())];
                }
            }
            None => {}
        }
    }

    fn mouse_up(&mut self, ui: &Ui) {
        match self.input.mouse.take() {
            Some(Mouse::Paint) => {
                let held = self.held(ui);
                self.release(held);
            }
            Some(Mouse::Button(_, false)) => {
                self.input.hold = match self.input.hold {
                    Hold::None => Hold::First,
                    Hold::First => Hold::Second,
                    Hold::Second => Hold::None,
                };
                self.input.locked = self.input.hold != Hold::None;
            }
            _ => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn touch(&mut self, ui: &Ui, id: u64, phase: TouchPhase, pos: Pos2, force: Option<f32>, t: f64, free: bool) {
        match phase {
            TouchPhase::Start => {
                // Screens without pressure report exactly one half for fingers.
                let is_pen = force.is_some_and(|f| f > 0.0 && f != 0.5);
                let role =
                    if self.settings.touch_button && self.button_at(self.canvas_rect).distance(pos) < BUTTON + 6.0 {
                        self.input.hold = Hold::First;
                        self.input.locked = false;
                        Duty::Button
                    } else if !free || (self.input.pen_down && !is_pen) {
                        Duty::Nothing
                    } else if is_pen {
                        self.stop_fingers();
                        self.input.pen_seen = true;
                        self.input.pen_down = true;
                        Duty::Paint
                    } else {
                        self.finger_down(ui, t)
                    };
                self.input.touches.insert(id, Touch { start: pos, at: pos, began: t, role });
                if role == Duty::Paint {
                    self.input.hover = is_pen.then_some(pos);
                    self.begin(ui, pos, force.unwrap_or(1.0), t, true);
                }
            }
            TouchPhase::Move => {
                let Some(touch) = self.input.touches.get(&id) else { return };
                let (role, start) = (touch.role, touch.start);
                match role {
                    Duty::Paint => {
                        let p = self.point(ui, pos, force.unwrap_or(1.0), t);
                        self.input.batch.extend(p);
                    }
                    Duty::Button => {
                        let far = pos.distance(start) > BUTTON * 1.4;
                        self.input.hold = if far { Hold::Second } else { Hold::First };
                    }
                    Duty::Move => {
                        let old = self.fingers();
                        if let Some(touch) = self.input.touches.get_mut(&id) {
                            touch.at = pos;
                        }
                        let new = self.fingers();
                        if let (Some((_, _, moved)), true) = (&mut self.input.taps, pos.distance(start) > 9.0) {
                            *moved = true;
                        }
                        if self.input.taps.is_some_and(|t| t.2) {
                            self.turn_view(ui.ctx(), old.0, new.0, new.1 / old.1, new.2 - old.2);
                        }
                    }
                    Duty::Nothing => {}
                }
                if let Some(touch) = self.input.touches.get_mut(&id) {
                    touch.at = pos;
                }
            }
            TouchPhase::End | TouchPhase::Cancel => {
                self.flush(ui);
                let Some(touch) = self.input.touches.remove(&id) else { return };
                match touch.role {
                    Duty::Paint => {
                        self.input.pen_down = false;
                        if phase == TouchPhase::End {
                            let held = self.held(ui);
                            self.release(held);
                        } else {
                            self.cancel_drag();
                        }
                    }
                    Duty::Button => self.input.hold = Hold::None,
                    _ => {}
                }
                if !self.input.touches.values().any(|t| t.role == Duty::Move) {
                    if let Some((fingers, began, moved)) = self.input.taps.take() {
                        if !moved && t - began < 0.35 {
                            match fingers {
                                2 => self.run(ui.ctx(), Command::Undo),
                                3 => self.run(ui.ctx(), Command::Redo),
                                4 => self.run(ui.ctx(), Command::HidePanels),
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
    }

    /// What another finger on the canvas does.
    fn finger_down(&mut self, ui: &Ui, t: f64) -> Duty {
        let paints = match self.settings.fingers {
            Fingers::Paint => true,
            Fingers::Move => false,
            Fingers::Auto => !self.input.pen_seen,
        };
        let others = self.input.touches.values().filter(|t| matches!(t.role, Duty::Paint | Duty::Move)).count();
        if others == 0 && paints {
            return Duty::Paint;
        }
        // A second finger turns the first one into a gesture. What it painted by accident is taken back.
        self.flush(ui);
        let mut began = t;
        for touch in self.input.touches.values_mut().filter(|t| t.role == Duty::Paint) {
            began = touch.began;
            touch.role = Duty::Move;
            if t - touch.began < 0.3 {
                self.input.taps = None;
            }
        }
        if self.drag.is_some() {
            if t - began < 0.3 {
                self.cancel_drag();
            } else {
                let held = self.held(ui);
                self.release(held);
            }
        }
        let (most, start, moved) = self.input.taps.unwrap_or((0, began, false));
        self.input.taps = Some((most.max(others + 1), start, moved));
        Duty::Move
    }

    /// The palm often lands before the pen does.
    fn stop_fingers(&mut self) {
        if self.input.touches.values().any(|t| t.role == Duty::Paint) {
            self.cancel_drag();
        }
        for t in self.input.touches.values_mut().filter(|t| t.role != Duty::Button) {
            t.role = Duty::Nothing;
        }
        self.input.taps = None;
    }

    /// Middle, distance and direction of the first two fingers.
    fn fingers(&self) -> (Pos2, f32, f32) {
        let mut all = self.input.touches.values().filter(|t| t.role == Duty::Move).map(|t| t.at);
        match (all.next(), all.next()) {
            (Some(a), Some(b)) => (a.lerp(b, 0.5), a.distance(b).max(1.0), (b - a).angle()),
            (Some(a), None) => (a, 1.0, 0.0),
            _ => (Pos2::ZERO, 1.0, 0.0),
        }
    }

    pub fn turn_view(&mut self, ctx: &egui::Context, from: Pos2, to: Pos2, zoom: f32, angle: f32) {
        let Some(f) = self.frame(ctx) else { return };
        if let Some(s) = self.current.and_then(|i| self.sessions.get_mut(i)) {
            s.view.turn(f, from, to, zoom, angle);
        }
    }

    fn wheel(&mut self, ctx: &egui::Context, at: Pos2, unit: MouseWheelUnit, delta: Vec2, m: Modifiers) {
        // Touchpads send points and move the canvas, wheels send lines and zoom.
        if unit == MouseWheelUnit::Point && !m.command {
            self.turn_view(ctx, at, at + delta, 1.0, 0.0);
        } else if m.shift {
            self.turn_view(ctx, at, at + vec2(delta.x + delta.y, 0.0) * 50.0, 1.0, 0.0);
        } else {
            let lines = if unit == MouseWheelUnit::Point { delta.y / 50.0 } else { delta.y };
            self.turn_view(ctx, at, at, 1.2f32.powf(lines), 0.0);
        }
    }

    fn overlays(&mut self, ui: &Ui, painter: &Painter, f: Frame, held: Held) {
        let accent = theme::of(ui).accent;
        let options = self.settings.options.clone();
        let color = color32(self.color.rgb());
        let second = color32(self.settings.second);
        let center = self.symmetry_open();
        let Some(s) = self.current.and_then(|i| self.sessions.get_mut(i)) else { return };
        let doc = s.editor.doc().rect();
        let double = |points: Vec<Pos2>, closed: bool| {
            // Dark and light together can be seen on every picture.
            for (w, c) in [(3.0, Color32::from_black_alpha(150)), (1.2, Color32::WHITE)] {
                let line = if closed {
                    Shape::closed_line(points.clone(), Stroke::new(w, c))
                } else {
                    Shape::line(points.clone(), Stroke::new(w, c))
                };
                painter.add(line);
            }
        };
        if options.grid.kind != GridKind::Off {
            let line = Stroke::new(1.0, accent.gamma_multiply(options.grid.opacity));
            for (a, b) in grid_lines(&options.grid, doc, f) {
                painter.line_segment([f.to_screen(a), f.to_screen(b)], line);
            }
        }
        let symmetry = s.editor.symmetry;
        for a in symmetry.axes() {
            let far = p2((doc.w() + doc.h()) as f32, 0.0).rot(a);
            painter.line_segment(
                [f.to_screen(symmetry.center), f.to_screen(symmetry.center + far)],
                Stroke::new(1.2, accent.gamma_multiply(0.7)),
            );
        }
        if center {
            let at = f.to_screen(symmetry.center);
            painter.circle(at, 7.0, Color32::WHITE, Stroke::new(2.0, accent));
        }
        if let (Some(outline), false) = (s.outline(), matches!(self.drag, Some(Drag::Transform { .. }))) {
            let phase = (ui.input(|i| i.time) * 12.0 % 8.0) as f32;
            ants(painter, &outline, f, phase);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
        }
        match &self.drag {
            Some(Drag::Area { points, .. }) => {
                let line = selection_line(options.select, points, held);
                double(line.iter().map(|p| f.to_screen(*p)).collect(), true);
            }
            Some(Drag::Shape { a, b }) => {
                let line = shape_line(&options, *a, *b, held);
                let color = color.gamma_multiply(options.fill_opacity);
                for m in s.editor.symmetry.copies() {
                    let points: Vec<_> = line.iter().map(|p| f.to_screen(m.apply(*p))).collect();
                    if options.shape == Form::Line || !options.shape_filled {
                        let stroke = Stroke::new((options.shape_width * f.scale()).max(1.0), color);
                        let closed = options.shape != Form::Line;
                        painter.add(if closed {
                            Shape::closed_line(points, stroke)
                        } else {
                            Shape::line(points, stroke)
                        });
                    } else {
                        painter.add(fan(&points, color));
                    }
                }
            }
            Some(Drag::Gradient { a, b }) => {
                let (from, to) = (f.to_screen(*a), f.to_screen(*b));
                if options.fill == FillKind::Radial {
                    painter.circle_stroke(from, from.distance(to), Stroke::new(1.0, accent));
                }
                double(vec![from, to], false);
                for (at, c) in [(from, color), (to, second)] {
                    painter.circle(at, 8.0, c, Stroke::new(2.0, Color32::WHITE));
                }
            }
            _ => {}
        }
        if let (Some(b), Tool::Transform) = (&self.frame_box, self.tool) {
            let q = b.quad.map(|p| f.to_screen(p));
            double(q.to_vec(), true);
            let k = f.to_screen(knob(&b.quad, 28.0 / f.scale()));
            double(vec![q[0].lerp(q[1], 0.5), k], false);
            let line = Stroke::new(1.8, accent);
            painter.circle(k, 6.0, Color32::WHITE, line);
            for i in 0..4 {
                painter.circle(q[i], 6.0, Color32::WHITE, line);
                let small = Rect::from_center_size(q[i].lerp(q[(i + 1) % 4], 0.5), vec2(9.0, 9.0));
                painter.rect(small, 2.0, Color32::WHITE, line, StrokeKind::Middle);
            }
        }
    }

    fn touch_button(&mut self, ui: &Ui, painter: &Painter, rect: Rect) {
        if !self.settings.touch_button {
            return;
        }
        let at = self.button_at(rect);
        let r = ui.interact(
            Rect::from_center_size(at, vec2(BUTTON, BUTTON) * 2.0),
            Id::unique("touch button"),
            Sense::hover(),
        );
        let hold = self.input.hold;
        r.widget_info(|| WidgetInfo::selected(Role::Button, true, hold != Hold::None, "Touch button"));
        let p = theme::of(ui);
        painter.circle(at, BUTTON, p.panel.gamma_multiply(0.75), Stroke::new(1.5, p.line));
        match hold {
            Hold::None => {
                painter.circle_stroke(at, BUTTON * 0.5, Stroke::new(1.5, p.weak));
            }
            Hold::First => {
                painter.circle_filled(at, BUTTON * 0.55, p.accent);
            }
            Hold::Second => {
                painter.circle_stroke(at, BUTTON * 0.78, Stroke::new(6.0, p.accent));
            }
        }
        if hold != Hold::None {
            let text = hold_names(self.tool)[(hold == Hold::Second) as usize];
            let left = self.settings.touch_button_at[0] > 0.7;
            let (align, side) = if left { (Align2::RIGHT_CENTER, -1.0) } else { (Align2::LEFT_CENTER, 1.0) };
            let place = at + vec2(side * (BUTTON + 14.0), 0.0);
            let galley = painter.layout_no_wrap(text.into(), theme::bold(13.0), p.text);
            let back = align.anchor_size(place, galley.size());
            painter.rect_filled(back.expand2(vec2(9.0, 5.0)), 7.0, p.panel);
            painter.galley(back.min, galley, p.text);
        } else if r.hovered() && self.drag.is_none() {
            r.on_hover_text("Hold with a finger, or click, to change what the tool does. Drag to move it.");
        }
    }

    fn cursor(&mut self, ui: &Ui, painter: &Painter, f: Frame, held: Held) {
        let space = ui.input(|i| i.key_down(Key::Space));
        let icon = match self.input.mouse {
            Some(Mouse::Pan) => Some(CursorIcon::Grabbing),
            Some(Mouse::Turn) => Some(CursorIcon::Alias),
            Some(Mouse::Button(..)) => Some(CursorIcon::PointingHand),
            _ if space => Some(CursorIcon::Grab),
            _ => None,
        };
        let Some(at) = self.input.hover else { return };
        if self.settings.touch_button && self.button_at(f.rect).distance(at) < BUTTON && self.drag.is_none() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            return;
        }
        if let Some(icon) = icon {
            ui.ctx().set_cursor_icon(icon);
            return;
        }
        let tool = self.tool_now(held);
        let ring = |r: f32| {
            painter.circle_stroke(at, r, Stroke::new(2.4, Color32::from_black_alpha(110)));
            painter.circle_stroke(at, r, Stroke::new(1.0, Color32::WHITE));
        };
        match tool {
            Tool::Brush | Tool::Eraser | Tool::Smudge => {
                let b = self.settings.options.brush_of(self.tool).clone();
                let r = b.size / 2.0 * f.scale();
                if r < 2.5 {
                    ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
                } else {
                    ui.ctx().set_cursor_icon(CursorIcon::None);
                    let turn = b.angle.to_radians();
                    let line: Vec<_> = (0..48)
                        .map(|i| {
                            let d = p2(r, 0.0).rot(i as f32 / 48.0 * std::f32::consts::TAU);
                            let mut d = p2(d.x, d.y * b.roundness.max(0.05)).rot(turn);
                            if f.view.mirror {
                                d.x = -d.x;
                            }
                            let d = d.rot(f.view.angle);
                            at + vec2(d.x, d.y)
                        })
                        .collect();
                    painter.add(Shape::closed_line(line.clone(), Stroke::new(2.4, Color32::from_black_alpha(110))));
                    painter.add(Shape::closed_line(line, Stroke::new(1.0, Color32::WHITE)));
                    if r > 30.0 {
                        painter.circle_filled(at, 1.5, Color32::WHITE);
                    }
                }
            }
            Tool::Liquify => {
                ui.ctx().set_cursor_icon(CursorIcon::None);
                ring(self.settings.options.liquify_size / 2.0 * f.scale());
            }
            Tool::Eyedropper => {
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
                if matches!(self.drag, Some(Drag::Pick)) {
                    painter.circle_stroke(at, 34.0, Stroke::new(16.0, Color32::from_black_alpha(90)));
                    painter.circle_stroke(at, 34.0, Stroke::new(13.0, color32(self.color.rgb())));
                }
            }
            Tool::Transform => ui.ctx().set_cursor_icon(CursorIcon::Move),
            Tool::Select | Tool::Fill | Tool::Shapes => {
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
                let sign = match (tool, held.first, held.second) {
                    (Tool::Select, true, true) => "∩",
                    (Tool::Select, true, false) => "+",
                    (Tool::Select, false, true) => "−",
                    _ => "",
                };
                painter.text(at + vec2(10.0, 10.0), Align2::LEFT_TOP, sign, theme::bold(15.0), theme::of(ui).accent);
            }
        }
    }

    fn canvas_menu(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let selected = self.session().is_some_and(|s| s.editor.state().selection.is_some());
        let all: &[Command] = if selected {
            &[
                Command::Deselect,
                Command::InvertSelection,
                Command::Transform,
                Command::Clear,
                Command::FillColor,
                Command::AddMask,
            ]
        } else {
            &[Command::Undo, Command::Redo, Command::SelectAll, Command::Transform, Command::MirrorView, Command::Fit]
        };
        for c in all {
            if crate::widgets::entry(ui, c.name(), self.shortcuts.text(*c)) {
                self.run(&ctx, *c);
            }
        }
    }
}

/// What the touch button does for a tool: held, and held with a slide to the side.
pub fn hold_names(tool: Tool) -> [&'static str; 2] {
    match tool {
        Tool::Brush | Tool::Smudge => ["Erase", "Pick a color"],
        Tool::Eraser => ["Paint", "Pick a color"],
        Tool::Select => ["Add to selection", "Take from selection"],
        Tool::Fill => ["Steps of 15°", "Pick a color"],
        Tool::Shapes => ["Equal sides", "From the center"],
        Tool::Transform => ["In steps", "From the center"],
        Tool::Liquify => ["Restore", "Restore"],
        Tool::Eyedropper => ["Pick a color", "Pick a color"],
    }
}

/// Lines from one side of the canvas to the other. None if they would be too close to see.
fn grid_lines(grid: &drawcraft_core::precision::Grid, doc: IRect, f: Frame) -> Vec<(P2, P2)> {
    let mut step = grid.spacing.max(1.0);
    while step * f.scale() < 6.0 {
        step *= 2.0;
    }
    let (w, h) = (doc.x1 as f32, doc.y1 as f32);
    let mut out: Vec<(P2, P2)> =
        (0..=(w / step) as i32).map(|i| (p2(i as f32 * step, 0.0), p2(i as f32 * step, h))).collect();
    if grid.kind == GridKind::Square {
        out.extend((0..=(h / step) as i32).map(|i| (p2(0.0, i as f32 * step), p2(w, i as f32 * step))));
        return out;
    }
    let rise = 30f32.to_radians().tan() * w;
    let high = step / 30f32.to_radians().cos();
    // The part of a line from the left to the right side that is between the top and the bottom.
    let mut cut = |l: f32, r: f32| {
        let at = |y: f32| if (r - l).abs() < 1e-3 { 0.0 } else { ((y - l) / (r - l)).clamp(0.0, 1.0) };
        let (a, b) = (at(0.0).min(at(h)), at(0.0).max(at(h)));
        if b > a {
            out.push((p2(w * a, l + (r - l) * a), p2(w * b, l + (r - l) * b)));
        }
    };
    for i in (-rise / high).floor() as i32..=((h + rise) / high).ceil() as i32 {
        let y = i as f32 * high;
        cut(y, y + rise);
        cut(y, y - rise);
    }
    out
}

fn fan(points: &[Pos2], color: Color32) -> Shape {
    let mut mesh = Mesh::default();
    let n = points.len() as u32;
    let middle = points.iter().fold(Vec2::ZERO, |a, p| a + p.to_vec2()) / n.max(1) as f32;
    mesh.colored_vertex(middle.to_pos2(), color);
    points.iter().for_each(|p| mesh.colored_vertex(*p, color));
    (0..n).for_each(|i| mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n));
    Shape::Mesh(Arc::new(mesh))
}

/// The moving dashes around a selection. Edges of single pixels are joined when they are too small to see.
fn ants(painter: &Painter, outline: &[Vec<P2>], f: Frame, phase: f32) {
    let clip = f.rect.expand(20.0);
    let mut shapes = Vec::new();
    for line in outline {
        let mut points: Vec<Pos2> = Vec::new();
        for p in line.iter().chain(line.first()) {
            let p = f.to_screen(*p);
            if points.last().is_none_or(|l| l.distance(p) >= 1.5) {
                points.push(p);
            }
        }
        // Only what is in the window, so that large selections stay fast.
        for part in points.split(|p| !clip.contains(*p)).filter(|p| p.len() > 1) {
            shapes.push(Shape::line(part.to_vec(), Stroke::new(1.4, Color32::from_black_alpha(190))));
            shapes.extend(Shape::dashed_line_with_offset(
                part,
                Stroke::new(1.4, Color32::WHITE),
                &[4.0],
                &[4.0],
                phase,
            ));
        }
        if shapes.len() > 6000 {
            break;
        }
    }
    painter.extend(shapes);
}

#[cfg(test)]
mod tests {
    use super::*;
    use drawcraft_core::precision::Grid;

    #[test]
    fn grid_lines_go_through_the_points_things_snap_to() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(500.0, 500.0));
        let view = View { center: P2::default(), zoom: 1.0, angle: 0.0, mirror: false };
        let f = Frame { view, rect, dense: 1.0 };
        for kind in [GridKind::Square, GridKind::Isometric] {
            let g = Grid { kind, spacing: 40.0, snap: true, ..Grid::default() };
            let lines = grid_lines(&g, IRect::new(0, 0, 400, 300), f);
            for i in 0..50 {
                let p = g.snap(p2(60.0 + i as f32 * 5.0, 70.0 + (i * 37 % 160) as f32));
                let near = |(a, b): &(P2, P2)| {
                    let (d, w) = (*b - *a, p - *a);
                    (d.x * w.y - d.y * w.x).abs() / d.len() < 0.05
                };
                assert!(lines.iter().filter(|l| near(l)).count() >= 2, "{kind:?} {p:?}");
            }
        }
    }
}
