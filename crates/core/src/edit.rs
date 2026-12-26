//! Everything that can be done to a drawing, with undo. The user interface and the tests both work through this.

use crate::blend::{Blend, put};
use crate::brush::Brush;
use crate::color::{F4, Rgb, from_px, to_px, unmultiply};
use crate::compose::{layers_only, picture, to_tiles};
use crate::doc::{Content, Document, Layer, LayerId, LayerMask, Props, check_size};
use crate::fill::{Paint, Search, area};
use crate::geom::{IRect, Mat3, P2, p2};
use crate::liquify::{Liquify, Mode};
use crate::mask::{Combine, Mask};
use crate::precision::Symmetry;
use crate::stroke::{Apply, Carry, Dab, Kind, Print, Sample, Smear, Stroke, apply, apply_mask, stamp, touched};
use crate::tiles::{Key, Pixels, TILE, TileMap, at, keys_in, tile_rect};
use crate::warp::{Quality, Texel, transform};
use rayon::prelude::*;
use std::collections::BTreeSet;
use std::sync::Arc;

pub type Done = Result<(), String>;

/// A drawing and what is chosen in it. Copies share their pixels.
#[derive(Clone, Debug)]
pub struct State {
    pub doc: Document,
    pub selection: Option<Arc<Mask>>,
    pub active: LayerId,
    /// All chosen layers, with the active one.
    pub chosen: BTreeSet<LayerId>,
    /// Painting goes to the mask of the active layer.
    pub on_mask: bool,
}

