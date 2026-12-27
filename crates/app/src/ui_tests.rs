//! Uses the whole program without a window: finds controls by the names that screen readers get, clicks them, and
//! paints with mouse, pen and fingers.

use crate::app::App;
use crate::commands::Command;
use crate::dialogs::Dialog;
use crate::settings::{Dock, Fingers, Settings};
use crate::tools::{FillKind, SelectKind, Tool};
use eframe::egui::{
    self, Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, TouchDeviceId, TouchId, TouchPhase,
    pos2, vec2,
};
use sketchcraft_core::compose::picture;
use sketchcraft_core::geom::{IRect, p2};
use std::path::PathBuf;
use std::time::{Duration, Instant};

struct Robot {
    ctx: Context,
    app: App,
    time: f64,
    folder: PathBuf,
    /// Name, place, and whether it is on.
    nodes: Vec<(String, Rect, Option<bool>, bool)>,
    modifiers: Modifiers,
    /// The window is asked to close.
    closing: bool,
    /// When the program wants its next frame.
    delay: std::time::Duration,
}

impl Robot {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("sketchcraft-ui-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let settings = Settings { library: folder.join("Library"), recovery_minutes: 0.5, ..Settings::default() };
        Settings::save(&folder, &settings.text()).unwrap();
        let ctx = Context::default();
        ctx.enable_accesskit();
        let app = App::new(&ctx, folder.clone());
        let mut r = Self {
            ctx,
            app,
            time: 0.0,
            folder,
            nodes: vec![],
            modifiers: Modifiers::NONE,
            closing: false,
            delay: Default::default(),
        };
        r.frames(3);
        r
    }

    fn with_drawing(name: &str) -> Self {
        let mut r = Self::new(name);
        r.app.new_drawing(400, 300, 72.0, Some([1.0; 3]));
        r.frames(3);
        r
    }

