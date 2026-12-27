//! Compares strokes with pictures that a person looked at and accepted.
//! After a change that is meant to look different: `SKETCHCRAFT_BLESS=1 cargo test -p sketchcraft-core --test golden`,
//! then look at the new pictures before they are committed.

use sketchcraft_core::image_io::{from_rgba8, open, png8};
use sketchcraft_core::presets::brushes;
use sketchcraft_core::stroke::preview;
use std::path::PathBuf;

const W: u32 = 300;
const H: u32 = 72;

#[test]
fn brushes_look_as_accepted() {
    let list = brushes();
    let columns = 3;
    let rows = (list.len() as u32).div_ceil(columns);
    let (w, h) = (W * columns, H * rows);
    let mut sheet = vec![255u8; (w * h * 4) as usize];
    for (i, b) in list.iter().enumerate() {
        let (cx, cy) = (i as u32 % columns * W, i as u32 / columns * H);
        for (j, p) in preview(b, [0.1, 0.35, 0.45], W, H).chunks(4).enumerate() {
            let (x, y) = (cx + j as u32 % W, cy + j as u32 / W);
            let o = ((y * w + x) * 4) as usize;
            let a = p[3] as f32 / 255.0;
            (0..3).for_each(|c| sheet[o + c] = (p[c] as f32 * a + 255.0 * (1.0 - a)).round() as u8);
        }
    }
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/brushes.png");
    if std::env::var_os("SKETCHCRAFT_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, png8(&sheet, w, h, 72.0).unwrap()).unwrap();
        return;
    }
    let file = std::fs::read(&path).expect("the accepted picture is part of the repository");
    let (gw, gh, want, _) = open(&file).unwrap();
    assert_eq!((gw, gh), (w, h), "brushes were added or removed: look at them and accept them");
    let have = from_rgba8(w, h, &sheet);
    for (i, b) in list.iter().enumerate() {
        let (cx, cy) = (i as u32 % columns * W, i as u32 / columns * H);
        let mut sum = 0.0;
        for y in cy..cy + H {
            for x in cx..cx + W {
                let (a, b) = (want.px(x as i32, y as i32), have.px(x as i32, y as i32));
                sum += (0..3).map(|c| (a[c] as f64 - b[c] as f64).abs() / 65535.0).sum::<f64>();
            }
        }
        let mean = sum / (W * H * 3) as f64;
        assert!(mean < 0.002, "{} looks different: {mean}", b.name);
    }
}
