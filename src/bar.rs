//! The floating bar: a small pill that opens into search and quick controls.
//! It runs as its own process, so it stays up when the Glide window closes.
use crate::{catalog::{self, Setting}, config::{Config, Hotkey}, desk::{self, Battery, Media}, files::{Entry, Kind}, icon, index::{Index, Query}, tweaks::{self, TWEAKS}, widgets::*, workers::*};
use eframe::egui::{self, *};
use std::{path::PathBuf, sync::{mpsc::{channel, Receiver}, Arc}, time::{Duration, Instant, SystemTime}};

/// The window never changes size; only the shape drawn in it does.
pub const WINDOW: [f32; 2] = [660.0, 540.0];
const GAP: f32 = 8.0;

/// A spring that settles without wobbling much. Position and speed.
#[derive(Clone, Copy)]
struct Spring { x: f32, v: f32 }
impl Spring {
    fn step(&mut self, to: f32, dt: f32) -> bool {
        // Small steps keep it stable after a slow frame.
        let n = (dt / 0.004).ceil().max(1.0);
        for _ in 0..n as usize {
            let h = dt / n;
            self.v += ((to - self.x) * 420.0 - self.v * 36.0) * h;
            self.x += self.v * h;
        }
        if (to - self.x).abs() < 0.3 && self.v.abs() < 4.0 { *self = Spring { x: to, v: 0.0 }; return false; }
        true
    }
}

enum Do { Open(PathBuf), Setting(usize), Glide(Vec<String>), Dark, Lock, Media(Media), Volume(f32, bool) }

pub struct Bar {
    cfg: Config,
    cfg_path: PathBuf,
    cfg_time: Option<SystemTime>,
    exe_time: Option<SystemTime>,
    checked: Instant,
    font: String,
    tx: Tx,
    rx: Receiver<Msg>,
    searcher: Searcher,
    index: Arc<Index>,
    indexed: Instant,
    apps: Arc<Vec<(String, PathBuf)>>,
    settings: Vec<Setting>,
    open: bool,
    had_focus: bool,
    query: String,
    sel: usize,
    gen: u64,
    files: Vec<Entry>,
    w: Spring,
    h: Spring,
    tall: f32,
    volume: Option<(f32, bool)>,
    battery: Battery,
    note: Option<(Instant, String)>,
    placed: bool,
    #[cfg(windows)]
    hwnd: isize,
}

impl Bar {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Bar {
        let cfg_path = Config::file();
        let cfg = Config::load(&cfg_path).0;
        let (t, rx) = channel();
        let tx = Tx { tx: t, ctx: cc.egui_ctx.clone() };
        desk::hotkey(tx.clone(), cfg.bar_hotkey);
        #[cfg(windows)]
        let hwnd = {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            match cc.window_handle().map(|h| h.as_raw()) { Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(), _ => 0 }
        };
        #[cfg(windows)]
        desk::off_taskbar(hwnd);
        #[cfg(windows)]
        desk::hide_for_fullscreen(hwnd);
        let (done, apps_tx) = (tx.clone(), tx.clone());
        apps_tx.spawn(|| Msg::Apps(desk::start_menu()));
        Bar {
            index: Index::build(cfg.index_roots.clone(), cfg.index_skip.clone(), move || done.send(Msg::IndexReady)),
            indexed: Instant::now(), cfg_time: mtime(&cfg_path), exe_time: own_time(), checked: Instant::now(), cfg, cfg_path, font: String::new(),
            searcher: Searcher::start(tx.clone()), tx, rx, apps: Arc::default(), settings: catalog::all(), open: std::env::args().any(|a| a == "--opened"), had_focus: false,
            query: String::new(), sel: 0, gen: 0, files: vec![], w: Spring { x: 40.0, v: 0.0 }, h: Spring { x: 10.0, v: 0.0 }, tall: 300.0,
            volume: desk::volume(), battery: desk::battery(), note: None, placed: false,
            #[cfg(windows)]
            hwnd,
        }
    }

    fn set_open(&mut self, on: bool) {
        if on && !self.open { self.volume = desk::volume(); self.battery = desk::battery(); }
        self.open = on;
        self.had_focus = false;
        self.query.clear();
        self.files.clear();
        self.sel = 0;
        self.gen += 1;
        #[cfg(windows)]
        if on { desk::focus(self.hwnd); }
        if on { self.tx.ctx.send_viewport_cmd(ViewportCommand::Focus); }
    }