struct Step {
    name: String,
    before: State,
    revision: u64,
    bytes: usize,
    /// Small changes with the same key become one step, such as the way of a slider.
    merge: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tool {
    Paint,
    Erase,
    /// How far it carries paint, from 0 to 1.
    Smudge(f32),
}

enum Live {
    Stroke(Box<LiveStroke>),
    Transform(LiveTransform),
    Liquify(LiveLiquify),
}

struct LiveStroke {
    before: State,
    tool: Tool,
    stroke: Stroke,
    print: Print,
    buffer: Pixels,
    /// All prints in the buffer.
    dabs: Vec<Dab>,
    /// Only for smudging and mixing.
    smear: Option<Smear>,
    carries: Vec<Carry>,
    copies: usize,
}

struct Floating {
    id: LayerId,
    moving: Pixels,
    rest: Pixels,
    mask: Option<TileMap<u8>>,
}

struct LiveTransform {
    before: State,
    parts: Vec<Floating>,
    from: IRect,
    quad: [P2; 4],
    shown: IRect,
}

struct LiveLiquify {
    before: State,
    field: Liquify,
}

/// Copied pixels, at the place where they were.
#[derive(Clone, Debug)]
pub struct Clip {
    pub pixels: Pixels,
    pub bounds: IRect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Above(LayerId),
    Below(LayerId),
    /// At the top of a group.
    Into(LayerId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Right,
    Left,
    Half,
    FlipHorizontal,
    FlipVertical,
}

pub struct Editor {
    state: State,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// How much memory old states may use.
    pub history_bytes: usize,
    pub symmetry: Symmetry,
    revision: u64,
    last_revision: u64,
    saved: u64,
    dirty: IRect,
    live: Option<Live>,
    strokes: u64,
}

const MAX_STEPS: usize = 250;

impl Editor {
    pub fn new(doc: Document) -> Self {
        let active = doc.layers.last().map_or(0, |l| l.id);
        let center = p2(doc.width as f32 / 2.0, doc.height as f32 / 2.0);
        let dirty = doc.rect();
        Self {
            state: State { doc, selection: None, active, chosen: BTreeSet::from([active]), on_mask: false },
            undo: Vec::new(),
            redo: Vec::new(),
            history_bytes: 768 << 20,
            symmetry: Symmetry::new(center),
            revision: 0,
            last_revision: 0,
            saved: 0,
            dirty,
            live: None,
            strokes: 0,
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }
    pub fn doc(&self) -> &Document {
        &self.state.doc
    }
    pub fn active(&self) -> Option<&Layer> {
        self.state.doc.find(self.state.active)
    }

    /// What has to be drawn again since the last call.
    pub fn take_dirty(&mut self) -> IRect {
        std::mem::take(&mut self.dirty)
    }
    fn touch(&mut self, r: IRect) {
        self.dirty = self.dirty.union(r.intersect(self.state.doc.rect()));
    }

    // History

    pub fn is_modified(&self) -> bool {
        self.revision != self.saved
    }
    /// Changes with every step, also with undo.
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn mark_saved(&mut self, revision: u64) {
        self.saved = revision;
    }
    /// For drawings that are not in a file as they are now.
    pub fn mark_unsaved(&mut self) {
        self.saved = u64::MAX;
    }
    pub fn undo_name(&self) -> Option<&str> {
        self.undo.last().map(|s| s.name.as_str())
    }
    pub fn redo_name(&self) -> Option<&str> {
        self.redo.last().map(|s| s.name.as_str())
    }
    pub fn steps(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }

    /// Changes in progress count as the step that is undone.
    pub fn undo(&mut self) -> bool {
        if self.live.is_some() {
            self.cancel();
            return true;
        }
        let Some(step) = self.undo.pop() else { return false };
        let step = self.swap(step);
        self.redo.push(step);
        true
    }
    pub fn redo(&mut self) -> bool {
        if self.live.is_some() {
            return false;
        }
        let Some(step) = self.redo.pop() else { return false };
        let step = self.swap(step);
        self.undo.push(step);
        true
    }
    fn swap(&mut self, step: Step) -> Step {
        let old = std::mem::replace(&mut self.state, step.before);
        self.touch(difference(&old.doc, &self.state.doc));
        let revision = std::mem::replace(&mut self.revision, step.revision);
        Step { before: old, revision, merge: None, ..step }
    }

    /// Keeps `before` as a step, if anything is different now.
    fn commit(&mut self, name: &str, before: State, merge: Option<String>) {
        let bytes = changed_bytes(&before, &self.state);
        self.last_revision += 1;
        let revision = std::mem::replace(&mut self.revision, self.last_revision);
        self.redo.clear();
        if merge.is_some() && self.undo.last().is_some_and(|s| s.merge == merge) {
            return;
        }
        self.undo.push(Step { name: name.into(), before, revision, bytes, merge });
        let mut total: usize = self.undo.iter().map(|s| s.bytes).sum();
        while self.undo.len() > MAX_STEPS || (total > self.history_bytes && self.undo.len() > 1) {
            total -= self.undo.remove(0).bytes;
        }
    }

    /// The next change with the same key starts a new step.
    pub fn seal(&mut self) {
        if let Some(s) = self.undo.last_mut() {
            s.merge = None;
        }
    }

    /// Makes one step out of `change`. If it fails, nothing happens.
    pub fn edit(&mut self, name: &str, change: impl FnOnce(&mut State) -> Done) -> Done {
        self.edit_as(name, None, change)
    }

    fn edit_as(&mut self, name: &str, merge: Option<String>, change: impl FnOnce(&mut State) -> Done) -> Done {
        self.finish();
        let before = self.state.clone();
        if let Err(e) = change(&mut self.state) {
            self.state = before;
            return Err(e);
        }
        let s = &mut self.state;
        if s.doc.find(s.active).is_none() {
            s.active = s.doc.layers.last().map_or(0, |l| l.id);
        }
        let doc = &s.doc;
        s.chosen.retain(|id| doc.find(*id).is_some());
        s.chosen.insert(s.active);
        s.on_mask &= doc.find(s.active).is_some_and(|l| l.mask.is_some());
        self.touch(difference(&before.doc, &self.state.doc));
        self.commit(name, before, merge);
        Ok(())
    }

    // Choosing layers is not a step.

    pub fn choose(&mut self, id: LayerId, add: bool) {
        if self.state.doc.find(id).is_none() {
            return;
        }
        self.finish();
        let s = &mut self.state;
        if add && s.chosen.len() > 1 && s.chosen.contains(&id) {
            s.chosen.remove(&id);
            if s.active == id {
                s.active = *s.chosen.first().expect("one is left");
            }
        } else {
            if !add {
                s.chosen.clear();
            }
            s.chosen.insert(id);
            s.active = id;
        }
        s.on_mask = false;
    }

    pub fn paint_on_mask(&mut self, on: bool) {
        self.finish();
        self.state.on_mask = on && self.active().is_some_and(|l| l.mask.is_some());
    }

    // Changes in progress

    pub fn is_live(&self) -> bool {
        self.live.is_some()
    }

    /// Ends whatever is in progress and keeps it.
    pub fn finish(&mut self) {
        match self.live {
            None => {}
            Some(Live::Stroke(_)) => self.end_stroke(),
            Some(Live::Transform(_)) => self.end_transform(),
            Some(Live::Liquify(_)) => self.end_liquify(),
        }
    }

    /// Ends whatever is in progress and takes it back.
    pub fn cancel(&mut self) {
        let before = match self.live.take() {
            None => return,
            Some(Live::Stroke(l)) => l.before,
            Some(Live::Transform(l)) => l.before,
            Some(Live::Liquify(l)) => l.before,
        };
        self.touch(difference(&self.state.doc, &before.doc));
        self.state = before;
    }

    // Strokes

    pub fn begin_stroke(&mut self, tool: Tool, brush: &Brush, color: Rgb, first: Sample) -> Done {
        self.finish();
        self.state.doc.paintable(self.state.active)?;
        let layer = self.active().expect("it can be painted on");
        let on_mask = self.state.on_mask;
        if tool == Tool::Erase && layer.props.alpha_lock && !on_mask {
            return Err("The transparency of this layer is locked.".into());
        }
        let mut brush = brush.clone().checked();
        // Paint gets lost along the way, not with every print. Closer prints must not change how far it goes.
        let carry = |part: f32| part.powf(brush.spacing / 0.06);
        let smear = match tool {
            Tool::Smudge(strength) => Some(Smear { strength: carry(strength.clamp(0.0, 1.0) * 0.98), load: None }),
            Tool::Paint if brush.mix > 0.0 => {
                let new = 1.0 - brush.mix.powf(brush.spacing * 2.0);
                Some(Smear { strength: carry(0.8 + 0.18 * brush.mix), load: Some((color, new)) })
            }
            _ => None,
        };
        if smear.is_some() {
            if on_mask {
                return Err("Smudging does not work on masks.".into());
            }
            // The end is only known when the paint has already been moved.
            brush.taper_out = 0.0;
        }
        let copies = self.symmetry.copies();
        self.strokes += 1;
        let live = LiveStroke {
            before: self.state.clone(),
            tool,
            print: Print::new(&brush),
            buffer: Pixels::default(),
            dabs: Vec::new(),
            carries: smear.iter().flat_map(|_| copies.iter().map(|_| Carry::new(&brush))).collect(),
            copies: copies.len(),
            smear,
            stroke: Stroke::new(brush, color, self.strokes, copies),
        };
        self.live = Some(Live::Stroke(Box::new(live)));
        self.extend_stroke(&[first]);
        Ok(())
    }

    pub fn extend_stroke(&mut self, samples: &[Sample]) {
        let Some(Live::Stroke(mut l)) = self.live.take() else { return };
        samples.iter().for_each(|s| l.stroke.add(*s));
        self.paint(&mut l);
        self.live = Some(Live::Stroke(l));
    }

    /// Replaces the whole stroke, for lines that follow the pointer.
    pub fn replace_stroke(&mut self, samples: &[Sample]) {
        let Some(Live::Stroke(mut l)) = self.live.take() else { return };
        l.stroke.restart(samples, None);
        self.repaint(&mut l);
        self.live = Some(Live::Stroke(l));
    }

    pub fn end_stroke(&mut self) {
        let Some(Live::Stroke(mut l)) = self.live.take() else { return };
        if l.stroke.finish() {
            self.repaint(&mut l);
        } else {
            self.paint(&mut l);
        }
        let name = match (l.tool, self.state.on_mask) {
            (Tool::Paint, false) => "Brush stroke",
            (Tool::Paint, true) => "Hide with mask",
            (Tool::Erase, false) => "Erase",
            (Tool::Erase, true) => "Show with mask",
            (Tool::Smudge(_), _) => "Smudge",
        };
        if !difference(&l.before.doc, &self.state.doc).is_empty() {
            self.commit(name, l.before, None);
        }
    }

    fn repaint(&mut self, l: &mut LiveStroke) {
        if l.smear.is_some() {
            self.touch(difference(&self.state.doc, &l.before.doc));
            self.state.doc = l.before.doc.clone();
            let brush = l.stroke.brush().clone();
            l.carries.iter_mut().for_each(|c| *c = Carry::new(&brush));
            return self.paint(l);
        }
        // Often only the end is different. The tiles before it stay as they are.
        let new = l.stroke.take();
        let same = l.dabs.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let inside = self.state.doc.rect();
        let mut keys = touched(&l.dabs[same..], inside);
        keys.extend(touched(&new[same..], inside));
        for k in &keys {
            l.buffer.take(*k);
        }
        stamp(&mut l.buffer, &l.print, &new, &keys, inside);
        self.put_down(l, &keys);
        l.dabs = new;
    }

    fn paint(&mut self, l: &mut LiveStroke) {
        let dabs = l.stroke.take();
        if dabs.is_empty() {
            return;
        }
        let inside = self.state.doc.rect();
        let Some(smear) = &l.smear else {
            let keys = touched(&dabs, inside);
            stamp(&mut l.buffer, &l.print, &dabs, &keys, inside);
            self.put_down(l, &keys);
            l.dabs.extend(dabs);
            return;
        };
        let selection = self.state.selection.clone();
        let layer = self.state.doc.find_mut(self.state.active).expect("checked at the start");
        let how = Apply {
            kind: Kind::Paint,
            opacity: l.stroke.brush().opacity,
            blend: Blend::Normal,
            alpha_lock: layer.props.alpha_lock,
            selection: selection.as_deref(),
        };
        let pixels = layer.pixels_mut().expect("checked at the start");
        let mut changed = IRect::EMPTY;
        for (i, d) in dabs.iter().enumerate() {
            changed = changed.union(l.carries[i % l.copies].drag(pixels, &l.print, d, smear, &how, inside));
        }
        self.touch(changed);
    }

    /// Shows the paint of the stroke on the layer.
    fn put_down(&mut self, l: &LiveStroke, keys: &BTreeSet<Key>) {
        let (id, on_mask) = (self.state.active, self.state.on_mask);
        let old = l.before.doc.find(id).expect("checked at the start");
        let brush = l.stroke.brush();
        let how = Apply {
            kind: if l.tool == Tool::Erase { Kind::Erase } else { Kind::Paint },
            opacity: brush.opacity,
            blend: brush.blend,
            alpha_lock: old.props.alpha_lock,
            selection: l.before.selection.as_deref(),
        };
        let layer = self.state.doc.find_mut(id).expect("checked at the start");
        if on_mask {
            let before = &old.mask.as_ref().expect("on_mask needs one").tiles;
            apply_mask(&mut layer.mask.as_mut().expect("the same layer").tiles, before, &l.buffer, keys, &how);
        } else {
            let before = old.pixels().expect("checked at the start");
            apply(layer.pixels_mut().expect("the same layer"), before, &l.buffer, keys, &how);
        }
        let changed = keys.iter().map(|k| tile_rect(*k)).fold(IRect::EMPTY, IRect::union);
        self.touch(changed);
    }

    // Fills

    /// The picture that fills and the magic wand look at.
    fn seen(&self, all: bool) -> Vec<[u8; 4]> {
        let doc = &self.state.doc;
        let flat = doc.flat();
        let marked: Vec<Layer> = flat.iter().filter(|(_, l)| l.props.reference).map(|(_, l)| (*l).clone()).collect();
        let bytes = |row: Vec<F4>| row.into_iter().map(|p| p.map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8));
        let row = |y: i32| {
            let r = IRect::new(0, y, doc.width as i32, y + 1);
            bytes(if !marked.is_empty() {
                layers_only(&marked, r)
            } else if all {
                picture(doc, r)
            } else {
                let own = self.active().map(|l| Layer { props: Props::default(), mask: None, ..l.clone() });
                layers_only(own.as_slice(), r)
            })
        };
        (0..doc.height as i32).into_par_iter().flat_map_iter(row).collect()
    }

