// No console window behind the app.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
mod app;
mod bar;
mod bench;
mod catalog;
mod config;
mod desk;
mod explorer;
mod files;
mod icon;
mod index;
mod instance;
mod pages;
mod shell;
mod panels;
mod tweaks;
mod widgets;
mod winsys;
mod workers;

use app::{App, Page};
use eframe::egui;
use std::{path::PathBuf, sync::atomic::{AtomicBool, Ordering::Relaxed}};

const HELP: &str = "glide [folder] [--page files|settings|speed|customize] [--renderer opengl|directx] [--replace on|off] [--background] [--new-window] [--verbose]";

/// Set once a frame has been drawn, so we know the graphics work.
pub static DREW: AtomicBool = AtomicBool::new(false);

fn main() {
    let directx = cfg!(windows) && std::env::args().any(|a| a == "directx");
    let explicit = std::env::args().any(|a| a == "--renderer");
    let _ = log::set_logger(&Logger);
    log::set_max_level(if std::env::args().any(|a| a == "--verbose") { log::LevelFilter::Debug } else { log::LevelFilter::Error });
    let main_thread = std::thread::current().id();
    std::panic::set_hook(Box::new(move |p| {
        let msg = p.to_string();
        log(&msg);
        // A failed background job must not take the app down.
        if std::thread::current().id() == main_thread { failed(&msg, explicit); }
    }));
    #[cfg(windows)]
    unsafe { windows_sys::Win32::System::Diagnostics::Debug::SetUnhandledExceptionFilter(Some(native_crash)); }
    let (mut start, mut page, mut note) = (None, Page::Files, None);
    let (mut bench, mut page_name, mut alone) = (None, String::new(), false);
    let (mut bar, mut background) = (false, false);
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        if a == "--page" {
            page_name = args.next().and_then(|s| s.into_string().ok()).unwrap_or_default();
            page = match page_name.split('/').next() {
                Some("settings") => Page::Settings,
                Some("speed") => Page::Speed,
                Some("customize") => Page::Customize,
                Some("files") => Page::Files,
                _ => { note = Some(format!("Usage: {HELP}")); Page::Files }
            };
        } else if a == "--replace" {
            page_name = format!("replace/{}", if args.next().is_some_and(|v| v == "off") { "off" } else { "on" });
        } else if a == "--background" {
            background = true;
        } else if a == "--bench" {
            bench = args.next().map(PathBuf::from);
        } else if ["--bar", "--again", "--opened", "--preview"].iter().any(|b| a == *b) {
            bar = true;
        } else if a == "--verbose" {
        } else if a == "--new-window" {
            alone = true;
        } else if a == "--renderer" {
            args.next();
        } else {
            match std::path::absolute(a.to_str().map_or_else(|| PathBuf::from(&a), winsys::fix_arg)) {
                Ok(p) if p.is_dir() => start = Some(p),
                _ => note = Some(format!("\"{}\" isn't a folder. Usage: {HELP}", a.to_string_lossy())),
            }
        }
    }
    if bar {
        // One bar is enough. A restarted one waits for the old one to leave.
        let Some(_lock) = instance::claim(explicit || std::env::args().any(|a| a == "--again"), "bar.lock") else { return };
        let options = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_title("Glide bar").with_app_id("glide-bar").with_inner_size(bar::WINDOW).with_resizable(false)
                .with_decorations(false).with_transparent(true).with_taskbar(false).with_has_shadow(false).with_active(false).with_always_on_top(),
            ..graphics(directx)
        };
        return run("Glide bar", options, explicit, Box::new(|cc| Ok(Box::new(bar::Bar::new(cc)))));
    }
    if background && !winsys::takeover_on() { return; }
    // Reuse the open window instead of adding another one.
    let _lock = if bench.is_none() && !alone {
        let mut lock = instance::claim(explicit, "lock");
        if lock.is_none() && background { return; }
        if lock.is_none() && instance::older_running() && instance::hand_over(None, "quit") { lock = instance::claim(true, "lock"); }
        if lock.is_none() && instance::hand_over(start.as_ref(), &page_name) { return; }
        lock
    } else { None };
    let listen = _lock.is_some();
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/glide.png")).unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Glide").with_app_id("glide").with_inner_size([1180.0, 760.0]).with_min_inner_size([640.0, 420.0]).with_icon(icon).with_active(!background),
        centered: true,
        ..graphics(directx)
    };
    run("Glide", options, explicit, Box::new(move |cc| Ok(Box::new(App::new(cc, start, page, note, bench, listen, page_name, background)))));
}

fn graphics(directx: bool) -> eframe::NativeOptions {
    #[cfg(windows)]
    if directx { return eframe::NativeOptions { renderer: eframe::Renderer::Wgpu, ..Default::default() }; }
    let _ = directx;
    eframe::NativeOptions { renderer: eframe::Renderer::Glow, ..Default::default() }
}

fn run(name: &str, options: eframe::NativeOptions, explicit: bool, make: eframe::AppCreator<'static>) {
    if let Err(e) = eframe::run_native(name, options, make) {
        log(&e.to_string());
        failed(&e.to_string(), explicit);
    }
}

/// Graphics problems end up in the same file as crashes.
struct Logger;
impl log::Log for Logger {
    fn enabled(&self, m: &log::Metadata) -> bool { m.level() <= log::Level::Error || m.level() <= log::max_level() && !m.target().starts_with("naga") }
    fn log(&self, r: &log::Record) { if self.enabled(r.metadata()) { log(&format!("{} {}: {}", r.level(), r.target(), r.args())); } }
    fn flush(&self) {}
}

fn log_file() -> PathBuf { config::Config::file().with_file_name("error.log") }

fn log(msg: &str) {
    use std::io::Write;
    let f = log_file();
    if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(f) {
        let _ = writeln!(f, "{} Glide {}: {msg}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), env!("CARGO_PKG_VERSION"));
    }
}

/// If the window never appeared, try once more with DirectX. A window system
/// can only be started once per process, hence the new one.
fn failed(msg: &str, explicit: bool) {
    if cfg!(windows) && !explicit && !DREW.load(Relaxed) {
        if let Ok(exe) = std::env::current_exe() {
            if std::process::Command::new(exe).args(std::env::args_os().skip(1)).args(["--renderer", "directx"]).spawn().is_ok() {
                std::process::exit(0);
            }
        }
    }
    let short: String = msg.chars().take(500).collect();
    fatal(&format!("Glide had to stop.\n\n{short}\n\nDetails are saved in:\n{}", log_file().display()));
    std::process::exit(1);
}

/// Crashes inside a driver or Windows itself, which Rust can't report.
#[cfg(windows)]
unsafe extern "system" fn native_crash(p: *const windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS) -> i32 {
    let r = &*(*p).ExceptionRecord;
    let msg = format!("Windows error {:#x} at {:p}", r.ExceptionCode as u32, r.ExceptionAddress);
    log(&msg);
    failed(&msg, std::env::args().any(|a| a == "--renderer"));
    1
}

#[cfg(windows)]
fn fatal(msg: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    unsafe { MessageBoxW(std::ptr::null_mut(), w(msg).as_ptr(), w("Glide").as_ptr(), MB_OK | MB_ICONERROR); }
}
#[cfg(not(windows))]
fn fatal(msg: &str) { eprintln!("{msg}"); }
