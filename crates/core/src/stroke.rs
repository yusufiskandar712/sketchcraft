//! From the points of a pen to prints of a brush tip, and from prints to pixels.

use crate::blend::{Blend, put};
use crate::brush::{Brush, MIN_SIZE};
use crate::color::{F4, Hsv, Rgb, from_px, to_px};
use crate::geom::{IRect, Mat3, P2, Rng, floor, lerp, p2, smoothstep};
use crate::mask::Mask;
use crate::texture::{Grain, Mips, Surface, Tip, tip};
use crate::tiles::{Key, Pixels, Px, TileMap, at, keys_in, tile_rect};
use std::collections::BTreeSet;

/// One report of a pen or mouse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub p: P2,
    /// From 0 to 1. A mouse always gives 1.
    pub pressure: f32,
    /// Seconds.
    pub t: f64,
}

/// One print of the tip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dab {
    pub c: P2,
    /// From pixels around the center to the tip, which goes from -1 to 1.
    inv: [f32; 4],
    /// Half of the largest side, in pixels.
    pub radius: f32,
    alpha: f32,
    color: Rgb,
}

impl Dab {
    pub fn rect(&self) -> IRect {
        let r = self.radius * std::f32::consts::SQRT_2 + 1.0;
        IRect::around([self.c - p2(r, r), self.c + p2(r, r)])
    }
}

/// Follows the pen and places prints.
pub struct Stroke {
    brush: Brush,
    color: Rgb,
    seed: u64,
    /// The stroke is repeated through each of these (symmetry).
    copies: Vec<Mat3>,
    raw: Vec<Sample>,
    total: Option<f32>,

    rng: Rng,
    steady: Option<Sample>,
    last: Option<Sample>,
    mid: Option<Sample>,
    until_next: f32,
    traveled: f32,
    speed: f32,
    direction: f32,
    printed: bool,
    dabs: Vec<Dab>,
}

impl Stroke {
    pub fn new(brush: Brush, color: Rgb, seed: u64, copies: Vec<Mat3>) -> Self {
        let copies = if copies.is_empty() { vec![Mat3::IDENTITY] } else { copies };
        Self {
            brush: brush.checked(),
            color,
            seed,
            copies,
            raw: Vec::new(),
            total: None,
            rng: Rng(seed),
            steady: None,
            last: None,
            mid: None,
            until_next: 0.0,
            traveled: 0.0,
            speed: 0.0,
            direction: 0.0,
            printed: false,
            dabs: Vec::new(),
        }
    }

    pub fn brush(&self) -> &Brush {
        &self.brush
    }

    pub fn take(&mut self) -> Vec<Dab> {
        std::mem::take(&mut self.dabs)
    }

    pub fn add(&mut self, s: Sample) {
        if !s.p.is_finite() || s.p.x.abs() > 1e6 || s.p.y.abs() > 1e6 {
            return;
        }
        self.raw.push(s);
        self.follow(s);
    }

    /// The pen is up. True if the stroke has to be painted again from the start, because its end gets thin.
    pub fn finish(&mut self) -> bool {
        self.settle();
        let again = self.brush.taper_out > 0.0 && self.traveled > 0.0;
        if again {
            let raw = std::mem::take(&mut self.raw);
            let total = self.traveled;
            self.restart(&raw, Some(total));
            self.settle();
        }
        again
    }

    /// Forgets everything and starts over with these points.
    pub fn restart(&mut self, raw: &[Sample], total: Option<f32>) {
        let copies = std::mem::take(&mut self.copies);
        *self = Self::new(self.brush.clone(), self.color, self.seed, copies);
        self.total = total;
        raw.iter().for_each(|s| self.add(*s));
    }

    /// Smoothing lets the brush trail behind the pen. The time constant makes it independent of how often a pen reports.
    fn follow(&mut self, s: Sample) {
        let next = match self.steady {
            None => s,
            Some(old) => {
                let k = self.brush.smoothing;
                let lag = k * k * 0.3;
                let dt = (s.t - old.t).clamp(0.0, 0.1) as f32;
                let part = if lag <= 0.0 { 1.0 } else { 1.0 - (-dt / lag).exp() };
                Sample { p: old.p.lerp(s.p, part), pressure: lerp(old.pressure, s.pressure, part), t: s.t }
            }
        };
        self.steady = Some(next);
        self.point(next);
    }