    fn frame(&mut self, mut events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        if self.ctx.input(|i| i.modifiers) != self.modifiers {
            events.insert(0, Event::ModifiersChanged(self.modifiers));
        }
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1366.0, 768.0))),
            time: Some(self.time),
            focused: true,
            events,
            ..RawInput::default()
        };
        let mut input = input;
        if self.closing {
            input.viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
        }
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| app.frame_ui(ui));
        self.delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        if let Some(update) = output.platform_output.accesskit_update.take() {
            self.nodes = update
                .nodes
                .iter()
                .filter_map(|(_, n)| {
                    let b = n.bounds()?;
                    let rect = Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32));
                    let name = n.label().or(n.value())?.to_owned();
                    let on = n.toggled().map(|t| t == egui::accesskit::Toggled::True).or(n.is_selected());
                    Some((name, rect, on, n.is_disabled()))
                })
                .collect();
        }
        output.drop_without_applying_deltas();
    }
    fn frames(&mut self, n: usize) {
        (0..n).for_each(|_| self.frame(vec![]));
    }

    fn find(&self, name: &str) -> Option<&(String, Rect, Option<bool>, bool)> {
        self.nodes.iter().find(|n| n.0 == name).or_else(|| self.nodes.iter().find(|n| n.0.starts_with(name)))
    }
    fn at(&self, name: &str) -> Pos2 {
        let all = || self.nodes.iter().map(|n| n.0.as_str()).collect::<Vec<_>>().join(" | ");
        self.find(name).unwrap_or_else(|| panic!("nothing is called {name:?}: {}", all())).1.center()
    }

    fn button(&mut self, pos: Pos2, button: PointerButton, pressed: bool) {
        self.frame(vec![Event::PointerButton { pos, button, pressed, modifiers: self.modifiers }]);
    }
    fn click_at(&mut self, pos: Pos2) {
        self.frame(vec![Event::PointerMoved(pos)]);
        self.button(pos, PointerButton::Primary, true);
        self.button(pos, PointerButton::Primary, false);
        // Long enough to not be a double click with the next one.
        self.time += 0.6;
        self.frames(2);
    }
    fn click(&mut self, name: &str) {
        self.click_at(self.at(name));
    }
    fn drag(&mut self, points: &[Pos2]) {
        self.frame(vec![Event::PointerMoved(points[0])]);
        self.button(points[0], PointerButton::Primary, true);
        points[1..].iter().for_each(|p| self.frame(vec![Event::PointerMoved(*p)]));
        self.button(*points.last().unwrap(), PointerButton::Primary, false);
        self.time += 0.6;
        self.frames(1);
    }
    fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.modifiers = modifiers;
        for pressed in [true, false] {
            self.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]);
        }
        self.modifiers = Modifiers::NONE;
        self.frames(1);
    }
    fn touch(&mut self, id: u64, phase: TouchPhase, pos: Pos2, force: Option<f32>) {
        // The first finger is a mouse as well, as eframe does it.
        let mut events = vec![Event::Touch { device_id: TouchDeviceId(1), id: TouchId(id), phase, pos, force }];
        if id == 1 {
            events.push(Event::PointerMoved(pos));
            if phase != TouchPhase::Move {
                let pressed = phase == TouchPhase::Start;
                let modifiers = Modifiers::NONE;
                events.push(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers });
            }
        }
        self.frame(events);
    }

    /// From the drawing to the window.
    fn to(&self, x: f32, y: f32) -> Pos2 {
        self.app.frame(&self.ctx).unwrap().to_screen(p2(x, y))
    }
    fn pixel(&self, x: i32, y: i32) -> [u8; 3] {
        let doc = self.app.session().unwrap().editor.doc();
        let p = picture(doc, IRect::new(x, y, x + 1, y + 1))[0];
        [p[0], p[1], p[2]].map(|v| (v * 255.0).round() as u8)
    }
    fn steps(&self) -> usize {
        self.app.session().unwrap().editor.steps().0
    }
    fn wait(&mut self, what: &str, ready: impl Fn(&App) -> bool) {
        let start = Instant::now();
        while !ready(&self.app) {
            assert!(start.elapsed() < Duration::from_secs(20), "waited too long for {what}");
            std::thread::sleep(Duration::from_millis(5));
            self.frames(1);
        }
    }
    fn simple_brush(&mut self, size: f32) {
        let b = &mut self.app.settings.options.brush;
        *b = sketchcraft_core::brush::Brush { size, smoothing: 0.0, ..Default::default() };
        self.app.color = sketchcraft_core::color::Hsv { h: 0.0, s: 1.0, v: 1.0 };
    }
}

impl Drop for Robot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

const RED: [u8; 3] = [255, 0, 0];
const WHITE: [u8; 3] = [255; 3];

#[test]
fn from_the_first_screen_to_a_saved_drawing() {
    let mut r = Robot::new("first");
    r.click("New drawing");
    r.click("Create");
    assert_eq!(r.app.session().unwrap().editor.doc().width, 2048);
    r.simple_brush(100.0);
    let (a, b) = (r.to(500.0, 1000.0), r.to(1500.0, 1000.0));
    r.drag(&[a, a.lerp(b, 0.5), b]);
    assert_eq!((r.pixel(1000, 1000), r.pixel(1000, 1200)), (RED, WHITE));
    r.click("Save");
    r.wait("saving", |a| !a.session().unwrap().editor.is_modified());
    let path = r.app.session().unwrap().path.clone().unwrap();
    assert_eq!(path, r.folder.join("Library").join("Untitled.sketchcraft"));
    r.click("Close Untitled");
    assert!(r.app.sessions.is_empty());
    r.frames(2);
    r.wait("the list", |a| a.home.has("Untitled"));
    r.frames(2);
    r.click("Drawing Untitled");
    r.wait("opening", |a| a.current.is_some());
    r.frames(2);
    assert_eq!(r.pixel(1000, 1000), RED);
    assert!(!r.app.session().unwrap().editor.is_modified());
}

