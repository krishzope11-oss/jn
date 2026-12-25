//! Theme application and the small set of hand-drawn widgets Glide uses.
use crate::{config::{Config, Rgb}, files::Kind};
use eframe::egui::{self, *};
use std::{path::Path, sync::Arc};

pub fn rgb(c: Rgb) -> Color32 { Color32::from_rgb(c[0], c[1], c[2]) }

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// Black or white, whichever reads better on `c`.
pub fn on(c: Color32) -> Color32 {
    let l = 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
    if l > 150.0 { Color32::from_rgb(18, 18, 26) } else { Color32::WHITE }
}

#[derive(Clone, Copy)]
pub struct Pal { pub bg: Color32, pub panel: Color32, pub card: Color32, pub text: Color32, pub muted: Color32, pub accent: Color32, pub r: u8, pub fs: f32 }

impl Pal {
    pub fn of(c: &Config) -> Pal {
        let t = &c.theme;
        Pal { bg: rgb(t.bg), panel: rgb(t.panel), card: rgb(t.card), text: rgb(t.text), muted: rgb(t.muted), accent: rgb(t.accent), r: c.radius, fs: c.font_size }
    }
    pub fn select(&self) -> Color32 { mix(self.bg, self.accent, 0.24) }
    pub fn hover(&self) -> Color32 { mix(self.bg, self.card, 0.65) }
    pub fn line(&self) -> Color32 { mix(self.card, self.muted, 0.12) }
}

pub fn apply_theme(ctx: &Context, c: &Config) {
    let p = Pal::of(c);
    let theme = if c.theme.dark { egui::Theme::Dark } else { egui::Theme::Light };
    ctx.set_theme(theme);
    let mut v = if c.theme.dark { Visuals::dark() } else { Visuals::light() };
    let r = CornerRadius::same(p.r);
    v.panel_fill = p.bg;
    v.window_fill = p.panel;
    v.window_stroke = Stroke::new(1.0, p.line());
    v.window_corner_radius = CornerRadius::same(p.r.saturating_add(4));
    v.menu_corner_radius = r;
    v.extreme_bg_color = mix(p.bg, p.card, 0.6);
    v.text_edit_bg_color = Some(mix(p.bg, p.card, 0.6));
    v.faint_bg_color = p.panel;
    v.weak_text_color = Some(p.muted);
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = mix(p.card, p.accent, 0.45);
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.override_text_color = Some(p.text);
    let hot = mix(p.card, p.accent, 0.22);
    for (w, fill) in [(&mut v.widgets.noninteractive, p.panel), (&mut v.widgets.inactive, p.card), (&mut v.widgets.hovered, hot),
        (&mut v.widgets.active, mix(p.card, p.accent, 0.4)), (&mut v.widgets.open, hot)] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::NONE;
        w.fg_stroke = Stroke::new(1.2, p.text);
        w.corner_radius = CornerRadius::same(p.r.min(12));
        w.expansion = 0.0;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.line());
    ctx.all_styles_mut(|s| {
        s.visuals = v.clone();
        s.animation_time = if c.animations { 0.14 } else { 0.0 };
        if !c.animations { s.scroll_animation = style::ScrollAnimation::none(); }
        s.interaction.selectable_labels = false;
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        for (k, f) in s.text_styles.iter_mut() {
            f.size = match k { TextStyle::Heading => c.font_size * 1.6, TextStyle::Small => c.font_size * 0.82, TextStyle::Monospace => c.font_size * 0.9, _ => c.font_size };
        }
    });
    ctx.send_viewport_cmd(ViewportCommand::SetTheme(if c.theme.dark { SystemTheme::Dark } else { SystemTheme::Light }));
}

pub const FONTS: &[(&str, &str)] = &[("Segoe UI", "segoeui.ttf"), ("Built-in", ""), ("Calibri", "calibri.ttf"), ("Verdana", "verdana.ttf"),
    ("Trebuchet MS", "trebuc.ttf"), ("Georgia", "georgia.ttf"), ("Consolas", "consola.ttf"), ("Comic Sans MS", "comic.ttf")];

