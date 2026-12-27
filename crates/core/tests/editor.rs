//! The editor as a person uses it: strokes, layers, selections, and undo after each of them.

use sketchcraft_core::blend::Blend;
use sketchcraft_core::brush::Brush;
use sketchcraft_core::compose::picture;
use sketchcraft_core::doc::{Content, Document};
use sketchcraft_core::edit::{Editor, Place, Tool, Turn};
use sketchcraft_core::fill::{Paint, Search};
use sketchcraft_core::geom::{IRect, P2, p2};
use sketchcraft_core::liquify::Mode;
use sketchcraft_core::mask::{Combine, Mask};
use sketchcraft_core::precision::SymmetryKind;
use sketchcraft_core::raster::fill;
use sketchcraft_core::stroke::{Print, Sample, Stroke, stamp, touched};
use sketchcraft_core::tiles::Pixels;
use sketchcraft_core::warp::Quality;

const RED: [f32; 3] = [1.0, 0.0, 0.0];
const BLUE: [f32; 3] = [0.0, 0.0, 1.0];

fn editor() -> Editor {
    Editor::new(Document::new(300, 200, 72.0, Some([1.0; 3])))
}

fn hard(size: f32) -> Brush {
    Brush { size, smoothing: 0.0, ..Brush::default() }
}

fn stroke(e: &mut Editor, tool: Tool, b: &Brush, color: [f32; 3], points: &[P2]) {
    let s = |i: usize| Sample { p: points[i], pressure: 1.0, t: i as f64 * 0.01 };
    e.begin_stroke(tool, b, color, s(0)).unwrap();
    (1..points.len()).for_each(|i| e.extend_stroke(&[s(i)]));
    e.end_stroke();
}

fn look(e: &Editor) -> Vec<[u16; 4]> {
    picture(e.doc(), e.doc().rect()).into_iter().map(sketchcraft_core::color::to_px).collect()
}

fn pixel(e: &Editor, x: i32, y: i32) -> [f32; 3] {
    let p = picture(e.doc(), IRect::new(x, y, x + 1, y + 1))[0];
    [p[0], p[1], p[2]].map(|v| (v * 100.0).round() / 100.0)
}

fn square(e: &Editor, a: f32, b: f32) -> Mask {
    fill(e.doc().width, e.doc().height, &[vec![p2(a, a), p2(b, a), p2(b, b), p2(a, b)]], true)
}

/// Does something, and checks that undo and redo bring back exactly what was there.
fn undoable(e: &mut Editor, what: &str, act: impl FnOnce(&mut Editor)) {
    let (before, steps) = (look(e), e.steps().0);
    act(e);
    let after = look(e);
    assert_eq!(e.steps().0, steps + 1, "{what} is one step");
    assert!(e.undo());
    assert!(look(e) == before, "undo of {what}");
    assert!(e.redo());
    assert!(look(e) == after, "redo of {what}");
}

#[test]
fn a_stroke_has_no_gaps_and_the_right_width() {
    let mut e = editor();
    stroke(&mut e, Tool::Paint, &hard(20.0), RED, &[p2(30., 100.), p2(150., 100.), p2(270., 100.)]);
    for x in 30..270 {
        for y in [91, 100, 108] {
            assert_eq!(pixel(&e, x, y), RED, "{x} {y}");
        }
        assert_eq!(pixel(&e, x, 88), [1.0; 3]);
        assert_eq!(pixel(&e, x, 111), [1.0; 3]);
    }
}

#[test]
fn fast_curves_are_round() {
    // A quarter circle that is reported at only 5 places.
    let at = |i: i32| p2(150.0, 180.0) + p2(0.0, -120.0).rot(i as f32 / 4.0 * std::f32::consts::FRAC_PI_2);
    let mut e = editor();
    stroke(&mut e, Tool::Paint, &hard(6.0), RED, &(0..5).map(at).collect::<Vec<_>>());
    for i in 1..40 {
        let p = p2(150.0, 180.0) + p2(0.0, -118.5).rot(i as f32 / 40.0 * std::f32::consts::FRAC_PI_2);
        assert!(pixel(&e, p.x as i32, p.y as i32)[1] < 0.5, "{i} {p:?}");
    }
}

