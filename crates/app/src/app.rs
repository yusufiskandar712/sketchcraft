//! The program: what is open, what is chosen, and how commands are carried out.

use crate::brushes::BrushPanel;
use crate::canvas::Input;
use crate::commands::{Command, Shortcuts};
use crate::dialogs::Dialog;
use crate::home::Home;
use crate::session::{Session, View};
use crate::settings::{Dock, Settings, load_brushes, save_brushes};
use crate::storage::{self, Jobs, Message, Recovery};
use crate::theme;
use crate::tools::{Box4, Drag, Tool, center};
use drawcraft_core::brush::Brush;
use drawcraft_core::color::{Hsv, to_bytes};
use drawcraft_core::doc::{Document, LayerId};
use drawcraft_core::edit::{Clip, Done, Turn};
use drawcraft_core::fill::Paint;
use drawcraft_core::format::EXTENSION;
use drawcraft_core::geom::p2;
use drawcraft_core::image_io;
use drawcraft_core::mask::Mask;
use drawcraft_core::precision::SymmetryKind;
use eframe::egui::{self, Color32, ColorImage, Context, Event, Id, Key, Rect, Ui, ViewportCommand, vec2};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub struct Notice {
    pub text: String,
    pub problem: bool,
    until: Instant,
}

pub struct App {
    folder: PathBuf,
    pub settings: Settings,
    stored: String,
    next_store: Instant,
    pub shortcuts: Shortcuts,
    pub brushes: Vec<Brush>,
    stored_brushes: Vec<Brush>,
    pub brush_panel: BrushPanel,
    pub sessions: Vec<Session>,
    /// None is the home screen.
    pub current: Option<usize>,
    next_id: u64,
    pub color: Hsv,
    pub tool: Tool,
    pub tool_before: Tool,
    pub drag: Option<Drag>,
    pub frame_box: Option<Box4>,
    pub input: Input,
    pub canvas_rect: Rect,
    pub window: Rect,
    pub dialog: Option<Dialog>,
    pub notices: Vec<Notice>,
    pub home: Home,
    pub jobs: Jobs,
    recovery: Option<Recovery>,
    pub clip: Option<Clip>,
    pub hidden: bool,
    /// Sessions that close when they are saved.
    closing: Vec<u64>,
    quitting: bool,
    /// The layer whose name is being typed.
    pub renaming: Option<(LayerId, String)>,
    /// Milliseconds of the last frames.
    pub frame_ms: f32,
}

