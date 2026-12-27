#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod brushes;
mod canvas;
#[cfg(debug_assertions)]
mod capture;
mod color;
mod commands;
mod dialogs;
#[cfg(windows)]
mod file_icon;
mod home;
mod icons;
mod layers;
mod panels;
mod session;
mod settings;
mod storage;
mod theme;
mod tools;
#[cfg(test)]
mod ui_tests;
mod widgets;

use app::App;
use eframe::egui::{ViewportBuilder, vec2};
use std::path::PathBuf;

fn main() -> eframe::Result {
    let files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    #[cfg(debug_assertions)]
    if let [first, folder] = &files[..]
        && first.as_os_str() == "--capture"
    {
        return capture(folder.clone());
    }
    #[cfg(windows)]
    tell_installer();
    let folder = settings::folder();
    settings::take_over(&folder.with_file_name("DrawCraft"), &folder);
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("SketchCraft")
            .with_icon(icons::program())
            .with_inner_size(vec2(1280.0, 800.0))
            .with_min_inner_size(vec2(760.0, 480.0))
            .with_maximized(true),
        ..Default::default()
    };
    eframe::run_native(
        "SketchCraft",
        options,
        Box::new(move |cc| {
            let mut app = App::new(&cc.egui_ctx, folder);
            files.iter().for_each(|f| app.open(f));
            Ok(Box::new(app))
        }),
    )
}

/// The installer looks for this name, so it never replaces or removes a program that has a drawing open.
#[cfg(windows)]
fn tell_installer() {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateMutexW(security: *const c_void, owned: i32, name: *const u16) -> *mut c_void;
    }
    let name: Vec<u16> = "SketchCraft.Running\0".encode_utf16().collect();
    // Windows removes the name when the program ends.
    unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
}

/// A window that nobody sees, for pictures of the program.
#[cfg(debug_assertions)]
fn capture(folder: PathBuf) -> eframe::Result {
    let viewport = ViewportBuilder::default()
        .with_title("SketchCraft pictures")
        .with_inner_size(vec2(1366.0, 768.0))
        .with_position([-12000.0, -12000.0])
        .with_active(false)
        .with_taskbar(false);
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        "SketchCraft pictures",
        options,
        Box::new(|cc| Ok(Box::new(capture::Tour::new(&cc.egui_ctx, folder)))),
    )
}