    /// Follow changes made in the Glide window. Returns true if the bar should end.
    fn housekeeping(&mut self) -> bool {
        if self.checked.elapsed() < Duration::from_millis(900) { return false; }
        self.checked = Instant::now();
        #[cfg(windows)]
        desk::off_taskbar(self.hwnd);
        let t = mtime(&self.cfg_path);
        if t != self.cfg_time {
            self.cfg_time = t;
            let key = self.cfg.bar_hotkey;
            self.cfg = Config::load(&self.cfg_path).0;
            self.placed = false;
            if !self.cfg.bar && !preview() { return true; }
            if key != self.cfg.bar_hotkey { return restart(); }
        }
        // A newer Glide was put in place.
        if own_time() != self.exe_time { return restart(); }
        let every = self.cfg.index_minutes as u64 * 60;
        if every > 0 && self.indexed.elapsed().as_secs() > every {
            self.indexed = Instant::now();
            let done = self.tx.clone();
            self.index = Index::build(self.cfg.index_roots.clone(), self.cfg.index_skip.clone(), move || done.send(Msg::IndexReady));
            self.tx.spawn(|| Msg::Apps(desk::start_menu()));
        }
        false
    }

    fn search(&mut self) {
        self.gen += 1;
        self.sel = 0;
        if self.query.trim().len() < 2 { self.files.clear(); return; }
        self.searcher.ask(1, self.gen, self.query.clone(), self.index.clone());
    }

    fn act(&mut self, d: Do) {
        let r = match d {
            Do::Open(p) if p.is_dir() => glide(&[p.display().to_string()]),
            Do::Open(p) => open::that_detached(p).map_err(|e| e.to_string()),
            Do::Setting(i) => match crate::panels::for_target(self.settings[i].target) {
                Some(p) => glide(&["--page".into(), format!("settings/{p:?}")]),
                None => catalog::open(&self.settings[i]),
            },
            Do::Glide(a) => glide(&a),
            Do::Lock => { desk::lock(); Ok(()) }
            Do::Media(m) => { desk::media(m); return; }
            Do::Volume(v, m) => { self.volume = Some((v, m)); desk::set_volume(v, m); return; }
            Do::Dark => {
                // The same values as the switch on the Speed up page.
                let t = TWEAKS.iter().find(|t| t.id == "dark").unwrap();
                let r = if t.is_on() { t.disable(None) } else { t.enable().map(|_| ()) };
                tweaks::sys::broadcast();
                if let Err(e) = r { self.note = Some((Instant::now(), e)); }
                return;
            }
        };
        match r { Ok(()) => self.set_open(false), Err(e) => self.note = Some((Instant::now(), e)) }
    }
}

fn preview() -> bool { std::env::args().any(|a| a == "--opened" || a == "--preview") }
fn mtime(p: &std::path::Path) -> Option<SystemTime> { std::fs::metadata(p).ok()?.modified().ok() }
fn own_time() -> Option<SystemTime> { mtime(&std::env::current_exe().ok()?) }
fn restart() -> bool {
    std::env::current_exe().is_ok_and(|e| std::process::Command::new(e).args(["--bar", "--again"]).spawn().is_ok())
}
fn glide(args: &[String]) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    std::process::Command::new(exe).args(args).spawn().map(|_| ()).map_err(|e| e.to_string())
}

