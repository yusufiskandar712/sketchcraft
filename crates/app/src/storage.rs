//! Drawings on the disk. Slow work happens in the background and reports back with a [`Message`].

use eframe::egui::{self, ColorImage};
use sketchcraft_core::doc::Document;
use sketchcraft_core::format::{self, EXTENSION, write_file};
use sketchcraft_core::image_io::{self, Export};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::SystemTime;

pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub changed: SystemTime,
    pub bytes: u64,
}

pub enum Message {
    Saved {
        session: u64,
        revision: u64,
        path: PathBuf,
        result: Result<(), String>,
    },
    Recovery {
        session: u64,
        revision: u64,
        result: Result<(), String>,
    },
    Exported {
        path: PathBuf,
        result: Result<(), String>,
    },
    Opened {
        path: PathBuf,
        recovered: bool,
        result: Result<Opened, String>,
    },
    /// The library and the deleted drawings, newest first.
    Listed(Vec<Entry>, Vec<Entry>),
    Thumbnail {
        path: PathBuf,
        changed: SystemTime,
        result: Option<(u32, u32, ColorImage)>,
    },
}

pub struct Opened {
    pub doc: Document,
    /// Pictures of other programs have no SketchCraft file yet.
    pub is_drawing: bool,
    pub note: Option<String>,
}

pub struct Jobs {
    ctx: egui::Context,
    /// One more owner for every file that is being written.
    writing: Arc<()>,
    send: Sender<Message>,
    pub receive: Receiver<Message>,
}

impl Jobs {
    pub fn new(ctx: &egui::Context) -> Self {
        let (send, receive) = channel();
        Self { ctx: ctx.clone(), writing: Arc::new(()), send, receive }
    }

    fn run(&self, work: impl FnOnce(&dyn Fn(Message)) + Send + 'static) {
        let (send, ctx) = (self.send.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            work(&|m| {
                // Nobody listens anymore when the program ends.
                let _ = send.send(m);
                ctx.request_repaint();
            });
        });
    }

    fn write(&self, work: impl FnOnce(&dyn Fn(Message)) + Send + 'static) {
        let writing = self.writing.clone();
        self.run(move |done| {
            work(done);
            drop(writing);
        });
    }

    /// Waits until all files are written. For the end of the program.
    pub fn finish(&self) {
        while Arc::strong_count(&self.writing) > 1 {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    pub fn save(&self, session: u64, revision: u64, doc: Document, path: PathBuf) {
        self.write(move |done| {
            let result = write_drawing(&doc, &path);
            done(Message::Saved { session, revision, path, result });
        });
    }
    pub fn save_recovery(&self, session: u64, revision: u64, doc: Document, path: PathBuf) {
        self.write(move |done| done(Message::Recovery { session, revision, result: write_drawing(&doc, &path) }));
    }
    pub fn export(&self, doc: Document, how: Export, path: PathBuf) {
        self.write(move |done| {
            let result = image_io::export(&doc, how).and_then(|data| write_file(&path, &data));
            done(Message::Exported { path, result });
        });
    }
    pub fn open(&self, path: PathBuf, recovered: bool) {
        self.run(move |done| {
            let result = read(&path);
            done(Message::Opened { path, recovered, result });
        });
    }
    pub fn list(&self, library: PathBuf, recent: Vec<PathBuf>) {
        self.run(move |done| {
            let mut all = drawings(&library);
            for path in recent {
                if !all.iter().any(|e| e.path == path) {
                    all.extend(entry(&path));
                }
            }
            all.sort_by_key(|e| std::cmp::Reverse(e.changed));
            let deleted = drawings(&deleted_folder(&library));
            let files: Vec<_> = all.iter().chain(&deleted).map(|e| (e.path.clone(), e.changed)).collect();
            done(Message::Listed(all, deleted));
            for (path, changed) in files {
                let result = thumbnail(&path);
                done(Message::Thumbnail { path, changed, result });
            }
        });
    }
}

pub fn write_drawing(doc: &Document, path: &Path) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("The folder {} was not made: {e}", dir.display()))?;
    }
    write_file(path, &format::to_bytes(doc))
}

pub fn read(path: &Path) -> Result<Opened, String> {
    let data = std::fs::read(path).map_err(|e| format!("{} cannot be read: {e}", path.display()))?;
    if format::is_drawing(path) {
        let (doc, lost) = format::from_bytes(&data)?;
        let note = (lost > 0)
            .then(|| format!("This file is damaged. {lost} of its parts could not be read; everything else is here."));
        return Ok(Opened { doc, is_drawing: true, note });
    }
    let (w, h, pixels, note) = image_io::open(&data)?;
    let mut doc = Document::new(w, h, 72.0, None);
    *doc.layers[0].pixels_mut().expect("a new layer can be painted on") = pixels;
    doc.layers[0].props.name = "Picture".into();
    Ok(Opened { doc, is_drawing: false, note })
}

