//! User preferences and themes, stored as readable JSON.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::{Path, PathBuf}};

pub type Rgb = [u8; 3];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    pub name: String,
    pub dark: bool,
    pub bg: Rgb,
    pub panel: Rgb,
    pub card: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    pub accent: Rgb,
}

const fn hex(v: u32) -> Rgb {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

impl Theme {
    pub fn presets() -> Vec<Theme> {
        [
            ("Midnight", true, 0x12131a, 0x181a24, 0x232634, 0xeceef8, 0x9298b3, 0x8b7bff),
            ("Ocean", true, 0x0d1720, 0x12202c, 0x1b2f3f, 0xe6f1f8, 0x86a0b3, 0x3ec6e0),
            ("Forest", true, 0x111814, 0x17211b, 0x223128, 0xe8f2ea, 0x8fa896, 0x5fd38d),
            ("Ember", true, 0x1a1413, 0x231b19, 0x342724, 0xf7ece8, 0xb39a92, 0xff8a5c),
            ("Rose", true, 0x1a1218, 0x231821, 0x352431, 0xf9eaf3, 0xb394a8, 0xff7eb6),
            ("Carbon", true, 0x0a0a0a, 0x121212, 0x202020, 0xf2f2f2, 0x969696, 0xd8d8d8),
            ("Daylight", false, 0xfbfbfe, 0xf0f1f7, 0xe3e5ef, 0x1c1e2b, 0x5f657d, 0x5b4be0),
            ("Paper", false, 0xfaf6ee, 0xf1eadc, 0xe5dbc7, 0x2f2920, 0x746853, 0xb0562a),
            ("Mint", false, 0xf6fbf8, 0xe8f3ed, 0xd6e8de, 0x17281f, 0x547061, 0x138a5b),
        ]
        .into_iter()
        .map(|(n, dark, bg, panel, card, text, muted, accent)| Theme {
            name: n.into(), dark, bg: hex(bg), panel: hex(panel), card: hex(card),
            text: hex(text), muted: hex(muted), accent: hex(accent),
        })
        .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum View { List, Grid }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hotkey { AltSpace, CtrlSpace, Off }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortBy { Name, Modified, Kind, Size }

/// A registry value as it was before Glide touched it. `None` = it didn't exist.
pub type Original = Option<crate::tweaks::Val>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub theme: Theme,
    pub font: String,
    pub font_size: f32,
    pub radius: u8,
    pub row_height: f32,
    pub grid_size: f32,
    pub sidebar_width: f32,
    pub animations: bool,
    pub colorful_icons: bool,
    pub striped: bool,
    pub show_sidebar: bool,
    pub show_preview: bool,
    pub show_status: bool,
    pub show_places: bool,
    pub show_drives: bool,
    pub show_hidden: bool,
    pub show_ext: bool,
    pub folders_first: bool,
    pub confirm_delete: bool,
    pub single_click: bool,
    pub view: View,
    pub sort: SortBy,
    pub sort_desc: bool,
    pub start_folder: PathBuf,
    pub pinned: Vec<PathBuf>,
    pub pinned_settings: Vec<String>,
    pub index_roots: Vec<PathBuf>,
    pub index_skip: Vec<String>,
    pub index_minutes: u32,
    pub bar: bool,
    pub bar_bottom: bool,
    pub bar_hotkey: Hotkey,
    pub asked_bar: bool,
    pub asked_takeover: bool,
    pub tweak_originals: BTreeMap<String, Vec<Original>>,
}

impl Default for Config {
    fn default() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        Config {
            theme: Theme::presets().remove(0),
            font: "Segoe UI".into(),
            font_size: 14.0,
            radius: 10,
            row_height: 34.0,
            grid_size: 124.0,
            sidebar_width: 220.0,
            animations: true,
            colorful_icons: true,
            striped: false,
            show_sidebar: true,
            show_preview: true,
            show_status: true,
            show_places: true,
            show_drives: true,
            show_hidden: false,
            show_ext: true,
            folders_first: true,
            confirm_delete: true,
            single_click: false,
            view: View::List,
            sort: SortBy::Name,
            sort_desc: false,
            start_folder: home.clone(),
            pinned: vec![],
            pinned_settings: vec!["ms-settings:display".into(), "ms-settings:network-wifi".into(), "ms-settings:appsfeatures".into()],
            index_roots: vec![home],
            index_skip: ["node_modules", ".git", "target", "$Recycle.Bin", "System Volume Information", "WinSxS", "__pycache__", "Temp"]
                .map(String::from).to_vec(),
            index_minutes: 15,
            bar: false,
            bar_bottom: false,
            bar_hotkey: Hotkey::AltSpace,
            asked_bar: false,
            asked_takeover: false,
            tweak_originals: BTreeMap::new(),
        }
    }
}

impl Config {
    pub fn file() -> PathBuf {
        dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("Glide").join("config.json")
    }

    /// Returns the config and an optional warning for the user.
    pub fn load(path: &Path) -> (Config, Option<String>) {
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return (Config::default(), None),
            Err(e) => return (Config::default(), Some(format!("Couldn't read your settings: {e}"))),
        };
        match serde_json::from_str::<Config>(&text) {
            Ok(c) => (c.sane(), None),
            Err(_) => {
                // Keep the broken file: it may hold the registry originals.
                let bak = path.with_extension("broken.json");
                let _ = fs::copy(path, &bak);
                (Config::default(), Some(format!("Settings file was damaged. Saved a copy as {}", bak.display())))
            }
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p)?;
        }
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        fs::rename(tmp, path)
    }

    /// Clamp hand-edited values so a typo can't make the window unusable.
    fn sane(mut self) -> Self {
        self.font_size = self.font_size.clamp(10.0, 24.0);
        self.radius = self.radius.min(24);
        self.row_height = self.row_height.clamp(22.0, 64.0);
        self.grid_size = self.grid_size.clamp(80.0, 260.0);
        self.sidebar_width = self.sidebar_width.clamp(160.0, 400.0);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip_partial_and_broken() {
        let dir = std::env::temp_dir().join(format!("glide-cfg-{}", std::process::id()));
        let f = dir.join("config.json");
        let mut c = Config::default();
        c.radius = 3;
        c.save(&f).unwrap();
        c.save(&f).unwrap(); // overwriting works too
        assert_eq!(Config::load(&f).0, c);
        fs::write(&f, r#"{"font_size": 900}"#).unwrap();
        let (p, warn) = Config::load(&f);
        assert!(warn.is_none() && p.font_size == 24.0 && p.radius == 10);
        fs::write(&f, "{oops").unwrap();
        assert!(Config::load(&f).1.is_some());
        assert!(dir.join("config.broken.json").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
