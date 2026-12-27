//! The `.sketchcraft` file. The description for other programs is docs/DOCUMENT_FORMAT_SPEC.md.
//! Files come from anywhere, so nothing in them is trusted.

use crate::compose::thumbnail;
use crate::doc::{Content, Document, Layer, LayerId, LayerMask, Props, check_size};
use crate::tiles::{AREA, Key, Pixels, Px, TILE, TileMap};
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;

pub const EXTENSION: &str = "sketchcraft";
/// The program was called DrawCraft at first. Drawings from that time are the same inside, so they still open.
pub const OLD_EXTENSION: &str = "drawcraft";
/// From the old name too. It stays, so that every drawing starts the same way.
const MAGIC: &[u8; 8] = b"DRAWCRFT";
const VERSION: u32 = 1;
const THUMBNAIL: u32 = 384;
/// Groups inside of groups. Deeper ones do not come from this program.
const MAX_DEPTH: usize = 64;

/// Whether the name of a file says that it is a drawing of this program.
pub fn is_drawing(path: &Path) -> bool {
    path.extension().is_some_and(|e| [EXTENSION, OLD_EXTENSION].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

#[derive(Serialize, Deserialize)]
struct Head {
    width: u32,
    height: u32,
    ppi: f32,
    paper: Option<[f32; 3]>,
    next_id: LayerId,
    layers: Vec<LayerHead>,
}

#[derive(Serialize, Deserialize)]
struct LayerHead {
    id: LayerId,
    #[serde(flatten)]
    props: Props,
    #[serde(default)]
    mask: Option<MaskHead>,
    /// Only groups have this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    layers: Option<Vec<LayerHead>>,
}

#[derive(Serialize, Deserialize)]
struct MaskHead {
    enabled: bool,
}

/// What a list of files shows without reading all of a drawing.
#[derive(Clone, Debug)]
pub struct Info {
    pub width: u32,
    pub height: u32,
    pub ppi: f32,
    /// PNG.
    pub thumbnail: Vec<u8>,
}

fn heads(layers: &[Layer]) -> Vec<LayerHead> {
    let head = |l: &Layer| LayerHead {
        id: l.id,
        props: l.props.clone(),
        mask: l.mask.as_ref().map(|m| MaskHead { enabled: m.enabled }),
        layers: l.is_group().then(|| heads(l.children())),
    };
    layers.iter().map(head).collect()
}

fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    out.extend(name);
    out.extend((data.len() as u64).to_le_bytes());
    out.extend(crc32fast::hash(data).to_le_bytes());
    out.extend(data);
}

fn squeeze(id: LayerId, (x, y): Key, raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len() / 4);
    out.extend(id.to_le_bytes());
    out.extend(x.to_le_bytes());
    out.extend(y.to_le_bytes());
    let mut z = ZlibEncoder::new(out, Compression::fast());
    z.write_all(raw).and_then(|()| z.finish()).expect("writing to memory does not fail")
}

/// The high bytes of all pixels come before the low ones, one channel after the other. This compresses better.
fn planes(tile: &[Px]) -> Vec<u8> {
    let mut out = Vec::with_capacity(AREA * 8);
    for shift in [8, 0] {
        for c in 0..4 {
            out.extend(tile.iter().map(|p| (p[c] >> shift) as u8));
        }
    }
    out
}

fn unplanes(raw: &[u8]) -> Vec<Px> {
    let get = |i: usize, c: usize| (raw[c * AREA + i] as u16) << 8 | raw[(c + 4) * AREA + i] as u16;
    (0..AREA)
        .map(|i| {
            let a = get(i, 3);
            // A color can not be stronger than its alpha.
            [get(i, 0).min(a), get(i, 1).min(a), get(i, 2).min(a), a]
        })
        .collect()
}