    /// Draws the part that smoothing and curves still hold back.
    fn settle(&mut self) {
        if let (Some(end), Some(steady)) = (self.raw.last().copied(), self.steady)
            && steady.p.dist(end.p) > 0.01
        {
            for i in 1..=8 {
                let t = smoothstep(i as f32 / 8.0);
                let pressure = lerp(steady.pressure, end.pressure, t);
                self.point(Sample { p: steady.p.lerp(end.p, t), pressure, t: end.t + i as f64 * 0.004 });
            }
            self.steady = Some(Sample { t: end.t + 0.032, ..end });
        }
        if let (Some(mid), Some(last)) = (self.mid, self.last) {
            self.walk(mid, last);
            self.mid = Some(last);
        }
        if !self.printed
            && let Some(last) = self.last
        {
            self.print(last);
        }
    }

    /// Curves go from middle to middle of the points, so there are no corners.
    fn point(&mut self, s: Sample) {
        let Some(last) = self.last else {
            (self.last, self.mid) = (Some(s), Some(s));
            // A tip that turns with the stroke has to wait for a direction.
            if !self.brush.follow && self.brush.taper_in <= 0.0 {
                self.print(s);
                self.until_next = self.step(s);
            }
            return;
        };
        let d = last.p.dist(s.p);
        if d < 0.01 {
            // Pressing harder on the same spot changes the pressure there.
            self.last = Some(Sample { pressure: last.pressure.max(s.pressure), ..last });
            return;
        }
        let dt = (s.t - last.t).max(0.001) as f32;
        self.speed = lerp(self.speed, d / dt, 0.35);
        let from = self.mid.expect("set together with last");
        let to =
            Sample { p: last.p.lerp(s.p, 0.5), pressure: (last.pressure + s.pressure) / 2.0, t: (last.t + s.t) / 2.0 };
        let pieces = ((from.p.dist(last.p) + last.p.dist(to.p)) / 2.0).ceil().clamp(1.0, 32.0) as i32;
        let mut a = from;
        for i in 1..=pieces {
            let t = i as f32 / pieces as f32;
            let on = |x: f32, y: f32, z: f32| lerp(lerp(x, y, t), lerp(y, z, t), t);
            let b = Sample {
                p: p2(on(from.p.x, last.p.x, to.p.x), on(from.p.y, last.p.y, to.p.y)),
                pressure: on(from.pressure, last.pressure, to.pressure),
                t: from.t + (to.t - from.t) * t as f64,
            };
            self.walk(a, b);
            a = b;
        }
        (self.last, self.mid) = (Some(s), Some(to));
    }

    fn walk(&mut self, a: Sample, b: Sample) {
        let d = a.p.dist(b.p);
        if d <= 1e-6 {
            return;
        }
        self.direction = (b.p - a.p).angle();
        let mut done = 0.0;
        while self.until_next <= d - done {
            done += self.until_next;
            self.traveled += self.until_next;
            let t = done / d;
            let s = Sample { p: a.p.lerp(b.p, t), pressure: lerp(a.pressure, b.pressure, t), t: a.t };
            self.print(s);
            self.until_next = self.step(s);
        }
        self.until_next -= d - done;
        self.traveled += d - done;
    }

    fn step(&self, s: Sample) -> f32 {
        // Thin tips need more prints, or a stroke along their short side would have gaps.
        let thin = if self.brush.tip == Tip::Round && self.brush.scatter == 0.0 {
            self.brush.roundness.max(0.15)
        } else {
            1.0
        };
        (self.size_at(s) * self.brush.spacing * thin).max(0.35)
    }