#[test]
fn unsaved_work_is_never_closed_without_a_question() {
    let mut r = Robot::with_drawing("close");
    r.simple_brush(20.0);
    let (a, b) = (r.to(100.0, 100.0), r.to(200.0, 100.0));
    r.drag(&[a, b]);
    r.click("Close Untitled");
    assert!(matches!(r.app.dialog, Some(Dialog::Close(_))));
    r.click("Cancel");
    assert_eq!(r.app.sessions.len(), 1);
    r.click("Close Untitled");
    r.key(Key::Enter, Modifiers::NONE);
    r.wait("saving", |a| a.sessions.is_empty());
    assert!(r.folder.join("Library/Untitled.sketchcraft").exists());
}

#[test]
fn nothing_to_do_needs_no_new_frames() {
    let mut r = Robot::new("idle");
    let rest = |r: &mut Robot, what: &str, at: Pos2| {
        r.frame(vec![Event::PointerMoved(at)]);
        // Tooltips and animations need a moment, small pictures come from another thread.
        for _ in 0..200 {
            r.frame(vec![]);
            if r.delay.as_millis() >= 300 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let why: Vec<_> = r.ctx.repaint_causes().iter().map(|c| c.to_string()).collect();
        panic!("{what} wants a frame in {:?}: {}", r.delay, why.join(", "));
    };
    rest(&mut r, "home", pos2(700.0, 700.0));
    r.app.new_drawing(400, 300, 72.0, Some([1.0; 3]));
    let (home, middle) = (pos2(23.0, 21.0), pos2(670.0, 380.0));
    rest(&mut r, "a button with its tooltip", home);
    rest(&mut r, "the canvas", middle);
    let ctx = r.ctx.clone();
    for c in [Command::Settings, Command::HidePanels] {
        r.app.run(&ctx, c);
        rest(&mut r, "after a command", middle);
        r.app.dialog = None;
    }
}

#[test]
fn quitting_saves_every_drawing_to_its_own_file() {
    let mut r = Robot::with_drawing("quit");
    r.simple_brush(20.0);
    // A second drawing with the same name, as when a picture is opened twice.
    for x in [100.0, 300.0] {
        let (a, b) = (r.to(x, 100.0), r.to(x + 30.0, 100.0));
        r.drag(&[a, b]);
        if x == 100.0 {
            r.app.add(sketchcraft_core::doc::Document::new(400, 300, 72.0, Some([1.0; 3])), "Untitled".into());
            r.frames(3);
        }
    }
    r.closing = true;
    r.frames(1);
    r.closing = false;
    assert!(matches!(r.app.dialog, Some(Dialog::Quit)));
    let ctx = r.ctx.clone();
    r.app.dialog = None;
    r.app.quit_answer(&ctx, true);
    // Impatient people click again. The question does not come back, and nothing is lost.
    r.closing = true;
    r.frames(1);
    r.closing = false;
    assert!(r.app.dialog.is_none() || r.app.sessions.iter().all(|s| s.saving.is_none()));
    r.wait("both files", |a| a.sessions.iter().all(|s| !s.editor.is_modified()));
    let paths: Vec<_> = r.app.sessions.iter().map(|s| s.path.clone().unwrap()).collect();
    assert_ne!(paths[0], paths[1]);
    for (path, x) in paths.iter().zip([115, 315]) {
        let doc = crate::storage::read(path).unwrap().doc;
        assert!(picture(&doc, IRect::new(x, 100, x + 1, 101))[0][1] < 0.01, "{}", path.display());
    }
}

#[test]
fn saving_twice_at_once_makes_one_file_with_the_last_state() {
    let mut r = Robot::with_drawing("twice");
    r.simple_brush(20.0);
    let ctx = r.ctx.clone();
    for y in [50.0, 100.0, 150.0] {
        let (a, b) = (r.to(100.0, y), r.to(200.0, y));
        r.drag(&[a, b]);
        r.app.run(&ctx, Command::Save);
    }
    r.wait("saving", |a| a.sessions.iter().all(|s| s.saving.is_none() && !s.editor.is_modified()));
    let files = crate::storage::drawings(&r.app.settings.library);
    assert_eq!(files.len(), 1);
    let doc = crate::storage::read(&files[0].path).unwrap().doc;
    assert!(picture(&doc, IRect::new(150, 150, 151, 151))[0][1] < 0.01);
}

#[test]
fn a_damaged_file_is_not_replaced() {
    let mut r = Robot::with_drawing("damaged");
    r.simple_brush(150.0);
    let (a, b) = (r.to(80.0, 100.0), r.to(320.0, 200.0));
    r.drag(&[a, b]);
    let path = r.folder.join("Library/Old.sketchcraft");
    crate::storage::write_drawing(r.app.session().unwrap().editor.doc(), &path).unwrap();
    let mut bytes = std::fs::read(&path).unwrap();
    let place = bytes.len() - 60;
    bytes[place] ^= 255;
    std::fs::write(&path, &bytes).unwrap();
    r.app.open(&path);
    r.wait("opening", |a| a.sessions.len() == 2);
    let ctx = r.ctx.clone();
    r.app.run(&ctx, Command::Save);
    r.wait("saving", |a| !a.session().unwrap().editor.is_modified());
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(r.app.session().unwrap().name, "Old 2");
}

#[test]
fn a_crash_loses_nothing() {
    let mut r = Robot::with_drawing("crash");
    r.simple_brush(20.0);
    let (a, b) = (r.to(100.0, 100.0), r.to(200.0, 100.0));
    r.drag(&[a, b]);
    let s = r.app.session_mut().unwrap();
    s.recovery.1 = Instant::now().checked_sub(Duration::from_secs(60)).expect("the computer runs longer than a minute");
    r.frames(1);
    r.wait("the copy", |a| a.session().unwrap().recovery.0 != 0);
    let file = r.app.session().unwrap().recovery_file.clone().unwrap();
    assert!(file.exists());
    // As if this run had ended: its folder has no lock anymore.
    let left = r.folder.join("Library/Recovery/old");
    std::fs::create_dir_all(&left).unwrap();
    std::fs::rename(&file, left.join("Lost.sketchcraft")).unwrap();
    let ctx = Context::default();
    let app = App::new(&ctx, r.folder.clone());
    let old = std::mem::replace(&mut r.app, app);
    r.ctx = ctx;
    r.ctx.enable_accesskit();
    r.wait("the lost drawing", |a| a.current.is_some());
    assert_eq!(r.app.session().unwrap().name, "Lost (recovered)");
    assert!(r.app.session().unwrap().editor.is_modified());
    assert_eq!(r.pixel(150, 100), RED);
    drop(old);
}

#[test]
fn every_tool_works_with_the_mouse() {
    let mut r = Robot::with_drawing("tools");
    r.simple_brush(20.0);
    // Shapes.
    r.click("Shapes (U)");
    let (a, b) = (r.to(50.0, 50.0), r.to(150.0, 150.0));
    r.drag(&[a, a.lerp(b, 0.3), b]);
    assert_eq!((r.pixel(100, 100), r.pixel(200, 100)), (RED, WHITE));
    // Eraser.
    r.click("Eraser (E)");
    r.app.settings.options.eraser.size = 20.0;
    r.app.settings.options.eraser.smoothing = 0.0;
    let (a, b) = (r.to(60.0, 100.0), r.to(140.0, 100.0));
    r.drag(&[a, a.lerp(b, 0.5), b]);
    assert_eq!((r.pixel(100, 100), r.pixel(100, 130)), (WHITE, RED));
    // Fill.
    r.click("Fill (G)");
    r.app.color = sketchcraft_core::color::Hsv { h: 2.0 / 3.0, s: 1.0, v: 1.0 };
    let at = r.to(100.0, 130.0);
    r.click_at(at);
    assert_eq!(r.pixel(100, 135), [0, 0, 255]);
    // Eyedropper.
    r.app.color = sketchcraft_core::color::Hsv { h: 0.0, s: 0.0, v: 0.0 };
    r.click("Eyedropper (I)");
    r.click_at(at);
    assert_eq!(sketchcraft_core::color::hex(r.app.color.rgb()), "0000FF");
    // Select and clear.
    r.click("Select (M)");
    r.app.settings.options.select = SelectKind::Rectangle;
    let (a, b) = (r.to(40.0, 110.0), r.to(100.0, 170.0));
    r.drag(&[a, a.lerp(b, 0.5), b]);
    assert!(r.app.session().unwrap().editor.state().selection.is_some());
    r.key(Key::Delete, Modifiers::NONE);
    assert_eq!((r.pixel(70, 135), r.pixel(130, 135)), (WHITE, [0, 0, 255]));
    r.key(Key::D, Modifiers::CTRL);
    assert!(r.app.session().unwrap().editor.state().selection.is_none());
    // Move everything to the right.
    let before = r.pixel(130, 135);
    r.click("Transform (V)");
    assert_eq!(r.app.tool, Tool::Transform);
    let (a, b) = (r.to(120.0, 100.0), r.to(220.0, 100.0));
    r.drag(&[a, a.lerp(b, 0.5), b]);
    r.click("Done");
    assert_eq!((r.pixel(230, 135), r.pixel(130, 135), r.app.tool), (before, WHITE, Tool::Select));
    // Liquify.
    r.key(Key::W, Modifiers::NONE);
    assert_eq!(r.app.tool, Tool::Liquify);
    r.app.settings.options.liquify_size = 80.0;
    let (a, b) = (r.to(245.0, 135.0), r.to(275.0, 135.0));
    r.drag(&[a, a.lerp(b, 0.3), a.lerp(b, 0.6), b]);
    r.key(Key::Enter, Modifiers::NONE);
    assert_ne!(r.pixel(260, 135), WHITE);
    // Smudge.
    r.key(Key::S, Modifiers::NONE);
    let steps = r.steps();
    let (a, b) = (r.to(230.0, 60.0), r.to(230.0, 35.0));
    r.drag(&[a, a.lerp(b, 0.5), b]);
    assert_eq!(r.steps(), steps + 1);
    // All of it can be undone.
    while r.app.session_mut().unwrap().editor.undo() {}
    assert_eq!((r.pixel(100, 100), r.pixel(230, 135)), (WHITE, WHITE));
}

#[test]
fn gradients_and_the_second_color() {
    let mut r = Robot::with_drawing("gradient");
    r.app.color = sketchcraft_core::color::Hsv { h: 0.0, s: 0.0, v: 0.0 };
    r.app.choose_tool(Tool::Fill);
    r.app.settings.options.fill = FillKind::Linear;
    let (a, b) = (r.to(0.0, 100.0), r.to(400.0, 100.0));
    r.frames(2);
    assert!(r.to(0.0, 100.0).distance(a) < 0.1, "the drawing stays where it is when panels change");
    r.drag(&[a + vec2(1.0, 0.0), a.lerp(b, 0.5), b - vec2(1.0, 0.0)]);
    let (left, middle, right) = (r.pixel(5, 50)[0], r.pixel(200, 50)[0], r.pixel(395, 50)[0]);
    assert!(left < 10 && (110..145).contains(&middle) && right > 245, "{left} {middle} {right}");
}

#[test]
fn a_pen_paints_with_pressure_and_the_palm_does_not() {
    let mut r = Robot::with_drawing("pen");
    r.simple_brush(40.0);
    r.app.settings.options.brush.pressure_size = 1.0;
    let at = |r: &Robot, x: f32| r.to(x, 150.0);
    r.touch(1, TouchPhase::Start, at(&r, 50.0), Some(0.1));
    for i in 1..=30 {
        r.touch(1, TouchPhase::Move, at(&r, 50.0 + i as f32 * 10.0), Some(0.1 + i as f32 * 0.03));
    }
    // The palm comes down while the pen paints.
    let palm = r.to(200.0, 250.0);
    r.touch(2, TouchPhase::Start, palm, None);
    r.touch(2, TouchPhase::End, palm, None);
    r.touch(1, TouchPhase::End, at(&r, 350.0), None);
    let width = |x: i32| (0..300).filter(|y| r.pixel(x, *y) != WHITE).count();
    assert!(width(80) < 14 && width(330) > 30, "{} {}", width(80), width(330));
    assert_eq!((r.steps(), r.pixel(200, 250)), (1, WHITE));
    // From now on one finger moves the canvas.
    let before = r.app.session().unwrap().view.center;
    r.touch(3, TouchPhase::Start, pos2(600.0, 400.0), None);
    (1..5).for_each(|i| r.touch(3, TouchPhase::Move, pos2(600.0 + i as f32 * 20.0, 400.0), None));
    r.touch(3, TouchPhase::End, pos2(680.0, 400.0), None);
    assert_eq!(r.steps(), 1);
    assert!(r.app.session().unwrap().view.center.x < before.x - 5.0);
}

#[test]
fn fingers_move_the_view_and_undo() {
    let mut r = Robot::with_drawing("touch");
    r.simple_brush(20.0);
    r.app.settings.fingers = Fingers::Auto;
    let (a, b) = (r.to(100.0, 100.0), r.to(200.0, 100.0));
    r.drag(&[a, b]);
    assert_eq!(r.steps(), 1);
    // Two fingers apart: the first one starts to paint, which must be taken back.
    let c = r.app.canvas_rect.center();
    let zoom = r.app.session().unwrap().view.zoom;
    r.touch(1, TouchPhase::Start, c - vec2(50.0, 0.0), None);
    r.touch(2, TouchPhase::Start, c + vec2(50.0, 0.0), None);
    for i in 1..=10 {
        r.touch(1, TouchPhase::Move, c - vec2(50.0 + i as f32 * 5.0, 0.0), None);
        r.touch(2, TouchPhase::Move, c + vec2(50.0 + i as f32 * 5.0, 0.0), None);
    }
    r.touch(2, TouchPhase::End, c + vec2(100.0, 0.0), None);
    r.touch(1, TouchPhase::End, c - vec2(100.0, 0.0), None);
    let view = r.app.session().unwrap().view;
    assert!((view.zoom / zoom - 1.85).abs() < 0.25, "{}", view.zoom / zoom);
    assert_eq!(r.steps(), 1);
    let tap = |r: &mut Robot, n: u64| {
        (1..=n).for_each(|i| r.touch(i, TouchPhase::Start, c + vec2(i as f32 * 40.0 - 90.0, 0.0), None));
        (1..=n).for_each(|i| r.touch(i, TouchPhase::End, c + vec2(i as f32 * 40.0 - 90.0, 0.0), None));
        r.frames(2);
    };
    tap(&mut r, 2);
    assert_eq!((r.steps(), r.pixel(150, 100)), (0, WHITE), "two fingers undo");
    tap(&mut r, 3);
    assert_eq!((r.steps(), r.pixel(150, 100)), (1, RED), "three fingers redo");
}

#[test]
fn the_touch_button_turns_the_brush_into_an_eraser() {
    let mut r = Robot::with_drawing("button");
    r.simple_brush(30.0);
    let (a, b) = (r.to(100.0, 100.0), r.to(300.0, 100.0));
    r.drag(&[a, a.lerp(b, 0.5), b]);
    let button = r.at("Touch button");
    // A finger holds it while the pen paints.
    r.touch(7, TouchPhase::Start, button, None);
    r.touch(8, TouchPhase::Start, r.to(180.0, 100.0), Some(0.9));
    r.touch(8, TouchPhase::Move, r.to(220.0, 100.0), Some(0.9));
    r.touch(8, TouchPhase::End, r.to(220.0, 100.0), None);
    r.touch(7, TouchPhase::End, button, None);
    r.frames(1);
    assert_eq!((r.pixel(200, 100), r.pixel(120, 100)), (WHITE, RED));
    assert_eq!(r.app.tool, Tool::Brush);
    // The mouse turns it on with one click and to the second way with another.
    r.click("Touch button");
    r.click("Touch button");
    r.app.color.s = 0.0;
    let at = r.to(120.0, 100.0);
    r.click_at(at);
    assert_eq!(sketchcraft_core::color::hex(r.app.color.rgb()), "FF0000", "it picks colors");
    r.click("Touch button");
    assert!(!r.app.input.locked);
}

#[test]
fn layers_with_the_mouse() {
    let mut r = Robot::with_drawing("layers");
    r.app.settings.docks = vec![Dock::Layers];
    r.simple_brush(40.0);
    let (a, b) = (r.to(100.0, 100.0), r.to(300.0, 100.0));
    r.drag(&[a, a.lerp(b, 0.5), b]);
    r.click("New layer");
    r.app.color = sketchcraft_core::color::Hsv { h: 2.0 / 3.0, s: 1.0, v: 1.0 };
    let (a, b) = (r.to(200.0, 50.0), r.to(200.0, 150.0));
    r.drag(&[a, a.lerp(b, 0.5), b]);
    assert_eq!(r.pixel(200, 100), [0, 0, 255]);
    r.click("Show Layer 2");
    assert_eq!(r.pixel(200, 100), RED);
    r.click("Show Layer 2");
    r.click("Clip to layer below");
    assert_eq!((r.pixel(200, 100), r.pixel(200, 60)), ([0, 0, 255], WHITE));
    // Drag the upper layer below the other one.
    let (from, to) = (r.at("Layer Layer 2"), r.at("Layer Layer 1") + vec2(0.0, 15.0));
    r.drag(&[from + vec2(40.0, 0.0), from + vec2(40.0, 10.0), to, to]);
    let names: Vec<_> = r.app.session().unwrap().editor.doc().layers.iter().map(|l| l.props.name.clone()).collect();
    assert_eq!(names, ["Layer 2", "Layer 1"]);
    r.key(Key::Z, Modifiers::CTRL);
    // Mask: the brush hides.
    r.click("Layer Layer 1");
    r.click("Add mask");
    let (a, b) = (r.to(120.0, 100.0), r.to(130.0, 100.0));
    r.drag(&[a, b]);
    assert_eq!((r.pixel(125, 100), r.pixel(280, 100)), (WHITE, RED));
    r.click("Picture of Layer 1");
    assert!(!r.app.session().unwrap().editor.state().on_mask);
    r.click("Group layers");
    r.click("Open Group 1");
    assert!(r.find("Layer Layer 1").is_none(), "a closed group hides its layers");
}

#[test]
fn copy_and_paste() {
    let mut r = Robot::with_drawing("paste");
    r.simple_brush(40.0);
    let (a, b) = (r.to(60.0, 60.0), r.to(80.0, 60.0));
    r.drag(&[a, b]);
    r.frame(vec![Event::Cut]);
    assert_eq!(r.pixel(70, 60), WHITE);
    r.key(Key::V, Modifiers::CTRL | Modifiers::SHIFT);
    assert_eq!(r.pixel(70, 60), RED);
    let image = egui::ColorImage::filled([30, 30], egui::Color32::from_rgb(0, 200, 0));
    r.frame(vec![Event::PasteImage(std::sync::Arc::new(image))]);
    assert_eq!((r.pixel(200, 150), r.app.session().unwrap().editor.doc().layers.len()), ([0, 200, 0], 3));
}

#[test]
fn views_zoom_and_mirror() {
    let mut r = Robot::with_drawing("view");
    let at = r.to(100.0, 100.0);
    r.frame(vec![Event::PointerMoved(at)]);
    let wheel = |lines: f32| Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: vec2(0.0, lines),
        phase: TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    };
    r.frame(vec![wheel(3.0)]);
    assert!(r.to(100.0, 100.0).distance(at) < 0.5, "the point under the pointer stays");
    assert!(r.app.session().unwrap().view.zoom > 1.0);
    r.key(Key::H, Modifiers::NONE);
    assert!(r.app.session().unwrap().view.mirror);
    r.simple_brush(20.0);
    let (a, b) = (r.to(100.0, 100.0), r.to(150.0, 100.0));
    assert!(b.x < a.x);
    r.drag(&[a, b]);
    assert_eq!(r.pixel(125, 100), RED, "painting works in a mirrored view");
}

