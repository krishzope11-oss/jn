//! Windows integration: folder takeover, startup apps, installed apps, mouse,
//! power and PC details. Only the current user's settings are ever written.
// Some fields and helpers are only used on Windows.
#![cfg_attr(not(windows), allow(dead_code))]
use crate::{config::Original, tweaks::Val};
use std::path::{Path, PathBuf};

pub const TAKEOVER: &str = "takeover";

#[derive(Clone, Debug)]
pub struct StartupApp { pub name: String, pub command: String, pub on: bool, pub mine: bool, pub folder: bool }
#[derive(Clone, Debug)]
pub struct Installed { pub name: String, pub version: String, pub publisher: String, pub size: u64, pub uninstall: String }
#[derive(Clone, Debug, Default)]
pub struct Mouse { pub speed: u32, pub lines: u32, pub swap: bool }
/// Minutes, 0 = never: screen plugged in, screen on battery, sleep plugged in, sleep on battery.
pub type Power = [u32; 4];

/// The Windows shell passes `"C:\"` for a drive, and `\"` reads as an escaped quote.
pub fn fix_arg(a: &str) -> PathBuf {
    match a.strip_suffix('"') { Some(s) => PathBuf::from(format!("{}\\", s.trim_end_matches('\\'))), None => PathBuf::from(a) }
}

/// Turn a registry uninstall entry into something `cmd` runs correctly.
pub fn uninstall_line(s: &str, exists: impl Fn(&str) -> bool) -> String {
    let s = s.trim();
    let l = s.to_ascii_lowercase();
    if l.starts_with("msiexec") { return s.replacen("/I{", "/X{", 1).replacen("/i{", "/X{", 1); }
    if !s.starts_with('"') {
        for (i, _) in l.match_indices(".exe") {
            let (exe, rest) = s.split_at(i + 4);
            if exe.contains(' ') && exists(exe) { return format!("\"{exe}\"{rest}"); }
        }
    }
    s.into()
}

/// Two last hex numbers of `powercfg /q`: plugged in, then battery, in seconds.
/// The words around them are translated, the numbers aren't.
pub fn parse_powercfg(out: &str) -> Option<(u32, u32)> {
    let v: Vec<u32> = out.split_whitespace().filter_map(|w| w.strip_prefix("0x")).filter_map(|h| u32::from_str_radix(h, 16).ok()).collect();
    (v.len() >= 2).then(|| (v[v.len() - 2] / 60, v[v.len() - 1] / 60))
}

#[cfg(windows)]
pub use win::*;
#[cfg(windows)]
mod win {
    use super::*;
    use crate::tweaks::sys;
    use std::{fs, os::windows::process::CommandExt, process::Command};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    use winreg::{enums::*, RegKey, RegValue};

    const NO_WINDOW: u32 = 0x0800_0000;
    const DIR: &str = r"Software\Classes\Directory\shell";
    const DRIVE: &str = r"Software\Classes\Drive\shell";
    /// What Win+E launches.
    const WIN_E: &str = r"Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command";
    /// Values changed in place, so their originals must be kept.
    const SAVED: [(&str, &str); 4] = [(DIR, ""), (DRIVE, ""), (WIN_E, ""), (WIN_E, "DelegateExecute")];

    pub fn home_exe() -> PathBuf {
        dirs::data_local_dir().unwrap_or_default().join(r"Programs\Glide\Glide.exe")
    }

    pub fn takeover_on() -> bool { crate::shell::autostarts() && home_exe().exists() }

