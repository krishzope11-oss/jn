// No console window behind the app.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
mod app;
mod catalog;
mod config;
mod explorer;
mod files;
mod icon;
mod index;
mod pages;
mod tweaks;
mod widgets;
mod workers;

use app::{App, Page};
use eframe::egui;
use std::path::PathBuf;

const HELP: &str = "glide [folder] [--page files|settings|speed|customize]";

fn main() {
    let (mut start, mut page, mut note) = (None, Page::Files, None);
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        if a == "--page" {
            page = match args.next().as_deref().and_then(|s| s.to_str()) {
                Some("settings") => Page::Settings,
                Some("speed") => Page::Speed,
                Some("customize") => Page::Customize,
                Some("files") => Page::Files,
                _ => { note = Some(format!("Usage: {HELP}")); Page::Files }
            };
        } else {
            match std::path::absolute(PathBuf::from(&a)) {
                Ok(p) if p.is_dir() => start = Some(p),
                _ => note = Some(format!("\"{}\" isn't a folder. Usage: {HELP}", a.to_string_lossy())),
            }
        }
    }
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/glide.png")).unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Glide").with_app_id("glide").with_inner_size([1180.0, 760.0]).with_min_inner_size([640.0, 420.0]).with_icon(icon),
        centered: true,
        ..Default::default()
    };
    if let Err(e) = eframe::run_native("Glide", options, Box::new(move |cc| Ok(Box::new(App::new(cc, start, page, note))))) {
        fatal(&format!("Glide couldn't open its window.\n\n{e}\n\nUpdating your graphics driver usually fixes this."));
    }
}

#[cfg(windows)]
fn fatal(msg: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    unsafe { MessageBoxW(std::ptr::null_mut(), w(msg).as_ptr(), w("Glide").as_ptr(), MB_OK | MB_ICONERROR); }
}
#[cfg(not(windows))]
fn fatal(msg: &str) { eprintln!("{msg}"); }