#[test]
fn opacity_limits_a_stroke_but_not_two() {
    let mut e = editor();
    let b = Brush { opacity: 0.5, ..hard(20.0) };
    // Back and forth in one stroke does not add up.
    stroke(&mut e, Tool::Paint, &b, [0.0; 3], &[p2(50., 100.), p2(150., 100.), p2(50., 100.)]);
    assert_eq!(pixel(&e, 100, 100), [0.5; 3]);
    stroke(&mut e, Tool::Paint, &b, [0.0; 3], &[p2(50., 100.), p2(150., 100.)]);
    assert_eq!(pixel(&e, 100, 100), [0.25; 3]);
}

#[test]
fn pressure_changes_the_width() {
    let mut e = editor();
    let b = Brush { pressure_size: 1.0, ..hard(40.0) };
    let s = |x: f32, pressure| Sample { p: p2(x, 100.0), pressure, t: x as f64 / 1000.0 };
    e.begin_stroke(Tool::Paint, &b, RED, s(20.0, 0.1)).unwrap();
    (1..=26).for_each(|i| e.extend_stroke(&[s(20.0 + i as f32 * 10.0, i as f32 / 26.0)]));
    e.end_stroke();
    let width = |x: i32| (0..200).filter(|y| pixel(&e, x, *y) != [1.0; 3]).count();
    assert!(width(60) < 12 && width(150) > 14 && width(150) < 28 && width(260) > 34);
}

#[test]
fn tapers_are_thin_at_both_ends_without_pressure() {
    let mut e = editor();
    let b = Brush { taper_in: 3.0, taper_out: 3.0, ..hard(20.0) };
    stroke(&mut e, Tool::Paint, &b, RED, &(0..=24).map(|i| p2(30.0 + i as f32 * 10.0, 100.0)).collect::<Vec<_>>());
    let width = |x: i32| (0..200).filter(|y| pixel(&e, x, *y) != [1.0; 3]).count();
    assert!(width(34) < 12 && width(266) < 12 && width(150) >= 20, "{} {} {}", width(34), width(266), width(150));
}

#[test]
fn strokes_are_the_same_every_time_and_however_they_arrive() {
    let b = sketchcraft_core::presets::brushes().into_iter().find(|b| b.name == "Confetti").unwrap();
    let points: Vec<_> =
        (0..40).map(|i| Sample { p: p2(20.0 + i as f32 * 6.0, 100.0), pressure: 0.8, t: i as f64 * 0.008 }).collect();
    let run = |size: usize| {
        let mut e = editor();
        e.begin_stroke(Tool::Paint, &b, RED, points[0]).unwrap();
        points[1..].chunks(size).for_each(|c| e.extend_stroke(c));
        e.end_stroke();
        look(&e)
    };
    assert!(run(1) == run(7) && run(1) == run(100));
}

#[test]
fn a_thin_end_is_the_same_as_painting_everything_again() {
    let b = Brush { taper_in: 1.0, taper_out: 3.0, flow: 0.4, smoothing: 0.3, ..hard(14.0) };
    let points: Vec<_> = (0..60)
        .map(|i| {
            let t = i as f32 / 59.0;
            // A loop, so that the end crosses the beginning.
            Sample {
                p: p2(150.0 + 120.0 * (t * 9.0).cos(), 100.0 + 70.0 * (t * 7.0).sin()),
                pressure: 0.7,
                t: i as f64 * 0.008,
            }
        })
        .collect();
    let mut e = editor();
    e.begin_stroke(Tool::Paint, &b, RED, points[0]).unwrap();
    points[1..].chunks(3).for_each(|c| e.extend_stroke(c));
    let before = look(&e);
    e.end_stroke();
    assert!(before != look(&e), "the end got thin");

    let mut fresh = Stroke::new(b.clone(), RED, 1, vec![]);
    points.iter().for_each(|s| fresh.add(*s));
    fresh.finish();
    let (dabs, area) = (fresh.take(), e.doc().rect());
    let mut pixels = Pixels::default();
    stamp(&mut pixels, &Print::new(&b), &dabs, &touched(&dabs, area), area);
    let painted = e.doc().find(e.state().active).unwrap().pixels().unwrap();
    for (x, y) in (0..200).flat_map(|y| (0..300).map(move |x| (x, y))) {
        assert_eq!(painted.px(x, y), pixels.px(x, y), "{x} {y}");
    }
}

