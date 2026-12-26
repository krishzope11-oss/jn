//! Per-user Windows tweaks. Everything lives in HKEY_CURRENT_USER, so no admin
//! rights are needed, and originals are remembered so each one can be undone.
use crate::config::Original;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Val { Dword(u32), Text(String) }

pub enum V { D(u32), S(&'static str) }
impl V {
    pub fn val(&self) -> Val { match self { V::D(n) => Val::Dword(*n), V::S(s) => Val::Text(s.to_string()) } }
}

pub struct Reg { pub key: &'static str, pub name: &'static str, pub on: V, pub off: Option<V> }

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Group { Speed, Comfort }

pub struct Tweak {
    pub id: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    pub group: Group,
    /// Included in "Apply recommended".
    pub recommended: bool,
    pub regs: &'static [Reg],
}

const ADV: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const EXP: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer";
const THEME: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
pub const CLASSIC_MENU: &str = r"Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}\InprocServer32";

use Group::*;
pub const TWEAKS: &[Tweak] = &[
    Tweak { id: "launch-pc", title: "Open Explorer to This PC", about: "Skips the Home page, which has to load recent and cloud files first.", group: Speed, recommended: true,
        regs: &[Reg { key: ADV, name: "LaunchTo", on: V::D(1), off: Some(V::D(2)) }] },
    Tweak { id: "folder-type", title: "Stop guessing folder types", about: "Explorer no longer scans big folders to decide whether they hold music or pictures.", group: Speed, recommended: true,
        regs: &[Reg { key: r"Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\Bags\AllFolders\Shell", name: "FolderType", on: V::S("NotSpecified"), off: None }] },
    Tweak { id: "menu-delay", title: "Instant menus", about: "Removes the 0.4 second wait before submenus open.", group: Speed, recommended: true,
        regs: &[Reg { key: r"Control Panel\Desktop", name: "MenuShowDelay", on: V::S("0"), off: Some(V::S("400")) }] },
    Tweak { id: "startup-delay", title: "Start apps right after sign-in", about: "Removes the pause Windows adds before launching startup apps.", group: Speed, recommended: true,
        regs: &[Reg { key: r"Software\Microsoft\Windows\CurrentVersion\Explorer\Serialize", name: "StartupDelayInMSec", on: V::D(0), off: None }] },
    Tweak { id: "no-bing", title: "No web results in Start search", about: "Start searches only your PC. Some Windows 11 versions ignore this.", group: Speed, recommended: true,
        regs: &[Reg { key: r"Software\Microsoft\Windows\CurrentVersion\Search", name: "BingSearchEnabled", on: V::D(0), off: Some(V::D(1)) }] },
    Tweak { id: "no-cloud-home", title: "No cloud files on the Home page", about: "Explorer stops asking Microsoft 365 for recent files.", group: Speed, recommended: true,
        regs: &[Reg { key: EXP, name: "ShowCloudFilesInQuickAccess", on: V::D(0), off: Some(V::D(1)) }] },
    Tweak { id: "no-recent", title: "No recent files on the Home page", about: "Home opens faster and shows less about what you opened.", group: Speed, recommended: false,
        regs: &[Reg { key: EXP, name: "ShowRecent", on: V::D(0), off: Some(V::D(1)) }, Reg { key: EXP, name: "ShowFrequent", on: V::D(0), off: Some(V::D(1)) }] },
    Tweak { id: "no-window-anim", title: "No minimise and maximise animation", about: "Windows snap into place at once.", group: Speed, recommended: false,
        regs: &[Reg { key: r"Control Panel\Desktop\WindowMetrics", name: "MinAnimate", on: V::S("0"), off: Some(V::S("1")) }] },
    Tweak { id: "no-taskbar-anim", title: "No taskbar animations", about: "Less motion, a little less work for slow graphics.", group: Speed, recommended: false,
        regs: &[Reg { key: ADV, name: "TaskbarAnimations", on: V::D(0), off: Some(V::D(1)) }] },
    Tweak { id: "no-transparency", title: "No transparency effects", about: "Helps older or integrated graphics.", group: Speed, recommended: false,
        regs: &[Reg { key: THEME, name: "EnableTransparency", on: V::D(0), off: Some(V::D(1)) }] },
    Tweak { id: "icons-only", title: "Icons instead of thumbnails", about: "Large photo and video folders open faster, without previews.", group: Speed, recommended: false,
        regs: &[Reg { key: ADV, name: "IconsOnly", on: V::D(1), off: Some(V::D(0)) }] },
    Tweak { id: "dark", title: "Dark mode", about: "Apps, taskbar and Settings.", group: Comfort, recommended: false,
        regs: &[Reg { key: THEME, name: "AppsUseLightTheme", on: V::D(0), off: Some(V::D(1)) }, Reg { key: THEME, name: "SystemUsesLightTheme", on: V::D(0), off: Some(V::D(1)) }] },
    Tweak { id: "show-ext", title: "Show file extensions", about: "See .pdf, .exe and so on. Makes disguised files easier to spot.", group: Comfort, recommended: false,
        regs: &[Reg { key: ADV, name: "HideFileExt", on: V::D(0), off: Some(V::D(1)) }] },
    Tweak { id: "show-hidden", title: "Show hidden files", about: "In Windows Explorer.", group: Comfort, recommended: false,
        regs: &[Reg { key: ADV, name: "Hidden", on: V::D(1), off: Some(V::D(2)) }] },
    Tweak { id: "compact", title: "Compact rows in Explorer", about: "Fits more files on screen in Windows 11.", group: Comfort, recommended: false,
        regs: &[Reg { key: ADV, name: "UseCompactMode", on: V::D(1), off: Some(V::D(0)) }] },
    Tweak { id: "classic-menu", title: "Full right-click menu", about: "Windows 11: skip \"Show more options\".", group: Comfort, recommended: false,
        regs: &[Reg { key: CLASSIC_MENU, name: "", on: V::S(""), off: None }] },
    Tweak { id: "taskbar-left", title: "Start button on the left", about: "Windows 11 taskbar alignment.", group: Comfort, recommended: false,
        regs: &[Reg { key: ADV, name: "TaskbarAl", on: V::D(0), off: Some(V::D(1)) }] },
    Tweak { id: "end-task", title: "\"End task\" in the taskbar menu", about: "Close a frozen app from its taskbar icon (Windows 11).", group: Comfort, recommended: false,
        regs: &[Reg { key: r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\TaskbarDeveloperSettings", name: "TaskbarEndTask", on: V::D(1), off: Some(V::D(0)) }] },
];

impl Tweak {
    pub fn is_on(&self) -> bool {
        self.regs.iter().all(|r| sys::read(r.key, r.name) == Some(r.on.val()))
    }
    pub fn enable(&self) -> Result<Vec<Original>, String> {
        let before: Vec<Original> = self.regs.iter().map(|r| sys::read(r.key, r.name)).collect();
        for r in self.regs {
            if let Err(e) = sys::write(r.key, r.name, Some(&r.on.val())) {
                let _ = self.put(&before);
                return Err(e);
            }
        }
        Ok(before)
    }
    /// Put back what was there; if it was already "on" before Glide, use the Windows default.
    pub fn disable(&self, saved: Option<&Vec<Original>>) -> Result<(), String> {
        let vals: Vec<Original> = self.regs.iter().enumerate().map(|(i, r)| {
            saved.and_then(|s| s.get(i)).filter(|v| **v != Some(r.on.val())).cloned()
                .unwrap_or_else(|| r.off.as_ref().map(V::val))
        }).collect();
        self.put(&vals)
    }
    fn put(&self, vals: &[Original]) -> Result<(), String> {
        self.regs.iter().zip(vals).try_for_each(|(r, v)| sys::write(r.key, r.name, v.as_ref()))
    }
}

#[cfg(windows)]
pub mod sys {
    use super::*;
    use std::{io::ErrorKind, os::windows::process::CommandExt, path::PathBuf, process::Command};
    use winreg::{enums::*, RegKey};

    pub fn read(key: &str, name: &str) -> Option<Val> {
        let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey(key).ok()?;
        k.get_value::<u32, _>(name).map(Val::Dword).ok().or_else(|| k.get_value::<String, _>(name).map(Val::Text).ok())
    }

    pub fn write(key: &str, name: &str, v: Option<&Val>) -> Result<(), String> {
        let hk = RegKey::predef(HKEY_CURRENT_USER);
        let r = match v {
            Some(v) => hk.create_subkey(key).and_then(|(k, _)| match v {
                Val::Dword(n) => k.set_value(name, n),
                Val::Text(s) => k.set_value(name, s),
            }),
            // The classic menu depends on the key existing at all, so remove the key.
            None if key == CLASSIC_MENU => hk.delete_subkey(key).map(|_| {
                let _ = hk.delete_subkey(key.trim_end_matches(r"\InprocServer32"));
            }),
            None => hk.open_subkey_with_flags(key, KEY_SET_VALUE).and_then(|k| k.delete_value(name)),
        };
        match r {
            Err(e) if v.is_none() && e.kind() == ErrorKind::NotFound => Ok(()),
            r => r.map_err(|e| format!("Windows refused the change: {e}")),
        }
    }

    /// Tell running apps that settings changed.
    pub fn broadcast() {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        std::thread::spawn(|| for area in ["ImmersiveColorSet", "Environment", "WindowMetrics"] {
            let w: Vec<u16> = area.encode_utf16().chain([0]).collect();
            unsafe {
                SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, w.as_ptr() as isize, SMTO_ABORTIFHUNG, 200, std::ptr::null_mut());
            }
        });
    }

    pub fn system32() -> PathBuf {
        PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("System32")
    }

    pub fn restart_explorer() -> Result<(), String> {
        const NO_WINDOW: u32 = 0x0800_0000;
        let run = |exe: &str, args: &[&str]| Command::new(system32().join(exe)).args(args).creation_flags(NO_WINDOW).output();
        run("taskkill.exe", &["/f", "/im", "explorer.exe"]).map_err(|e| e.to_string())?;
        // Windows normally restarts the shell itself. Start it only if it didn't.
        std::thread::sleep(std::time::Duration::from_millis(2000));
        let list = run("tasklist.exe", &["/fi", "imagename eq explorer.exe", "/nh"]).map_err(|e| e.to_string())?;
        if !String::from_utf8_lossy(&list.stdout).to_lowercase().contains("explorer.exe") {
            Command::new(system32().with_file_name("explorer.exe")).spawn().map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

#[cfg(not(windows))]
pub mod sys {
    use super::*;
    pub fn read(_: &str, _: &str) -> Option<Val> { None }
    pub fn write(_: &str, _: &str, _: Option<&Val>) -> Result<(), String> { Err("Only available on Windows".into()) }
    pub fn broadcast() {}
    pub fn system32() -> std::path::PathBuf { "/".into() }
    pub fn restart_explorer() -> Result<(), String> { Err("Only available on Windows".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_are_unique() {
        let mut ids: Vec<_> = TWEAKS.iter().map(|t| t.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), TWEAKS.len());
    }
    /// Writes to the real registry, so it only runs when asked (we run it in Wine).
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn every_tweak_round_trips() {
        for t in TWEAKS {
            let found: Vec<_> = t.regs.iter().map(|r| sys::read(r.key, r.name)).collect();
            // Some are already on, for example on Windows Server. Start from off.
            if t.is_on() { t.disable(None).unwrap(); }
            assert!(!t.is_on(), "{}", t.id);
            let start: Vec<_> = t.regs.iter().map(|r| sys::read(r.key, r.name)).collect();
            let saved = t.enable().unwrap();
            assert_eq!(saved, start, "{}", t.id);
            assert!(t.is_on(), "{}", t.id);
            t.disable(Some(&saved)).unwrap();
            assert!(!t.is_on(), "{}", t.id);
            let end: Vec<_> = t.regs.iter().map(|r| sys::read(r.key, r.name)).collect();
            assert_eq!(end, start, "{}", t.id);
            // Already on before Glide saw it: falls back to the Windows default.
            t.enable().unwrap();
            let again = t.enable().unwrap();
            t.disable(Some(&again)).unwrap();
            assert!(!t.is_on(), "{}", t.id);
            t.put(&found).unwrap();
        }
    }
}
