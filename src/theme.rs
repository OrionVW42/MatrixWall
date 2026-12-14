//! Look and feel: colours, fonts and small painting helpers for the settings
//! window. Same design language as SpaceMaster (Segoe UI, glowing accents,
//! soft cards), in MatrixWall's own neon green and cyan.

use eframe::egui::{self, Align2, Color32, FontFamily, FontId, Mesh, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(6, 9, 8);
pub const PANEL: Color32 = Color32::from_rgb(9, 13, 12);
pub const CARD: Color32 = Color32::from_rgb(14, 20, 18);
pub const CARD_HI: Color32 = Color32::from_rgb(20, 29, 26);
pub const LINE: Color32 = Color32::from_rgb(28, 40, 35);
pub const TEXT: Color32 = Color32::from_rgb(230, 240, 234);
pub const SUB: Color32 = Color32::from_rgb(168, 184, 176);
pub const MUTED: Color32 = Color32::from_rgb(124, 140, 132);
pub const DIM: Color32 = Color32::from_rgb(82, 96, 90);
pub const ACCENT: Color32 = Color32::from_rgb(57, 255, 20);
pub const ACCENT2: Color32 = Color32::from_rgb(0, 229, 255);
pub const ON_ACCENT: Color32 = Color32::from_rgb(4, 24, 2);
pub const DANGER: Color32 = Color32::from_rgb(248, 113, 113);

// Segoe Fluent / MDL2 icon glyphs.
pub const I_HOME: &str = "\u{E80F}";
pub const I_THEMES: &str = "\u{E790}";
pub const I_EDIT: &str = "\u{E70F}";
pub const I_HELP: &str = "\u{E897}";
pub const I_DESKTOP: &str = "\u{E7F4}";
pub const I_MOON: &str = "\u{E708}";
pub const I_LOCK: &str = "\u{E72E}";
pub const I_SHUFFLE: &str = "\u{E8B1}";
pub const I_UNDO: &str = "\u{E7A7}";
pub const I_PLAY: &str = "\u{E768}";
pub const I_FULL: &str = "\u{E740}";
pub const I_ADD: &str = "\u{E710}";
pub const I_COPY: &str = "\u{E8C8}";
pub const I_DELETE: &str = "\u{E74D}";
pub const I_SAVE: &str = "\u{E74E}";
pub const I_CHECK: &str = "\u{E73E}";

pub fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

// ---------- fonts ----------

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into()) + "\\Fonts";
    let mut load = |key: &str, files: &[&str]| -> bool {
        for f in files {
            if let Ok(bytes) = std::fs::read(format!("{dir}\\{f}")) {
                fonts.font_data.insert(key.to_string(), Arc::new(egui::FontData::from_owned(bytes)));
                return true;
            }
        }
        false
    };
    let regular = load("ui", &["segoeui.ttf"]);
    let semibold = load("ui-sb", &["seguisb.ttf", "segoeuib.ttf"]);
    let bold = load("ui-b", &["segoeuib.ttf", "seguisb.ttf"]);
    let icons = load("icons", &["SegoeIcons.ttf", "segmdl2.ttf"]);
    let symbols = load("sym", &["seguisym.ttf"]);
    let mut fallback: Vec<String> = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    if symbols {
        fallback.push("sym".into());
    }
    let fam = |main: Option<&str>| -> Vec<String> {
        let mut v: Vec<String> = main.into_iter().map(|s| s.to_string()).collect();
        v.extend(fallback.iter().cloned());
        v
    };
    if regular {
        fonts.families.insert(FontFamily::Proportional, fam(Some("ui")));
    }
    fonts.families.insert(FontFamily::Name("sb".into()), fam(if semibold { Some("ui-sb") } else if regular { Some("ui") } else { None }));
    fonts.families.insert(FontFamily::Name("b".into()), fam(if bold { Some("ui-b") } else if regular { Some("ui") } else { None }));
    let mut ic: Vec<String> = if icons { vec!["icons".into()] } else { vec![] };
    ic.extend(fallback.iter().cloned());
    fonts.families.insert(FontFamily::Name("icons".into()), ic);
    if symbols {
        if let Some(m) = fonts.families.get_mut(&FontFamily::Monospace) {
            m.push("sym".into());
        }
    }
    ctx.set_fonts(fonts);
}