impl eframe::App for Bar {
    fn clear_color(&self, _: &Visuals) -> [f32; 4] { [0.0; 4] }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ctx.cumulative_frame_nr() > 1 { crate::DREW.store(true, std::sync::atomic::Ordering::Relaxed); }
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Summon => { let on = !self.open; self.set_open(on); }
                Msg::HotkeyTaken => self.note = Some((Instant::now(), "Another app already uses the bar's shortcut. Pick another in Customize.".into())),
                Msg::Apps(a) => self.apps = Arc::new(a),
                Msg::Found { gen, res, .. } if gen == self.gen => self.files = res,
                Msg::IndexReady if self.open && !self.query.is_empty() => self.search(),
                _ => {}
            }
        }
        if self.housekeeping() { ctx.send_viewport_cmd(ViewportCommand::Close); return; }
        if self.font != self.cfg.font { apply_font(&ctx, &self.cfg.font); self.font = self.cfg.font.clone(); }
        if !self.placed {
            apply_theme(&ctx, &self.cfg);
            if let Some(m) = ctx.input(|i| i.viewport().monitor_size) {
                let y = if self.cfg.bar_bottom { m.y - WINDOW[1] - 56.0 } else { 0.0 };
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2((m.x - WINDOW[0]) / 2.0, y)));
                self.placed = true;
            }
        }
        let pal = Pal::of(&self.cfg);

        // Close when the user clicks elsewhere, but only once we had the focus.
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(false);
        if self.open && focused { self.had_focus = true; }
        if self.open && self.had_focus && !focused && !preview() { self.set_open(false); }
        if self.open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) { if self.query.is_empty() { self.set_open(false) } else { self.query.clear(); self.files.clear(); } }

        self.note = self.note.take().filter(|n| n.0.elapsed().as_secs() < 5);
        let clock = chrono::Local::now().format("%a %d %b   %H:%M").to_string();
        let small = pal.fs * 0.95;
        let idle_text = self.note.as_ref().map_or(clock, |n| n.1.clone());
        let text_w = ui.painter().layout_no_wrap(idle_text.clone(), FontId::proportional(small), pal.text).size().x;
        let bat = self.battery.percent.map(|p| format!("{p}%{}", if self.battery.charging { "+" } else { "" }));
        let idle = vec2((text_w + 62.0 + if bat.is_some() { 48.0 } else { 0.0 }).min(WINDOW[0] - 20.0), 36.0);
        let to = if self.open { vec2(620.0, self.tall.min(WINDOW[1] - GAP - 4.0)) } else { idle };

        let dt = ctx.input(|i| i.stable_dt).min(0.05);
        let moving = if self.cfg.animations {
            let (a, b) = (self.w.step(to.x, dt), self.h.step(to.y, dt));
            a | b
        } else { self.w.x = to.x; self.h.x = to.y; false };
        if moving { ctx.request_repaint(); }

        let full = ctx.content_rect();
        let size = vec2(self.w.x.clamp(20.0, full.width()), self.h.x.clamp(8.0, full.height() - GAP));
        let shape = if self.cfg.bar_bottom { Rect::from_min_size(pos2(full.center().x - size.x / 2.0, full.bottom() - GAP - size.y), size) }
            else { Rect::from_min_size(pos2(full.center().x - size.x / 2.0, full.top() + GAP), size) };
        let round = (size.y / 2.0).min(22.0);
        #[cfg(windows)]
        {
            let k = ctx.pixels_per_point();
            let p = |v: f32| (v * k).round() as i32;
            desk::set_shape(self.hwnd, [p(shape.left()), p(shape.top()), p(shape.right()), p(shape.bottom())], p(round));
        }
        let r = ui.interact(shape, Id::unique("pill"), Sense::click());
        let hover = r.hovered() && !self.open;
        let fill = if hover { mix(pal.panel, pal.accent, 0.12) } else { pal.panel };
        ui.painter().rect(shape, round, fill, Stroke::new(1.0, mix(pal.card, pal.muted, 0.35)), StrokeKind::Inside);
        // Fades between the two faces while the shape changes.
        let t = ((size.y - 36.0) / 90.0).clamp(0.0, 1.0);
        if t < 0.6 {
            let p = ui.painter().with_clip_rect(shape);
            let a = 1.0 - t / 0.6;
            let y = if self.cfg.bar_bottom { shape.bottom() - 18.0 } else { shape.top() + 18.0 };
            let left = shape.center().x - idle.x / 2.0;
            p.text(pos2(left + 21.0, y), Align2::CENTER_CENTER, icon::MAGNIFYING_GLASS, FontId::proportional(16.0), pal.accent.gamma_multiply(a));
            p.text(pos2(left + 40.0, y), Align2::LEFT_CENTER, &idle_text, FontId::proportional(small), pal.text.gamma_multiply(a));
            if let Some(b) = &bat { p.text(pos2(left + idle.x - 16.0, y), Align2::RIGHT_CENTER, b, FontId::proportional(small * 0.9), pal.muted.gamma_multiply(a)); }
        }
        if !self.open && r.clicked() { self.set_open(true); ctx.request_repaint(); }
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Glide bar"));
        if self.open {
            // Laid out at full width from the start, so nothing re-flows while it grows.
            let wide = Rect::from_min_size(pos2(full.center().x - 310.0, shape.top()), vec2(620.0, WINDOW[1])).shrink(16.0);
            let mut inner = ui.new_child(UiBuilder::new().max_rect(wide).layout(Layout::top_down(Align::Min)));
            inner.set_clip_rect(shape.shrink(2.0));
            inner.set_opacity(((t - 0.25) / 0.75).clamp(0.0, 1.0));
            let todo = self.face(&mut inner, &pal);
            let tall = inner.min_rect().height() + 32.0;
            if (tall - self.tall).abs() > 0.5 { self.tall = tall; ctx.request_repaint(); }
            if let Some(d) = todo { self.act(d); ctx.request_repaint(); }
        }
        // Wake for the clock and to notice changed settings, otherwise sleep.
        ctx.request_repaint_after(Duration::from_millis(1000));
    }
}