fn entry(path: &Path) -> Option<Entry> {
    let data = std::fs::metadata(path).ok()?;
    let is_drawing = data.is_file() && format::is_drawing(path);
    let name = path.file_stem()?.to_string_lossy().into_owned();
    is_drawing.then(|| Entry {
        path: path.into(),
        name,
        changed: data.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        bytes: data.len(),
    })
}

/// Newest first.
pub fn drawings(folder: &Path) -> Vec<Entry> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut all: Vec<_> = files.filter_map(|f| entry(&f.path())).collect();
    all.sort_by_key(|e| std::cmp::Reverse(e.changed));
    all
}

/// Only the start of the file is read. The preview is always there.
fn thumbnail(path: &Path) -> Option<(u32, u32, ColorImage)> {
    let mut start = Vec::new();
    std::fs::File::open(path).ok()?.take(4 << 20).read_to_end(&mut start).ok()?;
    let info = format::info(&start).ok()?;
    let img = image::load_from_memory_with_format(&info.thumbnail, image::ImageFormat::Png).ok()?.into_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Some((info.width, info.height, ColorImage::from_rgba_unmultiplied(size, img.as_raw())))
}

pub fn deleted_folder(library: &Path) -> PathBuf {
    library.join("Deleted")
}

/// The folder where this run of the program keeps copies of unsaved drawings. As long as the program runs it holds
/// a lock in it, so the next start knows which folders are left over from a crash.
pub struct Recovery {
    pub folder: PathBuf,
    lock: Option<std::fs::File>,
}

impl Recovery {
    /// Also returns the drawings of runs that did not end well. They belong to this run now.
    pub fn start(library: &Path) -> std::io::Result<(Self, Vec<PathBuf>)> {
        let all = library.join("Recovery");
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis();
        let folder = all.join(format!("{now}-{}", std::process::id()));
        std::fs::create_dir_all(&folder)?;
        let lock = std::fs::File::create(folder.join("lock"))?;
        lock.lock()?;
        let mut found = Vec::new();
        for old in std::fs::read_dir(&all)?.flatten().map(|d| d.path()).filter(|p| p.is_dir() && *p != folder) {
            let free = match std::fs::File::open(old.join("lock")) {
                Ok(f) => f.try_lock().is_ok(),
                Err(_) => true,
            };
            if free {
                found.extend(drawings(&old).iter().filter_map(|e| move_to(&e.path, &folder).ok()));
                let _ = std::fs::remove_file(old.join("lock"));
                // Only works when nothing is left in it.
                let _ = std::fs::remove_dir(&old);
            }
        }
        Ok((Self { folder, lock: Some(lock) }, found))
    }
}

impl Drop for Recovery {
    fn drop(&mut self) {
        self.lock = None;
        let _ = std::fs::remove_file(self.folder.join("lock"));
        let _ = std::fs::remove_dir(&self.folder);
    }
}

/// A name that every file system accepts.
pub fn clean_name(name: &str) -> String {
    let ok = |c: char| !c.is_control() && !r#"<>:"/\|?*"#.contains(c);
    let kept: String = name.chars().filter(|c| ok(*c)).take(120).collect();
    let kept = kept.trim().trim_end_matches('.').trim();
    let stem = kept.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    if kept.is_empty() {
        "Untitled".into()
    } else if reserved {
        format!("{kept}_")
    } else {
        kept.into()
    }
}

/// A file that does not exist yet: "Name", "Name 2", "Name 3"…
/// A path that no file has. `taken` are paths that will have one soon.
pub fn free_path(folder: &Path, name: &str, taken: &[PathBuf]) -> PathBuf {
    let name = clean_name(name);
    (1..)
        .map(|i| folder.join(if i == 1 { format!("{name}.{EXTENSION}") } else { format!("{name} {i}.{EXTENSION}") }))
        .find(|p| !p.exists() && !taken.contains(p))
        .expect("there is always another number")
}

/// Moves without ever replacing another file.
pub fn move_to(path: &Path, folder: &Path) -> Result<PathBuf, String> {
    let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    std::fs::create_dir_all(folder).map_err(|e| format!("The folder {} was not made: {e}", folder.display()))?;
    let to = free_path(folder, &name, &[]);
    let moved = std::fs::rename(path, &to).or_else(|_| {
        // Another disk.
        std::fs::copy(path, &to)?;
        std::fs::remove_file(path)
    });
    moved.map(|()| to).map_err(|e| format!("{name} was not moved: {e}"))
}

