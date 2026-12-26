//! Fills polygons with exact coverage at the edges.

use crate::geom::{IRect, P2, p2};
use crate::mask::Mask;

/// Collects the signed area that edges cover in each pixel. Summing up a row then gives the coverage.
struct Canvas {
    w: usize,
    h: usize,
    acc: Vec<f32>,
}

impl Canvas {
    fn line(&mut self, a: P2, b: P2) {
        if a.y == b.y {
            return;
        }
        let (dir, a, b) = if a.y < b.y { (1.0, a, b) } else { (-1.0, b, a) };
        let slope = (b.x - a.x) / (b.y - a.y);
        let mut x = if a.y < 0.0 { a.x - a.y * slope } else { a.x };
        let last = (b.y.ceil().max(0.0) as usize).min(self.h);
        for y in a.y.max(0.0) as usize..last {
            let dy = (y as f32 + 1.0).min(b.y) - (y as f32).max(a.y);
            let next = x + slope * dy;
            let d = dy * dir;
            let (x0, x1) = if x < next { (x, next) } else { (next, x) };
            x = next;
            // An edge to the left counts for the whole row, one to the right not at all.
            let far = self.w as f32;
            let (x0, x1) = (x0.clamp(0.0, far), x1.clamp(0.0, far));
            let row = &mut self.acc[y * (self.w + 2)..][..self.w + 2];
            let (first, end) = (x0 as usize, x1.ceil() as usize);
            if end <= first + 1 {
                let mid = (x0 + x1) / 2.0 - first as f32;
                row[first] += d * (1.0 - mid);
                row[first + 1] += d * mid;
            } else {
                let s = 1.0 / (x1 - x0);
                let head = 1.0 - (x0 - first as f32);
                let a0 = 0.5 * s * head * head;
                let tail = x1 - end as f32 + 1.0;
                let am = 0.5 * s * tail * tail;
                row[first] += d * a0;
                if end == first + 2 {
                    row[first + 1] += d * (1.0 - a0 - am);
                } else {
                    let a1 = s * (1.5 - (x0 - first as f32));
                    row[first + 1] += d * (a1 - a0);
                    row[first + 2..end - 1].iter_mut().for_each(|v| *v += d * s);
                    let a2 = a1 + (end - first - 3) as f32 * s;
                    row[end - 1] += d * (1.0 - a2 - am);
                }
                row[end] += d * am;
            }
        }
    }
}

/// Each part is a closed line. Where parts with the same direction overlap, the result is one area.
pub fn fill(w: u32, h: u32, parts: &[Vec<P2>], smooth: bool) -> Mask {
    let mut mask = Mask::new(w, h, 0);
    let area = IRect::around(parts.iter().flatten().copied()).intersect(mask.rect());
    if area.is_empty() {
        return mask;
    }
    let (cw, ch) = (area.w() as usize, area.h() as usize);
    let mut c = Canvas { w: cw, h: ch, acc: vec![0.0; (cw + 2) * ch] };
    let origin = p2(area.x0 as f32, area.y0 as f32);
    for part in parts.iter().filter(|p| p.iter().all(|p| p.is_finite())) {
        for (i, a) in part.iter().enumerate() {
            c.line(*a - origin, part[(i + 1) % part.len()] - origin);
        }
    }
    for y in 0..ch {
        let mut sum = 0.0;
        let row = &mut mask.data[(area.y0 as usize + y) * w as usize + area.x0 as usize..][..cw];
        for (v, a) in row.iter_mut().zip(&c.acc[y * (cw + 2)..]) {
            sum += a;
            let cover = sum.abs().min(1.0);
            *v = if smooth {
                (cover * 255.0 + 0.5) as u8
            } else if cover >= 0.5 {
                255
            } else {
                0
            };
        }
    }
    mask
}

/// The area that a round pen of this width covers along a line, as parts for [`fill`].
pub fn outline(line: &[P2], closed: bool, width: f32) -> Vec<Vec<P2>> {
    let r = width / 2.0;
    let n = ((r * 3.0) as usize).clamp(8, 96);
    let circle = |c: P2| -> Vec<P2> {
        (0..n).map(|i| c + p2(r, 0.0).rot(i as f32 / n as f32 * std::f32::consts::TAU)).collect()
    };
    let mut parts: Vec<_> = line.iter().map(|p| circle(*p)).collect();
    let pairs = line.windows(2).map(|w| (w[0], w[1]));
    let last = line.last().zip(line.first()).filter(|_| closed && line.len() > 2).map(|(a, b)| (*a, *b));
    for (a, b) in pairs.chain(last).filter(|(a, b)| a.dist(*b) > 1e-4) {
        let d = (b - a) * (r / a.dist(b));
        let side = p2(d.y, -d.x);
        parts.push(vec![a + side, b + side, b - side, a - side]);
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(m: &Mask) -> f32 {
        m.data.iter().map(|v| *v as f32 / 255.0).sum()
    }

    #[test]
    fn exact_areas() {
        let square = |a: f32, b: f32| vec![p2(a, a), p2(b, a), p2(b, b), p2(a, b)];
        assert!((area(&fill(50, 50, &[square(10.25, 20.75)], true)) - 110.25).abs() < 0.2);
        let tri = vec![p2(0.0, 0.0), p2(40.0, 0.0), p2(0.0, 30.0)];
        assert!((area(&fill(50, 50, &[tri], true)) - 600.0).abs() < 1.0);
        // Partly outside of the canvas on every side.
        assert_eq!(area(&fill(50, 50, &[square(-20.0, 90.0)], true)), 2500.0);
        assert!((area(&fill(50, 50, &[square(-20.0, 10.0)], true)) - 100.0).abs() < 1e-3);
        assert_eq!(area(&fill(50, 50, &[], true)), 0.0);
    }

    #[test]
    fn overlaps_and_either_direction() {
        let a = vec![p2(5., 5.), p2(25., 5.), p2(25., 25.), p2(5., 25.)];
        let mut b = a.clone();
        assert_eq!(area(&fill(50, 50, &[a.clone(), a.clone()], true)), 400.0);
        b.reverse();
        assert_eq!(area(&fill(50, 50, &[b], true)), 400.0);
    }

    #[test]
    fn pen_lines() {
        let m = fill(100, 100, &outline(&[p2(20., 50.), p2(80., 50.)], false, 10.0), true);
        let want = 600.0 + std::f32::consts::PI * 25.0;
        assert!((area(&m) - want).abs() < 6.0, "{} {want}", area(&m));
        assert_eq!((m.part(50, 50), m.part(50, 57)), (1.0, 0.0));
    }

    #[test]
    fn hard_edges() {
        let tri = vec![p2(0.0, 0.0), p2(40.0, 0.0), p2(0.0, 30.0)];
        assert!(fill(50, 50, &[tri], false).data.iter().all(|v| *v == 0 || *v == 255));
    }
}
