//! What each tool does when the pen goes down, moves and goes up.

use crate::app::App;
use crate::icons::Icon;
use crate::session::Frame;
use serde::{Deserialize, Serialize};
use sketchcraft_core::blend::Blend;
use sketchcraft_core::brush::Brush;
use sketchcraft_core::color::Hsv;
use sketchcraft_core::edit::{self, Editor};
use sketchcraft_core::fill::{GradientKind, Paint, Search};
use sketchcraft_core::geom::{IRect, P2, p2};
use sketchcraft_core::liquify::Mode;
use sketchcraft_core::mask::{Combine, Mask};
use sketchcraft_core::precision::Grid;
use sketchcraft_core::raster;
use sketchcraft_core::shapes::{Shape, corners, snap_angle};
use sketchcraft_core::stroke::Sample;
use sketchcraft_core::warp::Quality;
use sketchcraft_core::{brush, presets};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tool {
    #[default]
    Brush,
    Eraser,
    Smudge,
    Transform,
    Liquify,
    Select,
    Fill,
    Shapes,
    Eyedropper,
}

impl Tool {
    pub fn paints(self) -> bool {
        matches!(self, Tool::Brush | Tool::Eraser | Tool::Smudge)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SelectKind {
    Rectangle,
    Ellipse,
    #[default]
    Lasso,
    Wand,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FillKind {
    #[default]
    Area,
    Linear,
    Radial,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransformKind {
    #[default]
    Uniform,
    Free,
    Distort,
}

/// The settings of all tools.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub brush: Brush,
    pub eraser: Brush,
    pub smudge: Brush,
    pub smudge_strength: f32,
    pub select: SelectKind,
    pub combine: Combine,
    pub wand: Search,
    pub wand_all: bool,
    pub fill: FillKind,
    pub bucket: Search,
    pub bucket_all: bool,
    pub fill_opacity: f32,
    pub shape: Shape,
    pub shape_filled: bool,
    pub shape_width: f32,
    pub shape_sides: f32,
    pub shape_round: f32,
    pub transform: TransformKind,
    pub liquify: Mode,
    pub liquify_size: f32,
    pub liquify_strength: f32,
    pub pick_all: bool,
    /// Pixels on each side that are averaged.
    pub pick_radius: f32,
    pub grid: Grid,
    /// Strokes only go along the lines of the grid.
    pub follow_grid: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            brush: presets::brushes().swap_remove(6),
            eraser: presets::eraser_brush(),
            smudge: presets::smudge_brush(),
            smudge_strength: 0.8,
            select: SelectKind::Lasso,
            combine: Combine::Replace,
            wand: Search { grow: 0.0, ..Search::default() },
            wand_all: true,
            fill: FillKind::Area,
            bucket: Search::default(),
            bucket_all: false,
            fill_opacity: 1.0,
            shape: Shape::Rectangle,
            shape_filled: true,
            shape_width: 12.0,
            shape_sides: 6.0,
            shape_round: 0.4,
            transform: TransformKind::Uniform,
            liquify: Mode::Push,
            liquify_size: 200.0,
            liquify_strength: 0.6,
            pick_all: true,
            pick_radius: 0.0,
            grid: Grid::default(),
            follow_grid: false,
        }
    }
}

impl Options {
    pub fn checked(mut self) -> Self {
        for b in [&mut self.brush, &mut self.eraser, &mut self.smudge] {
            *b = std::mem::take(b).checked();
        }
        let limit = |v: &mut f32, lo: f32, hi: f32| *v = if v.is_finite() { v.clamp(lo, hi) } else { lo };
        for v in [
            &mut self.smudge_strength,
            &mut self.fill_opacity,
            &mut self.liquify_strength,
            &mut self.shape_round,
            &mut self.wand.tolerance,
            &mut self.bucket.tolerance,
            &mut self.grid.opacity,
        ] {
            limit(v, 0.0, 1.0);
        }
        limit(&mut self.shape_width, 1.0, 500.0);
        limit(&mut self.shape_sides, 3.0, 24.0);
        limit(&mut self.liquify_size, 10.0, 2000.0);
        limit(&mut self.pick_radius, 0.0, 20.0);
        limit(&mut self.grid.spacing, 4.0, 2000.0);
        for s in [&mut self.wand, &mut self.bucket] {
            limit(&mut s.gap, 0.0, 40.0);
            limit(&mut s.grow, 0.0, 20.0);
        }
        self
    }
    /// The brush of a tool that paints.
    pub fn brush_of(&mut self, tool: Tool) -> &mut Brush {
        match tool {
            Tool::Eraser => &mut self.eraser,
            Tool::Smudge => &mut self.smudge,
            _ => &mut self.brush,
        }
    }
}

/// Where the pointer is.
#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub at: P2,
    pub pressure: f32,
    pub t: f64,
}

