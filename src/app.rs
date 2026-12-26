//! Application state, commands and the window frame around each page.
use crate::{icon, catalog::{self, Setting}, config::{Config, View}, files::{self, Drive, Entry}, index::Index, panels::{Data, Panel as Inline}, tweaks::{sys, TWEAKS}, winsys, widgets::*, workers::*};
use eframe::egui::{self, *};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, sync::{atomic::Ordering::Relaxed, mpsc::{channel, Receiver}, Arc}, time::{Duration, Instant}};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page { Files, Settings, Speed, Customize }
pub const PAGES: [(Page, &str, &str); 4] = [(Page::Files, icon::FOLDER, "Files"), (Page::Settings, icon::GEAR, "Settings"), (Page::Speed, icon::LIGHTNING, "Speed up"), (Page::Customize, icon::PALETTE, "Customize")];

pub struct Tab {
    pub id: u64,
    pub path: PathBuf,
    pub back: Vec<PathBuf>,
    pub fwd: Vec<PathBuf>,
    pub entries: Vec<Entry>,
    pub results: Vec<Entry>,
    /// Rows on screen, as positions in `entries` or `results`.
    pub view: Vec<usize>,
    pub selected: HashSet<PathBuf>,
    pub cursor: Option<usize>,
    pub anchor: usize,
    pub query: String,
    pub everywhere: bool,
    pub loading: bool,
    pub searching: bool,
    pub error: Option<String>,
    pub gen: u64,
    pub scroll_to: bool,
    pub want: Vec<PathBuf>,
    pub address: Option<String>,
}

impl Tab {
    fn new(id: u64, path: PathBuf) -> Tab {
        Tab { id, path, back: vec![], fwd: vec![], entries: vec![], results: vec![], view: vec![], selected: HashSet::new(), cursor: None, anchor: 0,
            query: String::new(), everywhere: false, loading: false, searching: false, error: None, gen: 0, scroll_to: false, want: vec![], address: None }
    }
    pub fn global(&self) -> bool { self.everywhere && !self.query.trim().is_empty() }
    pub fn rows(&self) -> &[Entry] { if self.global() { &self.results } else { &self.entries } }
    pub fn row(&self, i: usize) -> Option<&Entry> { self.view.get(i).and_then(|k| self.rows().get(*k)) }
    pub fn refilter(&mut self, show_hidden: bool) {
        let words: Vec<String> = self.query.to_lowercase().split_whitespace().map(String::from).collect();
        let global = self.global();
        self.view = self.rows().iter().enumerate()
            .filter(|(_, e)| global || ((show_hidden || !e.hidden) && words.iter().all(|w| e.lower.contains(w.as_str()))))
            .map(|(i, _)| i).collect();
        let visible: HashSet<&PathBuf> = self.view.iter().map(|i| &self.rows()[*i].path).collect();
        let keep: HashSet<PathBuf> = self.selected.iter().filter(|p| visible.contains(p)).cloned().collect();
        self.selected = keep;
        self.cursor = self.cursor.filter(|c| *c < self.view.len());
        self.anchor = self.anchor.min(self.view.len().saturating_sub(1));
    }
    pub fn title(&self) -> String {
        self.path.file_name().map_or_else(|| self.path.display().to_string(), |n| n.to_string_lossy().into_owned())
    }
}

pub enum Act {
    Go(PathBuf), NewTab(PathBuf), CloseTab(usize), Back, Forward, Up, Refresh, Open(PathBuf), OpenSelected,
    Copy, Cut, Paste, AskDelete, AskRename, AskNewFolder, Reveal(PathBuf), Terminal(PathBuf), CopyPath(PathBuf), Pin(PathBuf),
    SelectAll, Resort, Refilter, Search, Page(Page), Setting(usize), Tweak(usize, bool), RestartExplorer, Inline(Option<Inline>), Takeover(bool), Bar(bool), Bench, Wallpaper(PathBuf), Startup(usize, bool), AskUninstall(usize), Mouse(winsys::Mouse), Power(usize, u32), Reindex, Toast(String), Fail(String), Palette,
}

pub enum Dialog { Rename(PathBuf, String), NewFolder(String), Delete(Vec<PathBuf>), Restart, Uninstall(winsys::Installed) }

pub enum Thumb { Loading, Ready(TextureHandle, [u32; 2]), None }

#[derive(Default)]
pub struct Palette { pub open: bool, pub query: String, pub sel: usize, pub gen: u64, pub files: Vec<Entry>, pub fresh: bool }
const PALETTE_TAB: u64 = 0;