#[test]
fn painting_respects_selection_lock_and_transparency() {
    let mut e = editor();
    let m = square(&e, 50.0, 100.0);
    e.select("Select", m, Combine::Replace).unwrap();
    stroke(&mut e, Tool::Paint, &hard(30.0), RED, &[p2(10., 75.), p2(290., 75.)]);
    assert_eq!((pixel(&e, 75, 75), pixel(&e, 40, 75), pixel(&e, 110, 75)), (RED, [1.0; 3], [1.0; 3]));
    e.deselect().unwrap();
    let id = e.state().active;
    e.set_props(id, "Lock transparency", false, |p| p.alpha_lock = true).unwrap();
    stroke(&mut e, Tool::Paint, &hard(30.0), BLUE, &[p2(10., 75.), p2(290., 75.)]);
    assert_eq!((pixel(&e, 75, 75), pixel(&e, 40, 75)), (BLUE, [1.0; 3]));
    let first = Sample { p: p2(5., 5.), pressure: 1.0, t: 0.0 };
    assert!(e.begin_stroke(Tool::Erase, &hard(5.0), RED, first).is_err());
    e.set_props(id, "Lock", false, |p| p.locked = true).unwrap();
    assert!(e.begin_stroke(Tool::Paint, &hard(5.0), RED, first).is_err());
    assert!(!e.is_live());
}

#[test]
fn symmetry_paints_every_copy() {
    let mut e = editor();
    e.symmetry.kind = SymmetryKind::Both;
    stroke(&mut e, Tool::Paint, &hard(10.0), RED, &[p2(40., 30.), p2(60., 30.)]);
    for (x, y) in [(50, 30), (250, 30), (50, 170), (250, 170)] {
        assert_eq!(pixel(&e, x, y), RED, "{x} {y}");
    }
    assert!(e.undo());
    assert_eq!(pixel(&e, 250, 170), [1.0; 3], "all copies are one step");
}

#[test]
fn smudge_carries_and_mixer_blends() {
    let mut e = editor();
    let m = square(&e, 50.0, 100.0);
    e.paint_area("Square", &m, Paint::Solid(RED, 1.0), Blend::Normal).unwrap();
    undoable(&mut e, "smudge", |e| {
        stroke(e, Tool::Smudge(0.95), &hard(20.0), BLUE, &[p2(80., 75.), p2(130., 75.)]);
    });
    let c = pixel(&e, 115, 75);
    assert!(c[0] > 0.95 && c[1] < 0.8 && c[2] < 0.8, "red is carried out of the square: {c:?}");
    undoable(&mut e, "mixer", |e| {
        stroke(e, Tool::Paint, &Brush { mix: 0.5, ..hard(20.0) }, BLUE, &[p2(60., 60.), p2(90., 60.)]);
    });
    let c = pixel(&e, 80, 60);
    assert!(c[0] > 0.2 && c[2] > 0.25, "both colors are there: {c:?}");
    let c = pixel(&e, 200, 150);
    assert_eq!(c, [1.0; 3]);
    stroke(&mut e, Tool::Paint, &Brush { mix: 0.9, ..hard(20.0) }, BLUE, &[p2(180., 150.), p2(220., 150.)]);
    assert_eq!(pixel(&e, 200, 150), BLUE, "without paint to mix with it paints");
}

#[test]
fn straight_lines_replace_the_stroke() {
    let mut e = editor();
    let s = |x: f32, y: f32, t: f64| Sample { p: p2(x, y), pressure: 1.0, t };
    e.begin_stroke(Tool::Paint, &hard(10.0), RED, s(20.0, 20.0, 0.0)).unwrap();
    for i in 0..20 {
        e.replace_stroke(&[s(20.0, 20.0, 0.0), s(20.0, 20.0 + i as f32 * 8.0, 0.1)]);
    }
    e.replace_stroke(&[s(20.0, 20.0, 0.0), s(200.0, 20.0, 0.1)]);
    e.end_stroke();
    assert_eq!((pixel(&e, 100, 20), pixel(&e, 20, 100)), (RED, [1.0; 3]), "older lines are gone");
    assert_eq!(e.steps().0, 1);
}