/// Keys and the touch button.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Held {
    /// Shift, or the first way to hold the touch button.
    pub first: bool,
    /// Alt, or the second way.
    pub second: bool,
    pub ctrl: bool,
    pub by_touch: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grab {
    Move,
    Rotate,
    Corner(usize),
    /// Between this corner and the next one.
    Edge(usize),
}

pub enum Drag {
    Stroke {
        first: Sample,
        line: bool,
        strongest: f32,
        along: Along,
    },
    Area {
        points: Vec<P2>,
        how: Combine,
    },
    /// Things that happen when the pen goes up, if it did not move away.
    Click {
        point: P2,
        how: Combine,
    },
    Shape {
        a: P2,
        b: P2,
    },
    Gradient {
        a: P2,
        b: P2,
    },
    Transform {
        grab: Grab,
        start: [P2; 4],
        from: P2,
    },
    Liquify {
        last: P2,
    },
    Pick,
    /// The middle of the symmetry.
    Center,
}

/// Strokes along the grid choose a direction after a short way.
#[derive(Clone, Copy, PartialEq)]
pub enum Along {
    Free,
    Waiting,
    Direction(P2),
}

/// The box around what is transformed.
#[derive(Clone, Copy, Debug)]
pub struct Box4 {
    pub from: IRect,
    pub quad: [P2; 4],
}

impl App {
    /// The tool that is used now. Keys and the touch button change it for as long as they are held.
    pub fn tool_now(&self, held: Held) -> Tool {
        match self.tool {
            t if t.paints() && held.second => Tool::Eyedropper,
            Tool::Fill if held.second => Tool::Eyedropper,
            Tool::Brush | Tool::Smudge if held.first && held.by_touch => Tool::Eraser,
            Tool::Eraser if held.first && held.by_touch => Tool::Brush,
            t => t,
        }
    }