pub fn rename(path: &Path, name: &str) -> Result<PathBuf, String> {
    let to = path.with_file_name(format!("{}.{EXTENSION}", clean_name(name)));
    if to == path {
        return Ok(to);
    }
    // Only upper and lower case may differ: then it is the same file.
    let same = to.to_string_lossy().to_lowercase() == path.to_string_lossy().to_lowercase();
    if to.exists() && !same {
        return Err(format!("There is already a drawing called {}.", clean_name(name)));
    }
    std::fs::rename(path, &to).map(|()| to).map_err(|e| format!("The drawing was not renamed: {e}"))
}

pub fn duplicate(path: &Path) -> Result<PathBuf, String> {
    let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let to = free_path(path.parent().unwrap_or(Path::new("")), &format!("{name} copy"), &[]);
    std::fs::copy(path, &to).map(|_| to).map_err(|e| format!("The drawing was not copied: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawings_survive_a_crash() {
        let dir = std::env::temp_dir().join(format!("sketchcraft-recovery-{}", std::process::id()));
        let (first, found) = Recovery::start(&dir).unwrap();
        assert!(found.is_empty());
        let doc = Document::new(10, 10, 72.0, None);
        write_drawing(&doc, &first.folder.join("Lost.sketchcraft")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(3));
        let (second, found) = Recovery::start(&dir).unwrap();
        assert!(found.is_empty(), "the first run is still there");
        // A crash gives the lock back, but leaves the files.
        let folder = first.folder.clone();
        let mut first = std::mem::ManuallyDrop::new(first);
        first.lock = None;
        std::thread::sleep(std::time::Duration::from_millis(3));
        let (third, found) = Recovery::start(&dir).unwrap();
        assert_eq!(found, [third.folder.join("Lost.sketchcraft")]);
        assert!(!folder.exists() && read(&found[0]).is_ok());
        std::fs::remove_file(&found[0]).unwrap();
        drop((second, third));
        assert_eq!(std::fs::read_dir(dir.join("Recovery")).unwrap().count(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn names() {
        for (name, want) in [
            ("a/b:c", "abc"),
            ("  x. ", "x"),
            ("", "Untitled"),
            ("con", "con_"),
            ("COM1.x", "COM1.x_"),
            ("Ünï 絵", "Ünï 絵"),
        ] {
            assert_eq!(clean_name(name), want);
        }
    }

    #[test]
    fn files_are_never_replaced() {
        let dir = std::env::temp_dir().join(format!("sketchcraft-storage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let doc = Document::new(40, 30, 72.0, Some([1.0; 3]));
        let a = free_path(&dir, "A", &[]);
        write_drawing(&doc, &a).unwrap();
        assert_eq!(free_path(&dir, "A", &[]), dir.join("A 2.sketchcraft"));
        assert_eq!(free_path(&dir, "A", &[dir.join("A 2.sketchcraft")]), dir.join("A 3.sketchcraft"));
        let b = duplicate(&a).unwrap();
        assert_eq!(b, dir.join("A copy.sketchcraft"));
        assert!(rename(&b, "A").is_err());
        let b = rename(&b, "a COPY").unwrap();
        assert_eq!(drawings(&dir).len(), 2);
        let gone = deleted_folder(&dir);
        move_to(&a, &gone).unwrap();
        write_drawing(&doc, &a).unwrap();
        assert_eq!(move_to(&a, &gone).unwrap(), gone.join("A 2.sketchcraft"));
        assert_eq!((drawings(&dir).len(), drawings(&gone).len()), (1, 2));
        let (w, h, img) = thumbnail(&b).unwrap();
        assert_eq!((w, h, img.resolution()), (40, 30, [40, 30]));
        assert!(read(&b).unwrap().is_drawing && read(&dir.join("none.png")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn drawings_of_drawcraft_still_open() {
        let dir = std::env::temp_dir().join(format!("sketchcraft-old-{}", std::process::id()));
        let old = dir.join("Old.drawcraft");
        write_drawing(&Document::new(40, 30, 72.0, None), &old).unwrap();
        assert_eq!(drawings(&dir).len(), 1);
        assert!(read(&old).unwrap().is_drawing && thumbnail(&old).is_some());
        assert_eq!(rename(&old, "Old").unwrap(), dir.join("Old.sketchcraft"), "a new name brings the new ending");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