pub struct App {
    pub cfg: Config,
    saved: Config,
    applied: Option<Config>,
    cfg_path: PathBuf,
    pub page: Page,
    pub tabs: Vec<Tab>,
    pub active: usize,
    next_id: u64,
    pub tx: Tx,
    rx: Receiver<Msg>,
    searcher: Searcher,
    pub thumbs_q: Thumbs,
    watch: Watch,
    pub thumbs: HashMap<PathBuf, Thumb>,
    pub text: Option<(PathBuf, Option<String>)>,
    pub index: Arc<Index>,
    next_index: Option<Arc<Index>>,
    indexed_at: Instant,
    pub drives: Vec<Drive>,
    pub clip: Option<(Vec<PathBuf>, bool)>,
    toasts: Vec<(Instant, bool, String)>,
    dialog: Option<Dialog>,
    pub busy: usize,
    pub palette: Palette,
    pub settings: Vec<Setting>,
    pub settings_query: String,
    pub tweak_on: Vec<bool>,
    pub needs_restart: bool,
    pub acts: Vec<Act>,
    pub focus_search: bool,
    pub panel: Option<Inline>,
    pub data: Option<Data>,
    pub apps_query: String,
    pub takeover: bool,
    pub bench: Option<Vec<crate::bench::Row>>,
    pub benching: bool,
    bench_flag: Option<PathBuf>,
    /// The main Glide, which later launches talk to.
    main: bool,
    /// Drawing its first frames unseen before it hides.
    warming: bool,
    /// Hidden since the last use, so the next folder replaces what's shown.
    idle: bool,
    title: String,
    #[cfg(windows)]
    v_down: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, start: Option<PathBuf>, page: Page, extra: Option<String>, bench_flag: Option<PathBuf>, listen: bool, page_name: String, background: bool) -> App {
        let cfg_path = Config::file();
        let (cfg, warn) = Config::load(&cfg_path);
        let (tx, rx) = channel();
        let tx = Tx { tx, ctx: cc.egui_ctx.clone() };
        let index = Self::build_index(&cfg, &tx);
        refresh_drives(&tx);
        let start = start.or_else(|| Some(cfg.start_folder.clone()).filter(|p| p.is_dir())).unwrap_or_else(|| Config::default().start_folder);
        let mut app = App {
            saved: cfg.clone(), applied: None, cfg, cfg_path, page, tabs: vec![], active: 0, next_id: 1,
            searcher: Searcher::start(tx.clone()), thumbs_q: Thumbs::start(tx.clone()), watch: Watch::start(tx.clone()),
            tx, rx, thumbs: HashMap::new(), text: None, index, next_index: None, indexed_at: Instant::now(), drives: vec![], clip: None,
            toasts: vec![], dialog: None, busy: 0, palette: Palette::default(), settings: catalog::all(), settings_query: String::new(),
            tweak_on: TWEAKS.iter().map(|t| t.is_on()).collect(), needs_restart: false, acts: vec![], focus_search: false,
            panel: None, data: None, apps_query: String::new(), takeover: winsys::takeover_on(), bench: None, benching: false, bench_flag,
            main: listen, warming: background, idle: background, title: String::new(),
            #[cfg(windows)]
            v_down: false,
        };
        #[cfg(windows)]
        {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(RawWindowHandle::Win32(h)) = cc.window_handle().map(|h| h.as_raw()) { crate::shell::set_main(h.hwnd.get()); }
        }
        if background { crate::shell::ghost(crate::shell::main(), true); }
        app.new_tab(start);
        if let Some(v) = page_name.strip_prefix("replace/") { app.acts.push(Act::Takeover(v == "on")); }
        if let Some(p) = crate::panels::from_page(&page_name) { app.run(Act::Inline(Some(p))); }
        if listen {
            crate::instance::listen(app.tx.clone());
            // Running a newer download? Update the copy that folders open with.
            if app.takeover || app.cfg.bar { if let Err(e) = winsys::install_copy() { app.toast(e, true); } }
            if winsys::old_takeover_on() {
                match winsys::old_takeover_undo(app.cfg.tweak_originals.get(winsys::TAKEOVER)) {
                    Ok(()) => { app.cfg.tweak_originals.remove(winsys::TAKEOVER); app.save(); app.acts.push(Act::Takeover(true)); }
                    Err(e) => app.toast(e, true),
                }
            }
            if app.takeover { winsys::repair_win_e(); }
            if app.takeover { crate::shell::replace(true, &app.tx); }
        }
        for m in [warn, extra].into_iter().flatten() { app.toast(m, true); }
        app
    }

    fn build_index(cfg: &Config, tx: &Tx) -> Arc<Index> {
        let t = tx.clone();
        Index::build(cfg.index_roots.clone(), cfg.index_skip.clone(), move || t.send(Msg::IndexReady))
    }
    pub fn indexing(&self) -> bool { self.next_index.is_some() || !self.index.done.load(Relaxed) }
    pub fn tab(&mut self) -> &mut Tab { &mut self.tabs[self.active] }
    pub fn toast(&mut self, m: String, bad: bool) {
        if self.toasts.len() > 3 { self.toasts.remove(0); }
        self.toasts.push((Instant::now(), bad, m));
    }

    fn new_tab(&mut self, p: PathBuf) {
        self.tabs.push(Tab::new(self.next_id, p));
        self.next_id += 1;
        self.active = self.tabs.len() - 1;
        self.load();
    }

    /// (Re)read the active tab's folder.
    fn load(&mut self) {
        let (by, desc, ff) = (self.cfg.sort, self.cfg.sort_desc, self.cfg.folders_first);
        let tx = self.tx.clone();
        let t = self.tab();
        t.gen += 1;
        t.loading = true;
        let (tab, gen, p) = (t.id, t.gen, t.path.clone());
        tx.spawn(move || {
            let res = files::list(&p).map_err(|e| match e.kind() {
                std::io::ErrorKind::PermissionDenied => "You don't have permission to open this folder.".into(),
                std::io::ErrorKind::NotFound => "This folder doesn't exist any more.".into(),
                _ => e.to_string(),
            }).map(|mut v| { files::sort(&mut v, by, desc, ff); v });
            Msg::Listed { tab, gen, res }
        });
    }

    fn navigate(&mut self, p: PathBuf) {
        let t = self.tab();
        t.path = p;
        t.entries.clear();
        t.results.clear();
        t.view.clear();
        t.selected.clear();
        t.query.clear();
        t.cursor = None;
        t.error = None;
        t.address = None;
        t.searching = false;
        self.thumbs_q.clear();
        self.thumbs.retain(|_, v| !matches!(v, Thumb::Loading));
        if self.thumbs.len() > 400 { self.thumbs.clear(); }
        self.page = Page::Files;
        self.load();
    }

    fn search(&mut self) {
        let ix = self.index.clone();
        let hidden = self.cfg.show_hidden;
        let s = self.searcher.clone();
        let t = self.tab();
        if t.global() {
            t.gen += 1;
            t.loading = false;
            t.searching = true;
            s.ask(t.id, t.gen, t.query.clone(), ix);
        } else {
            t.searching = false;
        }
        t.refilter(hidden);
    }

    pub fn search_palette(&mut self) {
        self.palette.gen += 1;
        self.palette.sel = 0;
        if self.palette.query.trim().len() < 2 { self.palette.files.clear(); return; }
        self.searcher.ask(PALETTE_TAB, self.palette.gen, self.palette.query.clone(), self.index.clone());
    }

    /// True if anything arrived.
    fn receive(&mut self) -> bool {
        let mut any = false;
        while let Ok(m) = self.rx.try_recv() {
            any = true;
            let hidden = self.cfg.show_hidden;
            match m {
                Msg::Listed { tab, gen, res } => {
                    let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab && t.gen == gen) else { continue };
                    t.loading = false;
                    match res {
                        Ok(v) => { t.entries = v; t.error = None; }
                        Err(e) => { t.entries.clear(); t.error = Some(e); }
                    }
                    t.refilter(hidden);
                    let want = std::mem::take(&mut t.want);
                    if !want.is_empty() {
                        log::debug!(target: "shell", "marking {want:?}, in list: {}", t.entries.iter().any(|e| want.contains(&e.path)));
                        t.cursor = (0..t.view.len()).find(|i| t.row(*i).is_some_and(|e| want.contains(&e.path)));
                        if let Some(c) = t.cursor { t.anchor = c; t.scroll_to = true; }
                        t.selected = want.into_iter().collect();
                        t.refilter(hidden);
                    }
                }
                Msg::Found { tab: PALETTE_TAB, gen, res } => if gen == self.palette.gen { self.palette.files = res; },
                Msg::Found { tab, gen, res } => {
                    let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab && t.gen == gen) else { continue };
                    t.results = res;
                    t.searching = false;
                    t.refilter(hidden);
                }
                Msg::Changed(p) => if self.tabs[self.active].path == p && !self.tabs[self.active].global() { self.load(); },
                Msg::Drives(d) => self.drives = d,
                Msg::Done { res, select } => {
                    self.busy = self.busy.saturating_sub(1);
                    match res { Ok(m) => self.toast(m, false), Err(e) => self.toast(e, true) }
                    if self.tab().global() { self.search(); } else {
                        self.tab().want = select;
                        self.load();
                    }
                    refresh_drives(&self.tx);
                }
                Msg::Thumb(p, img) => {
                    let v = match img {
                        Some((i, size)) => Thumb::Ready(self.tx.ctx.load_texture("thumb", i, TextureOptions::LINEAR), size),
                        None => Thumb::None,
                    };
                    self.thumbs.insert(p, v);
                }
                Msg::Text(p, s) => if self.text.as_ref().is_some_and(|(q, _)| *q == p) { self.text = Some((p, s)); },
                Msg::OpenRequest { page, folder, select } => {
                    self.palette.open = false;
                    log::debug!(target: "shell", "asked for {folder:?}, select {select:?}");
                    let idle = std::mem::take(&mut self.idle);
                    refresh_drives(&self.tx);
                    if let Some(p) = folder {
                        self.page = Page::Files;
                        match self.tabs.iter().position(|t| t.path == p) { Some(i) => { self.active = i; self.load(); } None if idle => self.navigate(p), None => self.new_tab(p) }
                        self.tab().want = select;
                    } else if page == "new" {
                        // Like a new Explorer window, but as a tab.
                        self.page = Page::Files;
                        if !idle { let p = self.start_folder(); self.new_tab(p); }
                    } else if let Some(v) = page.strip_prefix("replace/") { self.run(Act::Takeover(v == "on")); } else if let Some(p) = crate::panels::from_page(&page) { self.run(Act::Inline(Some(p))); } else if let Some((p, ..)) = PAGES.iter().find(|(_, _, n)| n.to_lowercase().starts_with(&page) && !page.is_empty()) { self.run(Act::Page(*p)); }
                    self.tx.ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                    self.tx.ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                Msg::Summon | Msg::HotkeyTaken | Msg::Apps(_) => {} // only for the bar
                Msg::Panel(d) => self.data = Some(d),
                Msg::Bench(r) => { self.benching = false; self.bench = Some(r); }
                Msg::IndexReady => {
                    if self.next_index.as_ref().is_some_and(|n| n.done.load(Relaxed)) { self.index = self.next_index.take().unwrap(); }
                    if self.tab().global() { self.search(); }
                    if self.palette.open && !self.palette.query.is_empty() {
                        let sel = self.palette.sel;
                        self.search_palette();
                        self.palette.sel = sel;
                    }
                }
            }
        }
        any
    }

    fn job(&mut self, f: impl FnOnce() -> (Result<String, String>, Vec<PathBuf>) + Send + 'static) {
        self.busy += 1;
        self.tx.spawn(move || { let (res, select) = f(); Msg::Done { res, select } });
    }

    pub fn paste_into(&mut self, src: Vec<PathBuf>, cut: bool) {
        let dir = self.tab().path.clone();
        self.job(move || {
            let (mut ok, mut errs) = (vec![], vec![]);
            for s in &src {
                match files::transfer(s, &dir, cut) { Ok(p) => ok.push(p), Err(e) => errs.push(e) }
            }
            let word = if cut { "Moved" } else { "Copied" };
            let res = if errs.is_empty() { Ok(format!("{word} {}", count(ok.len()))) } else { Err(format!("{word} {}. {}", count(ok.len()), errs.join("; "))) };
            (res, ok)
        });
    }

    /// On Windows this is shared with the desktop and other programs.
    pub fn clipboard(&self) -> Option<(Vec<PathBuf>, bool)> {
        #[cfg(windows)]
        return crate::shell::clip_files();
        #[cfg(not(windows))]
        self.clip.clone()
    }
    pub fn can_paste(&self) -> bool {
        #[cfg(windows)]
        return crate::shell::has_files();
        #[cfg(not(windows))]
        self.clip.is_some()
    }

    fn start_folder(&self) -> PathBuf { Some(self.cfg.start_folder.clone()).filter(|p| p.is_dir()).unwrap_or_else(|| Config::default().start_folder) }

    /// Closing puts it out of sight; the next folder then opens at once.
    fn put_away(&mut self) {
        crate::shell::hide();
        self.idle = true;
        self.palette.open = false;
        self.dialog = None;
        self.toasts.clear();
        self.page = Page::Files;
        self.panel = None;
        self.tabs.truncate(1);
        self.active = 0;
        self.tab().back.clear();
        self.tab().fwd.clear();
        let p = self.start_folder();
        self.navigate(p);
        if self.cfg != self.saved { self.save(); }
    }

    fn selection(&self) -> Vec<PathBuf> {
        let t = &self.tabs[self.active];
        t.view.iter().filter_map(|i| t.rows().get(*i)).filter(|e| t.selected.contains(&e.path)).map(|e| e.path.clone()).collect()
    }

    fn open_path(&mut self, p: PathBuf) {
        if p.is_dir() {
            let cur = self.tab().path.clone();
            self.tab().back.push(cur);
            self.tab().fwd.clear();
            self.navigate(p);
        } else if let Err(e) = open::that_detached(&p) {
            self.toast(format!("Couldn't open it: {e}"), true);
        }
    }

    fn run(&mut self, a: Act) {
        match a {
            Act::Go(p) => {
                if self.page == Page::Files && p == self.tab().path && !self.tab().global() { return self.load(); }
                let cur = self.tab().path.clone();
                if cur != p { self.tab().back.push(cur); self.tab().fwd.clear(); }
                self.navigate(p);
            }
            Act::NewTab(p) => { self.page = Page::Files; self.new_tab(p) }
            Act::CloseTab(i) => if self.tabs.len() > 1 && i < self.tabs.len() {
                self.tabs.remove(i);
                if self.active > i || self.active >= self.tabs.len() { self.active -= 1; }
            },
            Act::Back => if let Some(p) = self.tab().back.pop() {
                let cur = self.tab().path.clone();
                self.tab().fwd.push(cur.clone());
                self.tab().want = vec![cur];
                self.navigate(p);
            },
            Act::Forward => if let Some(p) = self.tab().fwd.pop() {
                let cur = self.tab().path.clone();
                self.tab().back.push(cur);
                self.navigate(p);
            },
            Act::Up => if let Some(p) = self.tab().path.parent().map(Path::to_path_buf) {
                let cur = self.tab().path.clone();
                self.tab().back.push(cur.clone());
                self.tab().fwd.clear();
                self.tab().want = vec![cur];
                self.navigate(p);
            },
            Act::Refresh => { self.thumbs.clear(); if self.tab().global() { self.search() } else { self.load() } }
            Act::Open(p) => self.open_path(p),
            Act::OpenSelected => {
                let s = self.selection();
                if s.len() > 15 { return self.toast("Select 15 items or fewer to open them together".into(), true); }
                if s.len() == 1 { return self.open_path(s[0].clone()); }
                for p in s { if p.is_dir() { self.new_tab(p) } else { self.open_path(p) } }
            }
            Act::Copy | Act::Cut => {
                let (s, cut) = (self.selection(), matches!(a, Act::Cut));
                if s.is_empty() { return; }
                #[cfg(windows)]
                if !crate::shell::set_clip_files(&s, cut) { return self.toast("Another program is using the clipboard. Try again.".into(), true); }
                #[cfg(not(windows))]
                self.tx.ctx.copy_text(paths_text(&s));
                self.toast(format!("{} {}", if cut { "Ready to move" } else { "Copied" }, count(s.len())), false);
                self.clip = Some((s, cut));
            }
            Act::Paste => if let Some((s, cut)) = self.clipboard() {
                if self.tab().global() { return self.toast("Clear the search first, then paste into a folder".into(), true); }
                if cut {
                    self.clip = None;
                    #[cfg(windows)]
                    crate::shell::clear_clip();
                }
                self.paste_into(s, cut);
            },
            Act::AskDelete => {
                let s = self.selection();
                if s.is_empty() { return; }
                if self.cfg.confirm_delete { self.dialog = Some(Dialog::Delete(s)) } else { self.delete(s) }
            }
            Act::AskRename => if let [p] = &self.selection()[..] {
                let n = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.dialog = Some(Dialog::Rename(p.clone(), n));
            },
            Act::AskNewFolder => if !self.tab().global() { self.dialog = Some(Dialog::NewFolder("New folder".into())) },
            Act::Reveal(p) => if let Err(e) = reveal(&p) { self.toast(e, true) },
            Act::Terminal(p) => if let Err(e) = terminal(&p) { self.toast(e, true) },
            Act::CopyPath(p) => { self.tx.ctx.copy_text(p.display().to_string()); self.toast("Path copied".into(), false) }
            Act::Pin(p) => match self.cfg.pinned.iter().position(|q| *q == p) { Some(i) => { self.cfg.pinned.remove(i); } None => self.cfg.pinned.push(p) },
            Act::SelectAll => { let t = self.tab(); t.selected = t.view.iter().map(|i| t.rows()[*i].path.clone()).collect(); }
            Act::Resort => {
                let (by, desc, ff, h) = (self.cfg.sort, self.cfg.sort_desc, self.cfg.folders_first, self.cfg.show_hidden);
                for t in &mut self.tabs {
                    files::sort(&mut t.entries, by, desc, ff);
                    if t.global() { files::sort(&mut t.results, by, desc, ff); }
                    t.refilter(h);
                }
            }
            Act::Refilter => { let h = self.cfg.show_hidden; for t in &mut self.tabs { t.refilter(h); } }
            Act::Search => self.search(),
            Act::Page(p) => {
                self.page = p;
                self.panel = None;
                if p == Page::Speed || p == Page::Settings { self.tweak_on = TWEAKS.iter().map(|t| t.is_on()).collect(); }
            }
            Act::Setting(i) if crate::panels::for_target(self.settings[i].target).is_some() => self.run(Act::Inline(crate::panels::for_target(self.settings[i].target))),
            Act::Inline(p) => {
                self.page = Page::Settings;
                self.panel = p;
                self.data = None;
                if let Some(p) = p { self.tweak_on = TWEAKS.iter().map(|t| t.is_on()).collect(); self.tx.spawn(move || Msg::Panel(Data::load(p))); }
            }
            Act::Takeover(on) => {
                self.cfg.asked_takeover = true;
                let r = if on { winsys::install_copy().and_then(|_| crate::shell::set_autostart(true)) }
                    else { crate::shell::set_autostart(false) };
                match r {
                    Ok(()) => { self.save(); self.toast(if on { "Glide is now your file explorer" } else { "Folders open in Windows Explorer again" }.into(), false); }
                    Err(e) => self.toast(e, true),
                }
                self.takeover = winsys::takeover_on();
                if self.main { crate::shell::replace(self.takeover, &self.tx); }
            }
            Act::Bar(on) => {
                self.cfg.asked_bar = true;
                self.cfg.bar = on;
                // The bar reads this file, and leaves by itself when it's switched off.
                self.save();
                let r = crate::desk::set_autostart(on).and_then(|_| if on { crate::desk::launch_bar() } else { Ok(()) });
                match r {
                    Ok(()) => self.toast(if on { "The Glide bar is on" } else { "The Glide bar is off" }.into(), false),
                    Err(e) => { self.cfg.bar = false; self.save(); self.toast(e, true); }
                }
            }
            Act::Bench => if !self.benching {
                self.benching = true;
                self.bench = None;
                let (p, ix) = (self.cfg.start_folder.clone(), self.index.clone());
                self.tx.spawn(move || Msg::Bench(crate::bench::run(p, ix)));
            },
            Act::Wallpaper(p) => match winsys::set_wallpaper(&p) { Ok(()) => self.toast("Desktop background changed".into(), false), Err(e) => self.toast(e, true) },
            Act::Startup(i, on) => if let Some(Data::Startup(v)) = &mut self.data {
                match winsys::set_startup(&v[i], on) { Ok(()) => v[i].on = on, Err(e) => self.toast(e, true) }
            },
            Act::AskUninstall(i) => if let Some(Data::Apps(v)) = &self.data { self.dialog = Some(Dialog::Uninstall(v[i].clone())); },
            Act::Mouse(m) => if let Some(Data::Mouse(old)) = &mut self.data {
                match winsys::set_mouse(old, &m) { Ok(()) => *old = m, Err(e) => self.toast(e, true) }
            },
            Act::Power(i, n) => if let Some(Data::Power(Some(p))) = &mut self.data {
                match winsys::set_power(i, n) { Ok(()) => p[i] = n, Err(e) => self.toast(e, true) }
            },
            Act::Setting(i) => if let Err(e) = catalog::open(&self.settings[i]) { self.toast(e, true) },
            Act::Tweak(i, on) => self.tweak(i, on),
            Act::RestartExplorer => self.dialog = Some(Dialog::Restart),
            Act::Reindex => {
                if let Some(n) = self.next_index.take() { n.cancel(); }
                self.next_index = Some(Self::build_index(&self.cfg, &self.tx));
                self.indexed_at = Instant::now();
            }
            Act::Toast(m) => self.toast(m, false),
            Act::Fail(m) => self.toast(m, true),
            Act::Palette => self.palette = Palette { open: true, fresh: true, gen: self.palette.gen + 1, ..Default::default() },
        }
    }

    fn tweak(&mut self, i: usize, on: bool) {
        let t = &TWEAKS[i];
        let was = t.is_on();
        let r = if on {
            t.enable().map(|before| if !was { self.cfg.tweak_originals.insert(t.id.into(), before); })
        } else {
            t.disable(self.cfg.tweak_originals.get(t.id)).map(|_| { self.cfg.tweak_originals.remove(t.id); })
        };
        match r {
            Ok(()) => { self.needs_restart |= was != on; sys::broadcast(); self.save(); }
            Err(e) => self.toast(format!("{}: {e}", t.title), true),
        }
        self.tweak_on[i] = t.is_on();
    }

    fn delete(&mut self, s: Vec<PathBuf>) {
        self.job(move || {
            let n = s.len();
            (files::recycle(&s).map(|_| format!("Moved {} to the Recycle Bin", count(n))).map_err(|e| format!("Couldn't delete: {e}")), vec![])
        });
    }

    fn save(&mut self) {
        if self.bench_flag.is_some() { return; }
        if let Err(e) = self.cfg.save(&self.cfg_path) { self.toast(format!("Couldn't save your settings: {e}"), true); }
        self.saved = self.cfg.clone();
    }

    fn keys(&mut self, ctx: &Context) {
        use egui::{Key as K, Modifiers as M};
        let hit = |m: M, k: K| ctx.input_mut(|i| i.consume_key(m, k));
        if hit(M::COMMAND, K::K) || hit(M::COMMAND, K::P) {
            if self.palette.open { self.palette.open = false } else { self.acts.push(Act::Palette) }
        }
        if self.palette.open || self.dialog.is_some() { return; }
        for (i, k) in [K::Num1, K::Num2, K::Num3, K::Num4].into_iter().enumerate() {
            if hit(M::COMMAND, k) { self.acts.push(Act::Page(PAGES[i].0)); }
        }
        if hit(M::COMMAND, K::F) { self.focus_search = true; }
        if self.page != Page::Files { return; }
        let here = self.tab().path.clone();
        if hit(M::COMMAND, K::T) { self.acts.push(Act::NewTab(here.clone())); }
        if hit(M::COMMAND, K::W) { self.acts.push(Act::CloseTab(self.active)); }
        if hit(M::CTRL, K::Tab) { self.active = (self.active + 1) % self.tabs.len(); }
        if hit(M::COMMAND, K::L) { self.tab().address = Some(here.display().to_string()); }
        if hit(M::COMMAND, K::H) { self.cfg.show_hidden ^= true; self.acts.push(Act::Refilter); }
        if hit(M::NONE, K::F5) { self.acts.push(Act::Refresh); }
        if hit(M::ALT, K::ArrowLeft) { self.acts.push(Act::Back); }
        if hit(M::ALT, K::ArrowRight) { self.acts.push(Act::Forward); }
        if hit(M::ALT, K::ArrowUp) { self.acts.push(Act::Up); }
        if ctx.input(|i| i.pointer.button_pressed(PointerButton::Extra1)) { self.acts.push(Act::Back); }
        if ctx.input(|i| i.pointer.button_pressed(PointerButton::Extra2)) { self.acts.push(Act::Forward); }
        if ctx.egui_wants_keyboard_input() { return; }
        // Everything below would clash with typing in a text box.
        if hit(M::COMMAND | M::SHIFT, K::N) { self.acts.push(Act::AskNewFolder); }
        if hit(M::COMMAND, K::A) { self.acts.push(Act::SelectAll); }
        if hit(M::NONE, K::Delete) { self.acts.push(Act::AskDelete); }
        if hit(M::NONE, K::F2) { self.acts.push(Act::AskRename); }
        if hit(M::NONE, K::Enter) { self.acts.push(Act::OpenSelected); }
        if hit(M::NONE, K::Backspace) { self.acts.push(Act::Back); }
        if hit(M::NONE, K::Escape) {
            let t = self.tab();
            if t.query.is_empty() { t.selected.clear(); } else { t.query.clear(); self.acts.push(Act::Search); }
        }
        #[cfg(windows)]
        {
            // Ask the key event itself: Ctrl may be up again by now.
            let up = ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Key { key: K::V, pressed: false, modifiers, .. } if modifiers.ctrl)));
            let held = crate::shell::paste_held();
            if crate::shell::has_files() && !self.v_down && (held || up) { self.acts.push(Act::Paste); }
            self.v_down = held;
        }
        let mine = self.clip.as_ref().map(|(s, _)| paths_text(s));
        let events = ctx.input(|i| i.events.clone());
        for e in events {
            match e {
                Event::Copy => self.acts.push(Act::Copy),
                Event::Cut => self.acts.push(Act::Cut),
                // Paste files only while our own copy is still what's on the clipboard.
                Event::Paste(_) if cfg!(windows) => {}
                Event::Paste(s) => if mine.as_ref().is_some_and(|m| m.replace('\r', "") == s.replace('\r', "")) { self.acts.push(Act::Paste) }
                    else { self.toast("Nothing copied in Glide to paste".into(), false) },
                Event::Text(s) if !s.trim().is_empty() => { self.tab().query.push_str(&s); self.focus_search = true; self.acts.push(Act::Search); }
                _ => {}
            }
        }
        let cols = if self.cfg.view == View::Grid { ctx.data(|d| d.get_temp::<usize>(Id::unique("grid-cols"))).unwrap_or(1) as i64 } else { 1 };
        let mut step = 0i64;
        let shift = ctx.input(|i| i.modifiers.shift);
        let mut arrow = |k: K, by: i64| if hit(M::NONE, k) || hit(M::SHIFT, k) { step += by; };
        arrow(K::ArrowDown, cols);
        arrow(K::ArrowUp, -cols);
        arrow(K::PageDown, 15);
        arrow(K::PageUp, -15);
        arrow(K::Home, -(1 << 40));
        arrow(K::End, 1 << 40);
        if cols > 1 { arrow(K::ArrowRight, 1); arrow(K::ArrowLeft, -1); }
        let t = self.tab();
        if step != 0 && !t.view.is_empty() {
            let last = t.view.len() as i64 - 1;
            let c = t.cursor.map_or(if step.abs() > 1 << 30 && step > 0 { last } else { 0 }, |c| (c as i64 + step).clamp(0, last)) as usize;
            t.cursor = Some(c);
            t.scroll_to = true;
            if !shift { t.anchor = c; }
            let (a, b) = (t.anchor.min(c), t.anchor.max(c));
            t.selected = (a..=b).filter_map(|i| t.row(i)).map(|e| e.path.clone()).collect();
        }
    }

    fn sidebar(&mut self, ui: &mut Ui, pal: &Pal) {
        ui.add_space(4.0);
        // As the file explorer it should feel like part of Windows, not an app.
        if !self.takeover { ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
            ui.painter().rect_filled(r, 8, pal.accent);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, icon::LIGHTNING, FontId::proportional(16.0), on(pal.accent));
            ui.label(RichText::new("Glide").size(pal.fs * 1.3).strong());
        }); }
        ui.add_space(6.0);
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Find anything"));
        ui.painter().rect_filled(rect, pal.r.min(12), if r.hovered() { mix(pal.card, pal.accent, 0.12) } else { pal.card });
        text_in(ui.painter(), rect.shrink2(vec2(12.0, 0.0)), "\u{f0004}  Find anything", pal.fs * 0.95, pal.muted, Align::Min);
        text_in(ui.painter(), rect.shrink2(vec2(12.0, 0.0)), "Ctrl K", pal.fs * 0.78, pal.muted, Align::Max);
        if r.clicked() { self.acts.push(Act::Palette); }
        ui.add_space(6.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        for (p, g, n) in PAGES { if nav(ui, pal, g, n, self.page == p).clicked() { self.acts.push(Act::Page(p)); } }
        let here = (self.page == Page::Files).then(|| self.tab().path.clone());
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let place = |ui: &mut Ui, acts: &mut Vec<Act>, g: &str, n: &str, p: &Path, pinned: bool| {
                let r = nav(ui, pal, g, n, here.as_deref() == Some(p)).on_hover_text(p.display().to_string());
                if r.clicked() { acts.push(Act::Go(p.into())); }
                if r.middle_clicked() { acts.push(Act::NewTab(p.into())); }
                r.context_menu(|ui| {
                    if ui.button("Open in new tab").clicked() { acts.push(Act::NewTab(p.into())); ui.close(); }
                    if pinned && ui.button("Unpin").clicked() { acts.push(Act::Pin(p.into())); ui.close(); }
                });
            };
            if !self.cfg.pinned.is_empty() {
                section(ui, pal, "Pinned");
                for p in self.cfg.pinned.clone() {
                    let n = p.file_name().map_or(p.display().to_string(), |n| n.to_string_lossy().into_owned());
                    place(ui, &mut self.acts, icon::STAR, &n, &p, true);
                }
            }
            if self.cfg.show_places {
                section(ui, pal, "Places");
                for (g, n, p) in [(icon::HOUSE, "Home", dirs::home_dir()), (icon::DESKTOP, "Desktop", dirs::desktop_dir()), (icon::DOWNLOAD_SIMPLE, "Downloads", dirs::download_dir()),
                    (icon::FILE_TEXT, "Documents", dirs::document_dir()), (icon::IMAGE, "Pictures", dirs::picture_dir()), (icon::MUSIC_NOTES, "Music", dirs::audio_dir()), (icon::FILM_STRIP, "Videos", dirs::video_dir())] {
                    if let Some(p) = p { place(ui, &mut self.acts, g, n, &p, false); }
                }
            }
            if self.cfg.show_drives && !self.drives.is_empty() {
                section(ui, pal, "Drives");
                for d in &self.drives {
                    place(ui, &mut self.acts, icon::HARD_DRIVE, &d.label, &d.path, false);
                    if d.total > 0 {
                        let used = 1.0 - d.free as f32 / d.total as f32;
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
                        let bar = Rect::from_min_size(r.min + vec2(38.0, 1.0), vec2((r.width() - 48.0).max(1.0), 4.0));
                        ui.painter().rect_filled(bar, 2, pal.card);
                        let fill = if used > 0.9 { Color32::from_rgb(0xe5, 0x5b, 0x5b) } else { pal.accent };
                        ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * used, 4.0)), 2, fill);
                        text_in(ui.painter(), Rect::from_min_max(pos2(bar.left(), bar.bottom()), r.max), &format!("{} free", files::human(d.free)), pal.fs * 0.76, pal.muted, Align::Min);
                    }
                }
            }
        });
    }

    fn dialogs(&mut self, ctx: &Context, pal: &Pal) {
        let Some(mut d) = self.dialog.take() else { return };
        let (mut ok, mut cancel) = (false, false);
        let m = Modal::new(Id::unique("dialog")).frame(Frame::popup(&ctx.global_style()).inner_margin(20)).show(ctx, |ui| {
            ui.set_width(380.0);
            let (title, yes) = match &d {
                Dialog::Rename(..) => ("Rename", "Rename"),
                Dialog::NewFolder(_) => ("New folder", "Create"),
                Dialog::Delete(_) => ("Move to the Recycle Bin?", "Delete"),
                Dialog::Uninstall(_) => ("Uninstall this app?", "Uninstall"),
                Dialog::Restart => ("Restart Windows Explorer?", "Restart"),
            };
            ui.label(RichText::new(title).size(pal.fs * 1.25).strong());
            ui.add_space(6.0);
            let is_text = match &mut d {
                Dialog::Rename(p, s) => { name_box(ui, s, !p.is_dir()); true }
                Dialog::NewFolder(s) => { name_box(ui, s, false); true }
                Dialog::Delete(v) => {
                    for p in v.iter().take(4) { ui.add(Label::new(p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).truncate()); }
                    if v.len() > 4 { ui.weak(format!("and {} more", v.len() - 4)); }
                    false
                }
                Dialog::Uninstall(a) => { ui.label(&a.name); ui.label(RichText::new("Its own uninstaller opens next.").color(pal.muted)); false }
                Dialog::Restart => { ui.label("The taskbar disappears for a few seconds and open Windows Explorer windows close. Your other apps stay open."); false }
            };
            let bad = match &d { Dialog::Rename(_, s) | Dialog::NewFolder(s) => files::check_name(s).err(), _ => None };
            if let (true, Some(e)) = (is_text, &bad) { ui.label(RichText::new(e).size(pal.fs * 0.85).color(pal.muted)); }
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ok = accent_button(ui, pal, yes).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
                cancel = ui.button("Cancel").clicked();
            });
            ok &= bad.is_none();
        });
        cancel |= m.should_close();
        if ok {
            match d {
                Dialog::Rename(p, s) => match files::rename(&p, &s) {
                    Ok(n) => {
                        for q in &mut self.cfg.pinned { if *q == p { *q = n.clone(); } }
                        if self.tab().global() {
                            if let (Some(e), Ok(new)) = (self.tab().results.iter_mut().find(|e| e.path == p), Entry::from_path(n)) { *e = new; }
                        } else { self.tab().want = vec![n]; self.load(); }
                    }
                    Err(e) => { self.toast(e, true); self.dialog = Some(Dialog::Rename(p, s)); }
                },
                Dialog::NewFolder(s) => {
                    let p = self.tab().path.join(&s);
                    match std::fs::create_dir(&p) {
                        Ok(()) => { self.tab().want = vec![p]; self.load(); }
                        Err(e) => {
                            self.toast(if e.kind() == std::io::ErrorKind::AlreadyExists { format!("\"{s}\" already exists") } else { e.to_string() }, true);
                            self.dialog = Some(Dialog::NewFolder(s));
                        }
                    }
                }
                Dialog::Delete(v) => self.delete(v),
                Dialog::Uninstall(a) => if let Err(e) = winsys::uninstall(&a) { self.toast(e, true) },
                Dialog::Restart => {
                    self.needs_restart = false;
                    self.job(|| (sys::restart_explorer().map(|_| "Windows Explorer restarted".into()), vec![]));
                }
            }
        } else if !cancel {
            self.dialog = Some(d);
        } else {
            ctx.memory_mut(|m| m.data.remove::<bool>(Id::unique("name-box")));
        }
        if self.dialog.is_none() { ctx.memory_mut(|m| m.data.remove::<bool>(Id::unique("name-box"))); }
    }

    fn show_toasts(&mut self, ctx: &Context, pal: &Pal) {
        self.toasts.retain(|(t, bad, _)| t.elapsed().as_secs() < if *bad { 8 } else { 3 });
        if self.toasts.is_empty() { return; }
        ctx.request_repaint_after(Duration::from_millis(300));
        Area::new(Id::unique("toasts")).anchor(Align2::CENTER_BOTTOM, [0.0, -44.0]).order(Order::Tooltip).interactable(false).show(ctx, |ui| {
            for (_, bad, m) in &self.toasts {
                let edge = if *bad { Color32::from_rgb(0xe5, 0x5b, 0x5b) } else { pal.accent };
                Frame::new().fill(pal.card).stroke(Stroke::new(1.0, edge)).corner_radius(pal.r).inner_margin(Margin::symmetric(16, 10)).show(ui, |ui| {
                    ui.set_max_width(520.0);
                    ui.label(m);
                });
            }
        });
    }
}