pub fn apply_font(ctx: &Context, name: &str) {
    let dir = std::env::var_os("SystemRoot").map(|r| Path::new(&r).join("Fonts"));
    let mut f = FontDefinitions::default();
    let mut load = |key: &str, file: &str, first: bool| {
        let Some(bytes) = dir.as_ref().filter(|_| !file.is_empty()).and_then(|d| std::fs::read(d.join(file)).ok()) else { return };
        f.font_data.insert(key.into(), Arc::new(FontData::from_owned(bytes)));
        let list = f.families.entry(FontFamily::Proportional).or_default();
        if first { list.insert(0, key.into()); } else { list.push(key.into()); }
    };
    if let Some((n, file)) = FONTS.iter().find(|(n, _)| *n == name) { load(n, file, true); }
    // File names can be in any language: fall back to Windows' own fonts.
    for file in ["segoeui.ttf", "Nirmala.ttc", "Nirmala.ttf", "msyh.ttc", "malgun.ttf"] { load(file, file, false); }
    let mut icons = FontData::from_static(include_bytes!("../assets/icons.ttf"));
    icons.tweak.y_offset_factor = 0.0;
    f.font_data.insert("icons".into(), Arc::new(icons));
    f.families.entry(FontFamily::Proportional).or_default().push("icons".into());
    ctx.set_fonts(f);
}

/// One line of text inside `rect`, shortened with "…" if it doesn't fit.
pub fn text_in(p: &Painter, rect: Rect, text: &str, size: f32, color: Color32, align: Align) {
    if rect.width() < 4.0 { return; }
    let mut job = text::LayoutJob::simple_singleline(text.into(), FontId::proportional(size), color);
    job.wrap = text::TextWrapping::truncate_at_width(rect.width());
    let g = p.layout_job(job);
    let x = match align { Align::Min => rect.left(), Align::Center => rect.center().x - g.size().x / 2.0, Align::Max => rect.right() - g.size().x };
    p.galley(pos2(x, rect.center().y - g.size().y / 2.0), g, color);
}

pub fn icon_button(ui: &mut Ui, pal: &Pal, glyph: &str, tip: &str, enabled: bool, active: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(32.0, 32.0), if enabled { Sense::click() } else { Sense::hover() });
    r.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, tip));
    let fill = if active { mix(pal.card, pal.accent, 0.3) } else if enabled && r.hovered() { pal.card } else { Color32::TRANSPARENT };
    ui.painter().rect_filled(rect, pal.r.min(10), fill);
    let col = if !enabled { pal.muted.gamma_multiply(0.4) } else if active { mix(pal.accent, pal.text, 0.3) } else { pal.text };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, glyph, FontId::proportional(16.0), col);
    r.on_hover_text(tip)
}

pub fn accent_button(ui: &mut Ui, pal: &Pal, text: &str) -> Response {
    ui.add(Button::new(RichText::new(text).color(on(pal.accent)).strong()).fill(pal.accent))
}

pub fn switch(ui: &mut Ui, pal: &Pal, on_now: bool, enabled: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(42.0, 24.0), if enabled { Sense::click() } else { Sense::hover() });
    r.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, on_now, ""));
    let t = ui.ctx().animate_bool(r.id, on_now);
    let a = if enabled { 1.0 } else { 0.4 };
    let track = mix(mix(pal.card, pal.muted, 0.35), pal.accent, t).gamma_multiply(a);
    ui.painter().rect_filled(rect, 12, track);
    let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t);
    ui.painter().circle_filled(pos2(x, rect.center().y), 8.5, mix(Color32::WHITE, on(pal.accent), t).gamma_multiply(a));
    r
}

pub fn nav(ui: &mut Ui, pal: &Pal, glyph: &str, text: &str, selected: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, selected, text));
    let t = ui.ctx().animate_bool(r.id, selected);
    let base = if r.hovered() { mix(pal.panel, pal.card, 0.8) } else { pal.panel };
    ui.painter().rect_filled(rect, pal.r.min(12), mix(base, mix(pal.panel, pal.accent, 0.22), t));
    if t > 0.0 {
        let h = 16.0 * t;
        ui.painter().rect_filled(Rect::from_center_size(pos2(rect.left() + 2.5, rect.center().y), vec2(3.0, h)), 2, pal.accent);
    }
    let col = if selected { pal.accent } else { pal.muted };
    ui.painter().text(pos2(rect.left() + 21.0, rect.center().y), Align2::CENTER_CENTER, glyph, FontId::proportional(15.0), col);
    text_in(ui.painter(), Rect::from_min_max(pos2(rect.left() + 38.0, rect.top()), rect.max - vec2(6.0, 0.0)), text, pal.fs, pal.text, Align::Min);
    r
}

