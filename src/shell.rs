//! Being the file explorer: Glide waits hidden, and when any program opens a
//! File Explorer window it shows that folder itself. Nothing in Windows is
//! patched; if Glide isn't running, Explorer simply opens as usual.
#[cfg(windows)]
use std::path::PathBuf;

/// Places in Explorer that are a start page rather than a folder.
#[cfg_attr(not(windows), allow(dead_code))]
fn is_start_page(p: &str) -> bool {
    ["::{20D04FE0-3AEA-1069-A2D8-08002B30309D}", "::{F874310E-B6B7-47DC-BC84-B9E6B38F5903}", "::{679F85CB-0220-4080-B29B-5540CC05AAB6}"].iter().any(|g| p.eq_ignore_ascii_case(g))
}

/// Is version `a` older than `b`?
pub fn older(a: &str, b: &str) -> bool {
    let n = |s: &str| s.trim().split('.').map(|x| x.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    n(a) < n(b)
}

#[cfg(windows)]
pub use win::*;
#[cfg(windows)]
mod win {
    use super::*;
    use crate::{tweaks::{sys, Val}, winsys, workers::{Msg, Tx}};
    use std::{sync::{atomic::{AtomicBool, AtomicI64, AtomicIsize, Ordering::Relaxed}, mpsc::{channel, Sender}, Mutex, OnceLock}, time::{Duration, Instant}};
    use windows::{core::Interface, Win32::{Storage::EnhancedStorage::PKEY_AppUserModel_ID, System::{Com::{CoCreateInstance, CoInitializeEx, StructuredStorage::PROPVARIANT, CLSCTX_ALL, COINIT_MULTITHREADED}, Variant::VARIANT}, UI::Shell::{Folder2, FolderItem, IShellFolderViewDual, IShellWindows, IWebBrowser2, PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow}, ShellWindows}}};
    use windows_sys::Win32::{Foundation::*, Graphics::Dwm::*, System::{DataExchange::*, Memory::*}, UI::{Accessibility::*, Input::KeyboardAndMouse::*, Shell::{DragQueryFileW, DROPFILES}, WindowsAndMessaging::*}};

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    static ON: AtomicBool = AtomicBool::new(false);
    static MAIN: AtomicIsize = AtomicIsize::new(0);
    static PASS_UNTIL: AtomicI64 = AtomicI64::new(0);
    static CAUGHT: OnceLock<Sender<isize>> = OnceLock::new();

    fn now() -> i64 { chrono::Local::now().timestamp_millis() }

    pub fn set_main(hwnd: isize) { MAIN.store(hwnd, Relaxed); }
    pub fn main() -> isize { MAIN.load(Relaxed) }

    /// Wait in the background from sign-in on.
    pub fn set_autostart(on: bool) -> Result<(), String> {
        let v = on.then(|| Val::Text(format!("\"{}\" --background", winsys::home_exe().display())));
        sys::write(RUN, "Glide files", v.as_ref())
    }

    pub fn autostarts() -> bool { sys::read(RUN, "Glide files").is_some() }

    /// Let Explorer itself open for the next `ms`.
    pub fn let_explorer_open(ms: i64) { PASS_UNTIL.store(now() + ms, Relaxed); }

    pub fn show() {
        let h = main() as HWND;
        unsafe { ShowWindow(h, if IsIconic(h) != 0 { SW_RESTORE } else { SW_SHOW }); }
    }
    pub fn hide() { unsafe { ShowWindow(main() as HWND, SW_HIDE); } }

    /// See-through and out of the way, without telling the window anything.
    pub fn ghost(h: isize, on: bool) {
        let h = h as HWND;
        unsafe {
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            if on {
                SetWindowLongPtrW(h, GWL_EXSTYLE, ex | (WS_EX_LAYERED | WS_EX_TRANSPARENT) as isize);
                SetLayeredWindowAttributes(h, 0, 0, LWA_ALPHA);
            } else {
                SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
                SetWindowLongPtrW(h, GWL_EXSTYLE, ex & !((WS_EX_LAYERED | WS_EX_TRANSPARENT) as isize));
            }
        }
    }

    /// Sit under File Explorer's own taskbar icon.
    pub fn use_explorer_icon(on: bool) {
        unsafe {
            let Ok(s) = SHGetPropertyStoreForWindow::<IPropertyStore>(windows::Win32::Foundation::HWND(main() as _)) else { return };
            let v = if on { PROPVARIANT::from("Microsoft.Windows.Explorer") } else { PROPVARIANT::default() };
            let _ = s.SetValue(&PKEY_AppUserModel_ID, &v);
        }
    }

    pub fn replace(on: bool, tx: &Tx) {
        ON.store(on, Relaxed);
        use_explorer_icon(on);
        if !on || CAUGHT.get().is_some() { return; }
        let (send, caught) = channel::<isize>();
        let _ = CAUGHT.set(send);
        std::thread::spawn(|| unsafe {
            EnumWindows(Some(note_open), 0);
            for (a, b) in [(EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW), (EVENT_OBJECT_UNCLOAKED, EVENT_OBJECT_UNCLOAKED)] {
                SetWinEventHook(a, b, std::ptr::null_mut(), Some(event), 0, 0, WINEVENT_OUTOFCONTEXT);
            }
            let mut m: MSG = std::mem::zeroed();
            while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 { DispatchMessageW(&m); }
        });
        let tx = tx.clone();
        std::thread::spawn(move || {
            unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
            for h in caught {
                let tx = tx.clone();
                // One slow folder must not hold up the next window.
                std::thread::spawn(move || {
                    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
                    // Whatever goes wrong, an Explorer window never stays invisible.
                    let taken = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| take(h, &tx))).unwrap_or(false);
                    if taken { unsafe { PostMessageW(h as HWND, WM_CLOSE, 0, 0); } } else { ghost(h, false); }
                });
            }
        });
    }

    /// Explorer windows already dealt with, so none is ever taken twice.
    static SEEN: Mutex<Vec<isize>> = Mutex::new(Vec::new());

    unsafe fn is_explorer(h: HWND) -> bool {
        let mut c = [0u16; 16];
        let n = GetClassNameW(h, c.as_mut_ptr(), 16).max(0) as usize;
        String::from_utf16_lossy(&c[..n]) == "CabinetWClass"
    }
    /// Windows can keep a prepared window hidden or "cloaked" until it's wanted.
    unsafe fn on_screen(h: HWND) -> bool {
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as _, 4);
        IsWindowVisible(h) != 0 && cloaked == 0
    }
    unsafe extern "system" fn note_open(h: HWND, _: LPARAM) -> windows_sys::core::BOOL {
        if is_explorer(h) && on_screen(h) { SEEN.lock().unwrap().push(h as isize); }
        1
    }

    unsafe extern "system" fn event(_: HWINEVENTHOOK, what: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
        if object != OBJID_WINDOW || child != 0 { return; }
        let id = h as isize;
        if what == EVENT_OBJECT_DESTROY { SEEN.lock().unwrap().retain(|s| *s != id); return; }
        if !ON.load(Relaxed) || !matches!(what, EVENT_OBJECT_CREATE | EVENT_OBJECT_SHOW | EVENT_OBJECT_UNCLOAKED) || !is_explorer(h) { return; }
        if SEEN.lock().unwrap().contains(&id) { return; }
        // Holding Shift opens the real one.
        let pass = now() < PASS_UNTIL.load(Relaxed) || GetAsyncKeyState(VK_SHIFT as i32) < 0;
        log::debug!(target: "shell", "explorer window {id:#x}: event {what:#x}, on screen {}, pass {pass}", on_screen(h));
        if !on_screen(h) {
            if pass { return; }
            // Unseen from the start, so nothing flashes. One that is only being
            // prepared must not stay that way, in case Glide ends before it's used.
            ghost(id, true);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(1500));
                if !SEEN.lock().unwrap().contains(&id) && unsafe { IsWindow(id as HWND) } != 0 { ghost(id, false); }
            });
            return;
        }
        SEEN.lock().unwrap().push(id);
        if pass { ghost(id, false); return; }
        ghost(id, true);
        if let Some(s) = CAUGHT.get() { let _ = s.send(id); }
    }

    /// Show this Explorer window's folder in Glide. False if Glide can't.
    fn take(h: isize, tx: &Tx) -> bool {
        let t = Instant::now();
        let alive = || unsafe { IsWindow(h as HWND) != 0 };
        let (_, _, path) = loop {
            if let Some(v) = view_of(h) { break v; }
            if !alive() || t.elapsed() > Duration::from_secs(10) { return false; }
            std::thread::sleep(Duration::from_millis(8));
        };
        let folder = if is_start_page(&path) { None } else {
            let p = PathBuf::from(&path);
            // The Recycle Bin, Control Panel, phones and zip files stay with Explorer.
            if !p.is_dir() { return false; }
            Some(p)
        };
        show();
        tx.send(Msg::OpenRequest { page: if folder.is_some() { "files" } else { "new" }.into(), folder: folder.clone(), select: vec![] });
        let Some(dir) = folder else { return true };
        // "Show in folder" marks a file, but only once Explorer has read the
        // whole folder. Wait for that plus a moment, then let its window go.
        let (t, mut ready, mut last) = (Instant::now(), None, String::new());
        while t.elapsed() < Duration::from_secs(6) && alive() {
            // Explorer may swap its view while loading, so look afresh.
            let Some((web, view, _)) = view_of(h) else { std::thread::sleep(Duration::from_millis(25)); continue };
            let s: Vec<PathBuf> = selected(&view).iter().filter_map(|p| Some(dir.join(p.file_name()?))).collect();
let seen = format!("state {:?}, selected {s:?}, focused {:?}", unsafe { web.ReadyState() }.map(|r| r.0), unsafe { view.FocusedItem().and_then(|f| f.Path()) });
            if seen != last { log::debug!(target: "shell", "{} ms: {seen}", t.elapsed().as_millis()); last = seen; }
            if !s.is_empty() { tx.send(Msg::OpenRequest { page: "files".into(), folder: Some(dir), select: s }); break; }
            // 4 is "complete".
            if ready.is_none() && unsafe { web.ReadyState() }.is_ok_and(|r| r.0 == 4) { ready = Some(Instant::now()); }
            if ready.is_some_and(|r| r.elapsed() > Duration::from_millis(1500)) { break; }
            std::thread::sleep(Duration::from_millis(25));
        }
        log::debug!(target: "shell", "done after {} ms, window alive: {}", t.elapsed().as_millis(), alive());
        true
    }

    fn view_of(h: isize) -> Option<(IWebBrowser2, IShellFolderViewDual, String)> {
        unsafe {
            let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
            (0..all.Count().ok()?).find_map(|i| {
                let w: IWebBrowser2 = all.Item(&VARIANT::from(i)).ok()?.cast().ok()?;
                if w.HWND().ok()?.0 as isize != h { return None; }
                let v: IShellFolderViewDual = w.Document().ok()?.cast().ok()?;
                let p = v.Folder().ok()?.cast::<Folder2>().ok()?.Self_().ok()?.Path().ok()?.to_string();
                (!p.is_empty()).then_some((w, v, p))
            })
        }
    }
    fn selected(v: &IShellFolderViewDual) -> Vec<PathBuf> {
        unsafe {
            let Ok(s) = v.SelectedItems() else { return vec![] };
            (0..s.Count().unwrap_or(0).min(500)).filter_map(|i| s.Item(&VARIANT::from(i)).ok()).filter_map(|f: FolderItem| f.Path().ok()).map(|p| PathBuf::from(p.to_string())).collect()
        }
    }

    const CF_HDROP: u32 = 15;
    fn effect_format() -> u32 { unsafe { RegisterClipboardFormatW("Preferred DropEffect\0".encode_utf16().collect::<Vec<_>>().as_ptr()) } }

    struct Clip;
    impl Clip {
        fn open() -> Option<Clip> {
            // Another program may be using it for a moment.
            (0..10).find_map(|_| unsafe {
                if OpenClipboard(main() as HWND) != 0 { return Some(Clip); }
                std::thread::sleep(Duration::from_millis(10));
                None
            })
        }
        fn put(&self, format: u32, data: &[u8]) -> bool {
            unsafe {
                let m = GlobalAlloc(GMEM_MOVEABLE, data.len());
                let p = GlobalLock(m) as *mut u8;
                if p.is_null() { return false; }
                p.copy_from_nonoverlapping(data.as_ptr(), data.len());
                GlobalUnlock(m);
                // Windows owns the memory once this succeeds.
                if SetClipboardData(format, m as _).is_null() { GlobalFree(m); return false; }
                true
            }
        }
    }
    impl Drop for Clip { fn drop(&mut self) { unsafe { CloseClipboard(); } } }

    pub fn has_files() -> bool { unsafe { IsClipboardFormatAvailable(CF_HDROP) != 0 } }

    /// Files on the clipboard, and whether they are to be moved.
    pub fn clip_files() -> Option<(Vec<PathBuf>, bool)> {
        use std::os::windows::ffi::OsStringExt;
        let _c = Clip::open()?;
        unsafe {
            let d = GetClipboardData(CF_HDROP);
            if d.is_null() { return None; }
            let files = (0..DragQueryFileW(d as _, u32::MAX, std::ptr::null_mut(), 0)).map(|i| {
                let n = DragQueryFileW(d as _, i, std::ptr::null_mut(), 0) as usize;
                let mut b = vec![0u16; n + 1];
                DragQueryFileW(d as _, i, b.as_mut_ptr(), b.len() as u32);
                PathBuf::from(std::ffi::OsString::from_wide(&b[..n]))
            }).collect();
            let e = GetClipboardData(effect_format());
            let p = if e.is_null() { std::ptr::null() } else { GlobalLock(e as _) as *const u32 };
            let cut = !p.is_null() && p.read_unaligned() & 2 != 0;
            if !p.is_null() { GlobalUnlock(e as _); }
            Some((files, cut))
        }
    }
    pub fn set_clip_files(files: &[PathBuf], cut: bool) -> bool {
        use std::os::windows::ffi::OsStrExt;
        let Some(c) = Clip::open() else { return false };
        let head = std::mem::size_of::<DROPFILES>();
        let mut b = vec![0u8; head];
        b[..4].copy_from_slice(&(head as u32).to_le_bytes());
        // The last field says the names are UTF-16.
        b[head - 4..].copy_from_slice(&1u32.to_le_bytes());
        for f in files { for u in f.as_os_str().encode_wide().chain([0]) { b.extend(u.to_le_bytes()); } }
        b.extend([0, 0]);
        unsafe { EmptyClipboard(); }
        c.put(CF_HDROP, &b) && c.put(effect_format(), &(if cut { 2u32 } else { 5 }).to_le_bytes())
    }
    pub fn clear_clip() { if let Some(_c) = Clip::open() { unsafe { EmptyClipboard(); } } }

    /// Ctrl+V held right now. egui reports a paste only when there is text.
    pub fn paste_held() -> bool { unsafe { GetAsyncKeyState(VK_CONTROL as i32) < 0 && GetAsyncKeyState(VK_V as i32) < 0 } }

    #[cfg(test)]
    mod tests {
        use super::*;
        /// Replaces the clipboard, so only on request.
        #[test]
        #[ignore]
        fn clipboard_round_trips() {
            let v = vec![PathBuf::from(r"C:\Windows\notepad.exe"), PathBuf::from("C:\\käse 日本.txt")];
            for cut in [false, true] {
                assert!(set_clip_files(&v, cut));
                assert_eq!(clip_files(), Some((v.clone(), cut)));
            }
            clear_clip();
            assert!(!has_files());
        }
    }
}

#[cfg(not(windows))]
pub use other::*;
#[cfg(not(windows))]
mod other {
    use crate::workers::Tx;
    pub fn set_autostart(_: bool) -> Result<(), String> { Ok(()) }
    pub fn let_explorer_open(_: i64) {}
    pub fn show() {}
    pub fn hide() {}
    pub fn ghost(_: isize, _: bool) {}
    pub fn main() -> isize { 0 }
    pub fn replace(_: bool, _: &Tx) {}
}

#[cfg(test)]
mod tests {
    #[test]
    fn versions_and_start_pages() {
        assert!(super::older("0.3.0", "0.4.0") && super::older("0.9.0", "0.10.0") && !super::older("0.4.0", "0.4.0"));
        assert!(super::is_start_page("::{20d04fe0-3aea-1069-a2d8-08002b30309d}") && !super::is_start_page("C:\\"));
    }
}