    pub fn similar(&self, at: P2, search: Search, all: bool) -> Mask {
        let (w, h) = (self.state.doc.width, self.state.doc.height);
        area(&self.seen(all), w, h, at.x.floor() as i32, at.y.floor() as i32, search)
    }

    pub fn fill(&mut self, at: P2, search: Search, all: bool, paint: Paint) -> Done {
        self.finish();
        self.state.doc.paintable(self.state.active)?;
        if self.state.selection.as_ref().is_some_and(|s| s.part(at.x.floor() as i32, at.y.floor() as i32) <= 0.0) {
            return Err("This place is outside of the selection.".into());
        }
        let mask = self.similar(at, search, all);
        self.paint_area("Fill", &mask, paint, Blend::Normal)
    }

    /// Paints everything that is selected, or the whole canvas.
    pub fn fill_selection(&mut self, name: &str, paint: Paint) -> Done {
        let all = Mask::new(self.state.doc.width, self.state.doc.height, 255);
        self.paint_area(name, &all, paint, Blend::Normal)
    }

    /// Puts paint in an area of the active layer, inside of the selection.
    pub fn paint_area(&mut self, name: &str, mask: &Mask, paint: Paint, blend: Blend) -> Done {
        self.edit(name, |s| {
            s.doc.paintable(s.active)?;
            let (selection, on_mask) = (s.selection.clone(), s.on_mask);
            let layer = s.doc.find_mut(s.active).expect("it can be painted on");
            let keep = layer.props.alpha_lock;
            let part = |x: i32, y: i32| mask.part(x, y) * selection.as_ref().map_or(1.0, |m| m.part(x, y));
            let bounds = mask.bounds();
            if on_mask {
                let m = layer.mask.as_mut().expect("on_mask needs one");
                each(&mut m.tiles, bounds, |x, y, v| {
                    let a = part(x, y) * paint.at(p2(x as f32 + 0.5, y as f32 + 0.5))[3];
                    *v = (*v as f32 * (1.0 - a) + 0.5) as u8;
                });
            } else {
                each(layer.pixels_mut().expect("it can be painted on"), bounds, |x, y, v| {
                    let a = part(x, y);
                    if a > 0.0 {
                        let mut d = from_px(*v);
                        put(blend, keep, &mut d, paint.at(p2(x as f32 + 0.5, y as f32 + 0.5)).map(|c| c * a), x, y);
                        *v = to_px(d);
                    }
                });
            }
            Ok(())
        })
    }