    pub fn press(&mut self, p: Point, held: Held, frame: Frame, touch: bool) {
        let near = if touch { 22.0 } else { 12.0 } / frame.scale();
        let tool = self.tool_now(held);
        let color = self.color.rgb();
        let options = &self.settings.options;
        let curve = self.settings.pressure;
        let show_center = self.symmetry_open();
        let Some(s) = self.current.and_then(|i| self.sessions.get_mut(i)) else { return };
        let e = &mut s.editor;
        if show_center && e.symmetry.center.dist(p.at) < near {
            self.drag = Some(Drag::Center);
            return;
        }
        self.drag = match tool {
            Tool::Brush | Tool::Eraser | Tool::Smudge => {
                let (kind, brush) = match tool {
                    Tool::Eraser => {
                        (edit::Tool::Erase, if self.tool == Tool::Brush { &options.brush } else { &options.eraser })
                    }
                    Tool::Smudge => (edit::Tool::Smudge(options.smudge_strength), &options.smudge),
                    _ => (edit::Tool::Paint, if self.tool == Tool::Eraser { &options.eraser } else { &options.brush }),
                };
                let first = Sample { p: p.at, pressure: curve.apply(p.pressure), t: p.t };
                if let Err(problem) = e.begin_stroke(kind, brush, color, first) {
                    self.complain(problem);
                    return;
                }
                let along = options.follow_grid && !options.grid.directions().is_empty();
                if kind == edit::Tool::Paint {
                    self.remember_color();
                }
                Some(Drag::Stroke {
                    first,
                    line: held.first && !held.by_touch,
                    strongest: first.pressure,
                    along: if along { Along::Waiting } else { Along::Free },
                })
            }
            Tool::Select => {
                let how = match (held.first, held.second) {
                    (true, true) => Combine::Intersect,
                    (true, false) => Combine::Add,
                    (false, true) => Combine::Subtract,
                    _ => options.combine,
                };
                Some(if options.select == SelectKind::Wand {
                    Drag::Click { point: p.at, how }
                } else {
                    let a = if options.select == SelectKind::Lasso { p.at } else { options.grid.snap(p.at) };
                    Drag::Area { points: vec![a], how }
                })
            }
            Tool::Fill if options.fill == FillKind::Area => Some(Drag::Click { point: p.at, how: Combine::Replace }),
            Tool::Fill => Some(Drag::Gradient { a: options.grid.snap(p.at), b: p.at }),
            Tool::Shapes => Some(Drag::Shape { a: options.grid.snap(p.at), b: options.grid.snap(p.at) }),
            Tool::Eyedropper => {
                self.pick(p.at);
                Some(Drag::Pick)
            }
            Tool::Transform => self.frame_box.map(|b| {
                let grab = grab(&b.quad, p.at, near, 28.0 / frame.scale());
                Drag::Transform { grab, start: b.quad, from: p.at }
            }),
            Tool::Liquify => Some(Drag::Liquify { last: p.at }),
        };
    }

    /// All points since the last call, the newest at the end.
    pub fn moved(&mut self, points: &[Point], held: Held) {
        let (Some(last), Some(mut drag)) = (points.last(), self.drag.take()) else { return };
        let options = &self.settings.options;
        let curve = self.settings.pressure;
        let grid = options.grid;
        let Some(s) = self.current.and_then(|i| self.sessions.get_mut(i)) else { return };
        let scale = s.view.zoom;
        let e = &mut s.editor;
        match &mut drag {
            Drag::Stroke { first, line, strongest, along } => {
                let mut samples: Vec<_> =
                    points.iter().map(|p| Sample { p: p.at, pressure: curve.apply(p.pressure), t: p.t }).collect();
                *strongest = samples.iter().fold(*strongest, |a, s| a.max(s.pressure));
                if *line {
                    let mut end = grid.snap(last.at);
                    if held.ctrl {
                        end = snap_angle(first.p, end, 15.0);
                    }
                    let start = Sample { p: grid.snap(first.p), pressure: *strongest, ..*first };
                    e.replace_stroke(&[start, Sample { p: end, pressure: *strongest, t: first.t + 0.25 }]);
                } else {
                    if *along == Along::Waiting && last.at.dist(first.p) * scale > 8.0 {
                        *along = Along::Direction(nearest(&grid, last.at - first.p));
                    }
                    if let Along::Direction(d) = *along {
                        samples.iter_mut().for_each(|s| {
                            let way = s.p - first.p;
                            s.p = first.p + d * (way.x * d.x + way.y * d.y);
                        });
                    }
                    if *along != Along::Waiting {
                        e.extend_stroke(&samples);
                    }
                }
            }
            Drag::Area { points: line, .. } => match options.select {
                SelectKind::Lasso => line.extend(points.iter().map(|p| p.at)),
                _ => {
                    line.truncate(1);
                    line.push(grid.snap(last.at));
                }
            },
            Drag::Click { .. } => {}
            Drag::Shape { b, .. } => *b = grid.snap(last.at),
            Drag::Gradient { a, b } => {
                *b = grid.snap(last.at);
                if held.first {
                    *b = snap_angle(*a, *b, 15.0);
                }
            }
            Drag::Transform { grab, start, from } => {
                let mut quad = dragged(options.transform, *grab, *start, *from, last.at, held);
                if *grab == Grab::Move && grid.snap {
                    let by = grid.snap(quad[0]) - quad[0];
                    quad = quad.map(|p| p + by);
                }
                if e.set_transform(quad, Quality::Fast)
                    && let Some(b) = &mut self.frame_box
                {
                    b.quad = quad;
                }
            }
            Drag::Liquify { last } => {
                let mode = if held.first { Mode::Restore } else { options.liquify };
                for p in points {
                    let (radius, strength) = (options.liquify_size / 2.0, options.liquify_strength * p.pressure);
                    e.liquify(mode, p.at, p.at - *last, radius, strength);
                    *last = p.at;
                }
            }
            Drag::Pick => self.pick(last.at),
            Drag::Center => e.symmetry.center = grid.snap(last.at),
        }
        self.drag = Some(drag);
    }