pub fn section(ui: &mut Ui, pal: &Pal, text: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(text).size(pal.fs * 0.82).color(pal.muted).strong());
}

pub fn card<R>(ui: &mut Ui, pal: &Pal, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new().fill(pal.panel).corner_radius(pal.r).inner_margin(16).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    }).inner
}

pub fn kind_color(k: Kind, pal: &Pal) -> Color32 {
    let c = Color32::from_rgb;
    match k {
        Kind::Folder => pal.accent,
        Kind::Image => c(0x4c, 0xb8, 0xe8), Kind::Video => c(0xe0, 0x6c, 0xb4), Kind::Audio => c(0xf0, 0x9a, 0x4a),
        Kind::Document => c(0x6b, 0x8c, 0xf2), Kind::Sheet => c(0x43, 0xb5, 0x7a), Kind::Slides => c(0xe8, 0x74, 0x4e),
        Kind::Code => c(0x9a, 0x7b, 0xe8), Kind::Archive => c(0xc9, 0xa2, 0x3f), Kind::App => c(0x5a, 0xa9, 0xa3), Kind::Other => c(0x8a, 0x90, 0xa3),
    }
}

/// Crisp at any size because it's drawn, not an image.
pub fn file_icon(p: &Painter, rect: Rect, kind: Kind, ext: &str, pal: &Pal, colorful: bool, alpha: f32) {
    let col = if colorful || kind == Kind::Folder { kind_color(kind, pal) } else { pal.muted }.gamma_multiply(alpha);
    let s = rect.width().min(rect.height());
    let at = |x: f32, y: f32| rect.center() + vec2((x - 0.5) * s, (y - 0.5) * s);
    let r = |v: f32| CornerRadius::same((s * v).round().max(1.0) as u8);
    if kind == Kind::Folder {
        let back = mix(col, Color32::BLACK, 0.22).gamma_multiply(alpha);
        p.rect_filled(Rect::from_min_max(at(0.08, 0.17), at(0.50, 0.45)), r(0.08), back);
        p.rect_filled(Rect::from_min_max(at(0.08, 0.26), at(0.92, 0.80)), r(0.09), back);
        p.rect_filled(Rect::from_min_max(at(0.08, 0.36), at(0.92, 0.84)), r(0.09), col);
        return;
    }
    let body = Rect::from_min_max(at(0.17, 0.07), at(0.83, 0.93));
    p.rect_filled(body, r(0.10), mix(pal.bg, col, 0.26).gamma_multiply(alpha));
    if s >= 40.0 {
        let tag = Rect::from_min_max(at(0.17, 0.62), at(0.83, 0.93));
        p.rect_filled(tag, CornerRadius { nw: 0, ne: 0, sw: (s * 0.1) as u8, se: (s * 0.1) as u8 }, col);
        let e: String = ext.chars().take(4).collect::<String>().to_uppercase();
        p.text(tag.center(), Align2::CENTER_CENTER, if e.is_empty() { "FILE" } else { &e }, FontId::proportional(s * 0.17), on(col));
        for (i, w) in [0.7, 0.62, 0.52].iter().enumerate() {
            let y = 0.24 + i as f32 * 0.11;
            p.rect_filled(Rect::from_min_max(at(0.28, y), at(*w, y + 0.035)), 1, col.gamma_multiply(0.6));
        }
    } else {
        p.rect_filled(Rect::from_min_max(at(0.30, 0.30), at(0.70, 0.38)), 1, col);
        p.rect_filled(Rect::from_min_max(at(0.30, 0.47), at(0.70, 0.55)), 1, col);
        p.rect_filled(Rect::from_min_max(at(0.30, 0.64), at(0.56, 0.72)), 1, col);
    }
}
