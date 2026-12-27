//! Shows the real window outside of the screen, walks through the program and keeps pictures of it.
//! Only in development builds: `cargo run -- --capture folder`.

use crate::app::App;
use crate::commands::Command;
use crate::dialogs::Dialog;
use crate::settings::{Dock, Settings};
use crate::theme::Look;
use crate::tools::{SelectKind, Tool};
use eframe::egui::{
    self, ColorImage, Context, Event, Modifiers, PointerButton, Pos2, ScreenshotCallback, ViewportCommand, vec2,
};
use sketchcraft_core::blend::Blend;
use sketchcraft_core::edit::{Editor, Tool as Kind};
use sketchcraft_core::fill::{GradientKind, Paint};
use sketchcraft_core::geom::{P2, p2};
use sketchcraft_core::precision::{GridKind, SymmetryKind};
use sketchcraft_core::presets;
use sketchcraft_core::raster;
use sketchcraft_core::shapes::Shape;
use sketchcraft_core::stroke::Sample;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

type Scene = (&'static str, fn(&mut App, &Context));

pub struct Tour {
    app: App,
    folder: PathBuf,
    scenes: Vec<Scene>,
    now: usize,
    /// Frames since the scene started. Animations and background work need some.
    frames: u32,
    pictures: (Sender<Arc<ColorImage>>, Receiver<Arc<ColorImage>>),
    /// Given to the program instead of the real mouse.
    events: Vec<Event>,
}

const WAIT: u32 = 45;

impl Tour {
    pub fn new(ctx: &Context, folder: PathBuf) -> Self {
        let home = folder.join("home");
        let _ = std::fs::remove_dir_all(&home);
        let settings = Settings { library: home.join("Drawings"), look: Look::Dark, ..Settings::default() };
        Settings::save(&home, &settings.text()).expect("the folder can be written");
        let app = App::new(ctx, home);
        Self { app, folder, scenes: scenes(), now: 0, frames: 0, pictures: channel(), events: vec![] }
    }
}

fn scenes() -> Vec<Scene> {
    vec![
        ("01-home-empty", |_, _| {}),
        ("02-new-drawing", |a, _| a.dialog = Some(Dialog::new_drawing())),
        ("03-workspace", |a, _| {
            a.dialog = None;
            a.new_drawing(1600, 1000, 144.0, Some([1.0; 3]));
            let s = a.session_mut().unwrap();
            landscape(&mut s.editor);
            s.name = "Evening lake".into();
            a.settings.docks = vec![Dock::Color, Dock::Layers];
            a.color = sketchcraft_core::color::Hsv { h: 0.07, s: 0.72, v: 0.93 };
            a.refresh();
        }),
        ("04-brush-editor", |a, _| {
            a.settings.options.brush = presets::brushes().into_iter().find(|b| b.name == "Soft pastel").unwrap();
            a.brush_panel.editing = true;
        }),
        ("05-precision", |a, _| {
            a.brush_panel.editing = false;
            a.settings.docks = vec![Dock::Precision, Dock::Color];
            a.settings.options.grid.kind = GridKind::Isometric;
            a.settings.options.grid.spacing = 60.0;
            a.session_mut().unwrap().editor.symmetry.kind = SymmetryKind::Radial;
        }),
        ("06-selection", |a, _| {
            a.settings.options.grid.kind = GridKind::Off;
            a.session_mut().unwrap().editor.symmetry.kind = SymmetryKind::Off;
            a.settings.docks = vec![Dock::Color, Dock::Layers];
            a.settings.options.select = SelectKind::Lasso;
            a.choose_tool(Tool::Select);
            let line = Shape::Ellipse.line(p2(500.0, 250.0), p2(1100.0, 700.0), 5, 0.0);
            let mask = raster::fill(1600, 1000, &[line], true);
            a.edit(|s| s.editor.select("Select", mask, sketchcraft_core::mask::Combine::Replace));
        }),
        ("07-transform", |a, _| {
            a.edit(|s| s.editor.deselect());
            a.choose_tool(Tool::Transform);
        }),
        ("08-shapes-options", |a, _| {
            a.give_up_tool();
            a.choose_tool(Tool::Shapes);
        }),
        ("09-export", |a, _| a.dialog = Some(Dialog::Export(Default::default()))),
        ("10-settings-general", |a, _| a.dialog = Some(Dialog::Settings(Default::default()))),
        ("11-settings-input", |a, _| a.dialog = Some(Dialog::settings_page(crate::dialogs::Page::Input))),
        ("12-settings-shortcuts", |a, _| a.dialog = Some(Dialog::settings_page(crate::dialogs::Page::Shortcuts))),
        ("13-canvas-size", |a, _| {
            let d = Dialog::size(a.session().unwrap().editor.doc(), true);
            a.dialog = Some(d);
        }),
        ("14-zoomed-in", |a, _| {
            a.dialog = None;
            a.choose_tool(Tool::Brush);
            let s = a.session_mut().unwrap();
            s.fit = false;
            s.view.zoom = 24.0;
            s.view.center = p2(1010.0, 330.0);
        }),
        ("15-turned", |a, _| {
            let s = a.session_mut().unwrap();
            s.view.zoom = 0.5;
            s.view.angle = 0.45;
            s.view.center = p2(800.0, 500.0);
        }),
        ("16-light", |a, ctx| {
            a.settings.look = Look::Light;
            crate::theme::choose(ctx, Look::Light);
            let s = a.session_mut().unwrap();
            s.view.angle = 0.0;
            s.fit = true;
        }),
        ("17-hidden-panels", |a, _| a.hidden = true),
        ("18-small-window", |a, ctx| {
            a.hidden = false;
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(900.0, 600.0)));
        }),
        ("19-small-left-handed", |a, _| {
            a.settings.left_handed = true;
            a.choose_tool(Tool::Select);
        }),
        ("20-save", |a, ctx| {
            a.settings.left_handed = false;
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1366.0, 768.0)));
            a.run(ctx, Command::Save);
        }),
        ("21-home-light", |a, _| {
            a.new_drawing(1080, 1350, 144.0, None);
            let s = a.session_mut().unwrap();
            s.name = "Symmetry study".into();
            pattern(&mut s.editor);
            let path = a.settings.library.join("Symmetry study.sketchcraft");
            crate::storage::write_drawing(a.session().unwrap().editor.doc(), &path).unwrap();
            a.show(None);
            a.refresh();
        }),
        ("22-home-dark", |a, ctx| {
            a.settings.look = Look::Dark;
            crate::theme::choose(ctx, Look::Dark);
        }),
    ]
}