#[test]
fn symmetry_and_grid_from_the_panel() {
    let mut r = Robot::with_drawing("precision");
    r.simple_brush(20.0);
    r.app.settings.docks = vec![Dock::Precision];
    r.frames(2);
    r.click("Symmetry: Off");
    r.click("Vertical");
    let (a, b) = (r.to(50.0, 100.0), r.to(70.0, 100.0));
    r.drag(&[a, b]);
    assert_eq!((r.pixel(60, 100), r.pixel(340, 100)), (RED, RED));
    r.click("Grid: Off");
    r.click("Square");
    r.click("Strokes follow the grid");
    let (a, b) = (r.to(50.0, 200.0), r.to(150.0, 215.0));
    r.drag(&[a, a.lerp(b, 0.2), a.lerp(b, 0.6), b]);
    assert_eq!((r.pixel(140, 200), r.pixel(140, 213)), (RED, WHITE), "the stroke is straight");
}

#[test]
fn brushes_can_be_chosen_changed_and_kept() {
    let mut r = Robot::with_drawing("brushes");
    r.click("Ink");
    r.click("Brush Dry ink");
    assert_eq!(r.app.settings.options.brush.name, "Dry ink");
    r.click("Edit brush");
    let place = r.at("Try the brush here");
    r.drag(&[place - vec2(60.0, 0.0), place, place + vec2(60.0, 0.0)]);
    assert!(r.find("Clear the trial").is_some());
    let count = r.app.brushes.len();
    let spacing = r.find("Spacing").unwrap().1;
    r.click_at(spacing.left_center() + vec2(150.0, 0.0));
    assert_ne!(
        r.app.settings.options.brush.spacing,
        r.app.brushes.iter().find(|b| b.name == "Dry ink").unwrap().spacing
    );
    r.click("Save as new");
    assert_eq!((r.app.brushes.len(), r.app.brushes.last().unwrap().name.as_str()), (count + 1, "Dry ink 2"));
    r.click("Back to the brushes");
    r.app.restore_brushes();
    assert_eq!(r.app.brushes.len(), count + 1, "own brushes stay");
}