pub fn f(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn fsb(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("sb".into()))
}
pub fn fb(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("b".into()))
}
pub fn ficon(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

pub fn apply_style(ctx: &egui::Context) {
    install_fonts(ctx);
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.extreme_bg_color = Color32::from_rgb(8, 12, 11);
    v.faint_bg_color = CARD;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = alpha(ACCENT, 0.30);
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.hyperlink_color = ACCENT;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.inactive.bg_fill = CARD_HI;
    v.widgets.inactive.weak_bg_fill = CARD_HI;
    v.widgets.inactive.corner_radius = egui::CornerRadius::same(8);
    v.widgets.hovered.bg_fill = mix(CARD_HI, ACCENT, 0.12);
    v.widgets.hovered.weak_bg_fill = mix(CARD_HI, ACCENT, 0.12);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, alpha(ACCENT, 0.6));
    v.widgets.hovered.corner_radius = egui::CornerRadius::same(8);
    v.widgets.active.bg_fill = mix(CARD_HI, ACCENT, 0.22);
    v.widgets.active.corner_radius = egui::CornerRadius::same(8);
    v.text_cursor.stroke = Stroke::new(2.0, ACCENT);
    v.slider_trailing_fill = true;
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(10.0, 9.0);
        s.spacing.button_padding = Vec2::new(14.0, 7.0);
        s.spacing.slider_width = 240.0;
        s.spacing.interact_size.y = 26.0;
        s.spacing.scroll = egui::style::ScrollStyle::solid();
        s.spacing.scroll.bar_width = 8.0;
        s.text_styles.insert(egui::TextStyle::Body, f(14.5));
        s.text_styles.insert(egui::TextStyle::Button, fsb(14.0));
        s.text_styles.insert(egui::TextStyle::Heading, fb(26.0));
        s.text_styles.insert(egui::TextStyle::Small, f(12.0));
        s.interaction.tooltip_delay = 0.4;
    });
}

// ---------- painting ----------

/// Soft radial glow: a smooth fade built from rings of triangles.
pub fn glow(p: &Painter, c: Pos2, r: f32, col: Color32, strength: f32) {
    let rings = 6;
    let seg = 48;
    let mut m = Mesh::default();
    for k in 0..=rings {
        let t = k as f32 / rings as f32;
        let a = strength * 0.10 * (1.0 - t).powf(2.2);
        let rr = r * t;
        for s in 0..seg {
            let ang = s as f32 / seg as f32 * std::f32::consts::TAU;
            m.colored_vertex(Pos2::new(c.x + rr * ang.cos(), c.y + rr * ang.sin()), alpha(col, a));
        }
    }
    for k in 0..rings as u32 {
        for s in 0..seg as u32 {
            let i0 = k * seg as u32 + s;
            let i1 = k * seg as u32 + (s + 1) % seg as u32;
            m.add_triangle(i0, i1, i1 + seg as u32);
            m.add_triangle(i0, i1 + seg as u32, i0 + seg as u32);
        }
    }
    p.add(Shape::mesh(m));
}

fn arc_points(c: Pos2, r: f32, a0: f32, a1: f32) -> Vec<Pos2> {
    let n = (((a1 - a0).abs() * r / 3.0).ceil() as usize).clamp(8, 256);
    (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            Pos2::new(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect()
}

/// A glowing ring (used for the logo).
pub fn ring(p: &Painter, c: Pos2, r: f32, w: f32, frac: f32, col: Color32, track: Color32) {
    p.circle_stroke(c, r, Stroke::new(w, track));
    let a0 = -std::f32::consts::FRAC_PI_2;
    let a1 = a0 + frac.clamp(0.0, 1.0) * std::f32::consts::TAU;
    let pts = arc_points(c, r, a0, a1);
    p.add(Shape::line(pts.clone(), Stroke::new(w + 7.0, alpha(col, 0.10))));
    p.add(Shape::line(pts.clone(), Stroke::new(w + 3.0, alpha(col, 0.18))));
    p.add(Shape::line(pts, Stroke::new(w, col)));
}

/// Faint dotted grid behind the content, for depth.
pub fn dot_grid(p: &Painter, r: Rect) {
    let step = 26.0;
    let col = Color32::from_rgba_unmultiplied(120, 200, 150, 9);
    let mut y = r.top() + 12.0;
    while y < r.bottom() {
        let mut x = r.left() + 12.0;
        while x < r.right() {
            p.circle_filled(Pos2::new(x, y), 1.0, col);
            x += step;
        }
        y += step;
    }
}

pub fn text_w(ui: &Ui, text: &str, font: FontId) -> f32 {
    ui.ctx().fonts_mut(|fo| fo.layout_no_wrap(text.to_string(), font, TEXT).size().x)
}

/// A small rounded label.
pub fn pill(ui: &Ui, p: &Painter, pos: Pos2, anchor: Align2, text: &str, fg: Color32, bg: Color32, size: f32) -> Rect {
    let font = fsb(size);
    let w = text_w(ui, text, font.clone()) + 16.0;
    let h = size + 10.0;
    let r = anchor.anchor_size(pos, Vec2::new(w, h));
    p.rect_filled(r, h / 2.0, bg);
    p.text(r.center(), Align2::CENTER_CENTER, text, font, fg);
    r
}

/// Section label: small accent caps above a bold title.
pub fn section(ui: &mut Ui, kicker: &str, title: &str) {
    ui.add_space(8.0);
    ui.label(egui::RichText::new(kicker.to_uppercase()).font(fsb(11.0)).color(ACCENT));
    if !title.is_empty() {
        ui.label(egui::RichText::new(title).font(fb(17.0)).color(TEXT));
    }
    ui.add_space(2.0);
}

pub fn hint(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(f(12.5)).color(MUTED));
}

/// Rounded card.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(CARD)
        .corner_radius(16.0)
        .stroke(Stroke::new(1.0, LINE))
        .inner_margin(egui::Margin::same(20))
        .show(ui, |ui| ui.vertical(add).inner)
        .inner
}

