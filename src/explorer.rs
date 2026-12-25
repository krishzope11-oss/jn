//! The Files page: tabs, toolbar, list/grid and preview.
use crate::{icon, app::{count, Act, App, Thumb}, config::{SortBy, View}, files::{human, Entry, Kind}, widgets::*, workers::{has_thumb, read_text, Msg}};
use eframe::egui::{self, *};
use std::{path::PathBuf, sync::atomic::Ordering::Relaxed, time::SystemTime};

fn when(t: Option<SystemTime>) -> String {
    let Some(t) = t else { return "".into() };
    let t: chrono::DateTime<chrono::Local> = t.into();
    let days = (chrono::Local::now().date_naive() - t.date_naive()).num_days();
    match days {
        0 => t.format("Today, %H:%M").to_string(),
        1 => t.format("Yesterday, %H:%M").to_string(),
        _ => t.format("%d %b %Y, %H:%M").to_string(),
    }
}

impl App {
    pub fn files_page(&mut self, ui: &mut Ui, pal: &Pal) {
        let bar = Frame::new().fill(pal.bg).inner_margin(Margin { left: 14, right: 14, top: 10, bottom: 4 });
        Panel::top("bar").show_separator_line(false).frame(bar).show(ui, |ui| {
            self.tab_strip(ui, pal);
            self.toolbar(ui, pal);
            self.takeover_hint(ui, pal);
        });
        if self.cfg.show_status {
            Panel::bottom("status").exact_size(28.0).show_separator_line(false).frame(Frame::new().fill(pal.bg).inner_margin(Margin::symmetric(18, 4))).show(ui, |ui| self.status(ui, pal));
        }
        if self.cfg.show_preview && ui.available_width() > 620.0 {
            Panel::right("preview").resizable(false).exact_size(250.0).show_separator_line(false)
                .frame(Frame::new().fill(pal.bg).inner_margin(Margin { left: 4, right: 14, top: 4, bottom: 6 })).show(ui, |ui| self.preview(ui, pal));
        }
        CentralPanel::default().frame(Frame::new().fill(pal.bg).inner_margin(Margin { left: 14, right: 8, top: 4, bottom: 4 })).show(ui, |ui| self.listing(ui, pal));
    }