impl Bar {
    fn face(&mut self, ui: &mut Ui, pal: &Pal) -> Option<Do> {
        let mut out = None;
        let r = ui.add(TextEdit::singleline(&mut self.query).id(Id::unique("bar-search")).hint_text("Search apps, files and settings").font(FontId::proportional(pal.fs * 1.25)).desired_width(f32::INFINITY).margin(Margin::symmetric(14, 11)));
        if !r.has_focus() { r.request_focus(); }
        if r.changed() { self.search(); }
        if let Some((_, n)) = &self.note { ui.label(RichText::new(n).color(pal.accent)); }
        ui.add_space(4.0);
        if self.query.trim().is_empty() { self.quick(ui, pal, &mut out) } else { self.results(ui, pal, &mut out) }
        out
    }

    fn quick(&mut self, ui: &mut Ui, pal: &Pal, out: &mut Option<Do>) {
        let arg = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let dark = tweak_on("dark");
        let find = |t: &str| self.settings.iter().position(|s| s.target == t).unwrap_or(0);
        ui.columns(4, |c| {
            for (i, (g, n, on_now, d)) in [
                (icon::FOLDER, "Files", false, Do::Glide(arg(&["--page", "files"]))),
                (icon::GEAR, "Settings", false, Do::Glide(arg(&["--page", "settings"]))),
                (icon::GLOBE, "Wi-Fi", false, Do::Setting(find("ms-settings:network-wifi"))),
                (icon::PALETTE, "Dark mode", dark, Do::Dark),
            ].into_iter().enumerate() {
                if tile(&mut c[i], pal, g, n, on_now).clicked() { *out = Some(d); }
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            match self.volume {
                Some((v, mute)) => {
                    if ui.button(if mute { "Unmute" } else { "Mute" }).clicked() { *out = Some(Do::Volume(v, !mute)); }
                    let mut n = v;
                    ui.spacing_mut().slider_width = 250.0;
                    if ui.add(Slider::new(&mut n, 0.0..=100.0).fixed_decimals(0).suffix("%")).changed() { *out = Some(Do::Volume(n, false)); }
                }
                None => { ui.label(RichText::new("No sound device").color(pal.muted)); }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, pal, icon::ARROW_RIGHT, "Next track", true, false).clicked() { *out = Some(Do::Media(Media::Next)); }
                if ui.button("Play / pause").clicked() { *out = Some(Do::Media(Media::Play)); }
                if icon_button(ui, pal, icon::ARROW_LEFT, "Previous track", true, false).clicked() { *out = Some(Do::Media(Media::Prev)); }
            });
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let mut places: Vec<PathBuf> = self.cfg.pinned.clone();
            places.extend([dirs::desktop_dir(), dirs::download_dir(), dirs::document_dir(), dirs::picture_dir(), dirs::home_dir()].into_iter().flatten());
            places.dedup();
            for p in places.into_iter().take(6) {
                let n = p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned();
                if ui.button(n).clicked() { *out = Some(Do::Open(p)); }
            }
        });
        ui.horizontal(|ui| {
            let power = match self.battery { Battery { percent: Some(p), charging } => format!("Battery {p}%{}", if charging { ", charging" } else { "" }), _ => "Plugged in".into() };
            ui.label(RichText::new(chrono::Local::now().format("%A, %d %B   %H:%M").to_string()).color(pal.muted));
            ui.label(RichText::new(power).color(pal.muted));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Lock").clicked() { *out = Some(Do::Lock); }
                let k = match self.cfg.bar_hotkey { Hotkey::AltSpace => "Alt+Space", Hotkey::CtrlSpace => "Ctrl+Space", Hotkey::Off => "" };
                ui.label(RichText::new(k).size(pal.fs * 0.82).color(pal.muted));
            });
        });
    }

    fn results(&mut self, ui: &mut Ui, pal: &Pal, out: &mut Option<Do>) {
        enum Pic { Glyph(&'static str), File(Kind, String) }
        let q = Query::new(&self.query);
        let mut items: Vec<(Pic, String, String, Do)> = vec![];
        let mut apps: Vec<(i32, usize)> = self.apps.iter().enumerate().filter_map(|(i, a)| q.score(&a.0.to_lowercase(), false).map(|s| (-s, i))).collect();
        apps.sort_unstable();
        for (_, i) in apps.into_iter().take(4) { items.push((Pic::File(Kind::App, "app".into()), self.apps[i].0.clone(), "App".into(), Do::Open(self.apps[i].1.clone()))); }
        let mut set: Vec<(i32, usize)> = self.settings.iter().enumerate().filter_map(|(i, s)| catalog::score(s, &self.query).map(|n| (-n, i))).collect();
        set.sort_unstable();
        for (_, i) in set.into_iter().take(3) { items.push((Pic::Glyph(icon::GEAR), self.settings[i].title.into(), self.settings[i].group.into(), Do::Setting(i))); }
        for e in self.files.iter().take(9 - items.len()) {
            items.push((Pic::File(e.kind(), e.ext().into()), e.name.clone(), e.path.parent().map(|p| p.display().to_string()).unwrap_or_default(), Do::Open(e.path.clone())));
        }
        if items.is_empty() { ui.label(RichText::new("Nothing found").color(pal.muted)); return; }
        let n = items.len();
        self.sel = self.sel.min(n - 1);
        let (down, up, enter) = ui.input(|i| (i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::Enter)));
        if down { self.sel = (self.sel + 1) % n; }
        if up { self.sel = (self.sel + n - 1) % n; }
        let mut pick = enter.then_some(self.sel);
        ui.spacing_mut().item_spacing.y = 2.0;
        for (i, (pic, title, sub, _)) in items.iter().enumerate() {
            let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
            r.widget_info(|| WidgetInfo::labeled(Role::Button, true, title));
            if i == self.sel { ui.painter().rect_filled(rect, 12, mix(pal.panel, pal.accent, 0.25)); } else if r.hovered() { ui.painter().rect_filled(rect, 12, pal.card); }
            let ic = Rect::from_center_size(pos2(rect.left() + 22.0, rect.center().y), vec2(24.0, 24.0));
            match pic { Pic::Glyph(g) => { ui.painter().text(ic.center(), Align2::CENTER_CENTER, *g, FontId::proportional(17.0), pal.accent); } Pic::File(k, x) => file_icon(ui.painter(), ic, *k, x, pal, true, 1.0) }
            let (a, b) = Rect::from_min_max(rect.min + vec2(44.0, 4.0), rect.max - vec2(10.0, 4.0)).split_top_bottom_at_fraction(0.54);
            text_in(ui.painter(), a, title, pal.fs, pal.text, Align::Min);
            text_in(ui.painter(), b, sub, pal.fs * 0.8, pal.muted, Align::Min);
            if r.clicked() { pick = Some(i); }
        }
        if let Some(i) = pick { *out = Some(items.swap_remove(i).3); }
    }
}