    pub fn release(&mut self, held: Held) {
        let Some(drag) = self.drag.take() else { return };
        let options = self.settings.options.clone();
        let (color, second) = (self.color.rgb(), self.settings.second);
        let Some(s) = self.current.and_then(|i| self.sessions.get_mut(i)) else { return };
        let zoom = s.view.zoom;
        let e = &mut s.editor;
        let (w, h) = (e.doc().width, e.doc().height);
        let mut painted = false;
        let done = match drag {
            Drag::Stroke { .. } => {
                e.end_stroke();
                Ok(())
            }
            Drag::Area { points, how } => {
                let line = selection_line(options.select, &points, held);
                if IRect::around(line.iter().copied()).w().max(IRect::around(line.iter().copied()).h()) as f32 * zoom
                    < 5.0
                {
                    // A click next to the selection removes it.
                    if how == Combine::Replace { e.deselect() } else { Ok(()) }
                } else {
                    e.select("Select", raster::fill(w, h, &[line], true), how)
                }
            }
            Drag::Click { point, how } if self.tool == Tool::Select => {
                let mask = e.similar(point, options.wand, options.wand_all);
                e.select("Select similar", mask, how)
            }
            Drag::Click { point, .. } => {
                painted = true;
                let paint = Paint::Solid(color, options.fill_opacity);
                e.fill(point, options.bucket, options.bucket_all, paint)
            }
            Drag::Shape { a, b } => {
                let line = shape_line(&options, a, b, held);
                if a.dist(b) * zoom < 3.0 || line.is_empty() {
                    Ok(())
                } else {
                    painted = true;
                    let mask = shape_mask(e, &options, &line);
                    e.paint_area(options.shape.name(), &mask, Paint::Solid(color, options.fill_opacity), Blend::Normal)
                }
            }
            Drag::Gradient { a, b } if a.dist(b) * zoom >= 3.0 => {
                painted = true;
                let kind = if options.fill == FillKind::Radial { GradientKind::Radial } else { GradientKind::Linear };
                let part = options.fill_opacity;
                e.fill_selection(
                    "Gradient",
                    Paint::Gradient { kind, from: a, to: b, start: (color, part), end: (second, part) },
                )
            }
            Drag::Pick => {
                self.remember_color();
                Ok(())
            }
            _ => Ok(()),
        };
        if painted {
            self.remember_color();
        }
        if let Err(problem) = done {
            self.complain(problem);
        }
    }