    /// Everything about the size that is not chance.
    fn size_at(&self, s: Sample) -> f32 {
        let b = &self.brush;
        let pressed = 1.0 - b.pressure_size * (1.0 - lerp(b.min_size, 1.0, s.pressure));
        // Speed counts in relation to the size: 60 sizes in a second are fast for any brush.
        let fast = (self.speed / (b.size.max(4.0) * 60.0 + 600.0)).min(1.0);
        let paced = 1.0 - b.speed_size * fast;
        let mut taper = 1.0;
        if b.taper_in > 0.0 {
            taper *= (self.traveled / (b.taper_in * b.size)).min(1.0);
        }
        if let Some(total) = self.total.filter(|_| b.taper_out > 0.0) {
            taper *= ((total - self.traveled) / (b.taper_out * b.size)).clamp(0.0, 1.0);
        }
        b.size * pressed * paced.max(0.05) * taper.sqrt()
    }

    fn print(&mut self, s: Sample) {
        self.printed = true;
        let full = self.size_at(s);
        let b = &self.brush;
        let fast = (self.speed / (b.size.max(4.0) * 60.0 + 600.0)).min(1.0);
        for _ in 0..b.count {
            // Always the same number of random values, so that editing one setting leaves the rest of the stroke alone.
            let r: [f32; 10] = std::array::from_fn(|_| self.rng.unit());
            let signed = |v: f32| v * 2.0 - 1.0;
            let mut size = full * (1.0 - b.size_jitter * r[0]);
            let mut alpha = b.flow
                * (1.0 - b.flow_jitter * r[1])
                * (1.0 - b.opacity_jitter * r[2])
                * (1.0 - b.pressure_flow * (1.0 - s.pressure))
                * (1.0 - b.pressure_opacity * (1.0 - s.pressure))
                * (1.0 - b.speed_opacity * fast);
            if size < MIN_SIZE {
                // Smaller than a pixel: the same size, but fainter.
                alpha *= (size / MIN_SIZE).max(0.0).powi(2);
                size = MIN_SIZE;
            }
            if alpha <= 0.0005 {
                continue;
            }
            let along = P2 { x: 1.0, y: 0.0 }.rot(self.direction);
            let across = p2(-along.y, along.x);
            let stray =
                across * (signed(r[3]) * b.scatter * b.size) + along * (signed(r[4]) * b.scatter * b.size * 0.5);
            let turned = b.angle.to_radians()
                + if b.follow { self.direction } else { 0.0 }
                + signed(r[5]) * b.angle_jitter * std::f32::consts::PI;
            let round = (b.roundness * (1.0 - b.roundness_jitter * r[6])).max(0.02);
            let radius = size / 2.0;
            let mut color = self.color;
            if b.hue_jitter + b.saturation_jitter + b.brightness_jitter > 0.0 {
                let c = Hsv::from_rgb(color, Hsv { h: 0.0, s: 1.0, v: 0.0 });
                color = Hsv {
                    h: c.h + signed(r[7]) * b.hue_jitter * 0.5,
                    s: (c.s + signed(r[8]) * b.saturation_jitter).clamp(0.0, 1.0),
                    v: (c.v + signed(r[9]) * b.brightness_jitter).clamp(0.0, 1.0),
                }
                .rgb();
            }
            let (sin, cos) = turned.sin_cos();
            // Turn back, then stretch the tip to the unit square. A thin tip keeps at least half a pixel.
            let (kx, ky) = (1.0 / radius, 1.0 / (radius * round).max(0.25));
            let inv = [cos * kx, sin * kx, -sin * ky, cos * ky];
            for m in &self.copies {
                let l = &m.0;
                // Copies only turn and mirror, so their inverse is the transposed matrix.
                let (a, b, c, d) = (l[0] as f32, l[1] as f32, l[3] as f32, l[4] as f32);
                let inv = [
                    inv[0] * a + inv[1] * b,
                    inv[0] * c + inv[1] * d,
                    inv[2] * a + inv[3] * b,
                    inv[2] * c + inv[3] * d,
                ];
                self.dabs.push(Dab { c: m.apply(s.p + stray), inv, radius, alpha, color });
            }
        }
    }
}

