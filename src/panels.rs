//! Settings changed inside Glide, plus the takeover and benchmark cards.
use crate::{app::{Act, App}, bench, files::human, icon, tweaks::TWEAKS, widgets::*, winsys::{self, Installed, Mouse, Power, StartupApp}};
use eframe::egui::{self, *};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel { Look, Mouse, Power, Startup, Apps, About }

pub enum Data { None, Mouse(Mouse), Power(Option<Power>), Startup(Vec<StartupApp>), Apps(Vec<Installed>), About(Vec<(String, String)>) }

impl Data {
    /// Runs on a worker thread.
    pub fn load(p: Panel) -> Data {
        match p {
            Panel::Look => Data::None,
            Panel::Mouse => Data::Mouse(winsys::mouse()),
            Panel::Power => Data::Power(winsys::power()),
            Panel::Startup => Data::Startup(winsys::startup_apps()),
            Panel::Apps => Data::Apps(winsys::installed()),
            Panel::About => Data::About(winsys::about()),
        }
    }
}

/// Panel, title, what's in it, matching Windows page.
const PANELS: [(Panel, &str, &str, &str); 6] = [
    (Panel::Look, "Taskbar, dark mode and Explorer", "Switches for how Windows looks and behaves", "ms-settings:colors"),
    (Panel::Apps, "Installed apps", "Find and uninstall", "ms-settings:appsfeatures"),
    (Panel::Startup, "Startup apps", "What runs when you sign in", "ms-settings:startupapps"),
    (Panel::Power, "Power and sleep", "When the screen and PC turn off", "ms-settings:powersleep"),
    (Panel::Mouse, "Mouse", "Pointer speed, scrolling, buttons", "ms-settings:mousetouchpad"),
    (Panel::About, "About this PC", "Windows version, processor, memory", "ms-settings:about"),
];

pub fn for_target(t: &str) -> Option<Panel> { PANELS.iter().find(|p| p.3 == t).map(|p| p.0) }

/// "settings/Power" and the like, as the bar asks for them.
pub fn from_page(s: &str) -> Option<Panel> { let n = s.strip_prefix("settings/")?; PANELS.iter().map(|p| p.0).find(|p| format!("{p:?}") == n) }

fn choice(m: u32) -> String { match m { 0 => "Never".into(), 60 => "1 hour".into(), m if m % 60 == 0 => format!("{} hours", m / 60), 1 => "1 minute".into(), m => format!("{m} minutes") } }

