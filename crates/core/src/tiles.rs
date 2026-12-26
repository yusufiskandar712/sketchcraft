//! Sparse images in square tiles. Tiles are shared until they are changed, so a copy of a whole
//! document costs almost nothing. Undo, live strokes and background saving rest on this.

use crate::geom::IRect;
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::sync::Arc;

pub const TILE: i32 = 128;
pub const AREA: usize = (TILE * TILE) as usize;

/// Red, green, blue, alpha. Colors are sRGB encoded and multiplied by alpha.
pub type Px = [u16; 4];
pub type Key = (i32, i32);

#[derive(Clone, Debug)]
pub struct TileMap<P> {
    tiles: BTreeMap<Key, Arc<[P]>>,
    /// The value of every pixel that is in no tile.
    pub blank: P,
}

pub type Pixels = TileMap<Px>;

impl Default for Pixels {
    fn default() -> Self {
        Self::new([0; 4])
    }
}

pub fn tile_rect((x, y): Key) -> IRect {
    IRect::new(x * TILE, y * TILE, (x + 1) * TILE, (y + 1) * TILE)
}

pub fn keys_in(r: IRect) -> impl Iterator<Item = Key> {
    let (xs, ys) = if r.is_empty() {
        (0..0, 0..0)
    } else {
        (r.x0.div_euclid(TILE)..(r.x1 - 1).div_euclid(TILE) + 1, r.y0.div_euclid(TILE)..(r.y1 - 1).div_euclid(TILE) + 1)
    };
    ys.flat_map(move |y| xs.clone().map(move |x| (x, y)))
}

/// Where a pixel is in its tile.
pub fn at(x: i32, y: i32) -> usize {
    (y.rem_euclid(TILE) * TILE + x.rem_euclid(TILE)) as usize
}

impl<P: Copy + PartialEq + Send + Sync> TileMap<P> {
    pub fn new(blank: P) -> Self {
        Self { tiles: BTreeMap::new(), blank }
    }
    pub fn get(&self, key: Key) -> Option<&Arc<[P]>> {
        self.tiles.get(&key)
    }
    pub fn px(&self, x: i32, y: i32) -> P {
        self.tiles.get(&(x.div_euclid(TILE), y.div_euclid(TILE))).map_or(self.blank, |t| t[at(x, y)])
    }
    pub fn iter(&self) -> impl Iterator<Item = (Key, &Arc<[P]>)> {
        self.tiles.iter().map(|(k, t)| (*k, t))
    }
    pub fn len(&self) -> usize {
        self.tiles.len()
    }
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }
    pub fn insert(&mut self, key: Key, tile: Arc<[P]>) {
        assert_eq!(tile.len(), AREA);
        self.tiles.insert(key, tile);
    }
    /// Takes a tile out, so that it can be changed without a copy.
    pub fn take(&mut self, key: Key) -> Option<Arc<[P]>> {
        self.tiles.remove(&key)
    }
    pub fn tile_mut(&mut self, key: Key) -> &mut [P] {
        let blank = self.blank;
        Arc::make_mut(self.tiles.entry(key).or_insert_with(|| Arc::from(vec![blank; AREA])))
    }

    /// Changes tiles on all processor cores. Tiles that end up blank are dropped.
    pub fn update(&mut self, keys: impl IntoIterator<Item = Key>, change: impl Fn(Key, &mut [P]) + Sync) {
        let blank = self.blank;
        let mut keys: Vec<Key> = keys.into_iter().collect();
        keys.sort_unstable();
        keys.dedup();
        let mut work: Vec<_> = keys
            .into_iter()
            .map(|k| (k, self.tiles.remove(&k).unwrap_or_else(|| Arc::from(vec![blank; AREA]))))
            .collect();
        work.par_iter_mut().for_each(|(k, t)| change(*k, Arc::make_mut(t)));
        self.tiles.extend(work.into_iter().filter(|(_, t)| t.iter().any(|p| *p != blank)));
    }

    /// The smallest rectangle with every pixel that is not blank.
    pub fn bounds(&self) -> IRect {
        let each = self.tiles.par_iter().map(|(k, t)| {
            let (r, mut b) = (tile_rect(*k), IRect::EMPTY);
            for (y, row) in t.as_chunks::<{ TILE as usize }>().0.iter().enumerate() {
                let first = row.iter().position(|p| *p != self.blank);
                let last = row.iter().rposition(|p| *p != self.blank);
                if let (Some(first), Some(last)) = (first, last) {
                    let y = r.y0 + y as i32;
                    b = b.union(IRect::new(r.x0 + first as i32, y, r.x0 + last as i32 + 1, y + 1));
                }
            }
            b
        });
        each.reduce(|| IRect::EMPTY, IRect::union)
    }

    /// The tiles that are not the same in both images.
    pub fn changed<'a>(&'a self, other: &'a Self) -> impl Iterator<Item = Key> + 'a {
        let differs = |a: Option<&Arc<[P]>>, b: Option<&Arc<[P]>>| match (a, b) {
            (Some(a), Some(b)) => !Arc::ptr_eq(a, b),
            (None, None) => false,
            _ => true,
        };
        let mine = self.tiles.keys().filter(move |k| differs(self.get(**k), other.get(**k)));
        let only_other = other.tiles.keys().filter(|k| !self.tiles.contains_key(k));
        mine.chain(only_other).copied()
    }

    pub fn bytes(&self) -> usize {
        self.len() * AREA * size_of::<P>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_share_tiles_until_changed() {
        let mut a = Pixels::default();
        a.tile_mut((0, 0))[5] = [1, 2, 3, 4];
        a.tile_mut((-1, 2))[0] = [9; 4];
        let b = a.clone();
        assert_eq!(a.changed(&b).count(), 0);
        a.tile_mut((0, 0))[5] = [7; 4];
        assert_eq!(a.changed(&b).collect::<Vec<_>>(), [(0, 0)]);
        assert_eq!((a.px(5, 0), b.px(5, 0)), ([7; 4], [1, 2, 3, 4]));
        assert_eq!(b.px(-128, 256), [9; 4]);
        assert_eq!(b.px(1000, 1000), [0; 4]);
    }

    #[test]
    fn keys_cover_negative_space() {
        assert_eq!(keys_in(IRect::new(-1, 0, 129, 1)).collect::<Vec<_>>(), [(-1, 0), (0, 0), (1, 0)]);
        assert_eq!(keys_in(IRect::EMPTY).count(), 0);
        assert_eq!(keys_in(IRect::new(0, 0, 128, 128)).count(), 1);
    }

    #[test]
    fn update_drops_blank_tiles_and_bounds_are_exact() {
        let mut a = Pixels::default();
        a.update(keys_in(IRect::new(0, 0, 300, 300)), |k, t| {
            if k == (1, 1) {
                t[at(130, 140)] = [1; 4];
                t[at(200, 141)] = [1; 4];
            }
        });
        assert_eq!(a.len(), 1);
        assert_eq!(a.bounds(), IRect::new(130, 140, 201, 142));
    }
}