    /// Up to 0.3, folders were pointed at Glide in the registry. That broke
    /// "Show in folder" in other programs, so it is only ever undone now.
    /// Remove what 0.3 may have left on Win+E, which would stop it from working.
    pub fn repair_win_e() {
        let ours = matches!(sys::read(WIN_E, ""), Some(Val::Text(s)) if s.contains("Glide.exe"));
        if !ours && sys::read(WIN_E, "DelegateExecute") != Some(Val::Text(String::new())) { return; }
        let _ = sys::write(WIN_E, "", None).and_then(|_| sys::write(WIN_E, "DelegateExecute", None));
        prune(WIN_E);
    }
    /// An empty per-user key could still hide the Windows one, so remove what's empty.
    fn prune(leaf: &str) {
        let hk = RegKey::predef(HKEY_CURRENT_USER);
        let mut k = leaf;
        while k.len() > r"Software\Classes\".len() {
            let empty = hk.open_subkey(k).is_ok_and(|r| r.enum_keys().next().is_none() && r.enum_values().next().is_none());
            if !empty || hk.delete_subkey(k).is_err() { break; }
            k = match k.rfind('\\') { Some(i) => &k[..i], None => break };
        }
    }

    pub fn old_takeover_on() -> bool { sys::read(DIR, "") == Some(Val::Text("glide".into())) }

    /// Copy this program to a permanent place, so moving the download can't break folders.
    pub fn install_copy() -> Result<PathBuf, String> {
        let (me, to) = (std::env::current_exe().map_err(|e| e.to_string())?, home_exe());
        if fs::canonicalize(&me).ok() == fs::canonicalize(&to).ok() && to.exists() { return Ok(to); }
        fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
        let stamp = |p: &Path| fs::metadata(p).ok().map(|m| (m.len(), m.modified().ok()));
        if to.exists() && stamp(&me) == stamp(&to) { return Ok(to); }
        // A running program can't be overwritten, but it can be renamed.
        let old = to.with_file_name("Glide.old.exe");
        let _ = fs::remove_file(&old);
        if to.exists() { let _ = fs::rename(&to, &old); }
        fs::copy(&me, &to).map_err(|e| format!("Couldn't copy Glide to {}: {e}", to.display()))?;
        Ok(to)
    }

    pub fn old_takeover_undo(saved: Option<&Vec<Original>>) -> Result<(), String> {
        let ours = |v: &Val| matches!(v, Val::Text(s) if s == "glide" || s.contains("Glide.exe"));
        for (i, (k, n)) in SAVED.iter().enumerate() {
            let v = saved.and_then(|s| s.get(i)).cloned().flatten().filter(|v| !ours(v));
            sys::write(k, n, v.as_ref())?;
        }
        let hk = RegKey::predef(HKEY_CURRENT_USER);
        for root in [DIR, DRIVE] {
            let _ = hk.delete_subkey(format!(r"{root}\glide\command"));
            let _ = hk.delete_subkey(format!(r"{root}\glide"));
        }
        for leaf in [DIR, DRIVE, WIN_E] { prune(leaf); }
        Ok(())
    }

    /// Lets the Glide that's already open come to the front.
    pub fn allow_focus() { unsafe { AllowSetForegroundWindow(u32::MAX); } }

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

    fn approved(root: &RegKey, kind: &str, name: &str) -> bool {
        // An odd first byte means switched off, no entry means on.
        root.open_subkey(format!(r"{APPROVED}\{kind}")).and_then(|k| k.get_raw_value(name)).map_or(true, |v| v.bytes.first().is_none_or(|b| b % 2 == 0))
    }

    pub fn startup_apps() -> Vec<StartupApp> {
        let (cu, lm) = (RegKey::predef(HKEY_CURRENT_USER), RegKey::predef(HKEY_LOCAL_MACHINE));
        let mut out = vec![];
        for (root, key, kind, mine) in [(&cu, RUN, "Run", true), (&lm, RUN, "Run", false), (&lm, RUN32, "Run32", false)] {
            let Ok(k) = root.open_subkey(key) else { continue };
            for (name, _) in k.enum_values().flatten() {
                if name.is_empty() { continue; }
                let command = k.get_value::<String, _>(&name).unwrap_or_default();
                out.push(StartupApp { on: approved(root, kind, &name), name, command, mine, folder: false });
            }
        }
        if let Some(d) = dirs::config_dir().map(|d| d.join(r"Microsoft\Windows\Start Menu\Programs\Startup")) {
            for e in fs::read_dir(d).into_iter().flatten().flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.eq_ignore_ascii_case("desktop.ini") { continue; }
                out.push(StartupApp { on: approved(&cu, "StartupFolder", &name), command: e.path().display().to_string(), name, mine: true, folder: true });
            }
        }
        out.sort_by_key(|a| (!a.mine, a.name.to_lowercase()));
        out
    }

    pub fn set_startup(a: &StartupApp, on: bool) -> Result<(), String> {
        let kind = if a.folder { "StartupFolder" } else { "Run" };
        let mut bytes = vec![0u8; 12];
        bytes[0] = if on { 2 } else { 3 };
        RegKey::predef(HKEY_CURRENT_USER).create_subkey(format!(r"{APPROVED}\{kind}"))
            .and_then(|(k, _)| k.set_raw_value(&a.name, &RegValue { bytes: bytes.into(), vtype: REG_BINARY })).map_err(|e| e.to_string())
    }

    pub fn installed() -> Vec<Installed> {
        const U: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
        const U32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
        let mut out: Vec<Installed> = vec![];
        for (root, key) in [(HKEY_LOCAL_MACHINE, U), (HKEY_LOCAL_MACHINE, U32), (HKEY_CURRENT_USER, U)] {
            let Ok(k) = RegKey::predef(root).open_subkey(key) else { continue };
            for id in k.enum_keys().flatten() {
                let Ok(a) = k.open_subkey(id) else { continue };
                let s = |n: &str| a.get_value::<String, _>(n).unwrap_or_default();
                let (name, uninstall) = (s("DisplayName"), s("UninstallString"));
                if name.is_empty() || uninstall.is_empty() || a.get_value::<u32, _>("SystemComponent").unwrap_or(0) == 1 || !s("ParentKeyName").is_empty() { continue; }
                out.push(Installed { name, version: s("DisplayVersion"), publisher: s("Publisher"), size: a.get_value::<u32, _>("EstimatedSize").unwrap_or(0) as u64 * 1024, uninstall });
            }
        }
        out.sort_by_key(|a| a.name.to_lowercase());
        out.dedup_by(|a, b| a.name == b.name && a.version == b.version);
        out
    }

    /// Starts the app's own uninstaller, which asks its own questions.
    pub fn uninstall(a: &Installed) -> Result<(), String> {
        let line = uninstall_line(&a.uninstall, |p| Path::new(p).exists());
        Command::new(sys::system32().join("cmd.exe")).raw_arg(format!("/S /C \"{line}\"")).creation_flags(NO_WINDOW).spawn().map(|_| ()).map_err(|e| e.to_string())
    }

    fn spi(action: u32, param: u32, p: *mut core::ffi::c_void, save: bool) -> Result<(), String> {
        let f = if save { SPIF_UPDATEINIFILE | SPIF_SENDCHANGE } else { 0 };
        if unsafe { SystemParametersInfoW(action, param, p, f) } != 0 { Ok(()) } else { Err("Windows refused the change".into()) }
    }

    pub fn mouse() -> Mouse {
        let (mut speed, mut lines) = (10u32, 3u32);
        let _ = spi(SPI_GETMOUSESPEED, 0, &mut speed as *mut u32 as _, false);
        let _ = spi(SPI_GETWHEELSCROLLLINES, 0, &mut lines as *mut u32 as _, false);
        Mouse { speed, lines, swap: unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 }
    }
    pub fn set_mouse(old: &Mouse, m: &Mouse) -> Result<(), String> {
        if old.speed != m.speed { spi(SPI_SETMOUSESPEED, m.speed, m.speed as usize as _, true)?; }
        if old.lines != m.lines { spi(SPI_SETWHEELSCROLLLINES, m.lines, std::ptr::null_mut(), true)?; }
        if old.swap != m.swap { spi(SPI_SETMOUSEBUTTONSWAP, m.swap as u32, std::ptr::null_mut(), true)?; }
        Ok(())
    }

    pub fn set_wallpaper(p: &Path) -> Result<(), String> {
        use std::os::windows::ffi::OsStrExt;
        let mut w: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
        spi(SPI_SETDESKWALLPAPER, 0, w.as_mut_ptr() as _, true)
    }

    fn powercfg(args: &[&str]) -> Result<String, String> {
        let o = Command::new(sys::system32().join("powercfg.exe")).args(args).creation_flags(NO_WINDOW).output().map_err(|e| e.to_string())?;
        if o.status.success() { Ok(String::from_utf8_lossy(&o.stdout).into_owned()) } else { Err("Windows refused the change".into()) }
    }
    pub fn power() -> Option<Power> {
        let (a, b) = parse_powercfg(&powercfg(&["/q", "SCHEME_CURRENT", "SUB_VIDEO", "VIDEOIDLE"]).ok()?)?;
        let (c, d) = parse_powercfg(&powercfg(&["/q", "SCHEME_CURRENT", "SUB_SLEEP", "STANDBYIDLE"]).ok()?)?;
        Some([a, b, c, d])
    }
    pub fn set_power(i: usize, minutes: u32) -> Result<(), String> {
        let n = ["monitor-timeout-ac", "monitor-timeout-dc", "standby-timeout-ac", "standby-timeout-dc"][i];
        powercfg(&["/change", n, &minutes.to_string()]).map(|_| ())
    }

    pub fn about() -> Vec<(String, String)> {
        use windows_sys::Win32::System::SystemInformation::*;
        let lm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let get = |k: &str, n: &str| lm.open_subkey(k).and_then(|k| k.get_value::<String, _>(n)).unwrap_or_default().trim().to_string();
        const NT: &str = r"Software\Microsoft\Windows NT\CurrentVersion";
        let build = get(NT, "CurrentBuild");
        // The registry still says "Windows 10" on Windows 11.
        let mut os = get(NT, "ProductName");
        if build.parse::<u32>().is_ok_and(|b| b >= 22000) { os = os.replace("Windows 10", "Windows 11"); }
        let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        unsafe { GlobalMemoryStatusEx(&mut m); }
        let gb = |n: u64| format!("{:.1} GB", n as f64 / (1u64 << 30) as f64);
        vec![
            ("PC name".into(), std::env::var("COMPUTERNAME").unwrap_or_default()),
            ("Windows".into(), format!("{os} {}", get(NT, "DisplayVersion"))),
            ("Build".into(), build),
            ("Processor".into(), get(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString")),
            ("Threads".into(), std::thread::available_parallelism().map_or(0, |n| n.get()).to_string()),
            ("Memory".into(), format!("{}, {} free", gb(m.ullTotalPhys), gb(m.ullAvailPhys))),
            ("PC maker".into(), get(r"HARDWARE\DESCRIPTION\System\BIOS", "SystemManufacturer")),
            ("Model".into(), get(r"HARDWARE\DESCRIPTION\System\BIOS", "SystemProductName")),
        ]
    }
}

#[cfg(not(windows))]
pub use other::*;
#[cfg(not(windows))]
mod other {
    use super::*;
    const NO: &str = "Only available on Windows";
    pub fn takeover_on() -> bool { false }
    pub fn install_copy() -> Result<PathBuf, String> { Err(NO.into()) }
    pub fn home_exe() -> PathBuf { PathBuf::new() }
    pub fn old_takeover_on() -> bool { false }
    pub fn repair_win_e() {}
    pub fn old_takeover_undo(_: Option<&Vec<Original>>) -> Result<(), String> { Err(NO.into()) }
    pub fn allow_focus() {}
    pub fn startup_apps() -> Vec<StartupApp> { vec![StartupApp { name: "Example".into(), command: "example --quiet".into(), on: true, mine: true, folder: false }] }
    pub fn set_startup(_: &StartupApp, _: bool) -> Result<(), String> { Err(NO.into()) }
    pub fn installed() -> Vec<Installed> { vec![Installed { name: "Example app".into(), version: "1.0".into(), publisher: "Example".into(), size: 5 << 20, uninstall: "x".into() }] }
    pub fn uninstall(_: &Installed) -> Result<(), String> { Err(NO.into()) }
    pub fn mouse() -> Mouse { Mouse { speed: 10, lines: 3, swap: false } }
    pub fn set_mouse(_: &Mouse, _: &Mouse) -> Result<(), String> { Err(NO.into()) }
    pub fn set_wallpaper(_: &Path) -> Result<(), String> { Err(NO.into()) }
    pub fn power() -> Option<Power> { Some([10, 5, 30, 15]) }
    pub fn set_power(_: usize, _: u32) -> Result<(), String> { Err(NO.into()) }
    pub fn about() -> Vec<(String, String)> { vec![("PC name".into(), "Example".into())] }
    #[allow(dead_code)]
    fn _v(_: Val) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shell_arguments() {
        assert_eq!(fix_arg("C:\""), PathBuf::from("C:\\"));
        assert_eq!(fix_arg("C:\\Users"), PathBuf::from("C:\\Users"));
    }
    #[test]
    fn uninstall_lines() {
        let yes = |p: &str| p == r"C:\Program Files\A\un.exe";
        assert_eq!(uninstall_line(r"C:\Program Files\A\un.exe /x", yes), "\"C:\\Program Files\\A\\un.exe\" /x");
        assert_eq!(uninstall_line("MsiExec.exe /I{AB}", yes), "MsiExec.exe /X{AB}");
        assert_eq!(uninstall_line("\"C:\\a b\\u.exe\" /S", yes), "\"C:\\a b\\u.exe\" /S");
    }
    #[test]
    fn powercfg_numbers() {
        assert_eq!(parse_powercfg("Min: 0x00000000\nMax: 0xffffffff\nAC: 0x00000258\nDC: 0x0000012c\n"), Some((10, 5)));
        assert_eq!(parse_powercfg("nothing"), None);
    }
    /// Changes the registry and copies the program; run in Wine only.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn old_takeover_is_undone() {
        use crate::tweaks::sys;
        const D: &str = r"Software\Classes\Directory\shell";
        const W: &str = r"Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}";
        let hk = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        // As 0.3 left it.
        let glide = Val::Text(r"C:\x\Glide.exe".into());
        sys::write(D, "", Some(&Val::Text("glide".into()))).unwrap();
        sys::write(&format!(r"{D}\glide\command"), "", Some(&glide)).unwrap();
        sys::write(&format!(r"{W}\shell\opennewwindow\command"), "", Some(&glide)).unwrap();
        assert!(old_takeover_on());
        let mut saved = vec![None; 8];
        saved[0] = Some(Val::Text("other".into()));
        old_takeover_undo(Some(&saved)).unwrap();
        assert!(!old_takeover_on());
        assert_eq!(sys::read(D, ""), Some(Val::Text("other".into())));
        assert!(hk.open_subkey(format!(r"{D}\glide")).is_err() && hk.open_subkey(W).is_err());
        sys::write(D, "", None).unwrap();
        let app = StartupApp { name: "glide-test".into(), command: "x".into(), on: true, mine: true, folder: false };
        sys::write(r"Software\Microsoft\Windows\CurrentVersion\Run", "glide-test", Some(&Val::Text("x".into()))).unwrap();
        let on = || startup_apps().iter().find(|a| a.name == "glide-test").unwrap().on;
        assert!(on());
        set_startup(&app, false).unwrap();
        assert!(!on());
        set_startup(&app, true).unwrap();
        assert!(on());
        sys::write(r"Software\Microsoft\Windows\CurrentVersion\Run", "glide-test", None).unwrap();
        let m = mouse();
        set_mouse(&m, &Mouse { speed: 7, ..m.clone() }).unwrap();
        assert_eq!(mouse().speed, 7);
        set_mouse(&mouse(), &m).unwrap();
        println!("{:?} apps: {}", about(), installed().len());
    }
}