/// Text box that takes focus once and selects the name without its extension.
fn name_box(ui: &mut Ui, s: &mut String, keep_ext: bool) {
    let key = Id::unique("name-box");
    let mut out = TextEdit::singleline(s).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8)).show(ui);
    if !ui.data(|d| d.get_temp::<bool>(key).unwrap_or(false)) {
        ui.data_mut(|d| d.insert_temp(key, true));
        out.response.response.request_focus();
        let end = s.rfind('.').filter(|i| *i > 0 && keep_ext).map_or(s.chars().count(), |i| s[..i].chars().count());
        out.state.cursor.set_char_range(Some(text::CCursorRange::two(text::CCursor::new(0), text::CCursor::new(end))));
        out.state.store(ui.ctx(), out.response.response.id);
    }
}

pub fn count(n: usize) -> String { if n == 1 { "1 item".into() } else { format!("{n} items") } }
fn paths_text(s: &[PathBuf]) -> String { s.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n") }

#[cfg(windows)]
fn reveal(p: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    crate::shell::let_explorer_open(4000);
    // Explorer needs the quotes around the path only, which `arg` can't express.
    std::process::Command::new(sys::system32().with_file_name("explorer.exe")).raw_arg(format!("/select,\"{}\"", p.display())).spawn().map(|_| ()).map_err(|e| e.to_string())
}
#[cfg(not(windows))]
fn reveal(p: &Path) -> Result<(), String> { open::that_detached(p.parent().unwrap_or(p)).map_err(|e| e.to_string()) }

fn terminal(dir: &Path) -> Result<(), String> {
    use std::process::Command;
    if !cfg!(windows) { return Command::new("x-terminal-emulator").current_dir(dir).spawn().map(|_| ()).map_err(|e| e.to_string()); }
    // Windows Terminal if installed, otherwise PowerShell.
    if Command::new("wt.exe").arg("-d").arg(".").current_dir(dir).spawn().is_ok() { return Ok(()); }
    let mut c = Command::new(sys::system32().join(r"WindowsPowerShell\v1.0\powershell.exe"));
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; c.creation_flags(0x10); } // new console window
    c.current_dir(dir).spawn().map(|_| ()).map_err(|e| e.to_string())
}

