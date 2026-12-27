//! An open drawing: the editor, where one looks at it, and the pictures of it on the graphics card.

use eframe::egui::{
    self, Color32, ColorImage, Context, Mesh, Painter, Pos2, Rect, Shape, TextureFilter, TextureHandle, TextureOptions,
    pos2,
};
use rayon::prelude::*;
use sketchcraft_core::compose::{MAX_LEVEL, VIEW, VIEW_FULL, on_view, thumbnail, view, view_rect};
use sketchcraft_core::doc::{Content, Document, Layer, LayerId, Props};
use sketchcraft_core::edit::Editor;
use sketchcraft_core::geom::{IRect, P2, p2};
use sketchcraft_core::mask::Mask;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// The point of the drawing in the middle of the window.
    pub center: P2,
    /// Pixels of the screen for each pixel of the drawing.
    pub zoom: f32,
    pub angle: f32,
    pub mirror: bool,
}

/// The view together with the place where it is shown.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub view: View,
    pub rect: Rect,
    /// Pixels of the screen for each point of the user interface.
    pub dense: f32,
}

impl Frame {
    /// Points of the user interface for each pixel of the drawing.
    pub fn scale(&self) -> f32 {
        self.view.zoom / self.dense
    }
    pub fn to_screen(self, p: P2) -> Pos2 {
        let mut d = p - self.view.center;
        if self.view.mirror {
            d.x = -d.x;
        }
        let d = d.rot(self.view.angle) * self.scale();
        self.rect.center() + egui::vec2(d.x, d.y)
    }
    pub fn to_doc(self, p: Pos2) -> P2 {
        let d = p - self.rect.center();
        let mut d = (p2(d.x, d.y) * (1.0 / self.scale())).rot(-self.view.angle);
        if self.view.mirror {
            d.x = -d.x;
        }
        self.view.center + d
    }
}

pub const ZOOM: std::ops::RangeInclusive<f32> = 0.02..=64.0;

impl View {
    pub fn fit(doc: &Document, rect: Rect, dense: f32) -> Self {
        let (w, h) = (doc.width as f32, doc.height as f32);
        let room = rect.shrink(28.0);
        let zoom = (room.width() / w).min(room.height() / h) * dense;
        let zoom = if zoom.is_finite() && zoom > 0.0 { zoom.clamp(*ZOOM.start(), 8.0) } else { 1.0 };
        Self { center: p2(w / 2.0, h / 2.0), zoom, angle: 0.0, mirror: false }
    }