    /// Takes back what the pen does right now.
    pub fn cancel_drag(&mut self) {
        let Some(drag) = self.drag.take() else { return };
        let Some(s) = self.current.and_then(|i| self.sessions.get_mut(i)) else { return };
        match drag {
            Drag::Stroke { .. } => s.editor.cancel(),
            Drag::Transform { start, .. } => {
                s.editor.set_transform(start, Quality::Fast);
                if let Some(b) = &mut self.frame_box {
                    b.quad = start;
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, at: P2) {
        let (radius, all) = (self.settings.options.pick_radius as i32, self.settings.options.pick_all);
        let Some(s) = self.current.and_then(|i| self.sessions.get(i)) else { return };
        if let Some(c) = s.editor.color_at(at, radius, all) {
            self.color = Hsv::from_rgb(c, self.color);
        }
    }

    /// Transform and Liquify start when they are chosen and end with another tool.
    pub fn choose_tool(&mut self, tool: Tool) {
        self.cancel_drag();
        let before = std::mem::replace(&mut self.tool, tool);
        if !matches!(before, Tool::Transform | Tool::Liquify) {
            self.tool_before = before;
        }
        self.frame_box = None;
        let Some(s) = self.current.and_then(|i| self.sessions.get_mut(i)) else { return };
        s.editor.finish();
        let started = match tool {
            Tool::Transform => s.editor.begin_transform().map(|from| {
                self.frame_box = Some(Box4 { from, quad: from.corners() });
            }),
            Tool::Liquify => s.editor.begin_liquify(),
            _ => return,
        };
        if let Err(problem) = started {
            self.tool = self.tool_before;
            self.complain(problem);
        }
    }

    pub fn set_box(&mut self, quad: [P2; 4]) {
        let Some(s) = self.current.and_then(|i| self.sessions.get_mut(i)) else { return };
        if let (Some(b), true) = (&mut self.frame_box, s.editor.set_transform(quad, Quality::Fast)) {
            b.quad = quad;
        }
    }

    pub fn resize_brush(&mut self, larger: bool) {
        let size = match self.tool {
            Tool::Liquify => &mut self.settings.options.liquify_size,
            t if t.paints() => &mut self.settings.options.brush_of(t).size,
            _ => return,
        };
        // One tenth, but at least one pixel.
        let step = (*size * 0.1).max(1.0);
        let new = if larger { *size + step } else { *size - step };
        *size = new.round().clamp(1.0, brush::MAX_SIZE);
    }
}

/// The direction of the grid that is closest to where the stroke goes.
fn nearest(grid: &Grid, way: P2) -> P2 {
    let all = grid.directions().iter().map(|d| p2(1.0, 0.0).rot(d.to_radians()));
    let along = |d: &P2| (d.x * way.x + d.y * way.y).abs();
    all.max_by(|a, b| along(a).total_cmp(&along(b))).unwrap_or(p2(1.0, 0.0))
}

pub fn selection_line(kind: SelectKind, points: &[P2], held: Held) -> Vec<P2> {
    let shape = match kind {
        SelectKind::Rectangle => Shape::Rectangle,
        SelectKind::Ellipse => Shape::Ellipse,
        _ => return points.to_vec(),
    };
    let (a, b) = corners(points[0], *points.last().unwrap_or(&points[0]), held.ctrl, false);
    shape.line(a, b, 0, 0.0)
}

pub fn shape_line(o: &Options, a: P2, b: P2, held: Held) -> Vec<P2> {
    let (a, b) = if o.shape == Shape::Line {
        let b = if held.first { snap_angle(a, b, 15.0) } else { b };
        if held.second { (a + a - b, b) } else { (a, b) }
    } else {
        corners(a, b, held.first, held.second)
    };
    o.shape.line(a, b, o.shape_sides.round() as u32, o.shape_round)
}

/// The shape and its symmetric copies.
fn shape_mask(e: &Editor, o: &Options, line: &[P2]) -> Mask {
    let (w, h) = (e.doc().width, e.doc().height);
    let mut out = Mask::new(w, h, 0);
    for m in e.symmetry.copies() {
        let line: Vec<P2> = line.iter().map(|p| m.apply(*p)).collect();
        let parts = if o.shape == Shape::Line || !o.shape_filled {
            raster::outline(&line, o.shape != Shape::Line, o.shape_width)
        } else {
            vec![line]
        };
        out.combine(&raster::fill(w, h, &parts, true), Combine::Add);
    }
    out
}

pub fn center(q: &[P2; 4]) -> P2 {
    q.iter().fold(P2::default(), |a, b| a + *b) * 0.25
}

/// Where the handle for turning is: outside of the first edge.
pub fn knob(q: &[P2; 4], away: f32) -> P2 {
    let top = q[0].lerp(q[1], 0.5);
    let out = top - center(q);
    top + out * (away / out.len().max(1e-3))
}

fn grab(q: &[P2; 4], p: P2, near: f32, away: f32) -> Grab {
    let handles = std::iter::once((Grab::Rotate, knob(q, away)))
        .chain((0..4).map(|i| (Grab::Corner(i), q[i])))
        .chain((0..4).map(|i| (Grab::Edge(i), q[i].lerp(q[(i + 1) % 4], 0.5))));
    let close = handles.map(|(g, at)| (g, at.dist(p))).filter(|(_, d)| *d < near);
    close.min_by(|a, b| a.1.total_cmp(&b.1)).map_or(Grab::Move, |(g, _)| g)
}

/// Where the corners are after a handle was moved from `from` to `to`.
pub fn dragged(kind: TransformKind, grab: Grab, start: [P2; 4], from: P2, to: P2, held: Held) -> [P2; 4] {
    let by = to - from;
    let c = center(&start);
    let unit = |v: P2| v * (1.0 / v.len().max(1e-3));
    let (u, v) = (unit(start[1] - start[0]), unit(start[3] - start[0]));
    let area = u.x * v.y - u.y * v.x;
    // A vector as parts along the two sides of the box.
    let parts = |d: P2| p2((d.x * v.y - d.y * v.x) / area, (u.x * d.y - u.y * d.x) / area);
    let scaled = |anchor: P2, k: P2| {
        start.map(|p| {
            let d = parts(p - anchor);
            anchor + u * (d.x * k.x) + v * (d.y * k.y)
        })
    };
    let ratio = |a: f32, b: f32| if b.abs() < 1e-3 { 1.0 } else { a / b };
    match grab {
        Grab::Move => {
            let by = match held.first {
                true if by.x.abs() > by.y.abs() => p2(by.x, 0.0),
                true => p2(0.0, by.y),
                false => by,
            };
            start.map(|p| p + by)
        }
        Grab::Rotate => {
            let mut a = (to - c).angle() - (from - c).angle();
            if held.first {
                let now = u.angle();
                let step = 15f32.to_radians();
                a = ((now + a) / step).round() * step - now;
            }
            start.map(|p| c + (p - c).rot(a))
        }
        Grab::Corner(i) if kind == TransformKind::Distort => {
            let mut q = start;
            q[i] = q[i] + by;
            q
        }
        Grab::Edge(i) if kind == TransformKind::Distort => {
            let mut q = start;
            q[i] = q[i] + by;
            q[(i + 1) % 4] = q[(i + 1) % 4] + by;
            q
        }
        _ if area.abs() < 1e-3 => start,
        Grab::Corner(i) => {
            let anchor = if held.second { c } else { start[(i + 2) % 4] };
            let (old, new) = (start[i] - anchor, start[i] + by - anchor);
            let k = if (kind == TransformKind::Uniform) != held.first {
                let k = (new.x * old.x + new.y * old.y) / (old.x * old.x + old.y * old.y).max(1e-3);
                p2(k, k)
            } else {
                let (o, n) = (parts(old), parts(new));
                p2(ratio(n.x, o.x), ratio(n.y, o.y))
            };
            scaled(anchor, k)
        }
        Grab::Edge(i) => {
            let middle = |i: usize| start[i % 4].lerp(start[(i + 1) % 4], 0.5);
            let anchor = if held.second { c } else { middle(i + 2) };
            let (o, n) = (parts(middle(i) - anchor), parts(middle(i) + by - anchor));
            scaled(anchor, if i % 2 == 0 { p2(1.0, ratio(n.y, o.y)) } else { p2(ratio(n.x, o.x), 1.0) })
        }
    }
}

pub const SELECT_KINDS: [(SelectKind, Icon, &str); 4] = [
    (SelectKind::Lasso, Icon::Lasso, "Lasso"),
    (SelectKind::Rectangle, Icon::Select, "Rectangle"),
    (SelectKind::Ellipse, Icon::Ellipse, "Ellipse"),
    (SelectKind::Wand, Icon::Wand, "Similar colors"),
];

#[cfg(test)]
mod tests {
    use super::*;

    const Q: [P2; 4] = [p2(0., 0.), p2(100., 0.), p2(100., 50.), p2(0., 50.)];

    fn close(a: [P2; 4], b: [P2; 4]) {
        assert!(a.iter().zip(b).all(|(a, b)| a.dist(b) < 1e-2), "{a:?} {b:?}");
    }

    #[test]
    fn handles() {
        let no = Held::default();
        let first = Held { first: true, ..no };
        let second = Held { second: true, ..no };
        let go = |k, g, from: P2, to: P2, h| dragged(k, g, Q, from, to, h);
        use TransformKind::*;
        close(go(Free, Grab::Move, p2(5., 5.), p2(15., 8.), no), Q.map(|p| p + p2(10., 3.)));
        close(go(Free, Grab::Move, p2(5., 5.), p2(15., 8.), first), Q.map(|p| p + p2(10., 0.)));
        close(go(Uniform, Grab::Corner(2), Q[2], p2(200., 100.), no), Q.map(|p| p * 2.0));
        close(go(Free, Grab::Corner(2), Q[2], p2(200., 50.), no), Q.map(|p| p2(p.x * 2.0, p.y)));
        close(go(Free, Grab::Corner(2), Q[2], p2(150., 50.), second), Q.map(|p| p2(p.x * 2.0 - 50.0, p.y)));
        close(go(Uniform, Grab::Edge(1), p2(100., 25.), p2(50., 90.), no), Q.map(|p| p2(p.x * 0.5, p.y)));
        close(go(Free, Grab::Edge(0), p2(50., 0.), p2(50., -50.), no), Q.map(|p| p2(p.x, p.y * 2.0 - 50.0)));
        close(go(Distort, Grab::Corner(0), Q[0], p2(-9., -9.), no), [p2(-9., -9.), Q[1], Q[2], Q[3]]);
        let turned = go(Free, Grab::Rotate, p2(50., -20.), p2(95., 25.), no);
        close(turned, [p2(75., -25.), p2(75., 75.), p2(25., 75.), p2(25., -25.)]);
        // The same handles on a box that is already turned.
        let quad = dragged(Free, Grab::Corner(2), turned, turned[2], turned[0] + (turned[2] - turned[0]) * 2.0, no);
        close(quad, turned.map(|p| turned[0] + (p - turned[0]) * 2.0));
        let a = go(Free, Grab::Rotate, p2(50., -20.), p2(60., -20.), first);
        close([a[0]; 4], [(Q[0] - p2(50., 25.)).rot(15f32.to_radians()) + p2(50., 25.); 4]);
    }

    #[test]
    fn handles_are_found() {
        assert_eq!(grab(&Q, p2(98., 3.), 8.0, 28.0), Grab::Corner(1));
        assert_eq!(grab(&Q, p2(50., 51.), 8.0, 28.0), Grab::Edge(2));
        assert_eq!(grab(&Q, p2(50., -27.), 8.0, 28.0), Grab::Rotate);
        assert_eq!(grab(&Q, p2(50., 25.), 8.0, 28.0), Grab::Move);
    }

    #[test]
    fn options_are_corrected() {
        let o: Options =
            serde_json::from_str(r#"{"shape_width": -4, "grid": {"spacing": 0}, "bucket": {"gap": 9999}}"#).unwrap();
        let o = o.checked();
        assert_eq!((o.shape_width, o.grid.spacing, o.bucket.gap), (1.0, 4.0, 40.0));
        assert_eq!(Options::default().brush.name, "Studio liner");
    }
}