#[test]
fn layer_operations_can_be_undone() {
    let mut e = editor();
    let m = square(&e, 50.0, 100.0);
    undoable(&mut e, "fill", |e| e.paint_area("Square", &m, Paint::Solid(RED, 1.0), Blend::Normal).unwrap());
    undoable(&mut e, "new layer", |e| e.add_layer().unwrap());
    let top = e.state().active;
    let m = square(&e, 75.0, 150.0);
    undoable(&mut e, "blue", |e| e.paint_area("Square", &m, Paint::Solid(BLUE, 0.5), Blend::Normal).unwrap());
    undoable(&mut e, "blend mode", |e| e.set_props(top, "Blend", false, |p| p.blend = Blend::Multiply).unwrap());
    assert_eq!(pixel(&e, 80, 80), [0.5, 0.0, 0.0]);
    undoable(&mut e, "duplicate", |e| e.duplicate_layers().unwrap());
    undoable(&mut e, "down", |e| e.shift_layer(false).unwrap());
    undoable(&mut e, "delete", |e| e.delete_layers().unwrap());
    undoable(&mut e, "group", |e| e.group_layers().unwrap());
    undoable(&mut e, "ungroup", |e| e.ungroup().unwrap());
    let shown = look(&e);
    undoable(&mut e, "flatten", |e| e.flatten().unwrap());
    let worst = shown.iter().flatten().zip(look(&e).iter().flatten()).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    assert!(worst <= 3, "{worst}");
    while e.undo() {}
    assert!(look(&e).iter().all(|p| *p == [65535; 4]));
    assert_eq!(e.doc().flat().len(), 1);
}

#[test]
fn merging_does_not_change_the_picture() {
    let mut e = editor();
    let m = square(&e, 50.0, 100.0);
    e.paint_area("a", &m, Paint::Solid(RED, 0.6), Blend::Normal).unwrap();
    e.add_layer().unwrap();
    let m = square(&e, 75.0, 150.0);
    e.paint_area("b", &m, Paint::Solid(BLUE, 0.7), Blend::Normal).unwrap();
    let top = e.state().active;
    e.set_props(top, "Opacity", false, |p| p.opacity = 0.5).unwrap();
    let before = look(&e);
    undoable(&mut e, "merge", |e| e.merge().unwrap());
    assert_eq!(e.doc().layers.len(), 1);
    let worst = before.iter().flatten().zip(look(&e).iter().flatten()).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    assert!(worst <= 3, "{worst}");
    assert!(e.merge().is_err(), "nothing below");
}

#[test]
fn groups_and_moving() {
    let mut e = editor();
    e.add_layer().unwrap();
    e.add_layer().unwrap();
    let ids: Vec<_> = e.doc().layers.iter().map(|l| l.id).collect();
    e.choose(ids[0], false);
    e.choose(ids[2], true);
    e.group_layers().unwrap();
    let order = |e: &Editor| e.doc().flat().iter().map(|(d, l)| (*d, l.id)).collect::<Vec<_>>();
    let group = e.state().active;
    assert_eq!(order(&e), [(0, ids[1]), (1, ids[0]), (1, ids[2]), (0, group)]);
    e.move_layer(ids[1], Place::Into(group)).unwrap();
    assert_eq!(order(&e), [(1, ids[0]), (1, ids[2]), (1, ids[1]), (0, group)]);
    // A group around everything in a group stays in that group.
    e.choose(ids[0], false);
    e.choose(ids[1], true);
    e.choose(ids[2], true);
    e.group_layers().unwrap();
    let inner = e.state().active;
    assert_eq!(order(&e), [(2, ids[0]), (2, ids[2]), (2, ids[1]), (1, inner), (0, group)]);
    assert!(e.move_layer(group, Place::Into(inner)).is_err());
    assert!(e.move_layer(group, Place::Above(group)).is_err());
    e.move_layer(ids[2], Place::Above(group)).unwrap();
    assert_eq!(order(&e).last(), Some(&(0, ids[2])));
    e.choose(group, false);
    e.delete_layers().unwrap();
    assert_eq!(order(&e), [(0, ids[2])]);
    e.delete_layers().unwrap();
    assert_eq!(e.doc().layers.len(), 1, "a drawing always has a layer");
}

#[test]
fn slider_changes_become_one_step() {
    let mut e = editor();
    let id = e.state().active;
    (0..10).for_each(|i| e.set_props(id, "Opacity", true, |p| p.opacity = i as f32 / 10.0).unwrap());
    assert_eq!(e.steps().0, 1);
    e.seal();
    e.set_props(id, "Opacity", true, |p| p.opacity = 0.3).unwrap();
    assert_eq!(e.steps().0, 2);
    e.undo();
    assert_eq!(e.active().unwrap().props.opacity, 0.9);
    e.undo();
    assert_eq!(e.active().unwrap().props.opacity, 1.0);
}