    /// Removes what is selected on the active layer, or everything.
    pub fn clear(&mut self) -> Done {
        self.edit("Clear", |s| {
            s.doc.paintable(s.active)?;
            let selection = s.selection.clone();
            let layer = s.doc.find_mut(s.active).expect("it can be painted on");
            if layer.props.alpha_lock {
                return Err("The transparency of this layer is locked.".into());
            }
            let pixels = layer.pixels_mut().expect("it can be painted on");
            match selection {
                None => *pixels = Pixels::default(),
                Some(m) => {
                    each(pixels, m.bounds(), |x, y, v| *v = to_px(from_px(*v).map(|c| c * (1.0 - m.part(x, y)))))
                }
            }
            Ok(())
        })
    }

    /// The color of the picture around a point. None where nothing is painted.
    pub fn color_at(&self, p: P2, radius: i32, all: bool) -> Option<Rgb> {
        let (x, y) = (p.x.floor() as i32, p.y.floor() as i32);
        let r = IRect::new(x - radius, y - radius, x + radius + 1, y + radius + 1).intersect(self.state.doc.rect());
        if !self.state.doc.rect().contains(x, y) {
            return None;
        }
        let px = if all {
            picture(&self.state.doc, r)
        } else {
            layers_only(self.active().map(std::slice::from_ref).unwrap_or_default(), r)
        };
        let sum = px.iter().fold([0.0; 4], |a: F4, b| std::array::from_fn(|i| a[i] + b[i]));
        (sum[3] > 0.0).then(|| unmultiply(sum))
    }

    // Selections

    pub fn select(&mut self, name: &str, mut mask: Mask, how: Combine) -> Done {
        self.edit(name, |s| {
            if let Some(old) = &s.selection {
                let mut new = (**old).clone();
                new.combine(&mask, how);
                mask = new;
            } else if matches!(how, Combine::Subtract | Combine::Intersect) {
                return Err("There is no selection to change.".into());
            }
            s.selection = (!mask.is_empty()).then(|| Arc::new(mask));
            Ok(())
        })
    }
    pub fn select_all(&mut self) -> Done {
        let all = Mask::new(self.state.doc.width, self.state.doc.height, 255);
        self.select("Select all", all, Combine::Replace)
    }
    pub fn deselect(&mut self) -> Done {
        if self.state.selection.is_none() {
            return Ok(());
        }
        self.edit("Deselect", |s| {
            s.selection = None;
            Ok(())
        })
    }
    /// Changes the selection that is there.
    pub fn change_selection(&mut self, name: &str, change: impl FnOnce(&mut Mask)) -> Done {
        self.edit(name, |s| {
            let mut m = (**s.selection.as_ref().ok_or("Select something first.")?).clone();
            change(&mut m);
            s.selection = (!m.is_empty()).then(|| Arc::new(m));
            Ok(())
        })
    }
    /// Selects what is painted on the active layer.
    pub fn select_layer(&mut self) -> Done {
        let mut mask = Mask::new(self.state.doc.width, self.state.doc.height, 0);
        let layer = self.active().ok_or("Select a layer first.")?;
        let own = to_tiles(&[Layer { props: Props::default(), ..layer.clone() }], self.state.doc.rect());
        let w = mask.w as usize;
        mask.data.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
            row.iter_mut().enumerate().for_each(|(x, v)| *v = (own.px(x as i32, y as i32)[3] >> 8) as u8);
        });
        if mask.is_empty() {
            return Err("There is nothing on this layer.".into());
        }
        self.select("Select layer content", mask, Combine::Replace)
    }

    // Clipboard

    /// What is selected on the active layer, or on all layers together.
    pub fn copy(&self, all: bool) -> Result<Clip, String> {
        let doc = &self.state.doc;
        let layers =
            if all { doc.layers.as_slice() } else { self.active().map(std::slice::from_ref).unwrap_or_default() };
        let mut pixels = to_tiles(layers, doc.rect());
        if let Some(m) = &self.state.selection {
            each(&mut pixels, doc.rect(), |x, y, v| *v = to_px(from_px(*v).map(|c| c * m.part(x, y))));
        }
        let bounds = pixels.bounds();
        if bounds.is_empty() { Err("There is nothing to copy here.".into()) } else { Ok(Clip { pixels, bounds }) }
    }

    pub fn cut(&mut self) -> Result<Clip, String> {
        let clip = self.copy(false)?;
        self.clear()?;
        if let Some(s) = self.undo.last_mut() {
            s.name = "Cut".into();
        }
        Ok(clip)
    }

    /// Adds a layer with the copy. `center` moves it there.
    pub fn paste(&mut self, name: &str, clip: &Clip, center: Option<P2>) -> Done {
        self.edit(name, |s| {
            let b = clip.bounds;
            let middle = p2((b.x0 + b.x1) as f32 / 2.0, (b.y0 + b.y1) as f32 / 2.0);
            // Whole pixels, so that nothing gets blurry.
            let by = center.map_or(P2::default(), |c| p2((c.x - middle.x).round(), (c.y - middle.y).round()));
            let pixels = transform(&clip.pixels, &Mat3::translate(by), s.doc.rect(), Quality::Best);
            if pixels.is_empty() {
                return Err("The copy is outside of the canvas.".into());
            }
            let name = s.doc.free_name("Pasted");
            let layer = s.doc.layer(&name, Content::Raster(pixels));
            insert_above(s, layer);
            s.selection = None;
            Ok(())
        })
    }

