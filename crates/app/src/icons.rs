//! The symbols, drawn for this program as short descriptions on a 24 × 24 grid:
//! `M x y` move, `L x y` line, `C x y x y x y` curve, `Z` close, `O x y r` ring, `D x y r` dot.

use eframe::egui::epaint::{CubicBezierShape, PathStroke};
use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2};

macro_rules! icons {
    ($($name:ident $data:literal)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Icon { $($name),* }
        impl Icon {
            #[cfg(test)]
            const ALL: &[Icon] = &[$(Icon::$name),*];
            const fn data(self) -> &'static str {
                match self { $(Icon::$name => $data),* }
            }
        }
    };
}

icons! {
    Brush "M 20 4 L 11.5 12.5 M 20 4 L 14 14.5 M 11.5 12.5 L 14 14.5 M 11.5 12.5 C 8 12 7 14 7 16 C 7 18 5.5 19 4 19 C 7 21 13 21 14 14.5"
    Eraser "M 14 4.5 L 20 10.5 L 11 19.5 L 7.5 19.5 L 3.5 15 Z M 9 9.5 L 15 15.5 M 11 19.5 L 20 19.5"
    Smudge "M 9 21 L 9 16 C 5 13 5 11 6.5 10.5 C 7.5 10 8.5 11 9.5 12 L 9.5 4.5 C 9.5 2.5 12.5 2.5 12.5 4.5 L 12.5 10 C 16 9.5 18.5 11 18.5 13 C 18.5 16 17 17 17 21"
    Transform "M 12 3 L 12 21 M 3 12 L 21 12 M 9.5 5.5 L 12 3 L 14.5 5.5 M 9.5 18.5 L 12 21 L 14.5 18.5 M 5.5 9.5 L 3 12 L 5.5 14.5 M 18.5 9.5 L 21 12 L 18.5 14.5"
    Liquify "M 3 8 C 7 4 9 12 13 8 C 16 5 18 6 21 8 M 3 13 C 7 9 9 17 13 13 C 16 10 18 11 21 13 M 3 18 C 7 14 9 22 13 18 C 16 15 18 16 21 18"
    Select "M 4 8 L 4 4 L 8 4 M 11 4 L 13 4 M 16 4 L 20 4 L 20 8 M 20 11 L 20 13 M 20 16 L 20 20 L 16 20 M 13 20 L 11 20 M 8 20 L 4 20 L 4 16 M 4 13 L 4 11"
    Ellipse "M 12 4 C 17 4 21 7.5 21 12 M 21 12 C 21 16.5 17 20 12 20 M 12 20 C 7 20 3 16.5 3 12 M 3 12 C 3 7.5 7 4 12 4"
    Lasso "M 8 17 C 1 14 3 5 12 5 C 21 5 23 14 15 16 C 12 17 9 17 8 17 M 8 17 C 6 15.5 4.5 17.5 6 19 C 7.5 20 9 18.5 8 17 M 6.5 19 L 5.5 21.5"
    Wand "M 4 20 L 14 10 M 17 3 L 17 6 M 17 11 L 17 14 M 11.5 8.5 L 14 8.5 M 19.5 8.5 L 22 8.5 M 13.5 5 L 15 6.5 M 19 10.5 L 20.5 12 M 20.5 5 L 19 6.5"
    Bucket "M 11 4 L 19 12 L 11.5 19.5 L 4 12 Z M 4 12 L 19 12 M 11 4 L 8.5 1.5 M 21 15 C 22.5 17.5 22.5 19.5 21 19.5 C 19.5 19.5 19.5 17.5 21 15"
    Shapes "M 3.5 13 L 12.5 13 L 12.5 21 L 3.5 21 Z M 8 10 L 12 3 L 16 10 Z O 17 16.5 4"
    Eyedropper "M 14 7 L 17 10 M 11.5 6.5 L 17.5 12.5 M 15 8.5 L 17.5 4.5 C 19 2.5 21.5 5 19.5 6.5 L 15.5 9 M 13.5 8.5 L 5 17 L 4 20 L 7 19 L 15.5 10.5"
    Image "M 3 5 L 21 5 L 21 19 L 3 19 Z O 8 10 1.7 M 3 17 L 9 13 L 12 15.5 L 16 11 L 21 16"
    Undo "M 8 4 L 4 8 L 8 12 M 4 8 L 14 8 C 22 8 22 19 14 19 L 8 19"
    Redo "M 16 4 L 20 8 L 16 12 M 20 8 L 10 8 C 2 8 2 19 10 19 L 16 19"
    Home "M 3.5 11 L 12 4 L 20.5 11 M 6 9 L 6 20 L 18 20 L 18 9 M 10 20 L 10 14 L 14 14 L 14 20"
    Layers "M 12 3.5 L 21 8 L 12 12.5 L 3 8 Z M 3 12 L 12 16.5 L 21 12 M 3 16 L 12 20.5 L 21 16"
    Palette "M 12 3.5 C 6 3.5 3 8 3 12 C 3 17 7 20.5 12 20.5 C 14.5 20.5 14 18 13.5 17 C 13 15.5 14 14.5 15.5 14.5 L 18 14.5 C 20 14.5 21 13 21 11 C 21 7 17 3.5 12 3.5 D 7.5 12 1.2 D 9.5 8 1.2 D 14 7.5 1.2 D 17.5 10.5 1.2"
    Precision "M 3 16 L 16 3 L 21 8 L 8 21 Z M 6 13 L 8 15 M 9 10 L 12 13 M 12 7 L 14 9 M 15 4 L 18 7"
    Plus "M 12 5 L 12 19 M 5 12 L 19 12"
    Trash "M 4 7 L 20 7 M 9 7 L 9 4 L 15 4 L 15 7 M 6 7 L 7 20 L 17 20 L 18 7 M 10 11 L 10.3 16.5 M 14 11 L 13.7 16.5"
    Folder "M 3 6 L 9.5 6 L 11.5 8.5 L 21 8.5 L 21 19 L 3 19 Z"
    Eye "M 2.5 12 C 6 5.5 18 5.5 21.5 12 C 18 18.5 6 18.5 2.5 12 Z O 12 12 2.8"
    EyeOff "M 2.5 12 C 4 15 7.5 17 12 17 C 16.5 17 20 15 21.5 12 M 6 16 L 4.5 18.5 M 12 17 L 12 20 M 18 16 L 19.5 18.5"
    Lock "M 5.5 11 L 18.5 11 L 18.5 20 L 5.5 20 Z M 8 11 L 8 8 C 8 3 16 3 16 8 L 16 11 D 12 15.5 1.2"
    Alpha "M 4 4 L 20 4 L 20 20 L 4 20 Z M 12 4 L 12 20 M 4 12 L 20 12 D 8 8 1.5 D 16 16 1.5"
    Clip "M 5 4 L 5 13 L 15 13 M 12 10 L 15 13 L 12 16 M 9 20 L 20 20 L 20 17"
    Mask "M 3.5 5 L 20.5 5 L 20.5 19 L 3.5 19 Z O 12 12 4"
    Reference "M 12 3 L 14.6 8.8 L 21 9.4 L 16.2 13.6 L 17.6 20 L 12 16.6 L 6.4 20 L 7.8 13.6 L 3 9.4 L 9.4 8.8 Z D 12 12.5 1.6"
    More "D 5 12 1.7 D 12 12 1.7 D 19 12 1.7"
    Search "O 10.5 10.5 6.5 M 15.5 15.5 L 20.5 20.5"
    Star "M 12 3 L 14.6 8.8 L 21 9.4 L 16.2 13.6 L 17.6 20 L 12 16.6 L 6.4 20 L 7.8 13.6 L 3 9.4 L 9.4 8.8 Z"
    Close "M 6 6 L 18 18 M 18 6 L 6 18"
    Gear "O 12 12 3.2 O 12 12 7 M 12 2.5 L 12 5 M 12 19 L 12 21.5 M 2.5 12 L 5 12 M 19 12 L 21.5 12 M 5.3 5.3 L 7 7 M 17 17 L 18.7 18.7 M 18.7 5.3 L 17 7 M 7 17 L 5.3 18.7"
    Export "M 12 15 L 12 3.5 M 8 7.5 L 12 3.5 L 16 7.5 M 5 12 L 5 20 L 19 20 L 19 12"
    Flip "M 12 3 L 12 5.5 M 12 8 L 12 10.5 M 12 13.5 L 12 16 M 12 18.5 L 12 21 M 9 6 L 9 18 L 3 18 Z M 15 6 L 15 18 L 21 18 Z"
    Rotate "M 19.5 12 C 19.5 22 4.5 22 4.5 12 C 4.5 4 14 3 18 8 M 18.5 3 L 18.3 8.3 L 13 8"
    Down "M 6 9.5 L 12 15.5 L 18 9.5"
    Right "M 9.5 6 L 15.5 12 L 9.5 18"
    Swap "M 7 8 L 19 8 M 16 5 L 19 8 L 16 11 M 17 16 L 5 16 M 8 13 L 5 16 L 8 19"
    Copy "M 8 8 L 20 8 L 20 20 L 8 20 Z M 16 8 L 16 4 L 4 4 L 4 16 L 8 16"
    Sliders "M 4 7 L 20 7 M 4 12 L 20 12 M 4 17 L 20 17 D 9 7 2.2 D 15 12 2.2 D 8 17 2.2"
    Save "M 4 4 L 16.5 4 L 20 7.5 L 20 20 L 4 20 Z M 8 4 L 8 9 L 15 9 L 15 4 M 7 20 L 7 13.5 L 17 13.5 L 17 20"
}