impl eframe::App for App {
    /// Also runs while hidden, unlike `ui`.
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        // This may run without drawing afterwards, so ask for a drawing.
        if self.receive() { ctx.request_repaint(); }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.warming {
            if ctx.cumulative_frame_nr() < 3 { ctx.request_repaint(); } else {
                self.warming = false;
                // Someone may have opened a folder in the meantime.
                if self.idle { crate::shell::hide(); }
                crate::shell::ghost(crate::shell::main(), false);
            }
        }
        if self.main && self.takeover && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.put_away();
        }
        // Named after the folder, like any explorer window.
        let here = &self.tabs[self.active].path;
        let title = if self.takeover && self.page == Page::Files { here.file_name().unwrap_or(here.as_os_str()).to_string_lossy().into_owned() } else { "Glide".into() };
        if title != self.title { ctx.send_viewport_cmd(ViewportCommand::Title(title.clone())); self.title = title; }
        if ctx.cumulative_frame_nr() > 1 { crate::DREW.store(true, Relaxed); }
        if let Some(f) = &self.bench_flag {
            // Ready means drawn, with the folder's contents in place.
            if ctx.cumulative_frame_nr() > 2 && !self.tabs[self.active].loading {
                let _ = std::fs::write(f, "");
                std::process::exit(0);
            }
            ctx.request_repaint();
        }
        let restyle = self.applied.as_ref().is_none_or(|a| *a != self.cfg);
        if restyle {
            if self.applied.as_ref().is_none_or(|a| a.font != self.cfg.font) { apply_font(&ctx, &self.cfg.font); }
            apply_theme(&ctx, &self.cfg);
            self.applied = Some(self.cfg.clone());
        }
        let pal = Pal::of(&self.cfg);
        self.keys(&ctx);
        let here = self.tab().path.clone();
        self.watch.set(&here);
        if self.cfg.show_sidebar {
            Panel::left("side").resizable(false).exact_size(self.cfg.sidebar_width).show_separator_line(false)
                .frame(Frame::new().fill(pal.panel).inner_margin(10)).show(ui, |ui| self.sidebar(ui, &pal));
        }
        match self.page {
            Page::Files => self.files_page(ui, &pal),
            p => { CentralPanel::default().frame(Frame::new().fill(pal.bg).inner_margin(Margin::symmetric(28, 20))).show(ui, |ui| match p {
                Page::Settings => self.settings_page(ui, &pal),
                Page::Speed => self.speed_page(ui, &pal),
                _ => self.customize_page(ui, &pal),
            }); }
        }
        self.dialogs(&ctx, &pal);
        if self.palette.open { self.palette_ui(&ctx, &pal); }
        self.show_toasts(&ctx, &pal);
        for a in std::mem::take(&mut self.acts) { self.run(a); }
        if self.page == Page::Files && !self.palette.open && self.dialog.is_none() {
            let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
            if !dropped.is_empty() && !self.tab().global() { self.paste_into(dropped, false); }
        }
        let every = self.cfg.index_minutes as u64 * 60;
        if every > 0 && self.indexed_at.elapsed().as_secs() > every && !self.indexing() { self.run(Act::Reindex); }
        if self.indexing() { ctx.request_repaint_after(Duration::from_millis(400)); }
        // Save once the mouse is released, not on every step of a slider.
        if self.cfg != self.saved && !ctx.input(|i| i.pointer.any_down()) { self.save(); }
        if self.applied.as_ref() != Some(&self.cfg) { ctx.request_repaint(); }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { if self.cfg != self.saved { self.save(); } }
}
