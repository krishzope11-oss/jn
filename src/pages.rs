//! Settings, Speed up, Customize and the Ctrl+K palette.
use crate::{icon, app::{Act, App, PAGES}, catalog, config::{Config, Theme}, files::Kind, tweaks::{Group, TWEAKS}, widgets::*};
use eframe::egui::{self, *};
use std::{path::PathBuf, sync::atomic::Ordering::Relaxed};

fn heading(ui: &mut Ui, pal: &Pal, t: &str, sub: &str) {
    ui.label(RichText::new(t).size(pal.fs * 1.75).strong());
    ui.label(RichText::new(sub).color(pal.muted));
    ui.add_space(10.0);
}

impl App {
    fn setting_card(&mut self, ui: &mut Ui, pal: &Pal, i: usize, w: f32, group: bool) {
        let s = &self.settings[i];
        let (rect, r) = ui.allocate_exact_size(vec2(w, 54.0), Sense::click());
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, s.title));
        let over = r.hovered() || ui.rect_contains_pointer(rect);
        ui.painter().rect_filled(rect, pal.r, if over { pal.card } else { pal.panel });
        let here = crate::panels::for_target(s.target).is_some();
        let sub: String = if here { "in Glide".into() } else if group { s.group.into() } else { s.words.into() };
        let tx = Rect::from_min_max(rect.min + vec2(14.0, 7.0), rect.max - vec2(34.0, 7.0));
        let (a, b) = tx.split_top_bottom_at_fraction(0.54);
        text_in(ui.painter(), a, s.title, pal.fs, pal.text, Align::Min);
        text_in(ui.painter(), b, &sub, pal.fs * 0.8, if here { pal.accent } else { pal.muted }, Align::Min);
        let pinned = self.cfg.pinned_settings.iter().any(|t| t == s.target);
        let target = s.target.to_string();
        if pinned || over {
            let st = Rect::from_center_size(pos2(rect.right() - 19.0, rect.center().y), vec2(24.0, 24.0));
            let sr = ui.interact(st, r.id.with("pin"), Sense::click()).on_hover_text(if pinned { "Unpin" } else { "Pin to top" });
            ui.painter().text(st.center(), Align2::CENTER_CENTER, if pinned { icon::STAR } else { icon::PUSH_PIN }, FontId::proportional(15.0), if pinned || sr.hovered() { pal.accent } else { pal.muted });
            if sr.clicked() {
                if pinned { self.cfg.pinned_settings.retain(|t| *t != target) } else { self.cfg.pinned_settings.push(target) }
                return;
            }
        }
        if r.clicked() { self.acts.push(Act::Setting(i)); }
    }

    fn cards(&mut self, ui: &mut Ui, pal: &Pal, items: &[usize], group: bool) {
        let cols = (ui.available_width() / 230.0).floor().max(1.0);
        let w = (ui.available_width() - 8.0 * (cols - 1.0)) / cols - 0.5;
        for row in items.chunks(cols as usize) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for i in row { self.setting_card(ui, pal, *i, w, group); }
            });
        }
    }

    pub fn settings_page(&mut self, ui: &mut Ui, pal: &Pal) {
        if let Some(p) = self.panel { return self.inline_panel(ui, pal, p); }
        heading(ui, pal, "Settings", "Every Windows setting in one searchable place. Cards marked \"in Glide\" open right here; the rest open their Windows page.");
        let focus = std::mem::take(&mut self.focus_search);
        let r = ui.add(TextEdit::singleline(&mut self.settings_query).hint_text("Search settings in your own words, like wallpaper or mic").desired_width(f32::INFINITY).margin(Margin::symmetric(14, 10)));
        if focus || ui.memory(|m| m.focused().is_none()) && ui.input(|i| i.events.iter().any(|e| matches!(e, Event::Text(_)))) { r.request_focus(); }
        let q = self.settings_query.trim().to_string();
        let mut hits: Vec<(i32, usize)> = if q.is_empty() { vec![] } else {
            self.settings.iter().enumerate().filter_map(|(i, s)| catalog::score(s, &q).map(|n| (-n, i))).collect()
        };
        hits.sort();
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            if let Some((_, i)) = hits.first() { self.acts.push(Act::Setting(*i)); }
        }
        ui.add_space(6.0);
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 12.0);
            if !q.is_empty() {
                let l = q.to_lowercase();
                let tw: Vec<usize> = (0..TWEAKS.len()).filter(|i| {
                    let s = format!("{} {}", TWEAKS[*i].title, TWEAKS[*i].about).to_lowercase();
                    l.split_whitespace().all(|w| s.contains(w))
                }).collect();
                if hits.is_empty() && tw.is_empty() { ui.add_space(30.0); ui.label(RichText::new(format!("No setting matches \"{q}\"")).color(pal.muted)); return; }
                let ids: Vec<usize> = hits.iter().map(|h| h.1).collect();
                self.cards(ui, pal, &ids, true);
                if !tw.is_empty() { section(ui, pal, "Change right here"); }
                for i in tw { self.tweak_row(ui, pal, i); }
                return;
            }
            self.bar_card(ui, pal);
            self.takeover_card(ui, pal);
            self.inline_cards(ui, pal);
            let pins: Vec<usize> = self.cfg.pinned_settings.iter().filter_map(|t| self.settings.iter().position(|s| s.target == t)).collect();
            if !pins.is_empty() { section(ui, pal, "Pinned"); self.cards(ui, pal, &pins, true); }
            let mut groups: Vec<&str> = vec![];
            for s in &self.settings { if groups.last() != Some(&s.group) { groups.push(s.group); } }
            for g in groups {
                section(ui, pal, g);
                let ids: Vec<usize> = (0..self.settings.len()).filter(|i| self.settings[*i].group == g).collect();
                self.cards(ui, pal, &ids, false);
            }
        });
    }

    pub fn tweak_row(&mut self, ui: &mut Ui, pal: &Pal, i: usize) {
        let t = &TWEAKS[i];
        Frame::new().fill(pal.panel).corner_radius(pal.r).inner_margin(Margin::symmetric(16, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let w = ui.available_width() - 60.0;
                ui.allocate_ui_with_layout(vec2(w, 40.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(w);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(t.title);
                    ui.label(RichText::new(t.about).size(pal.fs * 0.86).color(pal.muted));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if switch(ui, pal, self.tweak_on[i], cfg!(windows)).clicked() { self.acts.push(Act::Tweak(i, !self.tweak_on[i])); }
                });
            });
        });
    }

    pub fn speed_page(&mut self, ui: &mut Ui, pal: &Pal) {
        heading(ui, pal, "Speed up Windows", "Changes only your own account and can all be undone. Glide remembers what each setting was before.");
        let rec: Vec<usize> = (0..TWEAKS.len()).filter(|i| TWEAKS[*i].recommended).collect();
        let on_n = rec.iter().filter(|i| self.tweak_on[**i]).count();
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 12.0);
            card(ui, pal, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(format!("{on_n} of {} recommended speed-ups are on", rec.len())).size(pal.fs * 1.15).strong());
                        ui.add(ProgressBar::new(on_n as f32 / rec.len() as f32).desired_width(280.0).desired_height(6.0).fill(pal.accent));
                    });
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if on_n < rec.len() && accent_button(ui, pal, "Apply recommended").clicked() {
                        for i in &rec { if !self.tweak_on[*i] { self.acts.push(Act::Tweak(*i, true)); } }
                    }
                    let mine: Vec<usize> = (0..TWEAKS.len()).filter(|i| self.cfg.tweak_originals.contains_key(TWEAKS[*i].id)).collect();
                    if (!mine.is_empty() || self.takeover || self.cfg.bar) && ui.button("Undo everything Glide changed").clicked() { if self.takeover { self.acts.push(Act::Takeover(false)); } if self.cfg.bar { self.acts.push(Act::Bar(false)); } for i in mine { self.acts.push(Act::Tweak(i, false)); } }
                    if ui.button("Restart Windows Explorer").clicked() { self.acts.push(Act::RestartExplorer); }
                });
                if self.needs_restart { ui.label(RichText::new("Restart Windows Explorer to see every change. A few also need you to sign out and back in.").color(pal.accent)); }
            });
            self.bench_card(ui, pal);
            section(ui, pal, "Faster");
            for i in 0..TWEAKS.len() { if TWEAKS[i].group == Group::Speed { self.tweak_row(ui, pal, i); } }
            section(ui, pal, "Easier to use");
            for i in 0..TWEAKS.len() { if TWEAKS[i].group == Group::Comfort { self.tweak_row(ui, pal, i); } }
            section(ui, pal, "Often the real cause of a slow PC");
            let ids: Vec<usize> = ["ms-settings:startupapps", "ms-settings:storagesense", "ms-settings:appsfeatures", "taskmgr.exe", "dfrgui.exe", "ms-settings:powersleep"]
                .iter().filter_map(|t| self.settings.iter().position(|s| s.target == *t)).collect();
            self.cards(ui, pal, &ids, true);
        });
    }

    pub fn customize_page(&mut self, ui: &mut Ui, pal: &Pal) {
        heading(ui, pal, "Customize", "Changes show instantly and save by themselves.");
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 12.0);
            self.bar_card(ui, pal);
            section(ui, pal, "Theme");
            ui.horizontal_wrapped(|ui| {
                for t in Theme::presets() {
                    let (rect, r) = ui.allocate_exact_size(vec2(118.0, 84.0), Sense::click());
                    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &t.name));
                    let on_now = self.cfg.theme == t;
                    let p = ui.painter();
                    p.rect(rect, pal.r, rgb(t.bg), Stroke::new(if on_now { 2.0 } else { 1.0 }, if on_now { pal.accent } else if r.hovered() { pal.muted } else { pal.line() }), StrokeKind::Inside);
                    let side = Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2(26.0, 44.0));
                    p.rect_filled(side, 4, rgb(t.panel));
                    p.rect_filled(Rect::from_min_size(side.min + vec2(4.0, 5.0), vec2(18.0, 5.0)), 2, rgb(t.accent));
                    p.rect_filled(Rect::from_min_size(side.min + vec2(4.0, 14.0), vec2(14.0, 4.0)), 2, rgb(t.muted));
                    for (k, w) in [60.0, 46.0, 54.0].into_iter().enumerate() {
                        p.rect_filled(Rect::from_min_size(rect.min + vec2(42.0, 10.0 + k as f32 * 15.0), vec2(w, 9.0)), 3, rgb(t.card));
                    }
                    text_in(p, Rect::from_min_max(pos2(rect.left() + 10.0, rect.bottom() - 28.0), rect.max - vec2(6.0, 6.0)), &t.name, pal.fs * 0.9, rgb(t.text), Align::Min);
                    if r.clicked() { self.cfg.theme = t; }
                }
            });
            card(ui, pal, |ui| {
                let t = &mut self.cfg.theme;
                let before = t.clone();
                ui.horizontal_wrapped(|ui| {
                    for (n, c) in [("Accent", &mut t.accent), ("Background", &mut t.bg), ("Panels", &mut t.panel), ("Buttons", &mut t.card), ("Text", &mut t.text), ("Dim text", &mut t.muted)] {
                        ui.color_edit_button_srgb(c);
                        ui.label(n);
                        ui.add_space(10.0);
                    }
                });
                if *t != before {
                    t.name = "Custom".into();
                    t.dark = t.bg.iter().map(|c| *c as u32).sum::<u32>() < 384;
                }
                ui.horizontal(|ui| {
                    if ui.button("Copy theme").on_hover_text("Copies it as text to share or back up").clicked() {
                        ui.ctx().copy_text(serde_json::to_string(&self.cfg.theme).unwrap());
                        self.acts.push(Act::Toast("Theme copied".into()));
                    }
                    let id = Id::unique("theme-paste");
                    let mut s = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
                    let r = ui.add(TextEdit::singleline(&mut s).hint_text("Paste a copied theme here").desired_width(230.0));
                    if r.changed() {
                        match serde_json::from_str::<Theme>(&s) { Ok(t) => { self.cfg.theme = t; s.clear(); self.acts.push(Act::Toast("Theme applied".into())); } Err(_) if s.contains('{') => self.acts.push(Act::Fail("That isn't a Glide theme".into())), _ => {} }
                    }
                    ui.data_mut(|d| d.insert_temp(id, s));
                });
            });
            section(ui, pal, "Look");
            card(ui, pal, |ui| {
                Grid::new("look").num_columns(2).spacing([28.0, 10.0]).show(ui, |ui| {
                    ui.label("Font");
                    ComboBox::from_id_salt("font").selected_text(&self.cfg.font).show_ui(ui, |ui| for (n, _) in FONTS { ui.selectable_value(&mut self.cfg.font, n.to_string(), *n); });
                    ui.end_row();
                    // Sizes apply on release so the slider doesn't move under the mouse.
                    let slide = |ui: &mut Ui, n: &str, v: &mut f32, a: f32, b: f32| {
                        ui.label(n);
                        let id = Id::unique(("slide", n));
                        let mut now = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(*v);
                        let r = ui.add(Slider::new(&mut now, a..=b).step_by(1.0).fixed_decimals(0));
                        if r.dragged() { ui.data_mut(|d| d.insert_temp(id, now)); } else { ui.data_mut(|d| d.remove::<f32>(id)); if r.changed() || r.drag_stopped() { *v = now; } }
                        ui.end_row();
                    };
                    let c = &mut self.cfg;
                    slide(ui, "Text size", &mut c.font_size, 10.0, 24.0);
                    let mut rad = c.radius as f32;
                    slide(ui, "Corner roundness", &mut rad, 0.0, 24.0);
                    c.radius = rad as u8;
                    slide(ui, "Row height", &mut c.row_height, 22.0, 64.0);
                    slide(ui, "Grid size", &mut c.grid_size, 80.0, 260.0);
                    slide(ui, "Sidebar width", &mut c.sidebar_width, 160.0, 400.0);
                });
            });
            section(ui, pal, "Show and behave");
            card(ui, pal, |ui| {
                let was = (self.cfg.show_hidden, self.cfg.folders_first);
                let c = &mut self.cfg;
                let opts = [("Sidebar", &mut c.show_sidebar), ("Places in sidebar", &mut c.show_places), ("Drives in sidebar", &mut c.show_drives), ("Preview pane", &mut c.show_preview), ("Status bar", &mut c.show_status),
                    ("Animations", &mut c.animations), ("Colourful file icons", &mut c.colorful_icons), ("Striped rows", &mut c.striped), ("Hidden files", &mut c.show_hidden), ("File extensions", &mut c.show_ext),
                    ("Folders first", &mut c.folders_first), ("Open with one click", &mut c.single_click), ("Ask before deleting", &mut c.confirm_delete)];
                let cols = (ui.available_width() / 250.0).floor().max(1.0) as usize;
                Grid::new("opts").num_columns(cols).min_col_width(ui.available_width() / cols as f32 - 10.0).spacing([10.0, 10.0]).show(ui, |ui| {
                    for (i, (n, v)) in opts.into_iter().enumerate() {
                        ui.horizontal(|ui| { if switch(ui, pal, *v, true).clicked() { *v ^= true; } ui.label(n); });
                        if (i + 1) % cols == 0 { ui.end_row(); }
                    }
                });
                if !self.cfg.show_sidebar { ui.label(RichText::new("With the sidebar hidden, use Ctrl+1 to Ctrl+4 to switch pages.").color(pal.muted)); }
                if was.0 != self.cfg.show_hidden { self.acts.push(Act::Refilter); }
                if was.1 != self.cfg.folders_first { self.acts.push(Act::Resort); }
            });
            section(ui, pal, "Folders");
            card(ui, pal, |ui| {
                let here = self.tab().path.clone();
                ui.horizontal_wrapped(|ui| {
                    ui.label("Glide opens in");
                    ui.label(RichText::new(self.cfg.start_folder.display().to_string()).color(pal.accent));
                    if self.cfg.start_folder != here && ui.button(format!("Use {}", here.display())).clicked() { self.cfg.start_folder = here.clone(); }
                });
                ui.separator();
                ui.label("Search covers these folders");
                let mut drop: Option<usize> = None;
                for (i, p) in self.cfg.index_roots.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.small_button(icon::X).on_hover_text("Stop searching here").clicked() { drop = Some(i); }
                        ui.label(p.display().to_string());
                    });
                }
                let mut changed = drop.is_some();
                if let Some(i) = drop { self.cfg.index_roots.remove(i); }
                ui.horizontal_wrapped(|ui| {
                    let mut add: Vec<PathBuf> = self.drives.iter().map(|d| d.path.clone()).collect();
                    add.push(here);
                    add.dedup();
                    for p in add {
                        if !self.cfg.index_roots.contains(&p) && ui.button(format!("Add {}", p.display())).clicked() { self.cfg.index_roots.push(p); changed = true; }
                    }
                    if ui.button("Rebuild now").clicked() { changed = true; }
                });
                if changed { self.acts.push(Act::Reindex); }
                let n = self.index.count.load(Relaxed);
                ui.label(RichText::new(format!("{n} files{}. Refreshes every {} minutes. Skips {}.", if self.indexing() { ", still indexing" } else { "" }, self.cfg.index_minutes, self.cfg.index_skip.join(", "))).size(pal.fs * 0.86).color(pal.muted));
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Reset look and options").clicked() {
                    // Keep what the user collected, and the values needed to undo tweaks.
                    let old = self.cfg.clone();
                    self.cfg = Config { pinned: old.pinned, pinned_settings: old.pinned_settings, index_roots: old.index_roots, start_folder: old.start_folder, asked_takeover: old.asked_takeover, asked_bar: old.asked_bar, bar: old.bar, bar_bottom: old.bar_bottom, bar_hotkey: old.bar_hotkey, tweak_originals: old.tweak_originals, ..Config::default() };
                    self.acts.push(Act::Resort);
                }
                if ui.button("Open settings file").clicked() { self.acts.push(Act::Open(Config::file())); }
            });
            ui.add_space(20.0);
        });
    }

    pub fn palette_ui(&mut self, ctx: &Context, pal: &Pal) {
        enum Pic { Glyph(&'static str), File(Kind, String) }
        let q = self.palette.query.trim().to_string();
        let l = q.to_lowercase();
        let mut items: Vec<(Pic, String, String, Act)> = vec![];
        for (p, g, n) in PAGES { if n.to_lowercase().contains(&l) { items.push((Pic::Glyph(g), n.into(), "Page".into(), Act::Page(p))); } }
        if q.is_empty() {
            for p in self.cfg.pinned.iter().take(4) { items.push((Pic::File(Kind::Folder, "".into()), p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into(), p.display().to_string(), Act::Go(p.clone()))); }
            for t in self.cfg.pinned_settings.iter().take(4) {
                if let Some(i) = self.settings.iter().position(|s| s.target == t) { items.push((Pic::Glyph(icon::GEAR), self.settings[i].title.into(), self.settings[i].group.into(), Act::Setting(i))); }
            }
        } else {
            let mut h: Vec<(i32, usize)> = self.settings.iter().enumerate().filter_map(|(i, s)| catalog::score(s, &q).map(|n| (-n, i))).collect();
            h.sort();
            for (_, i) in h.into_iter().take(5) { items.push((Pic::Glyph(icon::GEAR), self.settings[i].title.into(), self.settings[i].group.into(), Act::Setting(i))); }
            for e in self.palette.files.iter().take(40) {
                items.push((Pic::File(e.kind(), e.ext().into()), e.name.clone(), e.path.parent().map(|p| p.display().to_string()).unwrap_or_default(), Act::Open(e.path.clone())));
            }
        }
        use egui::{Key as K, Modifiers as M};
        let n = items.len();
        let (down, up, enter) = ctx.input_mut(|i| (i.consume_key(M::NONE, K::ArrowDown), i.consume_key(M::NONE, K::ArrowUp), i.consume_key(M::NONE, K::Enter)));
        if n > 0 {
            self.palette.sel = self.palette.sel.min(n - 1);
            if down { self.palette.sel = (self.palette.sel + 1) % n; }
            if up { self.palette.sel = (self.palette.sel + n - 1) % n; }
        }
        let mut pick = (enter && n > 0).then_some(self.palette.sel);
        let area = Modal::default_area(Id::unique("palette")).anchor(Align2::CENTER_TOP, [0.0, 70.0]);
        let m = Modal::new(Id::unique("palette")).area(area).show(ctx, |ui| {
            ui.set_width(580.0f32.min(ctx.content_rect().width() - 60.0));
            let r = ui.add(TextEdit::singleline(&mut self.palette.query).hint_text("Find files, folders and settings").font(FontId::proportional(pal.fs * 1.2)).desired_width(f32::INFINITY).margin(Margin::symmetric(12, 10)));
            if std::mem::take(&mut self.palette.fresh) { r.request_focus(); }
            if r.changed() { self.search_palette(); }
            ui.spacing_mut().item_spacing.y = 2.0;
            if n == 0 { ui.add_space(8.0); ui.label(RichText::new(if self.indexing() { "Nothing yet, still indexing your files" } else { "Nothing found" }).color(pal.muted)); }
            ScrollArea::vertical().max_height(400.0).show(ui, |ui| for (i, (icon, title, sub, _)) in items.iter().enumerate() {
                let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
                r.widget_info(|| WidgetInfo::labeled(Role::Button, true, title));
                let sel = i == self.palette.sel;
                if sel { ui.painter().rect_filled(rect, pal.r.min(10), mix(pal.panel, pal.accent, 0.25)); } else if r.hovered() { ui.painter().rect_filled(rect, pal.r.min(10), pal.card); }
                if sel && (up || down) { ui.scroll_to_rect(rect, None); }
                let ic = Rect::from_center_size(pos2(rect.left() + 22.0, rect.center().y), vec2(24.0, 24.0));
                match icon { Pic::Glyph(g) => { ui.painter().text(ic.center(), Align2::CENTER_CENTER, *g, FontId::proportional(17.0), pal.accent); } Pic::File(k, x) => file_icon(ui.painter(), ic, *k, x, pal, self.cfg.colorful_icons, 1.0) }
                let tx = Rect::from_min_max(rect.min + vec2(44.0, 3.0), rect.max - vec2(10.0, 3.0));
                let (a, b) = tx.split_top_bottom_at_fraction(0.54);
                text_in(ui.painter(), a, title, pal.fs, pal.text, Align::Min);
                text_in(ui.painter(), b, sub, pal.fs * 0.8, pal.muted, Align::Min);
                if r.clicked() { pick = Some(i); }
            });
        });
        if let Some(i) = pick {
            self.acts.push(items.swap_remove(i).3);
            self.palette.open = false;
        } else if m.should_close() { self.palette.open = false; }
    }
}