    fn tab_strip(&mut self, ui: &mut Ui, pal: &Pal) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let w = ((ui.available_width() - 40.0) / self.tabs.len() as f32 - 4.0).clamp(60.0, 180.0);
            for i in 0..self.tabs.len() {
                let (rect, r) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
                let act = i == self.active;
                ui.painter().rect_filled(rect, pal.r.min(10), if act { pal.card } else if r.hovered() { pal.hover() } else { pal.panel });
                let many = self.tabs.len() > 1;
                let area = Rect::from_min_max(rect.min + vec2(12.0, 0.0), rect.max - vec2(if many { 28.0 } else { 10.0 }, 0.0));
                text_in(ui.painter(), area, &self.tabs[i].title(), pal.fs * 0.92, if act { pal.text } else { pal.muted }, Align::Min);
                if many {
                    let x = Rect::from_center_size(pos2(rect.right() - 15.0, rect.center().y), vec2(20.0, 20.0));
                    let xr = ui.interact(x, r.id.with("x"), Sense::click());
                    if xr.hovered() { ui.painter().rect_filled(x, 6, mix(pal.card, pal.muted, 0.3)); }
                    ui.painter().text(x.center(), Align2::CENTER_CENTER, icon::X, FontId::proportional(11.0), pal.muted);
                    if xr.clicked() || r.middle_clicked() { self.acts.push(Act::CloseTab(i)); }
                }
                if r.clicked() { self.active = i; }
            }
            if icon_button(ui, pal, icon::PLUS, "New tab (Ctrl+T)", true, false).clicked() {
                let p = self.tab().path.clone();
                self.acts.push(Act::NewTab(p));
            }
        });
    }

    fn toolbar(&mut self, ui: &mut Ui, pal: &Pal) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let (b, f, u) = { let t = self.tab(); (!t.back.is_empty(), !t.fwd.is_empty(), t.path.parent().is_some()) };
            if icon_button(ui, pal, icon::ARROW_LEFT, "Back (Alt+Left)", b, false).clicked() { self.acts.push(Act::Back); }
            if icon_button(ui, pal, icon::ARROW_RIGHT, "Forward (Alt+Right)", f, false).clicked() { self.acts.push(Act::Forward); }
            if icon_button(ui, pal, icon::ARROW_UP, "Up one folder (Alt+Up)", u, false).clicked() { self.acts.push(Act::Up); }
            if icon_button(ui, pal, icon::ARROW_CLOCKWISE, "Refresh (F5)", true, false).clicked() { self.acts.push(Act::Refresh); }
            ui.add_space(6.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, pal, icon::SIDEBAR_SIMPLE, "Preview pane", true, self.cfg.show_preview).clicked() { self.cfg.show_preview ^= true; }
                let grid = self.cfg.view == View::Grid;
                if icon_button(ui, pal, icon::SQUARES_FOUR, "Grid", true, grid).clicked() { self.cfg.view = View::Grid; }
                if icon_button(ui, pal, icon::LIST, "List", true, !grid).clicked() { self.cfg.view = View::List; }
                if icon_button(ui, pal, icon::FOLDER_PLUS, "New folder (Ctrl+Shift+N)", true, false).clicked() { self.acts.push(Act::AskNewFolder); }
                ui.add_space(6.0);
                let every = self.tab().everywhere;
                if icon_button(ui, pal, icon::GLOBE, if every { "Searching everywhere. Click for this folder only" } else { "Search everywhere, not just this folder" }, true, every).clicked() {
                    self.tab().everywhere ^= true;
                    self.focus_search = true;
                    self.acts.push(Act::Search);
                }
                let w = (ui.available_width() * 0.38).clamp(120.0, 260.0);
                let focus = std::mem::take(&mut self.focus_search);
                let hint = if every { "Search everywhere" } else { "Filter this folder" };
                let r = ui.add(TextEdit::singleline(&mut self.tab().query).hint_text(hint).desired_width(w).margin(Margin::symmetric(12, 7)));
                if focus {
                    r.request_focus();
                    let end = text::CCursor::new(self.tab().query.chars().count());
                    let mut s = TextEdit::load_state(ui.ctx(), r.id).unwrap_or_default();
                    s.cursor.set_char_range(Some(text::CCursorRange::one(end)));
                    s.store(ui.ctx(), r.id);
                }
                if r.changed() { self.acts.push(Act::Search); }
                if r.lost_focus() {
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) { self.tab().query.clear(); self.acts.push(Act::Search); }
                    // Enter opens the first match, so "type, Enter" is all it takes.
                    if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !self.tab().query.is_empty() {
                        let t = self.tab();
                        let p = t.row(t.cursor.unwrap_or(0)).map(|e| e.path.clone());
                        if let Some(p) = p { self.acts.push(Act::Open(p)); }
                    }
                }
                ui.add_space(6.0);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| self.address(ui, pal));
            });
        });
    }

    fn address(&mut self, ui: &mut Ui, pal: &Pal) {
        let (rect, bg) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
        ui.painter().rect_filled(rect, pal.r.min(10), pal.panel);
        if let Some(mut s) = self.tab().address.take() {
            let id = Id::unique("address");
            let r = ui.put(rect, TextEdit::singleline(&mut s).id(id).desired_width(rect.width()).margin(Margin::symmetric(12, 7)));
            if r.lost_focus() {
                if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    let p = PathBuf::from(s.trim().trim_matches('"'));
                    // Drive letters alone ("D:") mean "current folder on D", so finish them.
                    let p = if cfg!(windows) && p.as_os_str().len() == 2 && s.contains(':') { PathBuf::from(format!("{}\\", p.display())) } else { p };
                    if p.is_absolute() && p.exists() { self.acts.push(if p.is_dir() { Act::Go(p) } else { Act::Open(p) }); }
                    else { self.acts.push(Act::Fail(format!("Can't find \"{}\"", s.trim()))); }
                }
            } else {
                if !r.has_focus() { r.request_focus(); }
                self.tab().address = Some(s);
            }
            return;
        }
        let path = self.tab().path.clone();
        let parts: Vec<(String, PathBuf)> = path.ancestors().map(|a| {
            (a.file_name().map_or_else(|| a.display().to_string().trim_end_matches('\\').to_string(), |n| n.to_string_lossy().into_owned()), a.to_path_buf())
        }).collect();
        // Keep the deepest folders when space is short.
        let font = FontId::proportional(pal.fs * 0.95);
        let mut fit = vec![];
        let mut left = rect.width() - 20.0;
        for (n, p) in parts {
            let g = ui.painter().layout_no_wrap(n, font.clone(), pal.text);
            let w = g.size().x + 26.0;
            if w > left && !fit.is_empty() { break; }
            left -= w;
            fit.push((g, p, w));
        }
        let mut x = rect.left() + 6.0;
        let n = fit.len();
        let clip = ui.painter().with_clip_rect(rect);
        for (i, (g, p, w)) in fit.into_iter().rev().enumerate() {
            let r = Rect::from_min_size(pos2(x, rect.top() + 3.0), vec2(w - 12.0, rect.height() - 6.0));
            let resp = ui.interact(r.intersect(rect), bg.id.with(&p), Sense::click());
            if resp.hovered() { clip.rect_filled(r, 6, pal.card); }
            let last = i + 1 == n;
            clip.galley_with_override_text_color(pos2(r.left() + 7.0, r.center().y - g.size().y / 2.0), g, if last { pal.text } else { pal.muted });
            if !last { clip.text(pos2(r.right() + 6.0, r.center().y), Align2::CENTER_CENTER, "›", font.clone(), pal.muted); }
            if resp.clicked() { self.acts.push(Act::Go(p)); }
            x += w;
        }
        if bg.on_hover_text("Click empty space to type a path (Ctrl+L)").clicked() { self.tab().address = Some(path.display().to_string()); }
    }

    fn status(&mut self, ui: &mut Ui, pal: &Pal) {
        let small = |s: String| RichText::new(s).size(pal.fs * 0.84).color(pal.muted);
        let n = self.index.count.load(Relaxed);
        let ix = if self.indexing() { format!("Indexing… {n} files") } else { format!("{n} files searchable") };
        let busy = self.busy > 0;
        let t = self.tab();
        let mut s = if t.global() && t.view.len() >= 400 { "First 400 matches".into() } else { count(t.view.len()) };
        if !t.selected.is_empty() {
            let size: u64 = t.rows().iter().filter(|e| t.selected.contains(&e.path) && !e.is_dir).map(|e| e.size).sum();
            s += &format!("   ·   {} selected", t.selected.len());
            if size > 0 { s += &format!(", {}", human(size)); }
        }
        ui.horizontal_centered(|ui| {
            ui.label(small(s));
            if busy { ui.spinner(); ui.label(small("Working…".into())); }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(small(ix)));
        });
    }

    fn listing(&mut self, ui: &mut Ui, pal: &Pal) {
        let area = ui.available_rect_before_wrap();
        let bg = ui.interact(area, Id::unique("list-bg"), Sense::click());
        if bg.clicked() { self.tab().selected.clear(); }
        bg.context_menu(|ui| {
            let here = self.tab().path.clone();
            if ui.button("New folder").clicked() { self.acts.push(Act::AskNewFolder); ui.close(); }
            if ui.add_enabled(self.clip.is_some(), Button::new("Paste")).clicked() { self.acts.push(Act::Paste); ui.close(); }
            if ui.button("Open terminal here").clicked() { self.acts.push(Act::Terminal(here.clone())); ui.close(); }
            let pinned = self.cfg.pinned.contains(&here);
            if ui.button(if pinned { "Unpin this folder" } else { "Pin this folder" }).clicked() { self.acts.push(Act::Pin(here)); ui.close(); }
            if ui.checkbox(&mut self.cfg.show_hidden, "Show hidden files").clicked() { self.acts.push(Act::Refilter); }
        });
        let grid = self.cfg.view == View::Grid;
        if !grid { self.header(ui, pal); }
        let t = &self.tabs[self.active];
        if t.view.is_empty() {
            let (big, small) = if t.loading || t.searching { ("", "Loading…".to_string()) }
                else if let Some(e) = &t.error { (icon::PROHIBIT, e.clone()) }
                else if !t.query.is_empty() && !t.everywhere { (icon::MAGNIFYING_GLASS, format!("Nothing here matches \"{}\". Click \u{f000d} to search everywhere.", t.query)) }
                else if !t.query.is_empty() { (icon::MAGNIFYING_GLASS, format!("No files match \"{}\"{}", t.query, if self.indexing() { " yet, still indexing" } else { "" })) }
                else { (icon::FOLDER_OPEN, "This folder is empty".to_string()) };
            let c = area.center() - vec2(0.0, 30.0);
            ui.painter().text(c, Align2::CENTER_CENTER, big, FontId::proportional(42.0), pal.muted.gamma_multiply(0.6));
            text_in(ui.painter(), Rect::from_center_size(c + vec2(0.0, 46.0), vec2(area.width() - 20.0, 24.0)), &small, pal.fs, pal.muted, Align::Center);
            return;
        }
        ui.spacing_mut().item_spacing.y = if grid { 6.0 } else { 1.0 };
        let total = t.view.len();
        let (cols, cell) = if grid {
            let s = self.cfg.grid_size;
            let c = ((ui.available_width() - 10.0) / (s + 6.0)).floor().max(1.0) as usize;
            (c, vec2((ui.available_width() - 10.0) / c as f32 - 6.0, s + 24.0))
        } else { (1, vec2(ui.available_width(), self.cfg.row_height)) };
        ui.data_mut(|d| d.insert_temp(Id::unique("grid-cols"), cols));
        let scroll = std::mem::take(&mut self.tab().scroll_to);
        ScrollArea::vertical().id_salt((self.tabs[self.active].id, self.tabs[self.active].path.clone())).auto_shrink([false, false])
            .show_rows(ui, cell.y, total.div_ceil(cols), |ui, rows| {
                let gap = ui.spacing().item_spacing.y;
                let top = ui.max_rect().min;
                let wide = ui.max_rect().width() - 6.0;
                let first = rows.start;
                let place = |i: usize| Rect::from_min_size(
                    top + vec2((i % cols) as f32 * (cell.x + 6.0), ((i / cols) as f32 - first as f32) * (cell.y + gap)),
                    if grid { cell } else { vec2(wide, cell.y) });
                if let (true, Some(c)) = (scroll, self.tabs[self.active].cursor) { ui.scroll_to_rect(place(c).expand(2.0), None); }
                for i in rows.start * cols..(rows.end * cols).min(total) {
                    let rect = place(i);
                    let Some(e) = self.tabs[self.active].row(i).cloned() else { continue };
                    self.item(ui, pal, rect, i, &e, grid);
                }
            });
    }

    fn header(&mut self, ui: &mut Ui, pal: &Pal) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        let c = Cols::of(rect.with_max_x(rect.right() - 6.0), self.tab().global());
        for (by, name, r, al) in [(SortBy::Name, "Name", c.name, Align::Min), (SortBy::Modified, "Modified", c.date, Align::Min),
            (SortBy::Kind, if c.global { "Folder" } else { "Type" }, c.kind, Align::Min), (SortBy::Size, "Size", c.size, Align::Max)] {
            if r.width() < 5.0 { continue; }
            let resp = ui.interact(r, Id::unique(("head", name)), Sense::click());
            let me = self.cfg.sort == by && !c.global;
            let label = if me { format!("{name} {}", if self.cfg.sort_desc { icon::CARET_DOWN } else { icon::CARET_UP }) } else { name.into() };
            text_in(ui.painter(), r, &label, pal.fs * 0.84, if me || resp.hovered() { pal.text } else { pal.muted }, al);
            if resp.clicked() && !(c.global && by == SortBy::Kind) {
                if self.cfg.sort == by { self.cfg.sort_desc ^= true; } else { self.cfg.sort = by; self.cfg.sort_desc = matches!(by, SortBy::Modified | SortBy::Size); }
                self.acts.push(Act::Resort);
            }
        }
    }

    fn item(&mut self, ui: &mut Ui, pal: &Pal, rect: Rect, i: usize, e: &Entry, grid: bool) {
        let r = ui.interact(rect, Id::unique(("row", &e.path)), Sense::click());
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &e.name));
        let sel = self.tabs[self.active].selected.contains(&e.path);
        let cut = self.clip.as_ref().is_some_and(|(v, c)| *c && v.contains(&e.path));
        let alpha = if e.hidden || cut { 0.5 } else { 1.0 };
        let fill = if sel { pal.select() } else if r.hovered() { pal.hover() } else if self.cfg.striped && !grid && i % 2 == 1 { mix(pal.bg, pal.panel, 0.7) } else { Color32::TRANSPARENT };
        ui.painter().rect_filled(rect, pal.r.min(12), fill);
        let ext = e.ext().to_string();
        let name = if self.cfg.show_ext || e.is_dir || ext.is_empty() { e.name.as_str() } else { &e.name[..e.name.len().saturating_sub(ext.len() + 1).min(e.name.len())] };
        let ink = pal.text.gamma_multiply(alpha);
        if grid {
            let box_ = Rect::from_min_max(rect.min + vec2(8.0, 8.0), rect.max - vec2(8.0, 32.0));
            if !self.draw_thumb(ui, e, box_, pal) {
                let s = box_.width().min(box_.height()) * 0.74;
                file_icon(ui.painter(), Rect::from_center_size(box_.center(), vec2(s, s)), e.kind(), &ext, pal, self.cfg.colorful_icons, alpha);
            }
            text_in(ui.painter(), Rect::from_min_max(pos2(rect.left() + 6.0, rect.bottom() - 28.0), rect.max - vec2(6.0, 4.0)), name, pal.fs * 0.92, ink, Align::Center);
        } else {
            let c = Cols::of(rect, self.tabs[self.active].global());
            let s = (rect.height() * 0.72).min(32.0);
            file_icon(ui.painter(), Rect::from_center_size(pos2(c.name.left() + s / 2.0, rect.center().y), vec2(s, s)), e.kind(), &ext, pal, self.cfg.colorful_icons, alpha);
            text_in(ui.painter(), Rect::from_min_max(pos2(c.name.left() + s + 10.0, rect.top()), c.name.max), name, pal.fs, ink, Align::Min);
            let sub = |r: Rect, s: &str, a| text_in(ui.painter(), r, s, pal.fs * 0.88, pal.muted, a);
            sub(c.date, &when(e.modified), Align::Min);
            if c.global { sub(c.kind, &e.path.parent().map(|p| p.display().to_string()).unwrap_or_default(), Align::Min); }
            else { sub(c.kind, &(if e.kind() == Kind::Other && !ext.is_empty() { format!("{} file", ext.to_uppercase()) } else { e.kind().label().into() }), Align::Min); }
            if !e.is_dir { sub(c.size, &human(e.size), Align::Max); }
        }
        let m = ui.input(|i| i.modifiers);
        if r.clicked() {
            let t = self.tab();
            if m.shift {
                let (a, b) = (t.anchor.min(i), t.anchor.max(i));
                t.selected = (a..=b).filter_map(|k| t.row(k)).map(|e| e.path.clone()).collect();
            } else if m.command {
                if !t.selected.remove(&e.path) { t.selected.insert(e.path.clone()); }
                t.anchor = i;
            } else {
                t.selected = [e.path.clone()].into();
                t.anchor = i;
            }
            t.cursor = Some(i);
        }
        let plain = !m.shift && !m.command;
        if plain && (r.double_clicked() && !self.cfg.single_click || r.clicked() && self.cfg.single_click) { self.acts.push(Act::Open(e.path.clone())); }
        if r.middle_clicked() && e.is_dir { self.acts.push(Act::NewTab(e.path.clone())); }
        if r.secondary_clicked() && !self.tab().selected.contains(&e.path) {
            let t = self.tab();
            t.selected = [e.path.clone()].into();
            t.cursor = Some(i);
            t.anchor = i;
        }
        r.context_menu(|ui| {
            ui.set_min_width(180.0);
            let one = self.tab().selected.len() <= 1;
            let mut b = |ui: &mut Ui, on: bool, s: &str, a: Act| if on && ui.button(s).clicked() { self.acts.push(a); ui.close(); };
            b(ui, true, "Open", Act::OpenSelected);
            b(ui, one && e.is_dir, "Open in new tab", Act::NewTab(e.path.clone()));
            b(ui, one && !e.is_dir && self.tabs[self.active].global(), "Go to its folder", Act::Go(e.path.parent().unwrap_or(&e.path).into()));
            ui.separator();
            b(ui, true, "Copy", Act::Copy);
            b(ui, true, "Cut", Act::Cut);
            b(ui, one, "Copy path", Act::CopyPath(e.path.clone()));
            ui.separator();
            b(ui, one, "Rename", Act::AskRename);
            b(ui, true, "Delete", Act::AskDelete);
            ui.separator();
            b(ui, one && e.is_dir, if self.cfg.pinned.contains(&e.path) { "Unpin" } else { "Pin to sidebar" }, Act::Pin(e.path.clone()));
            b(ui, one && e.is_dir, "Open terminal here", Act::Terminal(e.path.clone()));
            b(ui, one && cfg!(windows) && has_thumb(e.ext()) && e.ext() != "webp", "Set as desktop background", Act::Wallpaper(e.path.clone()));
            b(ui, one, "Show in Windows Explorer", Act::Reveal(e.path.clone()));
        });
    }

    /// Draws the picture if there is one ready. Asks for it otherwise.
    fn draw_thumb(&mut self, ui: &Ui, e: &Entry, area: Rect, pal: &Pal) -> bool {
        if !has_thumb(e.ext()) { return false; }
        match self.thumbs.get(&e.path) {
            Some(Thumb::Ready(tex, _)) => {
                let s = tex.resolution_vec2();
                let k = (area.width() / s.x).min(area.height() / s.y).min(1.5);
                let r = Rect::from_center_size(area.center(), s * k);
                ui.painter().add(epaint::RectShape::filled(r, pal.r.min(10), Color32::WHITE).with_texture(tex.id(), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))));
                true
            }
            Some(_) => false,
            None => { self.thumbs.insert(e.path.clone(), Thumb::Loading); self.thumbs_q.ask(e.path.clone()); false }
        }
    }

    fn preview(&mut self, ui: &mut Ui, pal: &Pal) {
        let t = &self.tabs[self.active];
        let sel: Vec<&Entry> = t.rows().iter().filter(|e| t.selected.contains(&e.path)).collect();
        let one = (sel.len() == 1).then(|| sel[0].clone());
        let many = sel.len();
        Frame::new().fill(pal.panel).corner_radius(pal.r).inner_margin(14).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            let Some(e) = one else {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.35);
                    ui.label(RichText::new(if many > 1 { format!("{many} items selected") } else { "Select a file to preview it".into() }).color(pal.muted));
                });
                return;
            };
            let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 170.0), Sense::hover());
            if !self.draw_thumb(ui, &e, area, pal) {
                file_icon(ui.painter(), Rect::from_center_size(area.center(), vec2(110.0, 110.0)), e.kind(), e.ext(), pal, self.cfg.colorful_icons, 1.0);
            }
            ui.add_space(4.0);
            ui.add(Label::new(RichText::new(&e.name).strong().size(pal.fs * 1.08)).wrap());
            let mut line = |k: &str, v: String| if !v.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(k).size(pal.fs * 0.88).color(pal.muted));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(v).size(pal.fs * 0.88)));
                });
            };
            line("Type", e.kind().label().into());
            if !e.is_dir { line("Size", human(e.size)); }
            if let Some(Thumb::Ready(_, [w, h])) = self.thumbs.get(&e.path) { line("Dimensions", format!("{w} × {h}")); }
            line("Modified", when(e.modified));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if accent_button(ui, pal, "Open").clicked() { self.acts.push(Act::Open(e.path.clone())); }
                if ui.button("Copy path").clicked() { self.acts.push(Act::CopyPath(e.path.clone())); }
            });
            if matches!(e.kind(), Kind::Code) || matches!(e.ext(), "txt" | "md" | "log" | "csv" | "tsv") {
                if self.text.as_ref().is_none_or(|(p, _)| *p != e.path) {
                    self.text = Some((e.path.clone(), None));
                    let p = e.path.clone();
                    self.tx.spawn(move || { let s = read_text(&p); Msg::Text(p, s) });
                }
                if let Some((_, Some(s))) = &self.text {
                    ui.add_space(6.0);
                    ScrollArea::both().id_salt(&e.path).auto_shrink([false, false]).show(ui, |ui| {
                        ui.add(Label::new(RichText::new(s).monospace().size(pal.fs * 0.8).color(pal.muted)).extend());
                    });
                }
            }
        });
    }
}

struct Cols { name: Rect, date: Rect, kind: Rect, size: Rect, global: bool }
impl Cols {
    fn of(r: Rect, global: bool) -> Cols {
        let r = r.shrink2(vec2(10.0, 0.0));
        let w = r.width();
        // Drop columns as the window narrows.
        let size = if w > 330.0 { 76.0 } else { 0.0 };
        let date = if w > 480.0 { 150.0 } else { 0.0 };
        let kind = if global { (w * 0.3).max(120.0) } else if w > 600.0 { 110.0 } else { 0.0 };
        let cut = |x: f32, w: f32| Rect::from_min_size(pos2(x, r.top()), vec2(w.max(0.0), r.height()));
        let s = r.right() - size;
        let k = s - kind;
        let d = k - date;
        Cols { name: cut(r.left(), d - r.left() - 12.0), date: cut(d, date - 10.0), kind: cut(k, kind - 10.0), size: cut(s, size), global }
    }
}