    /// Changes zoom and angle. What was below `from` is below `to` afterwards.
    pub fn turn(&mut self, frame: Frame, from: Pos2, to: Pos2, zoom: f32, angle: f32) {
        let hold = Frame { view: *self, ..frame }.to_doc(from);
        self.zoom = (self.zoom * zoom).clamp(*ZOOM.start(), *ZOOM.end());
        self.angle = (self.angle + angle).rem_euclid(std::f32::consts::TAU);
        let now = Frame { view: *self, ..frame }.to_doc(to);
        self.center = self.center + hold - now;
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Spot {
    level: u32,
    x: i32,
    y: i32,
    /// Shows single pixels.
    sharp: bool,
}

struct ViewTile {
    texture: TextureHandle,
    /// The part that has to be painted again, in pixels of the view.
    stale: IRect,
    used: u64,
}

pub struct Thumbs {
    layer: Layer,
    pub picture: TextureHandle,
    pub mask: Option<TextureHandle>,
}

/// The lines around a selection.
type Outline = Arc<Vec<Vec<P2>>>;

pub struct Session {
    pub id: u64,
    pub editor: Editor,
    pub path: Option<PathBuf>,
    pub name: String,
    pub view: View,
    /// Shows the whole drawing as soon as the size of the window is known.
    pub fit: bool,
    /// Groups that do not show their layers.
    pub closed: HashSet<LayerId>,
    /// Where it is being written at the moment.
    pub saving: Option<PathBuf>,
    /// Saves once more after that, and where.
    pub again: Option<Option<PathBuf>>,
    /// The step that is in the recovery file, and when it was written.
    pub recovery: (u64, Instant),
    pub recovery_file: Option<PathBuf>,
    tiles: HashMap<Spot, ViewTile>,
    pub thumbs: HashMap<LayerId, Thumbs>,
    thumbs_of: Option<u64>,
    outline: Option<(Arc<Mask>, Outline)>,
    frame: u64,
}

const MAX_TILES: usize = 220;

impl Session {
    pub fn new(id: u64, doc: Document, name: String) -> Self {
        let view = View { center: P2::default(), zoom: 1.0, angle: 0.0, mirror: false };
        Self {
            id,
            editor: Editor::new(doc),
            path: None,
            name,
            view,
            fit: true,
            closed: HashSet::new(),
            saving: None,
            again: None,
            recovery: (0, Instant::now()),
            recovery_file: None,
            tiles: HashMap::new(),
            thumbs: HashMap::new(),
            thumbs_of: None,
            outline: None,
            frame: 0,
        }
    }

    /// Paints the drawing. True if there is more to do in the next frame.
    pub fn draw(&mut self, painter: &Painter, f: Frame) -> bool {
        self.frame += 1;
        let dirty = self.editor.take_dirty();
        let area = |s: Spot| {
            let n = 1 << s.level;
            IRect::new(s.x * VIEW * n, s.y * VIEW * n, (s.x + 1) * VIEW * n, (s.y + 1) * VIEW * n)
        };
        if !dirty.is_empty() {
            for (s, t) in &mut self.tiles {
                // One pixel more, because the edge of a smaller canvas is mixed with what is next to it.
                let part = on_view(dirty.grow(1 << s.level), s.level);
                t.stale = t.stale.union(part.intersect(view_rect(s.x, s.y)));
            }
        }
        let doc = self.editor.doc();
        let corners = [f.rect.left_top(), f.rect.right_top(), f.rect.right_bottom(), f.rect.left_bottom()];
        let seen = IRect::around(corners.map(|c| f.to_doc(c))).intersect(doc.rect());
        let level = (1.0 / f.view.zoom).log2().floor().clamp(0.0, MAX_LEVEL as f32) as u32;
        let size = VIEW << level;
        let sharp = f.view.zoom >= 2.0;
        let mut spots = Vec::new();
        if !seen.is_empty() {
            for y in seen.y0.div_euclid(size)..=(seen.y1 - 1).div_euclid(size) {
                for x in seen.x0.div_euclid(size)..=(seen.x1 - 1).div_euclid(size) {
                    spots.push(Spot { level, x, y, sharp });
                }
            }
        }
        let middle = |s: &Spot| {
            let r = area(*s);
            p2((r.x0 + r.x1) as f32 / 2.0, (r.y0 + r.y1) as f32 / 2.0).dist(f.view.center)
        };
        let fresh = |s: &Spot| self.tiles.get(s).is_some_and(|t| t.stale.is_empty());
        let mut todo: Vec<_> = spots.iter().copied().filter(|s| !fresh(s)).collect();
        // Changed tiles first, so that a stroke never waits.
        todo.sort_by(|a, b| {
            let key = |s: &Spot| (!self.tiles.contains_key(s), middle(s));
            key(a).partial_cmp(&key(b)).expect("distances are numbers")
        });
        let start = Instant::now();
        let mut left = todo.as_slice();
        while !left.is_empty() && start.elapsed() < Duration::from_millis(12) {
            let (now, later) = left.split_at(left.len().min(8));
            left = later;
            let ready: Vec<_> = now
                .par_iter()
                .map(|s| {
                    let part = self.tiles.get(s).map_or(view_rect(s.x, s.y), |t| t.stale);
                    let bytes = view(doc, s.level, part);
                    (part, ColorImage::from_rgba_premultiplied([part.w() as usize, part.h() as usize], &bytes))
                })
                .collect();
            for (s, (part, image)) in now.iter().zip(ready) {
                let filter = if s.sharp { TextureFilter::Nearest } else { TextureFilter::Linear };
                let options = TextureOptions { magnification: filter, ..TextureOptions::LINEAR };
                match self.tiles.get_mut(s) {
                    Some(t) => {
                        let whole = view_rect(s.x, s.y);
                        let at = [(part.x0 - whole.x0) as usize, (part.y0 - whole.y0) as usize];
                        t.texture.set_partial(at, image, options);
                        t.stale = IRect::EMPTY;
                    }
                    None => {
                        let texture = painter.ctx().load_texture("view", image, options);
                        self.tiles.insert(*s, ViewTile { texture, stale: IRect::EMPTY, used: 0 });
                    }
                }
            }
        }
        for s in &spots {
            let Some(t) = self.tiles.get_mut(s) else { continue };
            t.used = self.frame;
            let whole = area(*s);
            let part = whole.intersect(doc.rect());
            let mut mesh = Mesh::with_texture(t.texture.id());
            let uv = |v: i32, from: i32| (((v - from) as f32 / (1 << s.level) as f32) + 1.0) / VIEW_FULL as f32;
            for (x, y) in [(part.x0, part.y0), (part.x1, part.y0), (part.x1, part.y1), (part.x0, part.y1)] {
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: f.to_screen(p2(x as f32, y as f32)),
                    uv: pos2(uv(x, whole.x0), uv(y, whole.y0)),
                    color: Color32::WHITE,
                });
            }
            mesh.indices = vec![0, 1, 2, 0, 2, 3];
            painter.add(Shape::mesh(mesh));
        }
        if self.tiles.len() > MAX_TILES {
            let mut ages: Vec<_> = self.tiles.values().map(|t| t.used).collect();
            ages.sort_unstable();
            let limit = ages[ages.len() - MAX_TILES].min(self.frame - 1);
            self.tiles.retain(|_, t| t.used > limit);
        }
        !left.is_empty()
    }