/// The main action button: accent fill with an icon.
pub fn primary(ui: &mut Ui, icon: &str, text: &str, enabled: bool) -> Response {
    let font = fsb(14.0);
    let w = text_w(ui, text, font.clone()) + if icon.is_empty() { 32.0 } else { 56.0 };
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 38.0), if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let col = if !enabled { alpha(ACCENT, 0.3) } else if resp.hovered() { mix(ACCENT, Color32::WHITE, 0.2) } else { ACCENT };
    if enabled && resp.hovered() {
        p.rect_filled(r.expand(4.0), 13.0, alpha(ACCENT, 0.14));
    }
    p.rect_filled(r, 10.0, col);
    let mut x = r.left() + 16.0;
    if !icon.is_empty() {
        p.text(Pos2::new(x + 8.0, r.center().y + 1.0), Align2::CENTER_CENTER, icon, ficon(14.0), ON_ACCENT);
        x += 24.0;
    }
    p.text(Pos2::new(x, r.center().y), Align2::LEFT_CENTER, text, font, ON_ACCENT);
    if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

/// A secondary button: outlined, with an icon.
pub fn ghost(ui: &mut Ui, icon: &str, text: &str, enabled: bool) -> Response {
    let font = fsb(13.5);
    let w = text_w(ui, text, font.clone()) + if icon.is_empty() { 28.0 } else { 50.0 };
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 34.0), if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let hov = enabled && resp.hovered();
    p.rect_filled(r, 9.0, if hov { mix(CARD_HI, ACCENT, 0.12) } else { CARD_HI });
    p.rect_stroke(r, 9.0, Stroke::new(1.0, if hov { alpha(ACCENT, 0.7) } else { LINE }), egui::StrokeKind::Inside);
    let col = if !enabled { DIM } else if hov { ACCENT } else { SUB };
    let mut x = r.left() + 14.0;
    if !icon.is_empty() {
        p.text(Pos2::new(x + 7.0, r.center().y + 1.0), Align2::CENTER_CENTER, icon, ficon(13.0), col);
        x += 22.0;
    }
    p.text(Pos2::new(x, r.center().y), Align2::LEFT_CENTER, text, font, if enabled { TEXT } else { DIM });
    if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

/// A switch with a glowing knob, and its label.
pub fn toggle(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let font = f(14.0);
    let tw = text_w(ui, label, font.clone());
    let (r, mut resp) = ui.allocate_exact_size(Vec2::new(44.0 + 10.0 + tw, 26.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool(resp.id, *on);
    let p = ui.painter();
    let track = Rect::from_min_size(Pos2::new(r.left(), r.center().y - 11.0), Vec2::new(44.0, 22.0));
    let col = mix(Color32::from_rgb(34, 46, 41), ACCENT, t);
    if t > 0.5 {
        p.rect_filled(track.expand(3.0), 14.0, alpha(ACCENT, 0.12 * t));
    }
    p.rect_filled(track, 11.0, col);
    if resp.hovered() && t < 0.5 {
        p.rect_stroke(track, 11.0, Stroke::new(1.0, alpha(ACCENT, 0.6)), egui::StrokeKind::Inside);
    }
    let kx = track.left() + 11.0 + t * 22.0;
    p.circle_filled(Pos2::new(kx, track.center().y), 8.0, if t > 0.5 { ON_ACCENT } else { Color32::from_rgb(170, 186, 178) });
    p.text(Pos2::new(track.right() + 10.0, r.center().y), Align2::LEFT_CENTER, label, font, TEXT);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A row of segmented options (like tabs), returns true when changed.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    egui::Frame::new().fill(Color32::from_rgb(10, 15, 13)).corner_radius(10.0).stroke(Stroke::new(1.0, LINE)).inner_margin(egui::Margin::same(3)).show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.horizontal(|ui| {
            for (v, label) in options {
                let on = *value == *v;
                let font = fsb(13.0);
                let w = text_w(ui, label, font.clone()) + 24.0;
                let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
                let p = ui.painter();
                if on {
                    p.rect_filled(r, 8.0, alpha(ACCENT, 0.16));
                    p.rect_stroke(r, 8.0, Stroke::new(1.0, alpha(ACCENT, 0.55)), egui::StrokeKind::Inside);
                } else if resp.hovered() {
                    p.rect_filled(r, 8.0, CARD_HI);
                }
                p.text(r.center(), Align2::CENTER_CENTER, label, font, if on { ACCENT } else { SUB });
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
                    *value = *v;
                    changed = true;
                }
            }
        });
    });
    changed
}