pub fn to_bytes(doc: &Document) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(MAGIC);
    out.extend(VERSION.to_le_bytes());
    let head = Head {
        width: doc.width,
        height: doc.height,
        ppi: doc.ppi,
        paper: doc.paper,
        next_id: doc.next_id,
        layers: heads(&doc.layers),
    };
    chunk(&mut out, b"HEAD", &serde_json::to_vec(&head).expect("plain values can be written"));
    let (w, h, px) = thumbnail(doc, None, THUMBNAIL);
    chunk(&mut out, b"THMB", &crate::image_io::png8(&px, w, h, 72.0).expect("the size is right"));
    let mut count = 0u64;
    for (_, l) in doc.flat() {
        let mut add = |name: &[u8; 4], tiles: Vec<Vec<u8>>| {
            count += tiles.len() as u64;
            tiles.iter().for_each(|t| chunk(&mut out, name, t));
        };
        if let Some(p) = l.pixels() {
            let tiles: Vec<_> = p.iter().collect();
            add(b"TILE", tiles.par_iter().map(|(k, t)| squeeze(l.id, *k, &planes(t))).collect());
        }
        if let Some(m) = &l.mask {
            let tiles: Vec<_> = m.tiles.iter().collect();
            add(b"MASK", tiles.par_iter().map(|(k, t)| squeeze(l.id, *k, t)).collect());
        }
    }
    chunk(&mut out, b"DONE", &count.to_le_bytes());
    out
}

struct Chunks<'a> {
    rest: &'a [u8],
}

enum Next<'a> {
    Chunk([u8; 4], &'a [u8]),
    Damaged,
    End,
}

impl<'a> Chunks<'a> {
    fn open(data: &'a [u8]) -> Result<Self, String> {
        let rest = data.strip_prefix(MAGIC).ok_or("This is not a SketchCraft drawing.")?;
        let (version, rest) = rest.split_first_chunk().ok_or("The file ends after its first bytes.")?;
        if u32::from_le_bytes(*version) > VERSION {
            return Err("This drawing was made with a newer version of SketchCraft.".into());
        }
        Ok(Self { rest })
    }

    fn next(&mut self) -> Next<'a> {
        if self.rest.is_empty() {
            return Next::End;
        }
        let parts = (|| {
            let (name, rest) = self.rest.split_first_chunk::<4>()?;
            let (len, rest) = rest.split_first_chunk::<8>()?;
            let (crc, rest) = rest.split_first_chunk::<4>()?;
            let len = usize::try_from(u64::from_le_bytes(*len)).ok()?;
            Some((*name, u32::from_le_bytes(*crc), rest.get(..len)?, &rest[len..]))
        })();
        let Some((name, crc, data, rest)) = parts else {
            self.rest = &[];
            return Next::Damaged;
        };
        self.rest = rest;
        if crc32fast::hash(data) == crc { Next::Chunk(name, data) } else { Next::Damaged }
    }
}

fn read_head(data: &[u8]) -> Result<Head, String> {
    let head: Head =
        serde_json::from_slice(data).map_err(|e| format!("The description of the drawing is damaged: {e}"))?;
    check_size(head.width, head.height)?;
    Ok(head)
}

/// Reads size and thumbnail. `data` can be just the start of the file.
pub fn info(data: &[u8]) -> Result<Info, String> {
    let mut chunks = Chunks::open(data)?;
    let mut head = None;
    loop {
        match chunks.next() {
            Next::Chunk(name, data) if name == *b"HEAD" => head = Some(read_head(data)?),
            Next::Chunk(name, data) if name == *b"THMB" => {
                let h = head.ok_or("The description of the drawing is missing.")?;
                return Ok(Info { width: h.width, height: h.height, ppi: h.ppi, thumbnail: data.to_vec() });
            }
            Next::Chunk(..) => {}
            Next::Damaged | Next::End => return Err("The preview is damaged.".into()),
        }
    }
}

struct Tile {
    id: LayerId,
    key: Key,
    raw: Vec<u8>,
}