#[test]
fn masks() {
    let mut e = editor();
    e.fill_selection("Fill", Paint::Solid(RED, 1.0)).unwrap();
    let m = square(&e, 50.0, 100.0);
    e.select("Select", m, Combine::Replace).unwrap();
    undoable(&mut e, "mask", |e| e.add_mask().unwrap());
    assert_eq!((pixel(&e, 75, 75), pixel(&e, 20, 20)), (RED, [1.0; 3]));
    assert!(e.state().on_mask && e.state().selection.is_none());
    undoable(&mut e, "reveal", |e| stroke(e, Tool::Erase, &hard(20.0), BLUE, &[p2(20., 20.), p2(30., 20.)]));
    assert_eq!(pixel(&e, 20, 20), RED);
    undoable(&mut e, "hide", |e| stroke(e, Tool::Paint, &hard(20.0), BLUE, &[p2(75., 75.), p2(76., 75.)]));
    assert_eq!(pixel(&e, 75, 75), [1.0; 3]);
    undoable(&mut e, "invert", |e| e.invert_mask().unwrap());
    assert_eq!(pixel(&e, 75, 75), RED);
    let shown = look(&e);
    undoable(&mut e, "apply", |e| e.apply_mask().unwrap());
    assert!(look(&e) == shown && e.active().unwrap().mask.is_none());
    assert!(e.delete_mask().is_err());
}

#[test]
fn moving_a_layer_and_a_selection() {
    let mut e = editor();
    let m = square(&e, 50.0, 100.0);
    e.paint_area("a", &m, Paint::Solid(RED, 1.0), Blend::Normal).unwrap();
    undoable(&mut e, "move", |e| {
        let r = e.begin_transform().unwrap();
        assert_eq!(r, IRect::new(50, 50, 100, 100));
        assert!(e.set_transform(r.corners().map(|p| p + p2(100.0, 20.0)), Quality::Fast));
        e.end_transform();
    });
    assert_eq!((pixel(&e, 75, 75), pixel(&e, 175, 95)), ([1.0; 3], RED));
    // Only the left half, turned to twice its width.
    let mut left = Mask::new(300, 200, 0);
    (0..200).for_each(|y| (0..175).for_each(|x| left.data[y * 300 + x] = 255));
    e.select("Select", left, Combine::Replace).unwrap();
    let r = e.begin_transform().unwrap();
    assert_eq!(r, IRect::new(150, 70, 175, 120));
    e.set_transform([p2(10., 70.), p2(60., 70.), p2(60., 120.), p2(10., 120.)], Quality::Best);
    e.end_transform();
    assert_eq!((pixel(&e, 160, 90), pixel(&e, 30, 90), pixel(&e, 190, 90)), ([1.0; 3], RED, RED));
    assert!(e.state().selection.as_ref().unwrap().part(30, 90) > 0.9, "the selection moves along");
    e.deselect().unwrap();
    let steps = e.steps();
    e.begin_transform().unwrap();
    e.end_transform();
    assert_eq!(e.steps(), steps, "no change is no step");
    let before = look(&e);
    let r = e.begin_transform().unwrap();
    assert!(!e.set_transform([p2(0., 0.); 4], Quality::Fast), "a flat box is refused");
    e.set_transform(r.corners().map(|p| p * 0.5), Quality::Fast);
    e.cancel();
    assert!(look(&e) == before);
}

#[test]
fn fill_wand_and_clipboard() {
    let mut e = editor();
    let m = square(&e, 50.0, 100.0);
    e.paint_area("a", &m, Paint::Solid(RED, 1.0), Blend::Normal).unwrap();
    let exact = Search { grow: 0.0, ..Search::default() };
    e.fill(p2(75., 75.), exact, false, Paint::Solid(BLUE, 1.0)).unwrap();
    assert_eq!((pixel(&e, 51, 51), pixel(&e, 49, 49)), (BLUE, [1.0; 3]));
    let wand = e.similar(p2(75., 75.), exact, true);
    assert_eq!(wand.bounds(), IRect::new(50, 50, 100, 100));
    e.select("Wand", wand, Combine::Replace).unwrap();
    assert!(e.fill(p2(5., 5.), exact, false, Paint::Solid(RED, 1.0)).is_err(), "outside of the selection");
    let clip = e.cut().unwrap();
    assert_eq!(clip.bounds, IRect::new(50, 50, 100, 100));
    assert_eq!(pixel(&e, 75, 75), [1.0; 3]);
    undoable(&mut e, "paste", |e| e.paste("Paste", &clip, Some(p2(200., 100.))).unwrap());
    assert_eq!((pixel(&e, 180, 80), pixel(&e, 174, 80)), (BLUE, [1.0; 3]));
    e.paste("Paste in place", &clip, None).unwrap();
    assert_eq!(pixel(&e, 75, 75), BLUE);
    assert_eq!(e.color_at(p2(75., 75.), 1, true), Some(BLUE));
    assert_eq!(e.color_at(p2(-5., 75.), 1, true), None);
}