impl eframe::App for Tour {
    fn raw_input_hook(&mut self, _: &Context, input: &mut egui::RawInput) {
        // The real mouse must not disturb the pictures.
        input.events = std::mem::take(&mut self.events);
        input.focused = true;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.now == self.scenes.len() {
            // Nothing of this is worth a question.
            self.app.sessions.clear();
            self.app.current = None;
            return ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        let (name, start) = self.scenes[self.now];
        if self.frames == 0 {
            start(&mut self.app, &ctx);
        }
        if name.contains("workspace") && self.frames > 5 && self.frames < 40 {
            self.events = real_stroke(self.frames - 6, self.app.canvas_rect.center());
        }
        self.app.frame_ui(ui);
        self.frames += 1;
        if self.frames == WAIT {
            let send = self.pictures.0.clone();
            let back = ScreenshotCallback::new(move |image: Arc<ColorImage>| {
                let _ = send.send(image);
            });
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(back));
        }
        if let Ok(image) = self.pictures.1.try_recv() {
            save(&image, &self.folder.join(format!("{name}.png")));
            println!("{name}: {:.1} ms for the last frame", self.app.frame_ms);
            (self.now, self.frames) = (self.now + 1, 0);
        }
        ctx.request_repaint();
    }
}

fn save(image: &ColorImage, path: &Path) {
    let [w, h] = image.resolution();
    let bytes: Vec<u8> = image.pixels().iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect();
    image::save_buffer(path, &bytes, w as u32, h as u32, image::ExtendedColorType::Rgb8)
        .expect("the folder can be written");
}

/// One stroke with the mouse, through the same way as a person's.
fn real_stroke(i: u32, c: Pos2) -> Vec<Event> {
    let t = i as f32 / 30.0;
    let pos = c + vec2(t * 260.0 - 330.0, 170.0 + (t * 9.0).sin() * 22.0);
    let button =
        |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    match i {
        0 => vec![Event::PointerMoved(pos)],
        1 => vec![button(true)],
        30 => vec![button(false)],
        31.. => vec![],
        _ => vec![Event::PointerMoved(pos)],
    }
}