fn read_tile(data: &[u8], size: usize) -> Option<Tile> {
    let (id, rest) = data.split_first_chunk::<8>()?;
    let (x, rest) = rest.split_first_chunk::<4>()?;
    let (y, rest) = rest.split_first_chunk::<4>()?;
    let mut raw = Vec::with_capacity(size);
    // One byte more than expected shows that it is too long, without unpacking all of it.
    ZlibDecoder::new(rest).take(size as u64 + 1).read_to_end(&mut raw).ok()?;
    let key = (i32::from_le_bytes(*x), i32::from_le_bytes(*y));
    (raw.len() == size).then_some(Tile { id: u64::from_le_bytes(*id), key, raw })
}

/// The drawing, and how many parts of it could not be read. A damaged file gives everything that is still good.
pub fn from_bytes(data: &[u8]) -> Result<(Document, usize), String> {
    let mut chunks = Chunks::open(data)?;
    let (mut head, mut lost, mut tiles, mut masks, mut done) = (None, 0, Vec::new(), Vec::new(), None);
    loop {
        match chunks.next() {
            Next::Chunk(name, data) => match &name {
                b"HEAD" => head = Some(read_head(data)?),
                b"TILE" => tiles.push(data),
                b"MASK" => masks.push(data),
                b"DONE" => done = data.try_into().ok().map(u64::from_le_bytes),
                // Parts of a later version that do not change how the rest is read.
                _ => {}
            },
            Next::Damaged => lost += 1,
            Next::End => break,
        }
    }
    let head = head.ok_or("The description of the drawing is missing or damaged.")?;
    if done.is_none() && lost == 0 {
        lost = 1;
    }
    let (across, down) = ((head.width as i32 - 1) / TILE, (head.height as i32 - 1) / TILE);
    let fits = |t: &Tile| (0..=across).contains(&t.key.0) && (0..=down).contains(&t.key.1);
    let mut read = |list: Vec<&[u8]>, size: usize| -> Vec<Tile> {
        let all: Vec<_> = list.par_iter().map(|d| read_tile(d, size).filter(fits)).collect();
        lost += all.iter().filter(|t| t.is_none()).count();
        all.into_iter().flatten().collect()
    };
    let (tiles, masks) = (read(tiles, AREA * 8), read(masks, AREA));
    let mut pixels: HashMap<LayerId, Pixels> = HashMap::new();
    let ready: Vec<_> = tiles.into_par_iter().map(|t| (t.id, t.key, unplanes(&t.raw))).collect();
    for (id, key, tile) in ready {
        pixels.entry(id).or_default().insert(key, tile.into());
    }
    let mut veils: HashMap<LayerId, TileMap<u8>> = HashMap::new();
    for t in masks {
        veils.entry(t.id).or_insert_with(|| TileMap::new(255)).insert(t.key, t.raw.into());
    }
    let mut seen = std::collections::HashSet::new();
    let layers = build(head.layers, &mut pixels, &mut veils, &mut seen, 0)?;
    if layers.is_empty() {
        return Err("The drawing has no layers.".into());
    }
    let next_id = head.next_id.max(seen.iter().max().map_or(0, |m| m + 1));
    let ppi = if head.ppi.is_finite() { head.ppi.clamp(1.0, 10_000.0) } else { 72.0 };
    let paper = head.paper.map(|c| c.map(|v| if v.is_finite() { v.clamp(0.0, 1.0) } else { 1.0 }));
    Ok((Document { width: head.width, height: head.height, ppi, paper, layers, next_id }, lost))
}