    // Layers

    pub fn add_layer(&mut self) -> Done {
        self.edit("New layer", |s| {
            let name = s.doc.free_name("Layer");
            let layer = s.doc.raster(&name);
            insert_above(s, layer);
            Ok(())
        })
    }

    pub fn delete_layers(&mut self) -> Done {
        self.edit("Delete layer", |s| {
            for id in s.chosen.clone() {
                let Some((list, i)) = s.doc.place_mut(id) else { continue };
                if list[i].props.locked {
                    return Err("This layer is locked.".into());
                }
                list.remove(i);
                s.active = list.get(i.saturating_sub(1)).map_or(0, |l| l.id);
            }
            if s.doc.layers.is_empty() {
                let layer = s.doc.raster("Layer 1");
                s.doc.layers.push(layer);
            }
            s.chosen.clear();
            Ok(())
        })
    }

    pub fn duplicate_layers(&mut self) -> Done {
        self.edit("Duplicate layer", |s| {
            let mut new = BTreeSet::new();
            for id in tops(&s.doc, &s.chosen) {
                let mut copy = s.doc.find(id).expect("it was just listed").clone();
                copy.each_mut(&mut |l| l.id = s.doc.fresh_id());
                copy.props.name = format!("{} copy", copy.props.name);
                new.insert(copy.id);
                s.active = copy.id;
                let (list, i) = s.doc.place_mut(id).expect("it was just listed");
                list.insert(i + 1, copy);
            }
            s.chosen = new;
            Ok(())
        })
    }

    /// Changes the settings of one layer. Changes with the same `merge` become one step until [`Editor::seal`].
    pub fn set_props(&mut self, id: LayerId, name: &str, merge: bool, change: impl FnOnce(&mut Props)) -> Done {
        self.edit_as(name, merge.then(|| format!("{name} {id}")), |s| {
            let layer = s.doc.find_mut(id).ok_or("This layer is gone.")?;
            change(&mut layer.props);
            if !layer.is_group() && layer.props.blend == Blend::PassThrough {
                layer.props.blend = Blend::Normal;
            }
            Ok(())
        })
    }

    pub fn move_layer(&mut self, id: LayerId, to: Place) -> Done {
        self.edit("Move layer", |s| {
            let (Place::Above(target) | Place::Below(target) | Place::Into(target)) = to;
            let layer = s.doc.find(id).ok_or("This layer is gone.")?;
            let mut inside = false;
            layer.clone().each_mut(&mut |l| inside |= l.id == target);
            if inside {
                return Err("A layer cannot be moved into itself.".into());
            }
            let (list, i) = s.doc.place_mut(id).expect("it was found");
            let layer = list.remove(i);
            if let Place::Into(_) = to {
                match &mut s.doc.find_mut(target).ok_or("This group is gone.")?.content {
                    Content::Group(c) => c.push(layer),
                    Content::Raster(_) => return Err("Layers can only be moved into groups.".into()),
                }
            } else {
                let (list, i) = s.doc.place_mut(target).ok_or("This layer is gone.")?;
                list.insert(if matches!(to, Place::Above(_)) { i + 1 } else { i }, layer);
            }
            Ok(())
        })
    }

    /// One place up or down among its neighbours.
    pub fn shift_layer(&mut self, up: bool) -> Done {
        let id = self.state.active;
        let (list, i) = self.state.doc.place_mut(id).ok_or("Select a layer first.")?;
        let other = if up { list.get(i + 1) } else { i.checked_sub(1).and_then(|i| list.get(i)) };
        let other = other.ok_or(if up { "This layer is at the top." } else { "This layer is at the bottom." })?.id;
        self.move_layer(id, if up { Place::Above(other) } else { Place::Below(other) })
    }

    pub fn group_layers(&mut self) -> Done {
        self.edit("Group layers", |s| {
            let ids = tops(&s.doc, &s.chosen);
            let last = *ids.last().ok_or("Select a layer first.")?;
            let mut inside = Vec::new();
            let (_, spot) = s.doc.place_mut(last).ok_or("Select a layer first.")?;
            let mut spot = spot + 1;
            let mut anchor = None;
            for id in &ids {
                let (list, i) = s.doc.place_mut(*id).expect("it was just listed");
                if *id != last && list.iter().any(|l| l.id == last) {
                    spot -= 1;
                }
                if *id == last {
                    // Something that stays in the same list, to find it again.
                    anchor = list.iter().map(|l| l.id).find(|l| !ids.contains(l));
                    spot -= 1;
                }
                inside.push(list.remove(i));
            }
            let parent = anchor.is_none().then(|| parent_of(&s.doc, &inside, last)).flatten();
            let name = s.doc.free_name("Group");
            let group = s.doc.layer(&name, Content::Group(inside));
            (s.active, s.chosen) = (group.id, BTreeSet::from([group.id]));
            let list = match (anchor, parent) {
                (Some(a), _) => s.doc.place_mut(a).expect("it stayed").0,
                (None, Some(p)) => match &mut s.doc.find_mut(p).expect("it was just found").content {
                    Content::Group(c) => c,
                    Content::Raster(_) => unreachable!("only groups hold layers"),
                },
                (None, None) => &mut s.doc.layers,
            };
            list.insert(spot.min(list.len()), group);
            Ok(())
        })
    }

    pub fn ungroup(&mut self) -> Done {
        self.edit("Ungroup", |s| {
            let (list, i) = s.doc.place_mut(s.active).ok_or("Select a group first.")?;
            if !list[i].is_group() {
                return Err("Select a group first.".into());
            }
            let Content::Group(inside) = list.remove(i).content else { unreachable!("checked above") };
            s.active = inside.last().map_or(0, |l| l.id);
            s.chosen = inside.iter().map(|l| l.id).collect();
            list.splice(i..i, inside);
            if s.doc.layers.is_empty() {
                let layer = s.doc.raster("Layer 1");
                s.doc.layers.push(layer);
            }
            Ok(())
        })
    }