/// What all prints of a stroke have in common.
#[derive(Clone, Copy)]
pub struct Print {
    tip: Tip,
    picture: Option<&'static Mips>,
    hardness: f32,
    /// With how much of it shows.
    surface: Option<(Surface, f32)>,
}

impl Print {
    pub fn new(b: &Brush) -> Self {
        Self {
            tip: b.tip,
            picture: tip(b.tip),
            hardness: b.hardness,
            surface: (b.grain != Grain::None).then(|| (Surface::new(b.grain, b.grain_scale), b.grain_depth)),
        }
    }

    /// Calls `f` with how much of each pixel in `r` a print covers.
    fn each(&self, d: &Dab, r: IRect, mut f: impl FnMut(i32, i32, f32)) {
        // A round tip does not reach the corners.
        let reach = p2(d.radius + 1.0, d.radius + 1.0);
        let own = if self.tip == Tip::Round { IRect::around([d.c - reach, d.c + reach]) } else { d.rect() };
        let r = own.intersect(r);
        // The width of a pixel, measured on the tip in both directions.
        let px = 1.0 / d.radius;
        let thin = (d.inv[2].hypot(d.inv[3])).max(px);
        let picture = self.picture.map(|m| m.level(d.radius * 2.0));
        for y in r.y0..r.y1 {
            for x in r.x0..r.x1 {
                let (dx, dy) = (x as f32 + 0.5 - d.c.x, y as f32 + 0.5 - d.c.y);
                let u = d.inv[0] * dx + d.inv[1] * dy;
                let v = d.inv[2] * dx + d.inv[3] * dy;
                let mut c = match self.tip {
                    Tip::Round => {
                        let rr = u * u + v * v;
                        if rr >= (1.0 + thin) * (1.0 + thin) {
                            continue;
                        }
                        let l = rr.sqrt();
                        // How long the edge is here, depends on which side of a thin tip it is.
                        let edge = if l < 1e-4 || thin == px {
                            px
                        } else {
                            let (a, b) = (u * px, v * thin);
                            (a * a + b * b).sqrt() / l
                        };
                        let soft = 1.0 - self.hardness;
                        if soft <= edge {
                            ((1.0 - l) / edge + 0.5).clamp(0.0, 1.0)
                        } else {
                            smoothstep((1.0 + edge * 0.5 - l) / soft)
                        }
                    }
                    Tip::Square => {
                        let side =
                            |v: f32, px: f32| ((1.0 - v.abs()) / px.max(1.0 - self.hardness) + 0.5).clamp(0.0, 1.0);
                        side(u, px) * side(v, thin)
                    }
                    _ => {
                        if u.abs() >= 1.0 || v.abs() >= 1.0 {
                            continue;
                        }
                        let m = picture.expect("every other tip has a picture");
                        m.sample((u + 1.0) / 2.0, (v + 1.0) / 2.0, false)
                    }
                };
                if c <= 0.0 {
                    continue;
                }
                if let Some((surface, depth)) = &self.surface {
                    c = lerp(c, surface.takes(x as f32, y as f32, c), *depth);
                }
                f(x, y, c);
            }
        }
    }
}

/// The tiles that these prints reach.
pub fn touched(dabs: &[Dab], inside: IRect) -> BTreeSet<Key> {
    dabs.iter().flat_map(|d| keys_in(d.rect().intersect(inside))).collect()
}

