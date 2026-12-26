//! What a drawing consists of.

use crate::blend::Blend;
use crate::color::Rgb;
use crate::geom::IRect;
use crate::tiles::{Pixels, TileMap, keys_in};
use serde::{Deserialize, Serialize};

/// Longest side of a canvas, in pixels.
pub const MAX_SIDE: u32 = 10_000;
/// Largest canvas, in pixels. Selections and fills need a few bytes for each of them.
pub const MAX_AREA: u64 = 64_000_000;

pub type LayerId = u64;

#[derive(Clone, Debug)]
pub struct Document {
    pub width: u32,
    pub height: u32,
    pub ppi: f32,
    /// The color of the paper. None is a transparent canvas.
    pub paper: Option<Rgb>,
    /// From the bottom to the top.
    pub layers: Vec<Layer>,
    pub next_id: LayerId,
}

#[derive(Clone, Debug)]
pub struct Layer {
    pub id: LayerId,
    pub props: Props,
    pub mask: Option<LayerMask>,
    pub content: Content,
}

/// The settings of a layer, as they are saved.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Props {
    pub name: String,
    pub visible: bool,
    pub opacity: f32,
    pub blend: Blend,
    pub locked: bool,
    /// Painting changes colors, but not what is transparent.
    pub alpha_lock: bool,
    /// Shows only where the layer below it has something.
    pub clip: bool,
    /// Fills and the magic wand look at reference layers instead of the active one.
    pub reference: bool,
}

impl Default for Props {
    fn default() -> Self {
        Self {
            name: String::new(),
            visible: true,
            opacity: 1.0,
            blend: Blend::Normal,
            locked: false,
            alpha_lock: false,
            clip: false,
            reference: false,
        }
    }
}

/// 255 shows the layer, 0 hides it.
#[derive(Clone, Debug)]
pub struct LayerMask {
    pub tiles: TileMap<u8>,
    pub enabled: bool,
}

#[derive(Clone, Debug)]
pub enum Content {
    Raster(Pixels),
    /// From the bottom to the top.
    Group(Vec<Layer>),
}

impl Layer {
    pub fn pixels(&self) -> Option<&Pixels> {
        match &self.content {
            Content::Raster(p) => Some(p),
            Content::Group(_) => None,
        }
    }
    pub fn pixels_mut(&mut self) -> Option<&mut Pixels> {
        match &mut self.content {
            Content::Raster(p) => Some(p),
            Content::Group(_) => None,
        }
    }
    pub fn children(&self) -> &[Layer] {
        match &self.content {
            Content::Raster(_) => &[],
            Content::Group(c) => c,
        }
    }
    pub fn is_group(&self) -> bool {
        matches!(self.content, Content::Group(_))
    }
    /// Calls `f` for this layer and everything in it.
    pub fn each_mut(&mut self, f: &mut impl FnMut(&mut Layer)) {
        f(self);
        if let Content::Group(c) = &mut self.content {
            c.iter_mut().for_each(|l| l.each_mut(f));
        }
    }
}

/// A valid size for a canvas, or why it is not.
pub fn check_size(width: u32, height: u32) -> Result<(), String> {
    if width == 0 || height == 0 {
        Err("A canvas needs at least 1 pixel in each direction.".into())
    } else if width > MAX_SIDE || height > MAX_SIDE {
        Err(format!("A side can have {MAX_SIDE} pixels at most."))
    } else if width as u64 * height as u64 > MAX_AREA {
        Err(format!("A canvas can have {} million pixels at most.", MAX_AREA / 1_000_000))
    } else {
        Ok(())
    }
}

impl Document {
    /// A canvas with one empty layer.
    pub fn new(width: u32, height: u32, ppi: f32, paper: Option<Rgb>) -> Self {
        let mut doc = Self { width, height, ppi, paper, layers: Vec::new(), next_id: 1 };
        let layer = doc.raster("Layer 1");
        doc.layers.push(layer);
        doc
    }

    pub fn rect(&self) -> IRect {
        IRect::new(0, 0, self.width as i32, self.height as i32)
    }

    pub fn fresh_id(&mut self) -> LayerId {
        self.next_id += 1;
        self.next_id - 1
    }

    /// A new layer that is not in the document yet.
    pub fn raster(&mut self, name: &str) -> Layer {
        self.layer(name, Content::Raster(Pixels::default()))
    }

    pub fn layer(&mut self, name: &str, content: Content) -> Layer {
        let blend = if matches!(content, Content::Group(_)) { Blend::PassThrough } else { Blend::Normal };
        let props = Props { name: name.into(), blend, ..Props::default() };
        Layer { id: self.fresh_id(), props, mask: None, content }
    }