    /// Makes one layer out of the chosen ones, or out of the active one and the one below it.
    pub fn merge(&mut self) -> Done {
        self.edit("Merge layers", |s| {
            let mut ids = tops(&s.doc, &s.chosen);
            let rect = s.doc.rect();
            if ids.len() < 2 && !s.doc.find(s.active).is_some_and(Layer::is_group) {
                let (list, i) = s.doc.place_mut(s.active).ok_or("Select a layer first.")?;
                let below = i.checked_sub(1).ok_or("There is no layer below this one.")?;
                ids = vec![list[below].id, s.active];
            }
            let all: Vec<Layer> = ids.iter().map(|id| s.doc.find(*id).expect("it was just listed").clone()).collect();
            if all.iter().any(|l| l.props.locked) {
                return Err("One of these layers is locked.".into());
            }
            // The lowest layer keeps its way of blending with what is below. Its opacity goes into the pixels.
            let base = &all[0];
            let blend = if base.props.blend == Blend::PassThrough { Blend::Normal } else { base.props.blend };
            let props = Props { opacity: 1.0, blend, visible: true, reference: false, ..base.props.clone() };
            let mut flat = all.clone();
            flat[0].props.blend = if base.is_group() { base.props.blend } else { Blend::Normal };
            flat[0].props.clip = false;
            let pixels = to_tiles(&flat, rect);
            let keep = *ids.last().expect("there is at least one");
            for id in ids.iter().filter(|id| **id != keep) {
                let (list, i) = s.doc.place_mut(*id).expect("it was just listed");
                list.remove(i);
            }
            let layer = s.doc.find_mut(keep).expect("it was just listed");
            *layer = Layer { id: keep, props, mask: None, content: Content::Raster(pixels) };
            (s.active, s.chosen) = (keep, BTreeSet::from([keep]));
            Ok(())
        })
    }

    pub fn flatten(&mut self) -> Done {
        self.edit("Flatten", |s| {
            let pixels = to_tiles(&s.doc.layers, s.doc.rect());
            let mut layer = s.doc.raster("Artwork");
            layer.content = Content::Raster(pixels);
            s.active = layer.id;
            s.doc.layers = vec![layer];
            Ok(())
        })
    }

    pub fn set_paper(&mut self, paper: Option<Rgb>) -> Done {
        self.edit_as("Paper color", Some("paper".into()), |s| {
            s.doc.paper = paper;
            Ok(())
        })
    }

    /// Hides everything outside of the selection, or nothing if there is none.
    pub fn add_mask(&mut self) -> Done {
        self.edit("Add mask", |s| {
            let rect = s.doc.rect();
            let selection = s.selection.take();
            let layer = s.doc.find_mut(s.active).ok_or("Select a layer first.")?;
            if layer.mask.is_some() {
                return Err("This layer already has a mask.".into());
            }
            let mut tiles = TileMap::new(255);
            if let Some(m) = selection {
                each(&mut tiles, rect, |x, y, v| *v = (m.part(x, y) * 255.0 + 0.5) as u8);
            }
            layer.mask = Some(LayerMask { tiles, enabled: true });
            s.on_mask = true;
            Ok(())
        })
    }

    fn with_mask(
        &mut self,
        name: &str,
        change: impl FnOnce(IRect, &mut Option<LayerMask>, &mut Content) -> Done,
    ) -> Done {
        self.edit(name, |s| {
            let rect = s.doc.rect();
            let layer = s.doc.find_mut(s.active).ok_or("Select a layer first.")?;
            if layer.mask.is_none() {
                return Err("This layer has no mask.".into());
            }
            change(rect, &mut layer.mask, &mut layer.content)
        })
    }
    pub fn delete_mask(&mut self) -> Done {
        self.with_mask("Delete mask", |_, m, _| {
            *m = None;
            Ok(())
        })
    }
    pub fn toggle_mask(&mut self) -> Done {
        self.with_mask("Turn mask on or off", |_, m, _| {
            m.iter_mut().for_each(|m| m.enabled = !m.enabled);
            Ok(())
        })
    }
    pub fn invert_mask(&mut self) -> Done {
        self.with_mask("Invert mask", |rect, m, _| {
            m.iter_mut().for_each(|m| each(&mut m.tiles, rect, |_, _, v| *v = 255 - *v));
            Ok(())
        })
    }
    /// Removes the hidden pixels for good.
    pub fn apply_mask(&mut self) -> Done {
        self.with_mask("Apply mask", |rect, m, content| {
            let Content::Raster(p) = content else {
                return Err("The mask of a group cannot be applied. Merge the group instead.".into());
            };
            let m = m.take().expect("checked before");
            each(p, rect, |x, y, v| *v = to_px(from_px(*v).map(|c| c * m.tiles.px(x, y) as f32 / 255.0)));
            Ok(())
        })
    }

    // Transformation

    /// Lifts the chosen layers, or what is selected on the active one. Returns the box around it.
    pub fn begin_transform(&mut self) -> Result<IRect, String> {
        self.finish();
        let s = &self.state;
        let rect = s.doc.rect();
        let mut parts = Vec::new();
        if let Some(m) = &s.selection {
            s.doc.paintable(s.active)?;
            let all = self.active().and_then(Layer::pixels).expect("it can be painted on");
            let (mut moving, mut rest) = (all.clone(), all.clone());
            each(&mut moving, rect, |x, y, v| *v = to_px(from_px(*v).map(|c| c * m.part(x, y))));
            each(&mut rest, m.bounds(), |x, y, v| *v = to_px(from_px(*v).map(|c| c * (1.0 - m.part(x, y)))));
            parts.push(Floating { id: s.active, moving, rest, mask: None });
        } else {
            let mut problem = None;
            for id in tops(&s.doc, &s.chosen) {
                s.doc.find(id).expect("it was just listed").clone().each_mut(&mut |l| {
                    if let Some(p) = l.pixels() {
                        problem = problem.or(s.doc.paintable(l.id).err());
                        let mask = l.mask.as_ref().map(|m| m.tiles.clone());
                        parts.push(Floating { id: l.id, moving: p.clone(), rest: Pixels::default(), mask });
                    }
                });
            }
            if let Some(p) = problem {
                return Err(p.into());
            }
        }
        let from = parts.iter().map(|p| p.moving.bounds()).fold(IRect::EMPTY, IRect::union);
        if from.is_empty() {
            return Err("There is nothing to move here.".into());
        }
        let before = self.state.clone();
        self.live = Some(Live::Transform(LiveTransform { before, parts, from, quad: from.corners(), shown: from }));
        Ok(from)
    }