/// The curves have to be cut into lines first, so they are not longer than a few points here.
pub fn paint(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let k = rect.width().min(rect.height()) / 24.0;
    let origin = rect.center() - eframe::egui::vec2(12.0, 12.0) * k;
    let stroke = Stroke::new((1.55 * k).max(1.0), color);
    let mut words = icon.data().split_ascii_whitespace();
    let mut line: Vec<Pos2> = Vec::new();
    let mut shapes = Vec::new();
    let mut end = |line: &mut Vec<Pos2>, closed: bool| {
        if line.len() > 1 {
            let points = std::mem::take(line);
            shapes.push(if closed { Shape::closed_line(points, stroke) } else { Shape::line(points, stroke) });
        }
        line.clear();
    };
    let mut circles = Vec::new();
    while let Some(word) = words.next() {
        let mut number = || words.next().and_then(|w| w.parse::<f32>().ok()).unwrap_or(0.0);
        let mut point = || origin + eframe::egui::vec2(number(), number()) * k;
        match word {
            "M" => {
                end(&mut line, false);
                line.push(point());
            }
            "L" => line.push(point()),
            "C" => {
                let from = line.last().copied().unwrap_or_default();
                let curve = CubicBezierShape::from_points_stroke(
                    [from, point(), point(), point()],
                    false,
                    Color32::TRANSPARENT,
                    PathStroke::NONE,
                );
                line.extend((1..=8).map(|i| curve.sample(i as f32 / 8.0)));
            }
            "Z" => end(&mut line, true),
            _ => {
                end(&mut line, false);
                let (at, r) = (point(), number() * k);
                circles.push(if word == "D" {
                    Shape::circle_filled(at, r, color)
                } else {
                    Shape::circle_stroke(at, r, stroke)
                });
            }
        }
    }
    end(&mut line, false);
    p.extend(shapes);
    p.extend(circles);
}