fn stroke(e: &mut Editor, brush: &str, size: f32, color: [f32; 3], points: &[(f32, f32, f32)]) {
    let mut b = presets::brushes().into_iter().find(|b| b.name == brush).expect("a brush of ours");
    b.size = size;
    let at = |i: usize| {
        let (x, y, pressure) = points[i];
        Sample { p: p2(x, y), pressure, t: i as f64 * 0.02 }
    };
    e.begin_stroke(Kind::Paint, &b, color, at(0)).unwrap();
    let rest: Vec<Sample> = (1..points.len()).map(at).collect();
    e.extend_stroke(&rest);
    e.end_stroke();
}

fn rgb(hex: u32) -> [f32; 3] {
    [16, 8, 0].map(|s| ((hex >> s) & 255) as f32 / 255.0)
}

/// Many short strokes along a line, like a hand would do it.
fn dabs(e: &mut Editor, brush: &str, size: f32, colors: &[u32], n: usize, at: impl Fn(f32, f32) -> (P2, P2)) {
    for i in 0..n {
        let r = |k: u32| ((i as f32 * 12.9898 + k as f32 * 78.233).sin() * 43758.547).rem_euclid(1.0);
        let (a, b) = at(i as f32 / n as f32, r(1));
        let line: Vec<_> = (0..=8)
            .map(|k| {
                let t = k as f32 / 8.0;
                let q = a.lerp(b, t);
                (q.x, q.y + (t * 3.0 + r(2) * 6.0).sin() * size * 0.12, 0.45 + 0.5 * (t * 3.1).sin())
            })
            .collect();
        stroke(
            e,
            brush,
            size * (0.7 + 0.5 * r(3)),
            rgb(colors[(r(4) * colors.len() as f32) as usize % colors.len()]),
            &line,
        );
    }
}

fn named(e: &mut Editor, name: &str) {
    let id = e.state().active;
    e.set_props(id, "Rename", false, |p| p.name = name.into()).unwrap();
}