impl App {
    pub fn takeover_card(&mut self, ui: &mut Ui, pal: &Pal) {
        card(ui, pal, |ui| ui.horizontal(|ui| {
            let w = ui.available_width() - 60.0;
            ui.allocate_ui_with_layout(vec2(w, 40.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(w);
                ui.label(RichText::new("Make Glide the file explorer").strong());
                ui.add(Label::new(RichText::new("Every folder opens here: from the desktop, the File Explorer icon on the taskbar, Win+E and other programs. It waits in the background from sign-in, so closing it only hides it. Hold Shift while opening a folder to get the Windows one. Turn this off before deleting Glide.").size(pal.fs * 0.86).color(pal.muted)).wrap());
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| if switch(ui, pal, self.takeover, cfg!(windows)).clicked() { self.acts.push(Act::Takeover(!self.takeover)); });
        }));
    }

    pub fn bar_card(&mut self, ui: &mut Ui, pal: &Pal) {
        card(ui, pal, |ui| {
            ui.horizontal(|ui| {
                let w = ui.available_width() - 60.0;
                ui.allocate_ui_with_layout(vec2(w, 40.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(w);
                    ui.label(RichText::new("Floating bar").strong());
                    ui.add(Label::new(RichText::new("A small pill on top of your screen that opens into search, volume, music keys and quick settings. Starts with Windows. Your taskbar stays as it is.").size(pal.fs * 0.86).color(pal.muted)).wrap());
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| if switch(ui, pal, self.cfg.bar, cfg!(windows)).clicked() { self.acts.push(Act::Bar(!self.cfg.bar)); });
            });
            if self.cfg.bar { ui.horizontal(|ui| {
                use crate::config::Hotkey::*;
                ui.label("Place");
                ui.selectable_value(&mut self.cfg.bar_bottom, false, "Top");
                ui.selectable_value(&mut self.cfg.bar_bottom, true, "Bottom");
                ui.add_space(16.0);
                ui.label("Shortcut");
                for (k, n) in [(AltSpace, "Alt+Space"), (CtrlSpace, "Ctrl+Space"), (Off, "None")] { ui.selectable_value(&mut self.cfg.bar_hotkey, k, n); }
            }); }
        });
    }

    /// Asked once each, on the Files page.
    pub fn takeover_hint(&mut self, ui: &mut Ui, pal: &Pal) {
        if cfg!(windows) && !self.cfg.asked_bar && !self.cfg.bar {
            ui.add_space(4.0);
            Frame::new().fill(mix(pal.bg, pal.accent, 0.16)).corner_radius(pal.r).inner_margin(Margin::symmetric(14, 6)).show(ui, |ui| ui.horizontal(|ui| {
                ui.label("New: a floating bar for search and quick settings. It starts with Windows.");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Not now").clicked() { self.cfg.asked_bar = true; }
                    if accent_button(ui, pal, "Turn on").clicked() { self.acts.push(Act::Bar(true)); }
                });
            }));
            return;
        }
        if !cfg!(windows) || self.cfg.asked_takeover || self.takeover { return; }
        ui.add_space(4.0);
        Frame::new().fill(mix(pal.bg, pal.accent, 0.16)).corner_radius(pal.r).inner_margin(Margin::symmetric(14, 6)).show(ui, |ui| ui.horizontal(|ui| {
            ui.label("Replace File Explorer? Every folder then opens here, also from the taskbar icon.");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Not now").clicked() { self.cfg.asked_takeover = true; }
                if accent_button(ui, pal, "Turn on").clicked() { self.acts.push(Act::Takeover(true)); }
            });
        }));
    }

    pub fn inline_cards(&mut self, ui: &mut Ui, pal: &Pal) {
        section(ui, pal, "Change here in Glide");
        let cols = (ui.available_width() / 260.0).floor().max(1.0);
        let w = (ui.available_width() - 8.0 * (cols - 1.0)) / cols - 0.5;
        for row in PANELS.chunks(cols as usize) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (p, title, sub, _) in row {
                    let (rect, r) = ui.allocate_exact_size(vec2(w, 58.0), Sense::click());
                    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, *title));
                    ui.painter().rect_filled(rect, pal.r, mix(pal.panel, pal.accent, if r.hovered() { 0.22 } else { 0.10 }));
                    let (a, b) = rect.shrink2(vec2(14.0, 8.0)).split_top_bottom_at_fraction(0.54);
                    text_in(ui.painter(), a, title, pal.fs, pal.text, Align::Min);
                    text_in(ui.painter(), b, sub, pal.fs * 0.8, pal.muted, Align::Min);
                    if r.clicked() { self.acts.push(Act::Inline(Some(*p))); }
                }
            });
        }
    }

    pub fn inline_panel(&mut self, ui: &mut Ui, pal: &Pal, p: Panel) {
        let (_, title, sub, target) = PANELS.iter().find(|x| x.0 == p).unwrap();
        ui.horizontal(|ui| {
            if icon_button(ui, pal, icon::ARROW_LEFT, "All settings", true, false).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) { self.acts.push(Act::Inline(None)); }
            ui.label(RichText::new(*title).size(pal.fs * 1.75).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Open the Windows page").on_hover_text("For options Glide doesn't have").clicked() && cfg!(windows) {
                    if let Err(e) = open::that_detached(target) { self.acts.push(Act::Fail(e.to_string())); }
                }
            });
        });
        ui.label(RichText::new(*sub).color(pal.muted));
        ui.add_space(8.0);
        if p == Panel::Apps { ui.add(TextEdit::singleline(&mut self.apps_query).hint_text("Search apps").desired_width(f32::INFINITY).margin(Margin::symmetric(14, 9))); ui.add_space(4.0); }
        if p == Panel::Look {
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 12.0);
                if self.needs_restart { ui.horizontal(|ui| {
                    ui.label(RichText::new("Some changes show after Windows Explorer restarts.").color(pal.accent));
                    if ui.button("Restart it now").clicked() { self.acts.push(Act::RestartExplorer); }
                }); }
                for i in look_tweaks() { self.tweak_row(ui, pal, i); }
            });
            return;
        }
        let Some(data) = &self.data else { ui.spinner(); return };
        let mut acts = vec![];
        ScrollArea::vertical().id_salt(title).auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 12.0);
            let empty = |ui: &mut Ui, s: &str| { ui.label(RichText::new(s).color(pal.muted)); };
            match data {
                Data::None => {}
                Data::Mouse(m) => card(ui, pal, |ui| Grid::new("mouse").num_columns(2).spacing([28.0, 12.0]).show(ui, |ui| {
                    let mut n = m.clone();
                    // Applied on release: the slider itself is moved by the mouse being changed.
                    let held = |ui: &mut Ui, name: &str, v: &mut u32, max: u32| {
                        ui.label(name);
                        let id = Id::unique(("mouse", name));
                        let mut now = ui.data(|d| d.get_temp::<u32>(id)).unwrap_or(*v);
                        let r = ui.add(Slider::new(&mut now, 1..=max));
                        if r.dragged() { ui.data_mut(|d| d.insert_temp(id, now)); } else { ui.data_mut(|d| d.remove::<u32>(id)); if r.changed() || r.drag_stopped() { *v = now; } }
                        ui.end_row();
                    };
                    held(ui, "Pointer speed", &mut n.speed, 20);
                    held(ui, "Lines per scroll step", &mut n.lines, 20);
                    ui.label("Left-handed (swap buttons)");
                    if switch(ui, pal, n.swap, cfg!(windows)).clicked() { n.swap ^= true; }
                    ui.end_row();
                    if (n.speed, n.lines, n.swap) != (m.speed, m.lines, m.swap) { acts.push(Act::Mouse(n)); }
                })).inner,
                Data::Power(None) => empty(ui, "Windows didn't report its power settings on this PC. Use the Windows page instead."),
                Data::Power(Some(p)) => card(ui, pal, |ui| Grid::new("power").num_columns(2).spacing([28.0, 12.0]).show(ui, |ui| {
                    for (i, n) in ["Screen off, plugged in", "Screen off, on battery", "Sleep, plugged in", "Sleep, on battery"].iter().enumerate() {
                        ui.label(*n);
                        ComboBox::from_id_salt(("power", i)).selected_text(choice(p[i])).show_ui(ui, |ui| for m in [1, 2, 3, 5, 10, 15, 20, 30, 45, 60, 120, 180, 300, 0] {
                            if ui.selectable_label(p[i] == m, choice(m)).clicked() && p[i] != m { acts.push(Act::Power(i, m)); }
                        });
                        ui.end_row();
                    }
                })).inner,
                Data::Startup(v) => {
                    if v.is_empty() { empty(ui, "Nothing starts with Windows from here. Microsoft Store apps are on the Windows page."); }
                    for (i, a) in v.iter().enumerate() {
                        row(ui, pal, &a.name, &if a.mine { a.command.clone() } else { format!("For all users, needs admin: {}", a.command) }, 60.0, |ui| {
                            if switch(ui, pal, a.on, a.mine && cfg!(windows)).clicked() && a.mine { acts.push(Act::Startup(i, !a.on)); }
                        });
                    }
                }
                Data::Apps(v) => {
                    let q = self.apps_query.to_lowercase();
                    let hits: Vec<usize> = (0..v.len()).filter(|i| q.split_whitespace().all(|w| format!("{} {}", v[*i].name, v[*i].publisher).to_lowercase().contains(w))).collect();
                    empty(ui, &format!("{} apps. Microsoft Store apps are on the Windows page.", hits.len()));
                    for i in hits {
                        let a = &v[i];
                        let sub = [a.publisher.clone(), a.version.clone(), if a.size > 0 { human(a.size) } else { String::new() }].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ·  ");
                        row(ui, pal, &a.name, &sub, 100.0, |ui| if ui.button("Uninstall").clicked() { acts.push(Act::AskUninstall(i)); });
                    }
                }
                Data::About(v) => {
                    card(ui, pal, |ui| Grid::new("about").num_columns(2).spacing([28.0, 10.0]).show(ui, |ui| for (k, s) in v.iter().filter(|(_, s)| !s.trim().is_empty()) {
                        ui.label(RichText::new(k).color(pal.muted));
                        ui.label(s);
                        ui.end_row();
                    }));
                    if ui.button("Copy").clicked() {
                        ui.ctx().copy_text(v.iter().map(|(k, s)| format!("{k}: {s}")).collect::<Vec<_>>().join("\n"));
                        acts.push(Act::Toast("Copied".into()));
                    }
                }
            }
        });
        self.acts.append(&mut acts);
    }

    pub fn bench_card(&mut self, ui: &mut Ui, pal: &Pal) {
        section(ui, pal, "Benchmark");
        card(ui, pal, |ui| {
            ui.label(RichText::new("Glide against Windows on this PC").strong());
            ui.label(RichText::new("Opens and closes a few Glide, Explorer and Settings windows for about 30 seconds. Leave the mouse and keyboard alone while it runs.").size(pal.fs * 0.86).color(pal.muted));
            if let Some(rows) = &self.bench {
                ui.add_space(4.0);
                Grid::new("bench").num_columns(4).spacing([30.0, 8.0]).show(ui, |ui| {
                    for h in ["", "Glide", "Windows", ""] { ui.label(RichText::new(h).color(pal.muted)); }
                    ui.end_row();
                    for r in rows {
                        ui.label(&r.name);
                        ui.label(RichText::new(bench::ms(r.glide)).color(pal.accent).strong());
                        ui.label(if r.compared { bench::ms(r.windows) } else { "–".into() });
                        ui.label(match (r.glide, r.windows) {
                            (Some(g), Some(w)) if w >= g => format!("Glide {:.1}x faster", w / g),
                            (Some(g), Some(w)) => format!("Windows {:.1}x faster", g / w),
                            _ => String::new(),
                        });
                        ui.end_row();
                    }
                });
                ui.label(RichText::new("Middle of 3 runs. Glide is timed until the page is filled in, Windows until its window appears, which slightly favours Windows. Explorer also has a head start because it's always running.").size(pal.fs * 0.82).color(pal.muted));
            }
            ui.horizontal(|ui| {
                if self.benching { ui.spinner(); ui.label("Measuring…"); }
                else if accent_button(ui, pal, if self.bench.is_some() { "Run again" } else { "Run benchmark" }).clicked() { self.acts.push(Act::Bench); }
                if let Some(rows) = &self.bench { if ui.button("Copy results").clicked() { ui.ctx().copy_text(bench::as_text(rows)); self.acts.push(Act::Toast("Results copied".into())); } }
            });
        });
    }
}

fn row(ui: &mut Ui, pal: &Pal, title: &str, sub: &str, side: f32, add: impl FnOnce(&mut Ui)) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::hover());
    if !ui.is_rect_visible(rect) { return; }
    ui.painter().rect_filled(rect, pal.r, pal.panel);
    let inner = rect.shrink2(vec2(16.0, 7.0));
    let (a, b) = inner.with_max_x(inner.right() - side).split_top_bottom_at_fraction(0.54);
    text_in(ui.painter(), a, title, pal.fs, pal.text, Align::Min);
    text_in(ui.painter(), b, sub, pal.fs * 0.82, pal.muted, Align::Min);
    ui.scope_builder(UiBuilder::new().max_rect(inner).layout(Layout::right_to_left(Align::Center)), add);
}

/// Tweaks shown on the Look panel.
pub fn look_tweaks() -> Vec<usize> { (0..TWEAKS.len()).filter(|i| TWEAKS[*i].group == crate::tweaks::Group::Comfort || TWEAKS[*i].id.contains("anim") || TWEAKS[*i].id.contains("transparency")).collect() }