#[test]
fn shortcuts_can_be_changed() {
    let mut r = Robot::with_drawing("shortcuts");
    r.app.dialog = Some(Dialog::Settings(Default::default()));
    r.frames(2);
    r.click("Shortcuts");
    r.click("Keys for New drawing");
    r.key(Key::Z, Modifiers::CTRL);
    assert_eq!(r.app.shortcuts.text(Command::New), "Ctrl+N", "keys that are used are refused");
    r.click("Keys for New drawing");
    r.key(Key::F7, Modifiers::NONE);
    r.click("Done");
    assert!(r.app.dialog.is_none());
    r.key(Key::F7, Modifiers::NONE);
    assert!(matches!(r.app.dialog, Some(Dialog::New(_))));
}

/// Every command and every named control, in both looks, in a small window: nothing may panic.
#[test]
fn everything_can_be_pressed() {
    let mut r = Robot::with_drawing("everything");
    let skip = ["Open", "Place image", "Save as", "Export", "Settings", "Full screen"];
    for c in Command::ALL {
        if !skip.iter().any(|s| c.name().starts_with(s)) {
            let ctx = r.ctx.clone();
            r.app.run(&ctx, *c);
            r.frames(1);
            r.app.dialog = None;
            if r.app.current.is_none() {
                r.app.new_drawing(200, 200, 72.0, None);
            }
        }
    }
    r.app.hidden = false;
    r.app.settings.docks = vec![Dock::Color, Dock::Layers, Dock::Precision];
    for tool in [Tool::Brush, Tool::Select, Tool::Fill, Tool::Shapes, Tool::Eyedropper] {
        r.app.choose_tool(tool);
        r.frames(2);
        // Buttons that open a window of the system would stop the test.
        let files = ["Place image", "Open", "Export", "Canvas"];
        let names: Vec<_> = r.nodes.iter().filter(|n| n.1.width() < 400.0 && !n.3).map(|n| n.0.clone()).collect();
        for name in names {
            if files.iter().any(|f| name.starts_with(f)) || r.find(&name).is_none() {
                continue;
            }
            r.click(&name);
            r.key(Key::Escape, Modifiers::NONE);
            r.app.dialog = None;
            if r.app.current.is_none() {
                r.app.new_drawing(200, 200, 72.0, None);
                r.frames(2);
            }
        }
    }
}