/// Adds prints to the paint of a stroke that is on its way, but only in the tiles `keys`.
pub fn stamp(buffer: &mut Pixels, print: &Print, dabs: &[Dab], keys: &BTreeSet<Key>, inside: IRect) {
    buffer.update(keys.iter().copied(), |k, tile| {
        let r = tile_rect(k).intersect(inside);
        for d in dabs {
            print.each(d, r, |x, y, c| {
                let a = c * d.alpha;
                let p = &mut tile[at(x, y)];
                let mut under = from_px(*p);
                put(Blend::Normal, false, &mut under, [d.color[0] * a, d.color[1] * a, d.color[2] * a, a], x, y);
                *p = to_px(under);
            });
        }
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Paint,
    Erase,
}

/// How the paint of a stroke goes on a layer.
pub struct Apply<'a> {
    pub kind: Kind,
    pub opacity: f32,
    pub blend: Blend,
    pub alpha_lock: bool,
    pub selection: Option<&'a Mask>,
}

/// Calculates tiles of a layer again from what was there before and the paint of the stroke.
pub fn apply(layer: &mut Pixels, before: &Pixels, buffer: &Pixels, keys: &BTreeSet<Key>, how: &Apply) {
    let empty: std::sync::Arc<[Px]> = std::sync::Arc::from(vec![[0; 4]; crate::tiles::AREA]);
    layer.update(keys.iter().copied(), |k, tile| {
        let r = tile_rect(k);
        let old = before.get(k).unwrap_or(&empty);
        tile.copy_from_slice(old);
        let Some(paint) = buffer.get(k) else { return };
        for (i, p) in paint.iter().enumerate().filter(|(_, p)| p[3] > 0) {
            let (x, y) = (r.x0 + i as i32 % crate::tiles::TILE, r.y0 + i as i32 / crate::tiles::TILE);
            let amount = how.opacity * how.selection.map_or(1.0, |m| m.part(x, y));
            if amount <= 0.0 {
                continue;
            }
            let s = from_px(*p).map(|v| v * amount);
            let mut d = from_px(old[i]);
            match how.kind {
                Kind::Paint => put(how.blend, how.alpha_lock, &mut d, s, x, y),
                Kind::Erase => d = d.map(|v| v * (1.0 - s[3])),
            }
            tile[i] = to_px(d);
        }
    });
}

/// The same for the mask of a layer: painting hides, erasing shows.
pub fn apply_mask(mask: &mut TileMap<u8>, before: &TileMap<u8>, buffer: &Pixels, keys: &BTreeSet<Key>, how: &Apply) {
    mask.update(keys.iter().copied(), |k, tile| {
        let r = tile_rect(k);
        match before.get(k) {
            Some(old) => tile.copy_from_slice(old),
            None => tile.fill(before.blank),
        }
        let Some(paint) = buffer.get(k) else { return };
        for (i, p) in paint.iter().enumerate().filter(|(_, p)| p[3] > 0) {
            let (x, y) = (r.x0 + i as i32 % crate::tiles::TILE, r.y0 + i as i32 / crate::tiles::TILE);
            let a = from_px(*p)[3] * how.opacity * how.selection.map_or(1.0, |m| m.part(x, y));
            let to = if how.kind == Kind::Paint { 0.0 } else { 255.0 };
            tile[i] = (lerp(tile[i] as f32, to, a) + 0.5) as u8;
        }
    });
}

/// Paint that a finger or brush carries along. Used by the smudge tool and by mixer brushes.
/// A stroke with symmetry needs one for each copy.
pub struct Carry {
    side: i32,
    paint: Vec<F4>,
    started: bool,
}

/// What a smudging stroke does at each print.
pub struct Smear {
    /// How much of the carried paint stays from one print to the next.
    pub strength: f32,
    /// New paint that a mixer brush brings along, and how much of it.
    pub load: Option<(Rgb, f32)>,
}

impl Carry {
    pub fn new(b: &Brush) -> Self {
        let side = (b.size * std::f32::consts::SQRT_2).ceil() as i32 + 5;
        Self { side, paint: vec![[0.0; 4]; (side * side) as usize], started: false }
    }

    /// Prints depend on each other here, so they are done one after the other.
    pub fn drag(
        &mut self,
        layer: &mut Pixels,
        print: &Print,
        d: &Dab,
        smear: &Smear,
        how: &Apply,
        inside: IRect,
    ) -> IRect {
        let (cx, cy) = (floor(d.c.x), floor(d.c.y));
        let half = self.side / 2;
        let own = IRect::new(cx - half, cy - half, cx - half + self.side, cy - half + self.side);
        let area = own.intersect(inside);
        let slot = |x: i32, y: i32| ((y - own.y0) * self.side + x - own.x0) as usize;
        if !self.started {
            self.started = true;
            for y in area.y0..area.y1 {
                for x in area.x0..area.x1 {
                    self.paint[slot(x, y)] = from_px(layer.px(x, y));
                }
            }
            if smear.load.is_none() {
                return IRect::EMPTY;
            }
        }
        let mut changed = IRect::EMPTY;
        for k in keys_in(area.intersect(d.rect())) {
            // Tiles without paint stay away unless something is carried into them.
            let mut tile = layer.take(k);
            let mut wrote = false;
            print.each(d, tile_rect(k).intersect(area), |x, y, c| {
                let i = at(x, y);
                let here = tile.as_ref().map_or([0.0; 4], |t| from_px(t[i]));
                let held = &mut self.paint[slot(x, y)];
                for n in 0..4 {
                    held[n] = lerp(here[n], held[n], smear.strength);
                }
                let mut bring = *held;
                if let Some((color, part)) = smear.load {
                    let new = [color[0], color[1], color[2], 1.0];
                    // It only mixes with paint. Where there is none, new paint takes its place.
                    let keep = 1.0 - part;
                    let fill = 1.0 - keep * bring[3];
                    for n in 0..4 {
                        bring[n] = bring[n] * keep + new[n] * fill;
                    }
                }
                let a = (c * d.alpha).min(1.0) * how.opacity * how.selection.map_or(1.0, |m| m.part(x, y));
                if a <= 0.0 {
                    return;
                }
                let mut out: F4 = std::array::from_fn(|n| lerp(here[n], bring[n], a));
                if how.alpha_lock {
                    let k = if out[3] > 0.0 { here[3] / out[3] } else { 0.0 };
                    out = [out[0] * k, out[1] * k, out[2] * k, here[3]];
                }
                let px = to_px(out);
                if tile.is_none() && px == [0; 4] {
                    return;
                }
                let t = tile.get_or_insert_with(|| std::sync::Arc::from(vec![[0; 4]; crate::tiles::AREA]));
                std::sync::Arc::make_mut(t)[i] = px;
                wrote = true;
            });
            if let Some(tile) = tile {
                layer.insert(k, tile);
            }
            if wrote {
                changed = changed.union(tile_rect(k));
            }
        }
        changed.intersect(d.rect())
    }
}

/// An S curve with the pressure of a real stroke, as RGBA bytes on nothing. For lists and the brush editor.
pub fn preview(brush: &Brush, color: Rgb, w: u32, h: u32) -> Vec<u8> {
    let area = IRect::new(0, 0, w as i32, h as i32);
    let mut b = brush.clone();
    // Large brushes are shown smaller. Their grain shrinks with them.
    let most = h as f32 * if b.scatter > 0.3 { 0.3 } else { 0.5 };
    if b.size > most {
        b.grain_scale = (b.grain_scale * (most / b.size).max(0.4)).max(0.1);
        b.size = most;
    }
    b.size = b.size.max(1.5);
    let mut stroke = Stroke::new(Brush { smoothing: 0.0, ..b.clone() }, color, 7, Vec::new());
    let pad = h as f32 * 0.3;
    let n = 48;
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let wave = (t * std::f32::consts::TAU).sin() * h as f32 * 0.18;
        stroke.add(Sample {
            p: p2(lerp(pad, w as f32 - pad, t), h as f32 / 2.0 - wave),
            pressure: (t * std::f32::consts::PI).sin().max(0.05).powf(0.7),
            t: i as f64 * 0.012,
        });
    }
    let mut paint = Pixels::default();
    let print = Print::new(&b);
    if stroke.finish() {
        paint = Pixels::default();
    }
    let dabs = stroke.take();
    stamp(&mut paint, &print, &dabs, &touched(&dabs, area), area);
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let p = from_px(paint.px(x, y));
            let c = crate::color::to_bytes(crate::color::unmultiply(p));
            out.extend([c[0], c[1], c[2], (p[3] * brush.opacity.max(0.35) * 255.0 + 0.5) as u8]);
        }
    }
    out
}