/// The sign of the program: a brush stroke in the form of a D.
pub fn logo(p: &Painter, rect: Rect, back: Color32, front: Color32) {
    p.rect_filled(rect, rect.width() * 0.24, back);
    for q in d_shape() {
        let points =
            q.iter().map(|(x, y)| pos2(rect.left() + x * rect.width(), rect.top() + y * rect.height())).collect();
        p.add(Shape::convex_polygon(points, front, Stroke::NONE));
    }
}

/// Four-sided pieces that together make the D, thick and thin like a brush. From 0 to 1.
pub fn d_shape() -> Vec<[(f32, f32); 4]> {
    let mut middle: Vec<(f32, f32, f32)> = Vec::new();
    for i in 0..=8 {
        let t = i as f32 / 8.0;
        middle.push((0.36 - 0.02 * t, 0.24 + 0.53 * t, 0.035 + 0.03 * t));
    }
    let start = middle.len();
    for i in 0..=22 {
        let t = i as f32 / 22.0;
        let a = std::f32::consts::PI * (0.62 - 1.24 * t);
        middle.push((0.40 + 0.33 * a.cos().max(-0.4), 0.505 + 0.275 * a.sin(), 0.068 - 0.045 * t));
    }
    let pieces = |line: &[(f32, f32, f32)]| {
        let side = |i: usize| {
            let (a, b) = (line[i.saturating_sub(1)], line[(i + 1).min(line.len() - 1)]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let n = dx.hypot(dy).max(1e-6);
            let (x, y, r) = line[i];
            [(x - dy / n * r, y + dx / n * r), (x + dy / n * r, y - dx / n * r)]
        };
        (1..line.len()).map(|i| (side(i - 1), side(i))).map(|(a, b)| [a[0], a[1], b[1], b[0]]).collect::<Vec<_>>()
    };
    let mut out = pieces(&middle[..start]);
    out.extend(pieces(&middle[start..]));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_symbol_is_written_correctly() {
        for icon in Icon::ALL {
            let mut left = 0;
            for w in icon.data().split_ascii_whitespace() {
                let need = match w {
                    "M" | "L" => 2,
                    "C" => 6,
                    "O" | "D" => 3,
                    "Z" => 0,
                    n => {
                        assert!((0.0..=24.0).contains(&n.parse::<f32>().unwrap()), "{icon:?} {n}");
                        left -= 1;
                        continue;
                    }
                };
                assert_eq!(left, 0, "{icon:?} before {w}");
                left = need;
            }
            assert_eq!(left, 0, "{icon:?}");
        }
    }
}