    /// Small pictures of the layers. They wait until the pen is up.
    pub fn update_thumbs(&mut self, ctx: &Context) {
        if self.editor.is_live() || self.thumbs_of == Some(self.editor.revision()) {
            return;
        }
        self.thumbs_of = Some(self.editor.revision());
        let doc = self.editor.doc();
        let layers = doc.flat();
        self.thumbs.retain(|id, _| layers.iter().any(|(_, l)| l.id == *id));
        for (_, l) in layers {
            if self.thumbs.get(&l.id).is_some_and(|t| same_look(&t.layer, l)) {
                continue;
            }
            let plain = Layer { props: Props::default(), mask: None, ..l.clone() };
            let load = |(w, h, px): (u32, u32, Vec<u8>)| {
                let image = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px);
                ctx.load_texture("thumbnail", image, TextureOptions::LINEAR)
            };
            let picture = load(thumbnail(doc, Some(&[plain]), 64));
            let mask = l.mask.as_ref().map(|m| {
                // The mask of a white layer.
                let mut white = sketchcraft_core::tiles::Pixels::default();
                white.update(sketchcraft_core::tiles::keys_in(doc.rect()), |k, t| {
                    let r = sketchcraft_core::tiles::tile_rect(k).intersect(doc.rect());
                    for y in r.y0..r.y1 {
                        for x in r.x0..r.x1 {
                            let v = m.tiles.px(x, y) as u16 * 257;
                            t[sketchcraft_core::tiles::at(x, y)] = [v, v, v, 65535];
                        }
                    }
                });
                let white = Layer { id: 0, props: Props::default(), mask: None, content: Content::Raster(white) };
                load(thumbnail(doc, Some(&[white]), 64))
            });
            self.thumbs.insert(l.id, Thumbs { layer: l.clone(), picture, mask });
        }
    }

    /// The edge of the selection as lines, until the selection changes.
    pub fn outline(&mut self) -> Option<Outline> {
        let mask = self.editor.state().selection.as_ref()?;
        if self.outline.as_ref().is_none_or(|(m, _)| !Arc::ptr_eq(m, mask)) {
            self.outline = Some((mask.clone(), Arc::new(mask.outline())));
        }
        self.outline.as_ref().map(|(_, o)| o.clone())
    }
}

fn same_look(a: &Layer, b: &Layer) -> bool {
    let mask = match (&a.mask, &b.mask) {
        (None, None) => true,
        (Some(a), Some(b)) => a.tiles.changed(&b.tiles).next().is_none(),
        _ => false,
    };
    mask && match (&a.content, &b.content) {
        (Content::Raster(a), Content::Raster(b)) => a.changed(b).next().is_none(),
        (Content::Group(a), Content::Group(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.id == b.id && a.props == b.props && same_look(a, b))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_goes_there_and_back() {
        let rect = Rect::from_min_size(pos2(50.0, 40.0), egui::vec2(800.0, 600.0));
        for mirror in [false, true] {
            let view = View { center: p2(300.0, 200.0), zoom: 1.7, angle: 0.8, mirror };
            let f = Frame { view, rect, dense: 1.5 };
            let p = p2(123.0, 456.0);
            assert!(f.to_doc(f.to_screen(p)).dist(p) < 1e-2);
            assert_eq!(f.to_screen(view.center), rect.center());
            let (from, to) = (pos2(200.0, 300.0), pos2(260.0, 280.0));
            let hold = f.to_doc(from);
            let mut v = view;
            v.turn(f, from, to, 1.3, 0.4);
            assert!(Frame { view: v, ..f }.to_doc(to).dist(hold) < 1e-2);
        }
    }

    #[test]
    fn fit_shows_everything() {
        let doc = Document::new(3000, 1000, 72.0, None);
        let rect = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(700.0, 500.0));
        let f = Frame { view: View::fit(&doc, rect, 2.0), rect, dense: 2.0 };
        assert!(rect.contains(f.to_screen(p2(0.0, 0.0))) && rect.contains(f.to_screen(p2(3000.0, 1000.0))));
    }
}