    /// Puts the lifted pixels between these corners. False if that is not possible, then nothing changes.
    pub fn set_transform(&mut self, quad: [P2; 4], quality: Quality) -> bool {
        let Some(Live::Transform(mut l)) = self.live.take() else { return false };
        let m = Mat3::rect_to_quad(l.from, quad).filter(|_| quad.iter().all(|p| p.is_finite()));
        if let Some(m) = &m {
            let rect = self.state.doc.rect();
            for p in &l.parts {
                let moved = transform(&p.moving, m, rect, quality);
                let mask = p.mask.as_ref().map(|t| transform(t, m, rect, quality));
                let layer = self.state.doc.find_mut(p.id).expect("it was there at the start");
                layer.content = Content::Raster(if p.rest.is_empty() { moved } else { over(&p.rest, &moved) });
                if let (Some(own), Some(new)) = (&mut layer.mask, mask) {
                    own.tiles = new;
                }
            }
            let now = IRect::around(quad).grow(2);
            self.touch(l.shown.union(now).union(l.from));
            (l.quad, l.shown) = (quad, now);
        }
        self.live = Some(Live::Transform(l));
        m.is_some()
    }

    pub fn end_transform(&mut self) {
        let Some(Live::Transform(l)) = &self.live else { return };
        let (from, quad) = (l.from, l.quad);
        if quad == from.corners() {
            return self.cancel();
        }
        self.set_transform(quad, Quality::Best);
        let Some(Live::Transform(l)) = self.live.take() else { return };
        if let (Some(s), Some(m)) = (&l.before.selection, Mat3::rect_to_quad(from, quad)) {
            let mut tiles = TileMap::new(0u8);
            each(&mut tiles, s.rect(), |x, y, v| *v = s.data[(y * s.w + x) as usize]);
            let moved = transform(&tiles, &m, s.rect(), Quality::Best);
            let mut mask = Mask::new(s.w as u32, s.h as u32, 0);
            mask.data.iter_mut().enumerate().for_each(|(i, v)| *v = moved.px(i as i32 % s.w, i as i32 / s.w));
            self.state.selection = (!mask.is_empty()).then(|| Arc::new(mask));
        }
        self.commit("Transform", l.before, None);
    }

    // Liquify

    pub fn begin_liquify(&mut self) -> Done {
        self.finish();
        self.state.doc.paintable(self.state.active)?;
        let p = self.active().and_then(Layer::pixels).expect("it can be painted on");
        if p.is_empty() {
            return Err("There is nothing on this layer.".into());
        }
        let field = Liquify::new(p.clone(), self.state.doc.rect(), self.state.selection.clone());
        self.live = Some(Live::Liquify(LiveLiquify { before: self.state.clone(), field }));
        Ok(())
    }

    pub fn liquify(&mut self, mode: Mode, at: P2, moved: P2, radius: f32, strength: f32) {
        let Some(Live::Liquify(mut l)) = self.live.take() else { return };
        let part = l.field.touch(mode, at, moved, radius, strength);
        let layer = self.state.doc.find_mut(self.state.active).expect("checked at the start");
        l.field.draw(layer.pixels_mut().expect("checked at the start"), part);
        self.touch(part);
        self.live = Some(Live::Liquify(l));
    }

    pub fn end_liquify(&mut self) {
        let Some(Live::Liquify(l)) = self.live.take() else { return };
        if l.field.touched {
            self.commit("Liquify", l.before, None);
        }
    }

    // The canvas

    /// Changes the size of the canvas, not of the picture. `anchor` is 0 to 2 for left to right and top to bottom.
    pub fn resize_canvas(&mut self, w: u32, h: u32, anchor: (u8, u8)) -> Done {
        check_size(w, h)?;
        self.edit("Canvas size", |s| {
            let shift = |new: u32, old: u32, a: u8| ((new as i64 - old as i64) * a as i64 / 2) as f32;
            let by = p2(shift(w, s.doc.width, anchor.0), shift(h, s.doc.height, anchor.1));
            s.doc = moved(&s.doc, &Mat3::translate(by), w, h);
            s.selection = None;
            Ok(())
        })?;
        self.center_symmetry();
        Ok(())
    }

    /// Makes the whole picture larger or smaller.
    pub fn resize_image(&mut self, w: u32, h: u32, ppi: f32) -> Done {
        check_size(w, h)?;
        self.edit("Image size", |s| {
            if (w, h) != (s.doc.width, s.doc.height) {
                s.doc = resized(&s.doc, w, h);
                s.selection = None;
            }
            s.doc.ppi = ppi;
            Ok(())
        })?;
        self.center_symmetry();
        Ok(())
    }

    pub fn turn(&mut self, how: Turn) -> Done {
        self.edit("Turn canvas", |s| {
            let (w, h) = (s.doc.width as f32, s.doc.height as f32);
            // Exact numbers, so that pixels stay pixels.
            let m = match how {
                Turn::Right => Mat3([0., -1., h as f64, 1., 0., 0., 0., 0., 1.]),
                Turn::Left => Mat3([0., 1., 0., -1., 0., w as f64, 0., 0., 1.]),
                Turn::Half => Mat3([-1., 0., w as f64, 0., -1., h as f64, 0., 0., 1.]),
                Turn::FlipHorizontal => Mat3([-1., 0., w as f64, 0., 1., 0., 0., 0., 1.]),
                Turn::FlipVertical => Mat3([1., 0., 0., 0., -1., h as f64, 0., 0., 1.]),
            };
            let swap = matches!(how, Turn::Right | Turn::Left);
            let (w, h) = if swap { (s.doc.height, s.doc.width) } else { (s.doc.width, s.doc.height) };
            s.doc = moved(&s.doc, &m, w, h);
            s.selection = None;
            Ok(())
        })?;
        self.center_symmetry();
        Ok(())
    }