fn tweak_on(id: &str) -> bool { TWEAKS.iter().find(|t| t.id == id).is_some_and(|t| t.is_on()) }

fn tile(ui: &mut Ui, pal: &Pal, glyph: &str, name: &str, active: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let base = if active { pal.accent } else { pal.card };
    let ink = if active { on(pal.accent) } else { pal.text };
    ui.painter().rect_filled(rect, 14, if r.hovered() { mix(base, pal.accent, 0.25) } else { base });
    ui.painter().text(rect.center_top() + vec2(0.0, 22.0), Align2::CENTER_CENTER, glyph, FontId::proportional(20.0), if active { ink } else { pal.accent });
    text_in(ui.painter(), Rect::from_min_max(pos2(rect.left() + 4.0, rect.bottom() - 26.0), rect.max - vec2(4.0, 6.0)), name, pal.fs * 0.88, ink, Align::Center);
    r
}

#[cfg(test)]
mod tests {
    use super::Spring;
    #[test]
    fn spring_settles_even_on_slow_frames() {
        for dt in [0.004, 0.016, 0.05] {
            let mut s = Spring { x: 36.0, v: 0.0 };
            let mut t = 0.0;
            while s.step(400.0, dt) { t += dt; assert!(t < 1.0 && s.x < 440.0, "dt {dt} x {}", s.x); }
            assert_eq!(s.x, 400.0);
        }
    }
}
