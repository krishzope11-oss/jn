//! Small Windows services the floating bar needs. Stubs elsewhere so the bar
//! can still be drawn and tested.
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Battery { pub percent: Option<u8>, pub charging: bool }

/// Start menu shortcuts as (name, path).
pub fn start_menu() -> Vec<(String, PathBuf)> {
    let mut out = vec![];
    let mut dirs: Vec<PathBuf> = [std::env::var_os("ProgramData").map(PathBuf::from), dirs::config_dir()].into_iter().flatten()
        .map(|d| d.join(r"Microsoft\Windows\Start Menu\Programs".replace('\\', std::path::MAIN_SEPARATOR_STR))).collect();
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) { dirs.push(p); continue; }
            let ext = p.extension().map(|x| x.to_ascii_lowercase());
            let Some(name) = p.file_stem().map(|s| s.to_string_lossy().into_owned()) else { continue };
            if ext.is_some_and(|x| x == "lnk" || x == "url") && !name.to_lowercase().contains("uninstall") { out.push((name, p)); }
        }
    }
    out.sort_by_key(|a| a.0.to_lowercase());
    out.dedup_by(|a, b| a.0.eq_ignore_ascii_case(&b.0));
    out
}

#[cfg(windows)]
pub use win::*;
#[cfg(windows)]
mod win {
    use super::Battery;
    use crate::{config::Hotkey, tweaks::{sys, Val}, winsys, workers::{Msg, Tx}};
    use std::time::Duration;
    use windows::Win32::{Media::Audio::{eMultimedia, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator}, System::Com::{CoCreateInstance, CLSCTX_ALL}};
    use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, System::{Power::*, Shutdown::LockWorkStation}, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}};

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

    /// Start with Windows, from the permanent copy.
    pub fn set_autostart(on: bool) -> Result<(), String> {
        let v = if on { Some(Val::Text(format!("\"{}\" --bar", winsys::install_copy()?.display()))) } else { None };
        sys::write(RUN, "Glide bar", v.as_ref())
    }
    pub fn launch_bar() -> Result<(), String> {
        std::process::Command::new(winsys::home_exe()).arg("--bar").spawn().map(|_| ()).map_err(|e| e.to_string())
    }

    fn endpoint() -> Option<IAudioEndpointVolume> {
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            all.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?.Activate(CLSCTX_ALL, None).ok()
        }
    }
    /// 0 to 100, or nothing without a sound device.
    pub fn volume() -> Option<(f32, bool)> {
        let e = endpoint()?;
        unsafe { Some((e.GetMasterVolumeLevelScalar().ok()? * 100.0, e.GetMute().ok()?.as_bool())) }
    }
    pub fn set_volume(v: f32, mute: bool) {
        if let Some(e) = endpoint() { unsafe {
            let _ = e.SetMasterVolumeLevelScalar((v / 100.0).clamp(0.0, 1.0), std::ptr::null());
            let _ = e.SetMute(mute, std::ptr::null());
        } }
    }

    pub fn battery() -> Battery {
        let mut s: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        if unsafe { GetSystemPowerStatus(&mut s) } == 0 { return Battery::default(); }
        // 128 means "no battery", 255 means "unknown".
        Battery { percent: (s.BatteryFlag & 128 == 0 && s.BatteryLifePercent <= 100).then_some(s.BatteryLifePercent), charging: s.ACLineStatus == 1 }
    }

    pub fn lock() { unsafe { LockWorkStation(); } }
    pub fn media(key: super::Media) {
        let k = match key { super::Media::Prev => VK_MEDIA_PREV_TRACK, super::Media::Play => VK_MEDIA_PLAY_PAUSE, super::Media::Next => VK_MEDIA_NEXT_TRACK };
        unsafe { keybd_event(k as u8, 0, KEYEVENTF_EXTENDEDKEY, 0); keybd_event(k as u8, 0, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP, 0); }
    }

    /// Limit the window to the drawn shape, so clicks beside it reach what's below.
    /// `r` is left, top, right, bottom in pixels.
    pub fn set_shape(hwnd: isize, r: [i32; 4], round: i32) {
        unsafe {
            let g = CreateRoundRectRgn(r[0], r[1], r[2] + 1, r[3] + 1, round * 2, round * 2);
            // Windows owns the region after this.
            if SetWindowRgn(hwnd as HWND, g, 1) == 0 { DeleteObject(g as _); }
        }
    }

    /// Tool windows never get a taskbar button or a place in Alt+Tab, also
    /// after being hidden and shown again.
    pub fn off_taskbar(hwnd: isize) {
        unsafe {
            let ex = GetWindowLongPtrW(hwnd as HWND, GWL_EXSTYLE);
            let want = (ex | WS_EX_TOOLWINDOW as isize) & !(WS_EX_APPWINDOW as isize);
            if ex != want { SetWindowLongPtrW(hwnd as HWND, GWL_EXSTYLE, want); }
        }
    }

    pub fn focus(hwnd: isize) { unsafe { SetForegroundWindow(hwnd as HWND); } }

    /// The system-wide shortcut. Reports whether it could be registered.
    pub fn hotkey(tx: Tx, key: Hotkey) {
        let m = match key { Hotkey::AltSpace => MOD_ALT, Hotkey::CtrlSpace => MOD_CONTROL, Hotkey::Off => return };
        std::thread::spawn(move || unsafe {
            if RegisterHotKey(std::ptr::null_mut(), 1, m | MOD_NOREPEAT, VK_SPACE as u32) == 0 {
                return tx.send(Msg::HotkeyTaken);
            }
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                if msg.message == WM_HOTKEY { tx.send(Msg::Summon); }
            }
        });
    }

    /// Step aside while a game or video fills the screen.
    pub fn hide_for_fullscreen(hwnd: isize) {
        std::thread::spawn(move || {
            let mut hidden = false;
            loop {
                std::thread::sleep(Duration::from_millis(700));
                let full = unsafe { is_full(hwnd as HWND) };
                if full != hidden {
                    hidden = full;
                    unsafe { ShowWindow(hwnd as HWND, if full { SW_HIDE } else { SW_SHOWNOACTIVATE }); }
                }
            }
        });
    }
    unsafe fn is_full(me: HWND) -> bool {
        let f = GetForegroundWindow();
        if f.is_null() || f == me { return false; }
        let mut c = [0u16; 32];
        let n = GetClassNameW(f, c.as_mut_ptr(), 32).max(0) as usize;
        // The desktop itself also covers the whole screen.
        if ["Progman", "WorkerW", "Shell_TrayWnd", "Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow"].contains(&String::from_utf16_lossy(&c[..n]).as_str()) { return false; }
        // Maximised windows with a title bar are not full screen.
        if GetWindowLongPtrW(f, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION { return false; }
        let (mine, theirs) = (MonitorFromWindow(me, MONITOR_DEFAULTTOPRIMARY), MonitorFromWindow(f, MONITOR_DEFAULTTONEAREST));
        let mut i: MONITORINFO = std::mem::zeroed();
        i.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let mut r: RECT = std::mem::zeroed();
        mine == theirs && GetMonitorInfoW(theirs, &mut i) != 0 && GetWindowRect(f, &mut r) != 0
            && r.left <= i.rcMonitor.left && r.top <= i.rcMonitor.top && r.right >= i.rcMonitor.right && r.bottom >= i.rcMonitor.bottom
    }
}

#[derive(Clone, Copy)]
pub enum Media { Prev, Play, Next }

#[cfg(not(windows))]
pub use other::*;
#[cfg(not(windows))]
mod other {
    use super::*;
    use crate::{config::Hotkey, workers::Tx};
    pub fn set_autostart(_: bool) -> Result<(), String> { Err("Only available on Windows".into()) }
    pub fn launch_bar() -> Result<(), String> { Err("Only available on Windows".into()) }
    pub fn volume() -> Option<(f32, bool)> { Some((40.0, false)) }
    pub fn set_volume(_: f32, _: bool) {}
    pub fn battery() -> Battery { Battery { percent: Some(82), charging: true } }
    pub fn lock() {}
    pub fn media(_: Media) {}
    pub fn hotkey(_: Tx, _: Hotkey) {}
}