    fn center_symmetry(&mut self) {
        self.symmetry.center = p2(self.state.doc.width as f32 / 2.0, self.state.doc.height as f32 / 2.0);
    }
}

/// Changes every pixel in `area` that has a tile or could get one.
fn each<P: Texel>(map: &mut TileMap<P>, area: IRect, f: impl Fn(i32, i32, &mut P) + Sync) {
    map.update(keys_in(area), |k, tile| {
        let r = tile_rect(k).intersect(area);
        for y in r.y0..r.y1 {
            let row = &mut tile[at(r.x0, y)..][..r.w() as usize];
            row.iter_mut().enumerate().for_each(|(i, p)| f(r.x0 + i as i32, y, p));
        }
    });
}

fn over(below: &Pixels, above: &Pixels) -> Pixels {
    let mut out = below.clone();
    out.update(above.iter().map(|(k, _)| k), |k, tile| {
        let top = above.get(k).expect("only its own tiles");
        for (d, s) in tile.iter_mut().zip(top.iter()).filter(|(_, s)| s[3] > 0) {
            let mut c = from_px(*d);
            put(Blend::Normal, false, &mut c, from_px(*s), 0, 0);
            *d = to_px(c);
        }
    });
    out
}

/// Above the active layer. With an open group chosen, at the top of it.
fn insert_above(s: &mut State, layer: Layer) {
    (s.chosen, s.on_mask) = (BTreeSet::from([layer.id]), false);
    let active = std::mem::replace(&mut s.active, layer.id);
    match s.doc.place_mut(active) {
        Some((list, i)) => match &mut list[i].content {
            Content::Group(c) => c.push(layer),
            Content::Raster(_) => list.insert(i + 1, layer),
        },
        None => s.doc.layers.push(layer),
    }
}

/// The chosen layers from the bottom to the top, without those that are in a chosen group.
fn tops(doc: &Document, chosen: &BTreeSet<LayerId>) -> Vec<LayerId> {
    fn walk(layers: &[Layer], chosen: &BTreeSet<LayerId>, out: &mut Vec<LayerId>) {
        for l in layers {
            if chosen.contains(&l.id) { out.push(l.id) } else { walk(l.children(), chosen, out) }
        }
    }
    let mut out = Vec::new();
    walk(&doc.layers, chosen, &mut out);
    out
}

/// The group that lost its last layer when `last` was taken out. Only an empty group can be it.
fn parent_of(doc: &Document, taken: &[Layer], last: LayerId) -> Option<LayerId> {
    debug_assert!(taken.iter().any(|l| l.id == last));
    doc.flat().iter().find(|(_, l)| l.is_group() && l.children().is_empty()).map(|(_, l)| l.id)
}

fn moved(doc: &Document, m: &Mat3, w: u32, h: u32) -> Document {
    let mut out = Document { width: w, height: h, ..doc.clone() };
    let rect = out.rect();
    for l in &mut out.layers {
        l.each_mut(&mut |l| {
            if let Content::Raster(p) = &mut l.content {
                *p = transform(p, m, rect, Quality::Best);
            }
            if let Some(mask) = &mut l.mask {
                mask.tiles = transform(&mask.tiles, m, rect, Quality::Best);
            }
        });
    }
    out.trim();
    out
}

pub fn resized(doc: &Document, w: u32, h: u32) -> Document {
    moved(doc, &Mat3::scale(w as f64 / doc.width as f64, h as f64 / doc.height as f64), w, h)
}

/// The area where two versions of a drawing look different.
fn difference(a: &Document, b: &Document) -> IRect {
    let all = a.rect().union(b.rect());
    let (fa, fb) = (a.flat(), b.flat());
    if (a.width, a.height, a.paper) != (b.width, b.height, b.paper) || fa.len() != fb.len() {
        return all;
    }
    let mut out = IRect::EMPTY;
    let size = TILE;
    for ((da, a), (db, b)) in fa.into_iter().zip(fb) {
        let named = |p: &Props| Props { name: String::new(), ..p.clone() };
        let mask = |l: &Layer| l.mask.as_ref().map(|m| m.enabled);
        if (da, a.id, mask(a)) != (db, b.id, mask(b))
            || named(&a.props) != named(&b.props)
            || a.is_group() != b.is_group()
        {
            return all;
        }
        let mut add = |(x, y): Key| out = out.union(IRect::new(x * size, y * size, (x + 1) * size, (y + 1) * size));
        if let (Some(a), Some(b)) = (a.pixels(), b.pixels()) {
            a.changed(b).for_each(&mut add);
        }
        if let (Some(a), Some(b)) = (&a.mask, &b.mask) {
            a.tiles.changed(&b.tiles).for_each(&mut add);
        }
    }
    out.intersect(all)
}

/// Memory that `old` uses and `new` does not share.
fn changed_bytes(old: &State, new: &State) -> usize {
    let mut bytes = 0;
    for (_, l) in old.doc.flat() {
        let now = new.doc.find(l.id);
        if let Some(p) = l.pixels() {
            let same = now.and_then(Layer::pixels);
            let tiles = same.map_or(p.len(), |n| p.changed(n).filter(|k| p.get(*k).is_some()).count());
            bytes += tiles * crate::tiles::AREA * 8;
        }
        if let Some(m) = &l.mask {
            let same = now.and_then(|l| l.mask.as_ref());
            let tiles =
                same.map_or(m.tiles.len(), |n| m.tiles.changed(&n.tiles).filter(|k| m.tiles.get(*k).is_some()).count());
            bytes += tiles * crate::tiles::AREA;
        }
    }
    let shared = match (&old.selection, &new.selection) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        _ => false,
    };
    bytes + if shared { 0 } else { old.selection.as_ref().map_or(0, |m| m.data.len()) }
}
