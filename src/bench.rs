//! Side-by-side timing on the user's own PC.
use crate::{config::SortBy, files, index::Index};
use std::{fs, path::{Path, PathBuf}, process::Command, sync::Arc, time::{Duration, Instant}};

#[derive(Clone, Debug)]
pub struct Row { pub name: String, pub glide: Option<f64>, pub windows: Option<f64>, pub compared: bool }

const ROUNDS: usize = 3;

fn median(mut v: Vec<f64>) -> Option<f64> {
    v.sort_by(f64::total_cmp);
    (!v.is_empty()).then(|| v[v.len() / 2])
}

/// Start a second Glide that reports when its page is filled in, then closes.
fn glide_once(args: &[&str]) -> Option<f64> {
    let flag = std::env::temp_dir().join(format!("glide-bench-{}", std::process::id()));
    let _ = fs::remove_file(&flag);
    let t = Instant::now();
    let mut c = Command::new(std::env::current_exe().ok()?).args(args).arg("--bench").arg(&flag).spawn().ok()?;
    let mut r = None;
    while t.elapsed() < Duration::from_secs(12) {
        if flag.exists() { r = Some(t.elapsed().as_secs_f64() * 1000.0); break; }
        std::thread::sleep(Duration::from_millis(3));
    }
    if r.is_none() { let _ = c.kill(); }
    let _ = c.wait();
    let _ = fs::remove_file(&flag);
    r
}

pub fn run(home: PathBuf, ix: Arc<Index>) -> Vec<Row> {
    // Time the real Explorer, even while Glide stands in for it.
    crate::shell::let_explorer_open(120_000);
    let h = home.display().to_string();
    let rounds = |f: &dyn Fn() -> Option<f64>| median((0..ROUNDS).map_while(|_| { let r = f(); std::thread::sleep(Duration::from_millis(400)); r }).collect());
    let mut out = vec![
        Row { name: "Open a folder window".into(), glide: rounds(&|| glide_once(&[&h])), windows: rounds(&|| explorer_once(&home)), compared: true },
        Row { name: "Open settings".into(), glide: rounds(&|| glide_once(&["--page", "settings"])), windows: rounds(&settings_once), compared: true },
    ];
    let tmp = std::env::temp_dir().join(format!("glide-bench-files-{}", std::process::id()));
    if fs::create_dir_all(&tmp).is_ok() && (0..5000).all(|i| fs::write(tmp.join(format!("file {i}.txt")), "").is_ok()) {
        let list = median((0..ROUNDS).filter_map(|_| {
            let t = Instant::now();
            let mut v = files::list(&tmp).ok()?;
            files::sort(&mut v, SortBy::Name, false, true);
            Some(t.elapsed().as_secs_f64() * 1000.0)
        }).collect());
        out.push(Row { name: "Read and sort 5,000 files".into(), glide: list, windows: None, compared: false });
    }
    let _ = fs::remove_dir_all(&tmp);
    crate::shell::let_explorer_open(0);
    let n = ix.count.load(std::sync::atomic::Ordering::Relaxed);
    let t = Instant::now();
    ix.search("report", 100);
    out.push(Row { name: format!("Search {n} files by name"), glide: Some(t.elapsed().as_secs_f64() * 1000.0), windows: None, compared: false });
    out
}

pub fn ms(v: Option<f64>) -> String { v.map_or("no result".into(), |v| if v < 10.0 { format!("{v:.1} ms") } else { format!("{v:.0} ms") }) }

pub fn as_text(rows: &[Row]) -> String {
    let mut s = format!("Glide {} benchmark\n", env!("CARGO_PKG_VERSION"));
    for (k, v) in crate::winsys::about().iter().filter(|(k, _)| matches!(k.as_str(), "Windows" | "Build" | "Processor" | "Memory")) { s += &format!("{k}: {v}\n"); }
    for r in rows { s += &if r.compared { format!("{}: Glide {}, Windows {}\n", r.name, ms(r.glide), ms(r.windows)) } else { format!("{}: Glide {}\n", r.name, ms(r.glide)) }; }
    s
}

#[cfg(windows)]
use win::*;
#[cfg(windows)]
mod win {
    use super::*;
    use windows_sys::{core::BOOL, Win32::{Foundation::*, Graphics::Dwm::*, UI::WindowsAndMessaging::*}};

    unsafe extern "system" fn each(h: HWND, p: LPARAM) -> BOOL {
        let out = &mut *(p as *mut (&str, Vec<isize>));
        let mut name = [0u16; 64];
        let n = GetClassNameW(h, name.as_mut_ptr(), 64);
        // `class` may list several names.
        if n > 0 && out.0.split('|').any(|c| c == String::from_utf16_lossy(&name[..n as usize])) && IsWindowVisible(h) != 0 {
            // Store-style apps keep hidden "cloaked" windows around.
            let mut cloaked = 0u32;
            DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as _, 4);
            if cloaked == 0 { out.1.push(h as isize); }
        }
        1
    }
    fn windows(class: &str) -> Vec<isize> {
        let mut d = (class, vec![]);
        unsafe { EnumWindows(Some(each), &mut d as *mut _ as LPARAM); }
        d.1
    }
    /// Time until a new window shows. Closes only that window.
    fn until_window(class: &str, start: impl FnOnce() -> bool) -> Option<f64> {
        let before = windows(class);
        let t = Instant::now();
        if !start() { return None; }
        while t.elapsed() < Duration::from_secs(8) {
            if let Some(h) = windows(class).into_iter().find(|h| !before.contains(h)) {
                let r = t.elapsed().as_secs_f64() * 1000.0;
                std::thread::sleep(Duration::from_millis(500));
                unsafe { PostMessageW(h as HWND, WM_CLOSE, 0, 0); }
                std::thread::sleep(Duration::from_millis(500));
                return Some(r);
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        None
    }
    pub fn explorer_once(dir: &Path) -> Option<f64> {
        let exe = crate::tweaks::sys::system32().with_file_name("explorer.exe");
        until_window("CabinetWClass|ExplorerWClass", || Command::new(exe).arg(dir).spawn().is_ok())
    }
    pub fn settings_once() -> Option<f64> { until_window("ApplicationFrameWindow", || open::that_detached("ms-settings:").is_ok()) }
}
#[cfg(not(windows))]
fn explorer_once(_: &Path) -> Option<f64> { None }
#[cfg(not(windows))]
fn settings_once() -> Option<f64> { None }