    pub fn find(&self, id: LayerId) -> Option<&Layer> {
        fn find(layers: &[Layer], id: LayerId) -> Option<&Layer> {
            layers.iter().find_map(|l| if l.id == id { Some(l) } else { find(l.children(), id) })
        }
        find(&self.layers, id)
    }

    pub fn find_mut(&mut self, id: LayerId) -> Option<&mut Layer> {
        let (siblings, i) = self.place_mut(id)?;
        siblings.get_mut(i)
    }

    /// The list that holds a layer, and where it is in there.
    pub fn place_mut(&mut self, id: LayerId) -> Option<(&mut Vec<Layer>, usize)> {
        fn place(layers: &mut Vec<Layer>, id: LayerId) -> Option<(&mut Vec<Layer>, usize)> {
            if let Some(i) = layers.iter().position(|l| l.id == id) {
                return Some((layers, i));
            }
            layers.iter_mut().find_map(|l| match &mut l.content {
                Content::Group(c) => place(c, id),
                Content::Raster(_) => None,
            })
        }
        place(&mut self.layers, id)
    }

    /// Every layer from the bottom to the top, with how deep it is in groups. A group comes after its content.
    pub fn flat(&self) -> Vec<(usize, &Layer)> {
        fn walk<'a>(layers: &'a [Layer], depth: usize, out: &mut Vec<(usize, &'a Layer)>) {
            for l in layers {
                walk(l.children(), depth + 1, out);
                out.push((depth, l));
            }
        }
        let mut out = Vec::new();
        walk(&self.layers, 0, &mut out);
        out
    }

    /// Whether a layer and all groups around it are visible and not locked.
    pub fn paintable(&self, id: LayerId) -> Result<(), &'static str> {
        fn path<'a>(layers: &'a [Layer], id: LayerId, out: &mut Vec<&'a Layer>) -> bool {
            layers.iter().any(|l| {
                let hit = l.id == id || path(l.children(), id, out);
                if hit {
                    out.push(l);
                }
                hit
            })
        }
        let mut around = Vec::new();
        path(&self.layers, id, &mut around);
        match around.first() {
            None => Err("Select a layer first."),
            Some(l) if l.is_group() => Err("A group cannot be painted on. Select a layer in it."),
            _ if around.iter().any(|l| l.props.locked) => Err("This layer is locked."),
            _ if around.iter().any(|l| !l.props.visible) => Err("This layer is hidden."),
            _ => Ok(()),
        }
    }

    /// A name such as "Layer 3" that no layer has.
    pub fn free_name(&self, kind: &str) -> String {
        let flat = self.flat();
        (1..).map(|n| format!("{kind} {n}")).find(|n| flat.iter().all(|(_, l)| l.props.name != *n)).unwrap()
    }

    /// Removes tiles that are completely outside of the canvas.
    pub fn trim(&mut self) {
        let inside: std::collections::BTreeSet<_> = keys_in(self.rect()).collect();
        fn keep<P: Copy + PartialEq + Send + Sync>(
            t: &mut TileMap<P>,
            inside: &std::collections::BTreeSet<(i32, i32)>,
        ) {
            let mut out = TileMap::new(t.blank);
            t.iter().filter(|(k, _)| inside.contains(k)).for_each(|(k, tile)| out.insert(k, tile.clone()));
            *t = out;
        }
        for l in &mut self.layers {
            l.each_mut(&mut |l| {
                if let Some(p) = l.pixels_mut() {
                    keep(p, &inside);
                }
                if let Some(m) = &mut l.mask {
                    keep(&mut m.tiles, &inside);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree() {
        let mut d = Document::new(10, 10, 72.0, None);
        let inner = d.raster("inner");
        let inner_id = inner.id;
        let group = d.layer("group", Content::Group(vec![inner]));
        let group_id = group.id;
        d.layers.push(group);
        assert_eq!(d.find(inner_id).unwrap().props.name, "inner");
        assert_eq!(
            d.flat().iter().map(|(n, l)| (*n, l.id)).collect::<Vec<_>>(),
            [(0, 1), (1, inner_id), (0, group_id)]
        );
        assert!(d.paintable(inner_id).is_ok());
        assert!(d.paintable(group_id).is_err());
        d.find_mut(group_id).unwrap().props.locked = true;
        assert!(d.paintable(inner_id).is_err(), "a locked group locks its layers");
        assert!(d.paintable(99).is_err());
        assert_eq!(d.free_name("Layer"), "Layer 2");
    }

    #[test]
    fn sizes() {
        assert!(check_size(1, 1).is_ok() && check_size(8000, 8000).is_ok());
        assert!(check_size(0, 5).is_err() && check_size(10_001, 1).is_err() && check_size(9000, 9000).is_err());
    }
}