fn build(
    heads: Vec<LayerHead>,
    pixels: &mut HashMap<LayerId, Pixels>,
    veils: &mut HashMap<LayerId, TileMap<u8>>,
    seen: &mut std::collections::HashSet<LayerId>,
    depth: usize,
) -> Result<Vec<Layer>, String> {
    if depth > MAX_DEPTH {
        return Err("The groups in this drawing are nested too deep.".into());
    }
    let mut out = Vec::new();
    for h in heads {
        if h.id >= u64::MAX / 2 || !seen.insert(h.id) {
            return Err("The layers of this drawing are damaged.".into());
        }
        let mut props = h.props;
        props.opacity = if props.opacity.is_finite() { props.opacity.clamp(0.0, 1.0) } else { 1.0 };
        let mask = h
            .mask
            .map(|m| LayerMask { tiles: veils.remove(&h.id).unwrap_or_else(|| TileMap::new(255)), enabled: m.enabled });
        let content = match h.layers {
            Some(c) => Content::Group(build(c, pixels, veils, seen, depth + 1)?),
            None => Content::Raster(pixels.remove(&h.id).unwrap_or_default()),
        };
        out.push(Layer { id: h.id, props, mask, content });
    }
    Ok(out)
}

/// Writes a file completely or not at all: the old one stays until the new one is safely on the disk.
pub fn write_file(path: &Path, data: &[u8]) -> Result<(), String> {
    let name = path.file_name().ok_or("The file needs a name.")?;
    let mut temporary = std::ffi::OsString::from(".");
    temporary.push(name);
    temporary.push(format!(".{}.tmp", std::process::id()));
    let temporary = path.with_file_name(temporary);
    let write = || -> std::io::Result<()> {
        let mut f = std::fs::File::create(&temporary)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&temporary, path)
    };
    write().map_err(|e| {
        let _ = std::fs::remove_file(&temporary);
        format!("{} was not saved: {e}", path.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{IRect, Rng};
    use crate::tiles::{at, keys_in, tile_rect};

    fn sample() -> Document {
        let mut d = Document::new(300, 200, 150.0, Some([1.0, 0.5, 0.25]));
        let mut rng = Rng(1);
        d.layers[0].pixels_mut().unwrap().update(keys_in(IRect::new(0, 0, 300, 200)), |k, t| {
            let r = tile_rect(k);
            for (i, p) in t.iter_mut().enumerate() {
                let a = ((r.x0 + i as i32) * 97 % 65536) as u16;
                *p = [a / 2, a / 3, a, a];
            }
        });
        let mut inner = d.raster("inner");
        inner.pixels_mut().unwrap().tile_mut((1, 1))[at(3, 4)] = [rng.next_u64() as u16 / 2, 0, 0, 65535];
        let mut tiles = TileMap::new(255);
        tiles.tile_mut((0, 0))[7] = 13;
        inner.mask = Some(LayerMask { tiles, enabled: false });
        let mut g = d.layer("group, Ünïcode 絵", Content::Group(vec![inner]));
        g.props.opacity = 0.4;
        d.layers.push(g);
        d
    }

    fn same(a: &Document, b: &Document) {
        assert_eq!((a.width, a.height, a.ppi, a.paper, a.next_id), (b.width, b.height, b.ppi, b.paper, b.next_id));
        let (fa, fb) = (a.flat(), b.flat());
        assert_eq!(fa.len(), fb.len());
        for ((da, a), (db, b)) in fa.into_iter().zip(fb) {
            assert_eq!((da, a.id, &a.props), (db, b.id, &b.props));
            let tiles = |l: &Layer| l.pixels().map(|p| p.iter().map(|(k, t)| (k, t.to_vec())).collect::<Vec<_>>());
            assert_eq!(tiles(a), tiles(b));
            let mask = |l: &Layer| {
                l.mask.as_ref().map(|m| (m.enabled, m.tiles.iter().map(|(k, t)| (k, t.to_vec())).collect::<Vec<_>>()))
            };
            assert_eq!(mask(a), mask(b));
        }
    }

    #[test]
    fn round_trip() {
        let d = sample();
        let (back, lost) = from_bytes(&to_bytes(&d)).unwrap();
        assert_eq!(lost, 0);
        same(&d, &back);
        assert_eq!(to_bytes(&d), to_bytes(&back), "the same drawing gives the same file");
        let i = info(&to_bytes(&d)).unwrap();
        assert_eq!((i.width, i.height), (300, 200));
        assert!(image::load_from_memory(&i.thumbnail).is_ok());
    }

    #[test]
    fn a_cut_file_gives_what_is_there() {
        let data = to_bytes(&sample());
        let (d, lost) = from_bytes(&data[..data.len() - 40]).unwrap();
        assert!(lost > 0);
        assert_eq!(d.flat().len(), 3);
        assert!(!d.layers[0].pixels().unwrap().is_empty());
    }

    #[test]
    fn a_flipped_byte_loses_one_part() {
        let mut data = to_bytes(&sample());
        let place = data.windows(4).position(|w| w == b"TILE").unwrap() + 60;
        data[place] ^= 0xFF;
        let (d, lost) = from_bytes(&data).unwrap();
        assert_eq!(lost, 1);
        assert_eq!(d.layers[0].pixels().unwrap().len(), 5);
    }

    /// Damaged files in many ways must never crash the program.
    #[test]
    fn random_damage_never_panics() {
        let mut small = Document::new(130, 20, 72.0, None);
        small.layers[0].pixels_mut().unwrap().tile_mut((0, 0)).fill([9, 9, 9, 9]);
        let good = to_bytes(&small);
        let mut rng = Rng(99);
        for _ in 0..3000 {
            let mut bad = good.clone();
            for _ in 0..rng.next_u64() % 6 + 1 {
                let i = rng.next_u64() as usize % bad.len();
                bad[i] = rng.next_u64() as u8;
            }
            if rng.next_u64().is_multiple_of(3) {
                bad.truncate(rng.next_u64() as usize % bad.len());
            }
            let _ = from_bytes(&bad);
            let _ = info(&bad);
        }
    }

    #[test]
    fn valid_checksums_with_wrong_content() {
        let make = |head: &str, tile: &[u8]| {
            let mut out = MAGIC.to_vec();
            out.extend(VERSION.to_le_bytes());
            chunk(&mut out, b"HEAD", head.as_bytes());
            chunk(&mut out, b"TILE", tile);
            chunk(&mut out, b"DONE", &1u64.to_le_bytes());
            out
        };
        let head = |w: u32, id: u64| {
            format!(
                r#"{{"width":{w},"height":10,"ppi":72,"paper":null,"next_id":0,"layers":[{{"id":{id}}},{{"id":2,"opacity":7}}]}}"#
            )
        };
        assert!(from_bytes(&make(&head(4_000_000_000, 1), &[])).is_err());
        assert!(from_bytes(&make(&head(10, 2), &[])).is_err(), "two layers with one number");
        assert!(from_bytes(&make(&head(10, u64::MAX), &[])).is_err());
        let (d, lost) = from_bytes(&make(&head(10, 1), &squeeze(1, (50, 0), &[0; AREA * 8]))).unwrap();
        assert_eq!((lost, d.next_id, d.layers[1].props.opacity), (1, 3, 1.0), "a tile far outside is dropped");
        // A tile that would unpack to far more than a tile.
        let (_, lost) = from_bytes(&make(&head(10, 1), &squeeze(1, (0, 0), &vec![0; 50_000_000]))).unwrap();
        assert_eq!(lost, 1);
        let mut newer = make(&head(10, 1), &[]);
        newer[8] = 2;
        assert!(from_bytes(&newer).unwrap_err().contains("newer"));
    }

    #[test]
    fn saving_replaces_the_file_and_leaves_no_rest() {
        let dir = std::env::temp_dir().join(format!("sketchcraft-format-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a b.sketchcraft");
        write_file(&path, b"one").unwrap();
        write_file(&path, b"two").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        assert!(write_file(&dir.join("missing/x.sketchcraft"), b"").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
