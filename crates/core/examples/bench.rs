//! Measures the engine: `cargo run --release -p sketchcraft-core --example bench`. Prints a table for
//! docs/PERFORMANCE_BENCHMARKS.md. Each number is the middle one of several runs.

use sketchcraft_core::blend::Blend;
use sketchcraft_core::brush::Brush;
use sketchcraft_core::compose::{on_view, picture, view};
use sketchcraft_core::doc::Document;
use sketchcraft_core::edit::{Editor, Tool};
use sketchcraft_core::fill::{Paint, Search};
use sketchcraft_core::format;
use sketchcraft_core::geom::p2;
use sketchcraft_core::presets;
use sketchcraft_core::stroke::Sample;
use sketchcraft_core::warp::Quality;
use std::hint::black_box;
use std::time::Instant;

const SIDE: u32 = 4000;

fn middle(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn measure<T>(name: &str, runs: usize, mut f: impl FnMut() -> T) {
    let times = (0..runs).map(|_| {
        let start = Instant::now();
        black_box(f());
        start.elapsed().as_secs_f64() * 1000.0
    });
    println!("| {name} | {:.1} ms |", middle(times.collect()));
}

fn at(i: usize, n: usize) -> Sample {
    let t = i as f32 / n as f32;
    let y = SIDE as f32 * (0.5 + 0.3 * (t * 9.0).sin());
    Sample { p: p2(SIDE as f32 * (0.1 + 0.8 * t), y), pressure: 0.4 + 0.5 * (t * 5.0).sin().abs(), t: i as f64 / 240.0 }
}

/// Refreshes what changed on a screen that shows the whole drawing, as the program does.
fn show(e: &mut Editor) {
    const LEVEL: u32 = 2;
    let changed = e.take_dirty();
    black_box(view(e.doc(), LEVEL, on_view(changed, LEVEL)));
}

/// The time for one frame of a stroke: four samples of a pen, painted and put together with all layers.
/// Then the time after the pen is up, when brushes with a thin end paint the stroke again.
fn stroke(e: &mut Editor, name: &str, brush: &Brush) {
    const N: usize = 240;
    e.begin_stroke(Tool::Paint, brush, [0.1, 0.4, 0.8], at(0, N)).unwrap();
    show(e);
    let mut times = vec![];
    for i in (1..N).step_by(4) {
        let samples: Vec<Sample> = (i..i + 4).map(|k| at(k, N)).collect();
        let start = Instant::now();
        e.extend_stroke(&samples);
        show(e);
        times.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    let start = Instant::now();
    e.end_stroke();
    show(e);
    let end = start.elapsed().as_secs_f64() * 1000.0;
    let worst = times.iter().copied().fold(0.0, f64::max);
    println!("| {name}, {} px | {:.1} ms, worst {worst:.1} ms, end {end:.1} ms |", brush.size, middle(times));
}

fn main() {
    let all = presets::brushes();
    let get = |name: &str, size: f32| Brush { size, ..all.iter().find(|b| b.name == name).unwrap().clone() };
    let mut e = Editor::new(Document::new(SIDE, SIDE, 300.0, Some([1.0; 3])));
    let modes = Blend::GROUPS.concat();
    for i in 0..10 {
        if i > 0 {
            e.add_layer().unwrap();
        }
        let color = [i as f32 / 10.0, 0.5, 1.0 - i as f32 / 10.0];
        let n = 60;
        e.begin_stroke(Tool::Paint, &get("Flat gouache", 500.0), color, at(i, n)).unwrap();
        let rest: Vec<Sample> = (i + 1..n).map(|k| at(k, n)).collect();
        e.extend_stroke(&rest);
        e.end_stroke();
        let id = e.state().active;
        e.set_props(id, "", false, |p| p.blend = modes[i * 2]).unwrap();
    }
    e.take_dirty();
    println!(
        "Drawing: {SIDE} x {SIDE}, 10 painted layers with different blend modes, {} threads\n",
        rayon::current_num_threads()
    );
    println!("| What | Time |\n| --- | --- |");
    stroke(&mut e, "Frame of a stroke: Studio liner", &get("Studio liner", 12.0));
    stroke(&mut e, "Frame of a stroke: Soft round", &get("Soft round", 100.0));
    stroke(&mut e, "Frame of a stroke: Flat gouache", &get("Flat gouache", 200.0));
    stroke(&mut e, "Frame of a stroke: Soft round", &get("Soft round", 800.0));
    stroke(&mut e, "Frame of a stroke: Bristle mixer", &get("Bristle mixer", 100.0));
    measure("Put the whole drawing together", 5, || picture(e.doc(), e.doc().rect()));
    measure("Undo and redo", 9, || (e.undo(), e.redo()));
    measure("Fill the drawing", 3, || {
        let how = Search { tolerance: 0.1, contiguous: true, gap: 0.0, grow: 0.0 };
        e.fill(p2(20.0, 20.0), how, true, Paint::Solid([0.9; 3], 1.0)).unwrap();
        e.undo()
    });
    measure("Transform a layer, preview", 5, || {
        let b = e.begin_transform().unwrap();
        let (x, y, w, h) = (b.x0 as f32, b.y0 as f32, b.w() as f32, b.h() as f32);
        e.set_transform([p2(x + 50.0, y), p2(x + w, y + 90.0), p2(x + w, y + h), p2(x, y + h)], Quality::Fast);
        e.cancel();
    });
    let bytes = format::to_bytes(e.doc());
    measure("Save (without the disk)", 3, || format::to_bytes(e.doc()));
    measure("Open (without the disk)", 3, || format::from_bytes(&bytes).unwrap());
    println!("\nSize of the file: {:.1} MB", bytes.len() as f64 / 1e6);
}