/// An evening at a lake. Every part is made with the tools of the program.
fn landscape(e: &mut Editor) {
    let (w, h) = (1600.0, 1000.0);
    named(e, "Sky");
    let one = |hex| (rgb(hex), 1.0);
    let sky = |from: f32, to: f32, a, b| Paint::Gradient {
        kind: GradientKind::Linear,
        from: p2(0.0, from),
        to: p2(0.0, to),
        start: a,
        end: b,
    };
    e.fill_selection("Gradient", sky(0.0, 560.0, one(0x27466B), one(0xF2B57A))).unwrap();
    dabs(e, "Flat gouache", 70.0, &[0xF6C98E, 0xE99A6B, 0xD97F62, 0x7C7F99], 26, |t, r| {
        let y = 230.0 + 300.0 * r;
        (p2(t * w * 1.1 - 120.0, y), p2(t * w * 1.1 + 190.0, y - 16.0))
    });
    stroke(e, "Soft veil", 420.0, rgb(0xFFE2A6), &[(1010.0, 470.0, 1.0), (1011.0, 470.0, 1.0)]);
    let sun = raster::fill(1600, 1000, &[Shape::Ellipse.line(p2(950.0, 410.0), p2(1070.0, 530.0), 5, 0.0)], true);
    e.paint_area("Ellipse", &sun, Paint::Solid(rgb(0xFFF3CF), 1.0), Blend::Normal).unwrap();

    e.add_layer().unwrap();
    named(e, "Far hills");
    let hill = |f: &dyn Fn(f32) -> f32, bottom: f32| -> Vec<P2> {
        (0..=80).map(|i| i as f32 * 20.0).map(|x| p2(x, f(x))).chain([p2(w, bottom), p2(0.0, bottom)]).collect()
    };
    let far = |x: f32| 520.0 - 80.0 * (x * 0.004).sin() - 34.0 * (x * 0.011 + 1.0).sin();
    let mask = raster::fill(1600, 1000, &[hill(&far, 620.0)], true);
    e.paint_area("Polygon", &mask, sky(420.0, 640.0, one(0x6B6A8C), one(0xB98A86)), Blend::Normal).unwrap();
    dabs(e, "Soft pastel", 46.0, &[0x8A7D97, 0x5B5F84, 0xC4968A], 34, |t, r| {
        let x = t * w;
        (p2(x, far(x) + 22.0 + 50.0 * r), p2(x + 120.0, far(x + 120.0) + 26.0 + 50.0 * r))
    });

    e.add_layer().unwrap();
    named(e, "Lake");
    let lake = raster::fill(1600, 1000, &[vec![p2(0.0, 600.0), p2(w, 600.0), p2(w, h), p2(0.0, h)]], true);
    e.paint_area("Polygon", &lake, sky(600.0, 1000.0, one(0xD99A78), one(0x1E3A55)), Blend::Normal).unwrap();
    dabs(e, "Loaded filbert", 24.0, &[0xF7D09A, 0xE7A77A, 0x3D5E7C, 0x2A4866], 90, |t, r| {
        let y = 612.0 + 370.0 * t;
        let x = (r * 7.3).fract() * w;
        (p2(x - 40.0 - 120.0 * t, y), p2(x + 40.0 + 120.0 * t, y + 3.0))
    });

    e.add_layer().unwrap();
    named(e, "Sun on water");
    dabs(e, "Dry ink", 13.0, &[0xFFF1C4, 0xFFE0A0], 34, |t, r| {
        let (y, half) = (612.0 + 330.0 * t, 26.0 + 60.0 * t);
        (p2(1010.0 - half * (0.5 + r), y), p2(1010.0 + half * (0.4 + r), y + 1.0))
    });
    let id = e.state().active;
    e.set_props(id, "Blend mode", false, |p| (p.blend, p.opacity) = (Blend::Screen, 0.8)).unwrap();

    e.add_layer().unwrap();
    named(e, "Trees");
    for i in 0..13 {
        let x = 40.0 + i as f32 * 41.0 + (i as f32 * 2.4).sin() * 18.0;
        let top = 330.0 + (i as f32 * 1.7).sin() * 70.0 + i as f32 * 11.0;
        let trunk: Vec<_> = (0..=10)
            .map(|k| (x + (k as f32 * 0.6).sin() * 2.0, top + k as f32 * (650.0 - top) / 10.0, 0.2 + k as f32 * 0.05))
            .collect();
        stroke(e, "Brush pen", 15.0, rgb(0x14202B), &trunk);
        dabs(e, "Willow stick", 34.0, &[0x1B2F33, 0x233C3A, 0x14232C], 9, |t, r| {
            let (y, half) = (top + 20.0 + t * 260.0, 14.0 + 44.0 * t);
            (p2(x - half * (0.6 + 0.5 * r), y + 12.0), p2(x + half, y))
        });
    }
    e.add_layer().unwrap();
    named(e, "Reeds");
    for i in 0..70 {
        let r = ((i as f32 * 12.9898).sin() * 43758.547).rem_euclid(1.0);
        let x = 1080.0 + i as f32 * 7.6;
        let high = 120.0 + 200.0 * r;
        let bend = 60.0 * (r - 0.4);
        let line: Vec<_> =
            (0..=10).map(|k| k as f32 / 10.0).map(|t| (x + bend * t * t, 1010.0 - high * t, 1.0 - 0.85 * t)).collect();
        stroke(e, "Studio liner", 9.0, rgb([0x10212C, 0x1C3438, 0x2C4A45][i % 3]), &line);
    }
    let reeds = e.state().active;
    e.group_layers().unwrap();
    named(e, "Foreground");
    e.choose(reeds, false);
}

fn pattern(e: &mut Editor) {
    e.symmetry.kind = SymmetryKind::Radial;
    e.symmetry.count = 8;
    e.symmetry.center = p2(540.0, 675.0);
    let line = |r0: f32, r1: f32, turn: f32| -> Vec<(f32, f32, f32)> {
        (0..=30)
            .map(|i| i as f32 / 30.0)
            .map(|t| {
                let (r, a) = (r0 + (r1 - r0) * t, turn * t + (t * 6.0).sin() * 0.12);
                (540.0 + r * a.cos(), 675.0 + r * a.sin(), (t * 3.1).sin())
            })
            .collect()
    };
    stroke(e, "Flat gouache", 60.0, rgb(0x0B7F68), &line(120.0, 470.0, 0.35));
    stroke(e, "Brush pen", 34.0, rgb(0xE98A4A), &line(60.0, 400.0, 0.6));
    stroke(e, "Studio liner", 9.0, rgb(0x1E1E21), &line(30.0, 500.0, 0.25));
}