#[test]
fn fill_looks_at_reference_layers() {
    let mut e = editor();
    let ring = square(&e, 50.0, 100.0);
    let mut inner = square(&e, 60.0, 90.0);
    inner.invert();
    e.select("s", inner, Combine::Replace).unwrap();
    e.paint_area("lines", &ring, Paint::Solid([0.0; 3], 1.0), Blend::Normal).unwrap();
    e.deselect().unwrap();
    let lines = e.state().active;
    e.set_props(lines, "Reference", false, |p| p.reference = true).unwrap();
    e.add_layer().unwrap();
    e.fill(p2(75., 75.), Search { grow: 2.0, ..Search::default() }, false, Paint::Solid(RED, 1.0)).unwrap();
    assert_eq!((pixel(&e, 75, 75), pixel(&e, 20, 20)), (RED, [1.0; 3]), "lines of another layer hold the paint");
    assert!(e.doc().find(lines).unwrap().pixels().unwrap().px(75, 75)[3] == 0);
}

#[test]
fn liquify() {
    let mut e = editor();
    let m = square(&e, 50.0, 100.0);
    e.paint_area("a", &m, Paint::Solid(RED, 1.0), Blend::Normal).unwrap();
    undoable(&mut e, "liquify", |e| {
        e.begin_liquify().unwrap();
        (0..10).for_each(|i| e.liquify(Mode::Push, p2(95.0 + i as f32 * 2.0, 75.0), p2(2.0, 0.0), 40.0, 1.0));
        e.end_liquify();
    });
    assert!(pixel(&e, 106, 75)[1] < 0.1);
    let steps = e.steps();
    e.begin_liquify().unwrap();
    e.end_liquify();
    assert_eq!(e.steps(), steps);
}

#[test]
fn turning_and_resizing_the_canvas() {
    let mut e = editor();
    let mut m = Mask::new(300, 200, 0);
    m.data[5 * 300 + 10] = 255;
    e.paint_area("dot", &m, Paint::Solid(RED, 1.0), Blend::Normal).unwrap();
    let cases = [
        (Turn::Right, (200, 300), (194, 10)),
        (Turn::Left, (200, 300), (5, 289)),
        (Turn::Half, (300, 200), (289, 194)),
        (Turn::FlipHorizontal, (300, 200), (289, 5)),
        (Turn::FlipVertical, (300, 200), (10, 194)),
    ];
    for (turn, (w, h), (x, y)) in cases {
        e.turn(turn).unwrap();
        assert_eq!((e.doc().width, e.doc().height), (w, h));
        assert_eq!(pixel(&e, x, y), RED, "{turn:?}");
        e.undo();
    }
    e.resize_canvas(400, 100, (2, 0)).unwrap();
    assert_eq!((pixel(&e, 110, 5), e.doc().rect()), (RED, IRect::new(0, 0, 400, 100)));
    e.undo();
    e.resize_canvas(5, 5, (0, 0)).unwrap();
    assert!(e.active().unwrap().pixels().unwrap().is_empty(), "what is cut off is gone");
    e.undo();
    e.resize_image(600, 400, 144.0).unwrap();
    assert!(pixel(&e, 21, 11)[1] < 0.5);
    assert!(e.resize_image(0, 5, 72.0).is_err() && e.resize_canvas(20_000, 5, (0, 0)).is_err());
}

#[test]
fn history_stays_in_its_memory() {
    let mut e = editor();
    e.history_bytes = 3 << 20;
    for i in 0..30 {
        let color = [i as f32 / 30.0, 0.0, 0.0];
        e.fill_selection("Fill", Paint::Solid(color, 1.0)).unwrap();
    }
    // Every step holds 6 tiles of 128 KiB.
    let (steps, _) = e.steps();
    assert!((2..=5).contains(&steps), "{steps}");
}