impl App {
    pub fn new(ctx: &Context, folder: PathBuf) -> Self {
        let settings = Settings::load(&folder);
        theme::install(ctx);
        theme::choose(ctx, settings.look);
        ctx.set_zoom_factor(settings.scale);
        ctx.options_mut(|o| {
            o.zoom_with_keyboard = false;
            o.quit_shortcuts.clear();
        });
        let brushes = load_brushes(&folder);
        let jobs = Jobs::new(ctx);
        let mut app = Self {
            stored: settings.text(),
            shortcuts: Shortcuts::new(&settings.shortcuts),
            color: Hsv::from_rgb(settings.color, Hsv { h: 0.0, s: 0.0, v: 0.0 }),
            folder,
            settings,
            next_store: Instant::now(),
            stored_brushes: brushes.clone(),
            brushes,
            brush_panel: BrushPanel::default(),
            sessions: Vec::new(),
            current: None,
            next_id: 1,
            tool: Tool::Brush,
            tool_before: Tool::Brush,
            drag: None,
            frame_box: None,
            input: Input::default(),
            canvas_rect: Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0)),
            window: Rect::ZERO,
            dialog: None,
            notices: Vec::new(),
            home: Home::default(),
            jobs,
            recovery: None,
            clip: None,
            hidden: false,
            closing: Vec::new(),
            quitting: false,
            renaming: None,
            frame_ms: 0.0,
        };
        match Recovery::start(&app.settings.library) {
            Ok((recovery, found)) => {
                found.into_iter().for_each(|path| app.jobs.open(path, true));
                app.recovery = Some(recovery);
            }
            Err(e) => app.complain(format!("Unsaved drawings cannot be protected: {e}")),
        }
        app.refresh();
        app
    }

    pub fn session(&self) -> Option<&Session> {
        self.current.and_then(|i| self.sessions.get(i))
    }
    pub fn session_mut(&mut self) -> Option<&mut Session> {
        self.current.and_then(|i| self.sessions.get_mut(i))
    }
    /// Does something with the current drawing and shows what went wrong.
    pub fn edit(&mut self, change: impl FnOnce(&mut Session) -> Done) {
        if let Some(Err(problem)) = self.session_mut().map(change) {
            self.complain(problem);
        }
    }

    pub fn tell(&mut self, text: impl Into<String>) {
        self.note(text.into(), false);
    }
    pub fn complain(&mut self, text: impl Into<String>) {
        self.note(text.into(), true);
    }
    fn note(&mut self, text: String, problem: bool) {
        self.notices.retain(|n| n.text != text);
        let seconds = if problem { 7 } else { 3 };
        self.notices.push(Notice { text, problem, until: Instant::now() + Duration::from_secs(seconds) });
    }

    pub fn symmetry_open(&self) -> bool {
        let on = self.session().is_some_and(|s| s.editor.symmetry.kind != SymmetryKind::Off);
        on && !self.hidden && self.settings.docks.contains(&Dock::Precision)
    }

    pub fn remember_color(&mut self) {
        let c = self.color.rgb();
        let list = &mut self.settings.recent_colors;
        if list.first().is_none_or(|l| to_bytes(*l) != to_bytes(c)) {
            list.retain(|l| to_bytes(*l) != to_bytes(c));
            list.insert(0, c);
            list.truncate(20);
        }
    }

    /// Looks for drawings on the disk again.
    pub fn refresh(&mut self) {
        self.jobs.list(self.settings.library.clone(), self.settings.recent_files.clone());
    }

    // Drawings

    pub fn add(&mut self, doc: Document, name: String) -> &mut Session {
        self.leave();
        let mut s = Session::new(self.next_id, doc, name);
        s.editor.history_bytes = (self.settings.history_mb as usize) << 20;
        self.next_id += 1;
        self.sessions.push(s);
        self.current = Some(self.sessions.len() - 1);
        self.sessions.last_mut().expect("it was just added")
    }

    pub fn new_drawing(&mut self, w: u32, h: u32, ppi: f32, paper: Option<[f32; 3]>) {
        if let Err(problem) = drawcraft_core::doc::check_size(w, h) {
            return self.complain(problem);
        }
        let used = |n: &String| self.sessions.iter().any(|s| s.name == *n) || self.home.has(n);
        let name = (1..).map(|i| if i == 1 { "Untitled".into() } else { format!("Untitled {i}") }).find(|n| !used(n));
        self.add(Document::new(w, h, ppi, paper), name.expect("there is always another number"));
    }

    /// Ends what is in progress before something else is shown.
    fn leave(&mut self) {
        self.cancel_drag();
        if let Some(s) = self.session_mut() {
            s.editor.finish();
        }
        if matches!(self.tool, Tool::Transform | Tool::Liquify) {
            self.tool = self.tool_before;
        }
        (self.frame_box, self.renaming) = (None, None);
    }

    pub fn show(&mut self, to: Option<usize>) {
        if to != self.current {
            self.leave();
            self.current = to;
            if to.is_none() {
                self.refresh();
            }
        }
    }

    pub fn open(&mut self, path: &Path) {
        if let Some(i) = self.sessions.iter().position(|s| s.path.as_deref() == Some(path)) {
            self.show(Some(i));
        } else {
            self.jobs.open(path.into(), false);
        }
    }

    fn save(&mut self, i: usize, to: Option<PathBuf>) {
        let others = self.sessions.iter().enumerate().filter(|(k, _)| *k != i);
        let taken: Vec<_> = others.flat_map(|(_, s)| [s.path.clone(), s.saving.clone()]).flatten().collect();
        let Some(s) = self.sessions.get_mut(i) else { return };
        s.editor.finish();
        if s.saving.is_some() {
            s.again = Some(to);
            return;
        }
        let new = || storage::free_path(&self.settings.library, &s.name, &taken);
        let path = to.or_else(|| s.path.clone()).unwrap_or_else(new);
        if taken.contains(&path) {
            self.quitting = false;
            return self.complain(format!("{} is open in another tab. Choose another name.", path.display()));
        }
        s.saving = Some(path.clone());
        self.jobs.save(s.id, s.editor.revision(), s.editor.doc().clone(), path);
    }

    fn save_as(&mut self, i: usize) {
        let Some(s) = self.sessions.get(i) else { return };
        let dialog = rfd::FileDialog::new()
            .add_filter("DrawCraft drawing", &[EXTENSION])
            .set_directory(s.path.as_deref().and_then(Path::parent).unwrap_or(&self.settings.library))
            .set_file_name(format!("{}.{EXTENSION}", storage::clean_name(&s.name)));
        if let Some(path) = dialog.save_file() {
            self.save(i, Some(path.with_extension(EXTENSION)));
        }
    }

    pub fn ask_open(&mut self) {
        let mut all = vec![EXTENSION];
        all.extend(image_io::READABLE);
        let files = rfd::FileDialog::new()
            .add_filter("Drawings and pictures", &all)
            .set_directory(&self.settings.library)
            .pick_files();
        files.into_iter().flatten().for_each(|p| self.open(&p));
    }

    fn place_image(&mut self) {
        if let Some(path) = rfd::FileDialog::new().add_filter("Pictures", &image_io::READABLE).pick_file() {
            self.place(&path);
        }
    }

    /// Adds a picture as a layer in the middle of the view.
    pub fn place(&mut self, path: &Path) {
        let read = std::fs::read(path).map_err(|e| e.to_string()).and_then(|d| image_io::open(&d));
        match read {
            Ok((_, _, pixels, note)) => {
                let bounds = pixels.bounds();
                self.paste(Clip { pixels, bounds }, "Place image", true);
                note.into_iter().for_each(|n| self.tell(n));
            }
            Err(problem) => self.complain(problem),
        }
    }

    /// Closes at once or asks first.
    pub fn close(&mut self, i: usize) {
        let Some(s) = self.sessions.get_mut(i) else { return };
        s.editor.finish();
        let (id, modified) = (s.id, s.editor.is_modified());
        if modified { self.dialog = Some(Dialog::Close(id)) } else { self.drop_session(id) }
    }

    pub fn close_answer(&mut self, id: u64, save: bool) {
        let Some(i) = self.sessions.iter().position(|s| s.id == id) else { return };
        if save {
            self.closing.push(id);
            self.save(i, None);
        } else {
            self.drop_session(id);
        }
    }

    pub fn quit_answer(&mut self, ctx: &Context, save: bool) {
        self.quitting = true;
        for i in 0..self.sessions.len() {
            if save && self.sessions[i].editor.is_modified() {
                self.save(i, None);
            }
        }
        if !save {
            self.sessions.clear();
            self.current = None;
            self.forget_recovery();
        }
        self.finish_quit(ctx);
    }

    fn finish_quit(&mut self, ctx: &Context) {
        if self.quitting && !self.sessions.iter().any(|s| s.editor.is_modified()) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn drop_session(&mut self, id: u64) {
        let Some(i) = self.sessions.iter().position(|s| s.id == id) else { return };
        self.leave();
        let s = self.sessions.remove(i);
        if let Some(file) = s.recovery_file {
            let _ = std::fs::remove_file(file);
        }
        self.current = match self.current {
            Some(c) if c > i => Some(c - 1),
            Some(c) if c == i => (!self.sessions.is_empty()).then(|| i.min(self.sessions.len() - 1)),
            c => c,
        };
        if self.current.is_none() {
            self.refresh();
        }
    }

    /// The copies of this run are not needed after everything was saved or given up.
    fn forget_recovery(&mut self) {
        if let Some(r) = &self.recovery {
            storage::drawings(&r.folder).iter().for_each(|e| {
                let _ = std::fs::remove_file(&e.path);
            });
        }
    }

    pub fn export(&mut self, how: image_io::Export) {
        let Some(s) = self.session() else { return };
        let kind = how.kind;
        let dialog = rfd::FileDialog::new()
            .add_filter(kind.name(), &[kind.extension()])
            .set_directory(s.path.as_deref().and_then(Path::parent).unwrap_or(&self.settings.library))
            .set_file_name(format!("{}.{}", storage::clean_name(&s.name), kind.extension()));
        if let Some(path) = dialog.save_file() {
            let doc = s.editor.doc().clone();
            self.jobs.export(doc, how, path);
            self.tell("Exporting…");
        }
    }

    // Clipboard

    fn copy(&mut self, ctx: &Context, all: bool, cut: bool) {
        let Some(s) = self.session_mut() else { return };
        s.editor.finish();
        match if cut { s.editor.cut() } else { s.editor.copy(all) } {
            Ok(clip) => {
                ctx.copy_image(clip_image(&clip));
                self.clip = Some(clip);
                self.tell(if cut { "Cut" } else { "Copied" });
            }
            Err(problem) => self.complain(problem),
        }
    }

    fn paste(&mut self, clip: Clip, name: &str, in_middle: bool) {
        let choose = |s: &mut Session| {
            let b = clip.bounds;
            // In the middle of what can be seen, but not where most of it would be cut off.
            let (w, h) = (s.editor.doc().width as f32, s.editor.doc().height as f32);
            let keep = |c: f32, size: i32, all: f32| {
                let half = (size as f32 / 2.0).min(all / 2.0);
                c.clamp(half, all - half)
            };
            let to = p2(keep(s.view.center.x, b.w(), w), keep(s.view.center.y, b.h(), h));
            s.editor.paste(name, &clip, in_middle.then_some(to))
        };
        self.edit(choose);
    }

    fn paste_image(&mut self, image: &ColorImage) {
        // Our own copy still knows more colors than the clipboard of the system.
        if let Some(clip) = self.clip.as_ref().filter(|c| alike(&clip_image(c), image)).cloned() {
            return self.paste(clip, "Paste", true);
        }
        let [w, h] = image.resolution();
        let bytes: Vec<u8> = image.pixels().iter().flat_map(Color32::to_srgba_unmultiplied).collect();
        let pixels = image_io::from_rgba8(w as u32, h as u32, &bytes);
        let bounds = pixels.bounds();
        self.paste(Clip { pixels, bounds }, "Paste", true);
    }

    // Commands

    pub fn run(&mut self, ctx: &Context, c: Command) {
        if let Some(tool) = c.tool() {
            if self.current.is_some() {
                self.choose_tool(tool);
            }
            return;
        }
        match c {
            Command::New => return self.dialog = Some(Dialog::new_drawing()),
            Command::Open => return self.ask_open(),
            Command::Home => return self.show(None),
            Command::Settings => return self.dialog = Some(Dialog::Settings(Default::default())),
            Command::HidePanels => return self.hidden = !self.hidden,
            Command::FullScreen => {
                let on = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                return ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!on));
            }
            Command::NextDrawing if !self.sessions.is_empty() => {
                return self.show(Some(self.current.map_or(0, |c| (c + 1) % self.sessions.len())));
            }
            _ => {}
        }
        let Some(i) = self.current else { return };
        let middle = self.canvas_rect.center();
        let color = self.color.rgb();
        match c {
            Command::Save => self.save(i, None),
            Command::SaveAs => self.save_as(i),
            Command::Export => self.dialog = Some(Dialog::Export(Default::default())),
            Command::PlaceImage => self.place_image(),
            Command::CloseDrawing => self.close(i),
            Command::Undo | Command::Redo => {
                let undo = c == Command::Undo;
                // Changes in the box are one step with the rest of the transformation.
                self.cancel_drag();
                let done = self.session_mut().is_some_and(|s| if undo { s.editor.undo() } else { s.editor.redo() });
                if !done {
                    self.tell(if undo { "Nothing to undo" } else { "Nothing to redo" });
                }
            }
            Command::CopyAll => self.copy(ctx, true, false),
            Command::PasteInPlace => match self.clip.clone() {
                Some(clip) => self.paste(clip, "Paste in place", false),
                None => self.complain("Nothing was copied in DrawCraft yet."),
            },
            Command::Clear => self.edit(|s| s.editor.clear()),
            Command::FillColor => {
                self.remember_color();
                self.edit(|s| s.editor.fill_selection("Fill with color", Paint::Solid(color, 1.0)));
            }
            Command::SelectAll => self.edit(|s| s.editor.select_all()),
            Command::Deselect => self.edit(|s| s.editor.deselect()),
            Command::InvertSelection => self.edit(|s| s.editor.change_selection("Invert selection", Mask::invert)),
            Command::SelectLayer => self.edit(|s| s.editor.select_layer()),
            Command::Smaller | Command::Larger => self.resize_brush(c == Command::Larger),
            Command::SwapColors => {
                let second = std::mem::replace(&mut self.settings.second, color);
                self.color = Hsv::from_rgb(second, self.color);
            }
            Command::AddLayer => self.edit(|s| s.editor.add_layer()),
            Command::DuplicateLayer => self.edit(|s| s.editor.duplicate_layers()),
            Command::DeleteLayer => self.edit(|s| s.editor.delete_layers()),
            Command::GroupLayers => self.edit(|s| s.editor.group_layers()),
            Command::Ungroup => self.edit(|s| s.editor.ungroup()),
            Command::MergeLayers => self.edit(|s| s.editor.merge()),
            Command::Flatten => self.edit(|s| s.editor.flatten()),
            Command::LayerUp | Command::LayerDown => self.edit(|s| s.editor.shift_layer(c == Command::LayerUp)),
            Command::ClipLayer => self.edit(|s| {
                let id = s.editor.state().active;
                s.editor.set_props(id, "Clip to layer below", false, |p| p.clip = !p.clip)
            }),
            Command::AddMask => self.edit(|s| s.editor.add_mask()),
            Command::TurnRight
            | Command::TurnLeft
            | Command::TurnHalf
            | Command::FlipHorizontal
            | Command::FlipVertical => {
                let how = match c {
                    Command::TurnRight => Turn::Right,
                    Command::TurnLeft => Turn::Left,
                    Command::TurnHalf => Turn::Half,
                    Command::FlipHorizontal => Turn::FlipHorizontal,
                    _ => Turn::FlipVertical,
                };
                self.edit(|s| {
                    s.fit = true;
                    s.editor.turn(how)
                });
            }
            Command::CanvasSize | Command::ImageSize => {
                let Some(s) = self.session() else { return };
                self.dialog = Some(Dialog::size(s.editor.doc(), c == Command::CanvasSize));
            }
            Command::ZoomIn => self.turn_view(ctx, middle, middle, 1.25, 0.0),
            Command::ZoomOut => self.turn_view(ctx, middle, middle, 0.8, 0.0),
            Command::Fit | Command::FullSize | Command::MirrorView | Command::ResetRotation => {
                let (rect, dense) = (self.canvas_rect, ctx.pixels_per_point());
                let Some(s) = self.session_mut() else { return };
                match c {
                    Command::Fit => {
                        let mirror = s.view.mirror;
                        s.view = View { mirror, ..View::fit(s.editor.doc(), rect, dense) };
                    }
                    Command::FullSize => s.view.zoom = 1.0,
                    Command::MirrorView => {
                        s.view.mirror = !s.view.mirror;
                        s.view.angle = (-s.view.angle).rem_euclid(std::f32::consts::TAU);
                    }
                    _ => s.view.angle = 0.0,
                }
            }
            _ => {}
        }
    }

    fn keys(&mut self, ctx: &Context) {
        let events = ctx.input(|i| i.events.clone());
        let typing = ctx.text_edit_focused();
        for event in events {
            match event {
                Event::Key { key, pressed: true, repeat, modifiers, .. } => {
                    if self.dialog.is_some() || typing {
                        continue;
                    }
                    if self.editing_key(ctx, key, modifiers.shift) {
                        continue;
                    }
                    // A control that has the focus keeps the keys it needs.
                    let taken =
                        ctx.memory(|m| m.focused()).is_some() && matches!(key, Key::Tab | Key::Enter | Key::Space);
                    if let (Some(c), false) = (self.shortcuts.find(modifiers, key), taken) {
                        if !repeat || c.repeats() {
                            self.run(ctx, c);
                        }
                    }
                }
                Event::Copy | Event::Cut if !typing && self.dialog.is_none() => {
                    self.copy(ctx, false, matches!(event, Event::Cut));
                }
                Event::PasteImage(image) if !typing && self.dialog.is_none() => {
                    if self.current.is_some() {
                        self.paste_image(&image);
                    } else {
                        let [w, h] = image.resolution();
                        if drawcraft_core::doc::check_size(w as u32, h as u32).is_ok() {
                            self.add(Document::new(w as u32, h as u32, 72.0, None), "From clipboard".into());
                            self.paste_image(&image);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Enter, Escape, arrows and numbers while something is in progress.
    fn editing_key(&mut self, ctx: &Context, key: Key, large: bool) -> bool {
        if self.current.is_none() || ctx.memory(|m| m.focused()).is_some() {
            return false;
        }
        if key == Key::Escape && self.drag.is_some() {
            self.cancel_drag();
            return true;
        }
        let step = if large { 10.0 } else { 1.0 };
        let by = match key {
            Key::ArrowLeft => p2(-step, 0.0),
            Key::ArrowRight => p2(step, 0.0),
            Key::ArrowUp => p2(0.0, -step),
            Key::ArrowDown => p2(0.0, step),
            Key::Enter if matches!(self.tool, Tool::Transform | Tool::Liquify) => {
                self.choose_tool(self.tool_before);
                return true;
            }
            Key::Escape if matches!(self.tool, Tool::Transform | Tool::Liquify) => {
                self.give_up_tool();
                return true;
            }
            _ => {
                let digit = ctx.input(|i| i.modifiers.is_none()).then(|| key.name().parse::<u32>().ok()).flatten();
                let (Some(n), true) = (digit, self.tool.paints()) else { return false };
                let part = if n == 0 { 1.0 } else { n as f32 / 10.0 };
                self.settings.options.brush_of(self.tool).opacity = part;
                self.tell(format!("Opacity {:.0}%", part * 100.0));
                return true;
            }
        };
        match self.frame_box {
            Some(b) => {
                self.set_box(b.quad.map(|p| p + by));
                true
            }
            None => false,
        }
    }

    /// Ends Transform or Liquify without keeping the changes.
    pub fn give_up_tool(&mut self) {
        self.cancel_drag();
        if let Some(s) = self.session_mut() {
            s.editor.cancel();
        }
        self.choose_tool(self.tool_before);
    }

    pub fn turn_box(&mut self, how: Turn) {
        let Some(b) = self.frame_box else { return };
        let q = b.quad;
        let c = center(&q);
        let quarter = |a: f32| q.map(|p| c + (p - c).rot(a));
        self.set_box(match how {
            Turn::FlipHorizontal => [q[1], q[0], q[3], q[2]],
            Turn::FlipVertical => [q[3], q[2], q[1], q[0]],
            Turn::Right => quarter(std::f32::consts::FRAC_PI_2),
            Turn::Left => quarter(-std::f32::consts::FRAC_PI_2),
            Turn::Half => quarter(std::f32::consts::PI),
        });
    }

    fn messages(&mut self, ctx: &Context) {
        while let Ok(message) = self.jobs.receive.try_recv() {
            match message {
                Message::Saved { session, revision, path, result } => {
                    let closing = self.closing.iter().position(|c| *c == session).map(|i| self.closing.remove(i));
                    let Some(i) = self.sessions.iter().position(|s| s.id == session) else { continue };
                    let s = &mut self.sessions[i];
                    s.saving = None;
                    let again = s.again.take();
                    if let Err(problem) = result {
                        self.quitting = false;
                        self.complain(problem);
                        continue;
                    }
                    s.editor.mark_saved(revision);
                    s.name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    s.path = Some(path.clone());
                    if let Some(file) = s.recovery_file.take() {
                        let _ = std::fs::remove_file(file);
                    }
                    let (text, modified) = (format!("Saved {}", s.name), s.editor.is_modified());
                    self.tell(text);
                    self.remember_file(path);
                    if let Some(to) = again.filter(|to| to.is_some() || modified) {
                        self.closing.extend(closing);
                        self.save(i, to);
                        continue;
                    }
                    if closing.is_some() {
                        self.drop_session(session);
                    }
                    self.finish_quit(ctx);
                }
                Message::Recovery { session, revision, result } => {
                    let Some(s) = self.sessions.iter_mut().find(|s| s.id == session) else { continue };
                    s.recovery = (revision, Instant::now());
                    if let Err(problem) = result {
                        self.complain(format!("No recovery copy: {problem}"));
                    }
                }
                Message::Exported { path, result } => match result {
                    Ok(()) => self.tell(format!("Exported {}", path.display())),
                    Err(problem) => self.complain(problem),
                },
                Message::Opened { path, recovered, result } => match result {
                    Ok(opened) => {
                        let stem = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let name = if recovered { format!("{stem} (recovered)") } else { stem };
                        let s = self.add(opened.doc, name);
                        if recovered {
                            s.recovery_file = Some(path);
                            s.editor.mark_unsaved();
                            self.tell("A drawing that was not saved is back.");
                        } else if opened.is_drawing && opened.note.is_none() {
                            s.path = Some(path.clone());
                            self.remember_file(path);
                        } else if opened.is_drawing {
                            // It gets a new file, because the damaged one may still be of use.
                            s.editor.mark_unsaved();
                        }
                        opened.note.into_iter().for_each(|n| self.complain(n));
                    }
                    Err(problem) => self.complain(problem),
                },
                Message::Listed(all, deleted) => self.home.listed(all, deleted),
                Message::Thumbnail { path, changed, result } => self.home.thumbnail(ctx, path, changed, result),
            }
        }
    }

    fn remember_file(&mut self, path: PathBuf) {
        let list = &mut self.settings.recent_files;
        list.retain(|p| *p != path);
        list.insert(0, path);
        list.truncate(60);
    }

    /// Copies of unsaved drawings, and settings that changed.
    fn background(&mut self, ctx: &Context) {
        let pause = Duration::from_secs_f32(self.settings.recovery_minutes * 60.0);
        if let Some(r) = &self.recovery {
            for s in &mut self.sessions {
                let (revision, written) = s.recovery;
                let due = written.elapsed() >= pause && s.editor.revision() != revision;
                if due && s.editor.is_modified() && !s.editor.is_live() && s.saving.is_none() {
                    let file = s.recovery_file.get_or_insert_with(|| {
                        r.folder.join(format!("{} {}.{EXTENSION}", storage::clean_name(&s.name), s.id))
                    });
                    // Not again while this one is being written.
                    s.recovery.1 = Instant::now();
                    self.jobs.save_recovery(s.id, s.editor.revision(), s.editor.doc().clone(), file.clone());
                }
            }
        }
        if self.next_store <= Instant::now() {
            self.next_store = Instant::now() + Duration::from_secs(5);
            self.store();
        }
        if !self.sessions.is_empty() {
            ctx.request_repaint_after(Duration::from_secs(20));
        }
    }

    fn store(&mut self) {
        self.settings.color = self.color.rgb();
        let text = self.settings.text();
        if text != self.stored {
            match Settings::save(&self.folder, &text) {
                Ok(()) => self.stored = text,
                Err(problem) => self.complain(problem),
            }
        }
        if self.brushes != self.stored_brushes {
            match save_brushes(&self.folder, &self.brushes) {
                Ok(()) => self.stored_brushes = self.brushes.clone(),
                Err(problem) => self.complain(problem),
            }
        }
    }

    fn dropped(&mut self, ctx: &Context) {
        let files: Vec<_> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        for path in files {
            let is_drawing = path.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION));
            if is_drawing || self.current.is_none() { self.open(&path) } else { self.place(&path) }
        }
    }

    /// One frame. Without eframe, so that tests can use it as well.
    pub fn frame_ui(&mut self, ui: &mut Ui) {
        let start = Instant::now();
        let ctx = ui.ctx().clone();
        self.messages(&ctx);
        if ctx.input(|i| i.viewport().close_requested()) {
            self.leave();
            if self.sessions.iter().any(|s| s.editor.is_modified()) {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                // Asked already, and the files are being written.
                if !(self.quitting && self.sessions.iter().any(|s| s.saving.is_some())) {
                    self.quitting = false;
                    self.dialog = Some(Dialog::Quit);
                }
            }
        }
        self.keys(&ctx);
        self.dropped(&ctx);
        // Another command can end these tools, such as undo.
        let live = self.session().is_some_and(|s| s.editor.is_live());
        if matches!(self.tool, Tool::Transform | Tool::Liquify) && !live {
            (self.drag, self.frame_box, self.tool) = (None, None, self.tool_before);
        }
        if self.current.is_some() {
            self.workspace(ui);
        } else {
            self.home_screen(ui);
        }
        self.show_dialog(&ctx);
        self.show_notices(&ctx);
        self.background(&ctx);
        let title = self.session().map_or("DrawCraft".into(), |s| {
            format!("{}{} – DrawCraft", s.name, if s.editor.is_modified() { " •" } else { "" })
        });
        let known = Id::unique("window title");
        if ctx.data(|d| d.get_temp::<String>(known)).as_ref() != Some(&title) {
            ctx.data_mut(|d| d.insert_temp(known, title.clone()));
            ctx.send_viewport_cmd(ViewportCommand::Title(title));
        }
        self.frame_ms = self.frame_ms * 0.9 + start.elapsed().as_secs_f32() * 100.0;
    }

    fn show_notices(&mut self, ctx: &Context) {
        self.notices.retain(|n| n.until > Instant::now());
        if self.notices.is_empty() {
            return;
        }
        let p = theme::at(ctx);
        egui::Area::new(Id::unique("notices"))
            .anchor(egui::Align2::CENTER_BOTTOM, vec2(0.0, -64.0))
            .order(egui::Order::Tooltip)
            .interactable(false)
            .show(ctx, |ui| {
                ui.set_max_width(520.0);
                for n in &self.notices {
                    ui.vertical_centered(|ui| {
                        egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| {
                            ui.colored_label(if n.problem { p.danger } else { p.text }, &n.text);
                        });
                    });
                }
            });
        ctx.request_repaint_after(Duration::from_millis(400));
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.frame_ui(ui);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.store();
        self.jobs.finish();
        if !self.sessions.iter().any(|s| s.editor.is_modified()) {
            self.forget_recovery();
        }
    }
}

fn clip_image(clip: &Clip) -> ColorImage {
    let b = clip.bounds;
    let pixels = (b.y0..b.y1).flat_map(|y| (b.x0..b.x1).map(move |x| (x, y)));
    let pixels = pixels.map(|(x, y)| {
        let [r, g, b, a] = clip.pixels.px(x, y).map(|v| (v >> 8) as u8);
        Color32::from_rgba_premultiplied(r, g, b, a)
    });
    ColorImage::new([b.w() as usize, b.h() as usize], pixels.collect())
}

/// The clipboard rounds a little, so the pictures are never exactly the same.
fn alike(a: &ColorImage, b: &ColorImage) -> bool {
    let far = |(a, b): (&Color32, &Color32)| {
        a.to_srgba_unmultiplied().iter().zip(b.to_srgba_unmultiplied()).any(|(x, y)| x.abs_diff(y) > 6 && a.a() > 60)
    };
    a.resolution() == b.resolution()
        && a.pixels().iter().zip(b.pixels()).filter(|p| far(*p)).count() * 200 <= a.pixels().len()
}