#[test]
fn saved_state_is_known() {
    let mut e = editor();
    assert!(!e.is_modified());
    e.add_layer().unwrap();
    assert!(e.is_modified());
    e.mark_saved(e.revision());
    e.add_layer().unwrap();
    e.undo();
    assert!(!e.is_modified(), "back to what is in the file");
    e.undo();
    assert!(e.is_modified());
}

#[test]
fn dirty_area_is_small_for_small_strokes() {
    let mut e = Editor::new(Document::new(2000, 2000, 72.0, None));
    e.take_dirty();
    stroke(&mut e, Tool::Paint, &hard(10.0), RED, &[p2(500., 500.), p2(520., 500.)]);
    let r = e.take_dirty();
    assert!(r.contains(510, 500) && r.area() <= 256 * 256, "{r:?}");
    e.undo();
    assert!(e.take_dirty().contains(510, 500));
}

/// The active layer can be a group or gone after an undo. Nothing may panic then.
#[test]
fn random_actions_never_panic() {
    use sketchcraft_core::geom::Rng;
    for seed in 0..12 {
        let mut e = Editor::new(Document::new(150, 140, 72.0, None));
        let mut r = Rng(seed);
        for _ in 0..90 {
            let ids: Vec<_> = e.doc().flat().iter().map(|(_, l)| l.id).collect();
            let pick = ids[r.next_u64() as usize % ids.len()];
            let at = p2(r.unit() * 200.0 - 20.0, r.unit() * 200.0 - 20.0);
            let _ = match r.next_u64() % 26 {
                0 => e.add_layer(),
                1 => e.delete_layers(),
                2 => e.duplicate_layers(),
                3 => e.group_layers(),
                4 => e.ungroup(),
                5 => e.merge(),
                6 => e.add_mask(),
                7 => e.apply_mask(),
                8 => e.move_layer(pick, Place::Into(ids[0])),
                9 => e.move_layer(pick, Place::Above(ids[ids.len() - 1])),
                10 => e.set_props(pick, "x", true, |p| (p.clip, p.blend) = (!p.clip, Blend::PassThrough)),
                11 => e.fill(at, Search { gap: 8.0, ..Search::default() }, true, Paint::Solid(RED, 0.5)),
                12 => e.select_layer(),
                13 => e.deselect(),
                14 => e.change_selection("Feather", |m| m.feather(6.0)),
                15 => e.cut().and_then(|c| e.paste("Paste", &c, Some(at))),
                16 => e.begin_transform().map(|b| {
                    e.set_transform(b.corners().map(|p| p + at * 0.2), Quality::Fast);
                }),
                17 => e.begin_liquify().map(|()| e.liquify(Mode::Bloat, at, at, 50.0, 0.5)),
                18 => e.turn(Turn::Right),
                19 => {
                    e.undo();
                    Ok(())
                }
                20 => {
                    e.redo();
                    Ok(())
                }
                21 => {
                    e.choose(pick, r.unit() < 0.5);
                    e.paint_on_mask(r.unit() < 0.5);
                    Ok(())
                }
                22 => e.invert_mask(),
                _ => {
                    let tool = [Tool::Paint, Tool::Erase, Tool::Smudge(0.8)][r.next_u64() as usize % 3];
                    let first = Sample { p: at, pressure: r.unit(), t: 0.0 };
                    let done = e.begin_stroke(tool, &hard(30.0), BLUE, first);
                    e.extend_stroke(&[Sample { p: at * 0.3, pressure: 1.0, t: 0.1 }]);
                    done
                }
            };
        }
        e.finish();
        let doc = e.doc();
        let ids: std::collections::BTreeSet<_> = doc.flat().iter().map(|(_, l)| l.id).collect();
        assert_eq!(ids.len(), doc.flat().len(), "every layer has its own number");
        assert!(ids.contains(&e.state().active) && !doc.layers.is_empty());
        assert!(
            doc.flat()
                .iter()
                .all(|(_, l)| matches!(l.content, Content::Group(_)) || l.props.blend != Blend::PassThrough)
        );
        let (back, lost) = sketchcraft_core::format::from_bytes(&sketchcraft_core::format::to_bytes(doc)).unwrap();
        assert_eq!((lost, back.flat().len()), (0, doc.flat().len()));
    }
}
