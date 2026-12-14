// The settings window. Every change is saved straight away, and a running
// wallpaper / screensaver picks it up within a second. The editor shows a
// live animated preview drawn by the same engine as the wallpaper.

use crate::config::{self, ArtItem, ColorMode, Config, DesktopMode, Profile, Style, Target, ART_INTROS, ART_OUTROS, FONTS, NEON};
use crate::content::GLYPH_SETS;
use crate::engine::art_lines;
use crate::render::Offscreen;
use crate::system;
use eframe::egui::{self, Color32, FontId, Key, Modifiers, RichText, Sense, Stroke, TextureHandle, Vec2};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use crate::theme::{self, *};

const ACCENT_DIM: Color32 = Color32::from_rgb(20, 90, 12);

/// Dark backgrounds offered next to the colour picker.
const DARK: &[([u8; 3], &str)] = &[
    ([0, 0, 0], "Black"),
    ([4, 10, 6], "Dark green"),
    ([8, 0, 14], "Deep purple"),
    ([0, 6, 18], "Navy"),
    ([14, 0, 4], "Dark red"),
    ([18, 4, 30], "Synth purple"),
    ([10, 10, 10], "Charcoal"),
];

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Home,
    Themes,
    Editor,
    Help,
}

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Colors,
    Rain,
    Words,
    Art,
    Effects,
}

pub struct App {
    cfg: Config,
    saved: Config,
    changed_at: Option<Instant>,
    page: Page,
    tab: Tab,
    sel: usize,
    new_word: String,
    art_input: String,
    art_focused: bool,
    sel_word: Option<usize>,
    undo: Option<Profile>,
    status: Arc<Mutex<String>>,
    busy: Arc<Mutex<bool>>,
    preview: Option<Offscreen>,
    preview_tex: Option<TextureHandle>,
    last_preview: Instant,
    thumbs: Option<Offscreen>,
    thumb_tex: HashMap<u64, TextureHandle>,
    running: (Instant, bool),
    upd: Arc<Mutex<crate::update::Status>>,
}

pub fn run() {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1320.0, 860.0])
            .with_min_inner_size([980.0, 640.0])
            .with_title("MatrixWall"),
        ..Default::default()
    };
    let r = eframe::run_native(
        "MatrixWall",
        opts,
        Box::new(|cc| {
            theme::apply_style(&cc.egui_ctx);
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
            }
            let cfg = config::load();
            let auto = cfg.auto_update;
            let start_sel = std::env::var("MW_THEME").ok().and_then(|n| cfg.profiles.iter().position(|p| p.name == n)).unwrap_or(0);
            let app = App {
                saved: cfg.clone(),
                cfg,
                changed_at: None,
                page: match std::env::var("MW_PAGE").as_deref() {
                    Ok("themes") => Page::Themes,
                    Ok("editor") => Page::Editor,
                    Ok("help") => Page::Help,
                    _ => Page::Home,
                },
                tab: Tab::Colors,
                sel: start_sel,
                new_word: String::new(),
                art_input: String::new(),
                art_focused: false,
                sel_word: None,
                undo: None,
                status: Arc::new(Mutex::new(String::new())),
                busy: Arc::new(Mutex::new(false)),
                preview: Offscreen::new(640, 360, 0.55).ok(),
                preview_tex: None,
                last_preview: Instant::now(),
                thumbs: Offscreen::new(320, 180, 0.4).ok(),
                thumb_tex: HashMap::new(),
                running: (Instant::now() - Duration::from_secs(10), false),
                upd: Arc::new(Mutex::new(crate::update::Status::Idle)),
            };
            std::thread::spawn(crate::update::cleanup_old);
            if auto {
                app.check_updates(&cc.egui_ctx);
            }
            Ok(Box::new(app))
        }),
    );
    if let Err(e) = r {
        let _ = std::fs::write(config::data_dir().join("error.log"), format!("settings window failed: {e}\n"));
    }
}

fn hint(ui: &mut egui::Ui, text: &str) {
    theme::hint(ui, text);
}

fn section(ui: &mut egui::Ui, text: &str) {
    theme::section(ui, text, "");
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// A colour picker plus one-click neon (or dark) swatches.
fn color_row(ui: &mut egui::Ui, label: &str, c: &mut [u8; 3], swatches: &[([u8; 3], &str)]) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(120.0, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(120.0);
            ui.label(RichText::new(label).color(SUB));
        });
        ui.color_edit_button_srgb(c);
        ui.add_space(6.0);
        for (sw, name) in swatches {
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
            let selected = *sw == *c;
            ui.painter().rect_filled(r, 5.0, rgb(*sw));
            ui.painter().rect_stroke(r, 5.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
            if selected || resp.hovered() {
                ui.painter().rect_stroke(r.expand(2.0), 6.0, Stroke::new(2.0, Color32::WHITE), egui::StrokeKind::Outside);
            }
            if resp.on_hover_text(*name).clicked() {
                *c = *sw;
            }
        }
    });
}

fn profile_combo(ui: &mut egui::Ui, id: &str, names: &[String], value: &mut String) {
    egui::ComboBox::from_id_salt(id).selected_text(value.as_str()).width(220.0).show_ui(ui, |ui| {
        for n in names {
            ui.selectable_value(value, n.clone(), n);
        }
    });
}

fn profile_key(p: &Profile) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    serde_json::to_string(p).unwrap_or_default().hash(&mut h);
    h.finish()
}

/// A small square thumbnail of a piece of ASCII art. Real text when it fits,
/// otherwise one dot per character (so huge pasted art still reads).
fn paint_art_tile(ui: &egui::Ui, rect: egui::Rect, text: &str, fg: Color32, bg: Color32) {
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 6.0, bg);
    let lines = art_lines(text);
    if lines.is_empty() {
        return;
    }
    let cols = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1).max(1) as f32;
    let rows = lines.len() as f32;
    let inner = rect.shrink(6.0);
    let size = (inner.width() / (cols * 0.6)).min(inner.height() / (rows * 1.15));
    if size >= 6.0 {
        let (tw, th) = (cols * size * 0.6, rows * size * 1.15);
        let origin = inner.min + Vec2::new((inner.width() - tw) / 2.0, (inner.height() - th) / 2.0);
        for (i, l) in lines.iter().enumerate() {
            p.text(origin + Vec2::new(0.0, i as f32 * size * 1.15), egui::Align2::LEFT_TOP, l, FontId::monospace(size), fg);
        }
    } else {
        let cell = (inner.width() / cols).min(inner.height() / rows / 1.6);
        let (tw, th) = (cols * cell, rows * cell * 1.6);
        let origin = inner.min + Vec2::new((inner.width() - tw) / 2.0, (inner.height() - th) / 2.0);
        for (r, l) in lines.iter().enumerate() {
            for (c, chr) in l.chars().enumerate() {
                if chr == ' ' {
                    continue;
                }
                let dense = matches!(chr, '#' | '@' | '█' | '▓' | 'M' | 'W' | '%' | '&' | '8' | 'B');
                let light = matches!(chr, '.' | ',' | '\'' | '`' | '-' | '_' | ':' | '░');
                let a = if dense { 255 } else if light { 90 } else { 170 };
                let rr = egui::Rect::from_min_size(origin + Vec2::new(c as f32 * cell, r as f32 * cell * 1.6), Vec2::new(cell.max(1.0), (cell * 1.6).max(1.0)));
                p.rect_filled(rr, 0.0, Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), a));
            }
        }
    }
}

impl App {
    fn names(&self) -> Vec<String> {
        self.cfg.profiles.iter().map(|p| p.name.clone()).collect()
    }

    fn set_status(&self, s: impl Into<String>) {
        *self.status.lock().unwrap() = s.into();
    }

    fn check_updates(&self, ctx: &egui::Context) {
        let (upd, ctx) = (self.upd.clone(), ctx.clone());
        std::thread::spawn(move || {
            crate::update::check_and_download(&|st| {
                *upd.lock().unwrap() = st;
                ctx.request_repaint();
            });
        });
    }

    fn sel(&self) -> usize {
        self.sel.min(self.cfg.profiles.len().saturating_sub(1))
    }

    fn wallpaper_running(&mut self) -> bool {
        if self.running.0.elapsed() > Duration::from_secs(2) {
            self.running = (Instant::now(), system::wallpaper_running());
        }
        self.running.1
    }

    /// Run slow work (rendering a picture, copying the exe) off the UI thread.
    fn background(&self, ctx: &egui::Context, job: impl FnOnce(&Arc<Mutex<String>>) + Send + 'static) {
        if *self.busy.lock().unwrap() {
            return;
        }
        *self.busy.lock().unwrap() = true;
        let (status, busy, ctx) = (self.status.clone(), self.busy.clone(), ctx.clone());
        std::thread::spawn(move || {
            job(&status);
            *busy.lock().unwrap() = false;
            ctx.request_repaint();
        });
    }

    fn save_now(&mut self) {
        config::save(&self.cfg);
        self.saved = self.cfg.clone();
        self.changed_at = None;
    }

    fn add_profile(&mut self, mut p: Profile) {
        p.name = self.cfg.unique_name(&p.name);
        self.cfg.profiles.push(p);
        self.sel = self.cfg.profiles.len() - 1;
        self.page = Page::Editor;
    }

    fn thumb(&mut self, ctx: &egui::Context, p: &Profile, budget: &mut u32) -> Option<TextureHandle> {
        let key = profile_key(p);
        if let Some(t) = self.thumb_tex.get(&key) {
            return Some(t.clone());
        }
        if *budget == 0 {
            ctx.request_repaint_after(Duration::from_millis(30));
            return None;
        }
        *budget -= 1;
        let off = self.thumbs.as_mut()?;
        let px = off.snapshot(p)?;
        let img = egui::ColorImage::from_rgba_unmultiplied([off.w as usize, off.h as usize], &px);
        let tex = ctx.load_texture(format!("thumb{key}"), img, egui::TextureOptions::LINEAR);
        self.thumb_tex.insert(key, tex.clone());
        Some(tex)
    }

    fn show_thumb(&mut self, ui: &mut egui::Ui, p: &Profile, width: f32, budget: &mut u32) -> egui::Response {
        let size = Vec2::new(width, width * 9.0 / 16.0);
        match self.thumb(ui.ctx(), p, budget) {
            Some(t) => ui.add(egui::Image::new(egui::load::SizedTexture::new(t.id(), size)).corner_radius(8.0).sense(Sense::click())),
            None => {
                let (r, resp) = ui.allocate_exact_size(size, Sense::click());
                ui.painter().rect_filled(r, 8.0, rgb(p.bg));
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "drawing…", FontId::proportional(13.0), rgb(p.fg));
                resp
            }
        }
    }

    // ---------------- applying ----------------

    fn apply_desktop(&mut self, ctx: &egui::Context) {
        self.save_now();
        let cfg = self.cfg.clone();
        self.background(ctx, move |st| {
            let set = |s: &str| *st.lock().unwrap() = s.to_string();
            match cfg.desktop_mode {
                DesktopMode::Off => {
                    system::stop_wallpaper();
                    system::set_autostart(false);
                    set("Desktop: off. Your normal wallpaper is back.");
                }
                DesktopMode::Still => {
                    system::stop_wallpaper();
                    system::set_autostart(false);
                    set("Drawing the picture…");
                    match system::render_still(&cfg.profile_for(Target::Desktop), "wallpaper").and_then(|p| system::set_static_wallpaper(&p)) {
                        Ok(()) => set("Desktop: still picture set. Nothing keeps running (zero CPU)."),
                        Err(e) => set(&format!("Could not set the picture: {e}")),
                    }
                }
                DesktopMode::Animated => {
                    // A matching still picture first, so the desktop looks
                    // right even before the animation starts.
                    set("Drawing the picture…");
                    if !system::wallpaper_running() {
                        if let Ok(p) = system::render_still(&cfg.profile_for(Target::Desktop), "wallpaper") {
                            let _ = system::set_static_wallpaper(&p);
                        }
                    }
                    system::set_autostart(cfg.start_with_windows);
                    system::start_wallpaper();
                    set("Desktop: animated wallpaper running. Changes show up live.");
                }
            }
        });
    }

    fn apply_screensaver(&mut self, ctx: &egui::Context) {
        self.save_now();
        let cfg = self.cfg.clone();
        self.background(ctx, move |st| {
            let set = |s: &str| *st.lock().unwrap() = s.to_string();
            if cfg.screensaver_enabled && !system::is_installed() {
                set("The screensaver needs MatrixWall installed: press \"Install MatrixWall\" (or run MatrixWall-Setup.exe), then Apply again.");
                return;
            }
            system::set_screensaver(cfg.screensaver_enabled, cfg.screensaver_minutes, cfg.screensaver_lock);
            set(if cfg.screensaver_enabled { "Screensaver set." } else { "Screensaver turned off." });
        });
    }

    fn apply_lock(&mut self, ctx: &egui::Context, force: bool) {
        self.save_now();
        let p = self.cfg.profile_for(Target::Lock);
        self.background(ctx, move |st| {
            let set = |s: &str| *st.lock().unwrap() = s.to_string();
            set("Drawing the lock screen picture…");
            let pic = match system::render_still(&p, "lockscreen") {
                Ok(p) => p,
                Err(e) => return set(&format!("Could not draw the picture: {e}")),
            };
            if force {
                let ok = system::run_elevated(&format!("--lock-policy \"{}\"", pic.display()));
                set(if ok { "Forced lock screen picture set (admin)." } else { "Admin permission was refused." });
                return;
            }
            match system::set_lock_screen(&pic) {
                Ok(()) => set("Lock screen picture set. Press Win+L to see it."),
                Err(e) => set(&format!("Windows refused the lock screen picture ({e}). Try \"Force (admin)\".")),
            }
        });
    }

    // ---------------- pages ----------------

    fn nav(&mut self, ui: &mut egui::Ui) {
        let full = ui.max_rect();
        let p = ui.painter().clone();
        p.line_segment([full.right_top(), full.right_bottom()], Stroke::new(1.0, LINE));
        // logo: a glowing ring with a falling glyph in it
        let lc = egui::Pos2::new(full.left() + 38.0, full.top() + 44.0);
        theme::glow(&p, lc, 36.0, ACCENT, 1.0);
        theme::ring(&p, lc, 16.0, 3.5, 0.74, ACCENT, alpha(ACCENT2, 0.35));
        p.text(lc, egui::Align2::CENTER_CENTER, "M", fb(15.0), ACCENT2);
        p.text(egui::Pos2::new(full.left() + 64.0, full.top() + 34.0), egui::Align2::LEFT_CENTER, "MatrixWall", fb(20.0), TEXT);
        p.text(
            egui::Pos2::new(full.left() + 65.0, full.top() + 56.0),
            egui::Align2::LEFT_CENTER,
            format!("LIVE WALLPAPER  ·  {}", env!("CARGO_PKG_VERSION")),
            fsb(9.5),
            alpha(ACCENT, 0.85),
        );
        let mut y = full.top() + 96.0;
        let editing = self.cfg.profiles.get(self.sel()).map(|p| p.name.clone()).unwrap_or_default();
        let entries = [
            (Page::Home, "Home", I_HOME, "Desktop · saver · lock".to_string()),
            (Page::Themes, "Themes", I_THEMES, format!("{} themes", self.cfg.profiles.len())),
            (Page::Editor, "Editor", I_EDIT, editing),
            (
                Page::Help,
                "Help",
                I_HELP,
                match &*self.upd.lock().unwrap() {
                    crate::update::Status::Ready(v) => format!("Update {v} ready"),
                    crate::update::Status::Downloading(v) => format!("Downloading {v}…"),
                    _ => format!("Version {}", crate::update::VERSION),
                },
            ),
        ];
        for (pg, title, icon, sub) in entries {
            let r = egui::Rect::from_min_size(egui::Pos2::new(full.left() + 12.0, y), Vec2::new(full.width() - 24.0, 52.0));
            let resp = ui.interact(r, ui.make_persistent_id(("nav", title)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            let on = self.page == pg;
            if on {
                p.rect_filled(r, 12.0, alpha(ACCENT, 0.10));
                p.rect_filled(egui::Rect::from_min_size(egui::Pos2::new(r.left(), r.top() + 14.0), Vec2::new(3.0, 24.0)), 2.0, ACCENT);
            } else if resp.hovered() {
                p.rect_filled(r, 12.0, CARD);
            }
            let col = if on { ACCENT } else { MUTED };
            p.text(egui::Pos2::new(r.left() + 24.0, r.center().y + 1.0), egui::Align2::CENTER_CENTER, icon, ficon(16.0), col);
            p.text(egui::Pos2::new(r.left() + 46.0, r.top() + 17.0), egui::Align2::LEFT_CENTER, title, fsb(14.0), if on { TEXT } else { SUB });
            p.text(egui::Pos2::new(r.left() + 46.0, r.top() + 36.0), egui::Align2::LEFT_CENTER, &sub, theme::f(11.5), if on { MUTED } else { DIM });
            if resp.clicked() {
                self.page = pg;
            }
            if pg == Page::Help && matches!(*self.upd.lock().unwrap(), crate::update::Status::Ready(_)) {
                p.circle_filled(egui::Pos2::new(r.right() - 14.0, r.center().y), 4.5, ACCENT);
            }
            y += 56.0;
        }
        // status box at the bottom
        let running = self.wallpaper_running();
        let b = egui::Rect::from_min_size(egui::Pos2::new(full.left() + 12.0, full.bottom() - 70.0), Vec2::new(full.width() - 24.0, 56.0));
        p.rect_filled(b, 12.0, CARD);
        let (dot, txt, sub) = if running { (ACCENT, "Wallpaper running", "about 0.5% CPU, pauses when hidden") } else { (DIM, "Wallpaper off", "turn it on from Home") };
        if running {
            theme::glow(&p, egui::Pos2::new(b.left() + 18.0, b.top() + 19.0), 12.0, ACCENT, 1.5);
        }
        p.circle_filled(egui::Pos2::new(b.left() + 18.0, b.top() + 19.0), 4.0, dot);
        p.text(egui::Pos2::new(b.left() + 30.0, b.top() + 19.0), egui::Align2::LEFT_CENTER, txt, fsb(12.5), TEXT);
        p.text(egui::Pos2::new(b.left() + 30.0, b.top() + 38.0), egui::Align2::LEFT_CENTER, sub, theme::f(11.0), DIM);
    }

    /// Big card at the top of Home: the desktop theme playing live.
    fn hero(&mut self, ui: &mut egui::Ui) {
        let w = ui.available_width();
        let h = 260.0;
        let (r, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
        let p = ui.painter().clone();
        p.rect_filled(r, 22.0, CARD);
        p.rect_stroke(r, 22.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
        let pc = p.with_clip_rect(r.shrink(1.0));
        theme::glow(&pc, egui::Pos2::new(r.left() + 40.0, r.top()), 280.0, ACCENT, 0.5);
        theme::glow(&pc, egui::Pos2::new(r.right() - 220.0, r.center().y), 240.0, ACCENT2, 0.6);
        let running = self.wallpaper_running();
        let theme_p = self.cfg.profile_for(Target::Desktop);
        let (kicker, title, sub) = match (running, self.cfg.desktop_mode) {
            (true, _) => ("LIVE NOW", format!("{} is on your desktop", theme_p.name), "It moves behind your icons and changes the moment you edit the theme. When a game or a maximized window covers the desktop it stops drawing completely."),
            (false, DesktopMode::Still) => ("STILL PICTURE", format!("{} as a still wallpaper", theme_p.name), "Nothing is running. Switch to Animated below to make it move."),
            _ => ("READY", "Bring your desktop to life".to_string(), "Pick a theme, choose Animated and press Apply. MatrixWall draws on the graphics card at 20 frames a second and uses about 0.5% CPU."),
        };
        p.text(egui::Pos2::new(r.left() + 36.0, r.top() + 46.0), egui::Align2::LEFT_CENTER, kicker, fsb(11.0), ACCENT);
        let text_w = (w - 36.0 - 460.0).max(260.0);
        let mut job = egui::text::LayoutJob::single_section(title, egui::TextFormat { font_id: fb(30.0), color: TEXT, ..Default::default() });
        job.wrap.max_width = text_w;
        let g = ui.ctx().fonts_mut(|fo| fo.layout_job(job));
        let th = g.size().y;
        p.galley(egui::Pos2::new(r.left() + 36.0, r.top() + 64.0), g, TEXT);
        let mut job = egui::text::LayoutJob::single_section(sub.to_string(), egui::TextFormat { font_id: theme::f(14.0), color: SUB, ..Default::default() });
        job.wrap.max_width = text_w;
        let g = ui.ctx().fonts_mut(|fo| fo.layout_job(job));
        p.galley(egui::Pos2::new(r.left() + 36.0, r.top() + 74.0 + th), g, SUB);
        // live preview on the right
        let pw = 400.0f32.min(w * 0.45);
        let pr = egui::Rect::from_min_size(egui::Pos2::new(r.right() - pw - 24.0, r.center().y - pw * 9.0 / 32.0), Vec2::new(pw, pw * 9.0 / 16.0));
        self.update_preview(ui.ctx(), &theme_p);
        if let Some(t) = &self.preview_tex {
            p.rect_filled(pr.expand(6.0), 14.0, alpha(ACCENT, 0.06));
            p.image(t.id(), pr, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
            p.rect_stroke(pr, 6.0, Stroke::new(1.0, alpha(rgb(theme_p.fg), 0.5)), egui::StrokeKind::Outside);
        }
        let fps = theme_p.fps.clamp(5, 60);
        ui.ctx().request_repaint_after(Duration::from_secs_f32(1.0 / fps as f32));
    }

    /// Advance the live preview (shared by Home and the Editor).
    fn update_preview(&mut self, ctx: &egui::Context, p: &Profile) {
        let fps = p.fps.clamp(5, 60);
        if self.last_preview.elapsed() < Duration::from_secs_f32(1.0 / fps as f32) && self.preview_tex.is_some() {
            return;
        }
        self.last_preview = Instant::now();
        if let Some(off) = self.preview.as_mut() {
            if let Some(px) = off.frame(p) {
                let img = egui::ColorImage::from_rgba_unmultiplied([off.w as usize, off.h as usize], &px);
                match &mut self.preview_tex {
                    Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                    None => self.preview_tex = Some(ctx.load_texture("preview", img, egui::TextureOptions::LINEAR)),
                }
            }
        }
    }

    fn home(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let names = self.names();
        let busy = *self.busy.lock().unwrap();
        let mut budget = 2u32;
        self.hero(ui);
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Where it shows").font(fb(20.0)));
            ui.add_space(16.0);
            toggle(ui, &mut self.cfg.same_everywhere, "Use the same theme everywhere");
        });
        ui.add_space(6.0);

        let w = ((ui.available_width() - 40.0) / 3.0).max(260.0);
        ui.horizontal_top(|ui| {
            // Desktop
            ui.allocate_ui_with_layout(Vec2::new(w, 600.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                card(ui, |ui| {
                    ui.set_width(w - 34.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(I_DESKTOP).font(ficon(18.0)).color(ACCENT));
                        ui.label(RichText::new("Desktop wallpaper").font(fb(17.0)));
                    });
                    let p = self.cfg.profile_for(Target::Desktop);
                    self.show_thumb(ui, &p, w - 34.0, &mut budget);
                    ui.horizontal(|ui| {
                        ui.label("Theme");
                        profile_combo(ui, "dt", &names, &mut self.cfg.desktop_profile);
                    });
                    segmented(ui, &mut self.cfg.desktop_mode, &[(DesktopMode::Off, "Off"), (DesktopMode::Animated, "Animated"), (DesktopMode::Still, "Still picture")]);
                    hint(
                        ui,
                        match self.cfg.desktop_mode {
                            DesktopMode::Off => "Your normal Windows wallpaper.",
                            DesktopMode::Animated => "Moves behind your icons. About 0.5% CPU, and it stops drawing while a fullscreen or maximized window hides the desktop.",
                            DesktopMode::Still => "One frame as a normal wallpaper. Nothing keeps running: zero CPU.",
                        },
                    );
                    if self.cfg.desktop_mode == DesktopMode::Animated {
                        toggle(ui, &mut self.cfg.start_with_windows, "Start with Windows");
                        toggle(ui, &mut self.cfg.pause_fullscreen, "Pause while the desktop is hidden");
                    }
                    ui.add_space(4.0);
                    if theme::primary(ui, I_CHECK, "Apply to desktop", !busy).clicked() {
                        self.apply_desktop(&ctx);
                    }
                });
            });
            // Screensaver
            ui.allocate_ui_with_layout(Vec2::new(w, 600.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                card(ui, |ui| {
                    ui.set_width(w - 34.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(I_MOON).font(ficon(18.0)).color(ACCENT));
                        ui.label(RichText::new("Screensaver").font(fb(17.0)));
                    });
                    let p = self.cfg.profile_for(Target::Screensaver);
                    self.show_thumb(ui, &p, w - 34.0, &mut budget);
                    ui.add_enabled_ui(!self.cfg.same_everywhere, |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Theme");
                            profile_combo(ui, "ss", &names, &mut self.cfg.screensaver_profile);
                        });
                    });
                    toggle(ui, &mut self.cfg.screensaver_enabled, "Use MatrixWall as the screensaver");
                    ui.horizontal(|ui| {
                        ui.label("Start after");
                        ui.add(egui::DragValue::new(&mut self.cfg.screensaver_minutes).range(1..=240).suffix(" min"));
                    });
                    toggle(ui, &mut self.cfg.screensaver_lock, "Show the sign-in screen when it ends");
                    if !system::is_installed() {
                        hint(ui, "Windows screensavers must be installed. This copies MatrixWall to your programs folder and adds Start menu and Desktop shortcuts.");
                        if theme::ghost(ui, I_SAVE, "Install MatrixWall", !busy).clicked() {
                            self.background(&ctx, |st| {
                                *st.lock().unwrap() = match crate::installer::install_quiet() {
                                    Some(_) => "MatrixWall is installed. You can uninstall it from Settings > Apps.".into(),
                                    None => "Install failed.".into(),
                                };
                            });
                        }
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if theme::primary(ui, I_CHECK, "Apply", !busy).clicked() {
                            self.apply_screensaver(&ctx);
                        }
                        if theme::ghost(ui, I_PLAY, "Try it", true).on_hover_text("Move the mouse or press a key to stop it").clicked() {
                            self.save_now();
                            system::spawn_saver_test();
                        }
                    });
                });
            });
            // Lock screen
            ui.allocate_ui_with_layout(Vec2::new(w, 600.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                card(ui, |ui| {
                    ui.set_width(w - 34.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(I_LOCK).font(ficon(18.0)).color(ACCENT));
                        ui.label(RichText::new("Lock & sign-in screen").font(fb(17.0)));
                    });
                    let p = self.cfg.profile_for(Target::Lock);
                    self.show_thumb(ui, &p, w - 34.0, &mut budget);
                    ui.add_enabled_ui(!self.cfg.same_everywhere, |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Theme");
                            profile_combo(ui, "ls", &names, &mut self.cfg.lock_profile);
                        });
                    });
                    hint(ui, "Windows only allows a still picture here, so this draws one frame of the theme. The sign-in screen shows the same picture.");
                    ui.add_space(4.0);
                    if theme::primary(ui, I_CHECK, "Set lock screen picture", !busy).clicked() {
                        self.apply_lock(&ctx, false);
                    }
                    ui.horizontal(|ui| {
                        if theme::ghost(ui, "", "Force (admin)", !busy).on_hover_text("Only if Windows refuses the normal way. Machine-wide until removed.").clicked() {
                            self.apply_lock(&ctx, true);
                        }
                        if theme::ghost(ui, "", "Remove forced", !busy).clicked() {
                            let ok = system::run_elevated("--lock-policy-off");
                            self.set_status(if ok { "Forced picture removed." } else { "Admin permission was refused." });
                        }
                    });
                });
            });
        });
    }

    fn themes(&mut self, ui: &mut egui::Ui) {
        let mut budget = 2u32;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Themes").font(fb(26.0)));
            ui.add_space(20.0);
            ui.menu_button(RichText::new("+  New theme").strong(), |ui| {
                for p in Profile::presets() {
                    if ui.button(&p.name).clicked() {
                        self.add_profile(p);
                        ui.close();
                    }
                }
            });
            if theme::ghost(ui, I_SHUFFLE, "Random theme", true).clicked() {
                let mut p = Profile { name: "Random".into(), ..Profile::default() };
                p.randomize_all();
                self.add_profile(p);
            }
        });
        hint(ui, "Click a picture to edit that theme.");
        ui.add_space(6.0);
        let card_w = 300.0;
        let mut action: Option<(usize, &str)> = None;
        ui.horizontal_wrapped(|ui| {
            for i in 0..self.cfg.profiles.len() {
                let p = self.cfg.profiles[i].clone();
                ui.allocate_ui_with_layout(Vec2::new(card_w, 300.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    card(ui, |ui| {
                        ui.set_width(card_w - 34.0);
                        if self.show_thumb(ui, &p, card_w - 34.0, &mut budget).clicked() {
                            action = Some((i, "edit"));
                        }
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&p.name).strong().size(16.0));
                            let tag = match p.style {
                                Style::Classic => "classic",
                                Style::Nerd => "nerd",
                                Style::Custom => "custom",
                            };
                            ui.label(RichText::new(tag).small().color(MUTED));
                        });
                        let mut where_used = vec![];
                        if self.cfg.desktop_profile == p.name {
                            where_used.push("desktop");
                        }
                        if self.cfg.screensaver_profile == p.name {
                            where_used.push("screensaver");
                        }
                        if self.cfg.lock_profile == p.name {
                            where_used.push("lock screen");
                        }
                        hint(ui, &if where_used.is_empty() { "not in use".to_string() } else { format!("on: {}", where_used.join(", ")) });
                        ui.horizontal(|ui| {
                            if theme::ghost(ui, I_EDIT, "Edit", true).clicked() {
                                action = Some((i, "edit"));
                            }
                            if theme::ghost(ui, I_DESKTOP, "Desktop", true).clicked() {
                                action = Some((i, "desktop"));
                            }
                            if theme::ghost(ui, I_COPY, "", true).on_hover_text("Duplicate").clicked() {
                                action = Some((i, "dup"));
                            }
                            if self.cfg.profiles.len() > 1 && theme::ghost(ui, I_DELETE, "", true).on_hover_text("Delete").clicked() {
                                action = Some((i, "del"));
                            }
                        });
                    });
                });
            }
        });
        if let Some((i, what)) = action {
            match what {
                "edit" => {
                    self.sel = i;
                    self.page = Page::Editor;
                }
                "desktop" => {
                    self.cfg.desktop_profile = self.cfg.profiles[i].name.clone();
                    self.set_status(format!("\"{}\" is now the desktop theme. Press Apply on Home if the wallpaper is off.", self.cfg.profiles[i].name));
                }
                "dup" => {
                    let p = self.cfg.profiles[i].clone();
                    self.add_profile(p);
                }
                _ => {
                    self.cfg.profiles.remove(i);
                    self.sel = 0;
                    let first = self.cfg.profiles[0].name.clone();
                    let names = self.names();
                    for n in [&mut self.cfg.desktop_profile, &mut self.cfg.screensaver_profile, &mut self.cfg.lock_profile] {
                        if !names.contains(n) {
                            *n = first.clone();
                        }
                    }
                }
            }
        }
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let sel = self.sel();
        let names = self.names();

        // ---- header: which theme, its name, its style ----
        ui.horizontal(|ui| {
            ui.label(RichText::new("Editor").font(fb(26.0)));
            ui.add_space(12.0);
            let mut pick = names[sel].clone();
            egui::ComboBox::from_id_salt("edit_pick").selected_text(&pick).width(200.0).show_ui(ui, |ui| {
                for n in &names {
                    ui.selectable_value(&mut pick, n.clone(), n);
                }
            });
            if pick != names[sel] {
                self.sel = names.iter().position(|n| *n == pick).unwrap_or(0);
                self.sel_word = None;
            }
            ui.label("Name");
            let old = self.cfg.profiles[self.sel()].name.clone();
            let mut name = old.clone();
            ui.add(egui::TextEdit::singleline(&mut name).desired_width(200.0));
            let name = name.trim().to_string();
            if name != old && !name.is_empty() && !self.cfg.profiles.iter().any(|p| p.name == name) {
                for n in [&mut self.cfg.desktop_profile, &mut self.cfg.screensaver_profile, &mut self.cfg.lock_profile] {
                    if *n == old {
                        *n = name.clone();
                    }
                }
                let s = self.sel();
                self.cfg.profiles[s].name = name;
            }
        });
        let sel = self.sel();
        ui.horizontal(|ui| {
            let p = &mut self.cfg.profiles[sel];
            ui.label(RichText::new("Style").color(SUB));
            segmented(ui, &mut p.style, &[(Style::Classic, "Classic Matrix"), (Style::Nerd, "Nerd Gamer"), (Style::Custom, "Custom: your words + art")]);
        });
        ui.add_space(6.0);

        let total = ui.available_width();
        let left_w = (total * 0.46).clamp(420.0, 700.0);
        ui.horizontal_top(|ui| {
            // ---- left: live preview + randomize ----
            ui.allocate_ui_with_layout(Vec2::new(left_w, ui.available_height()), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(left_w);
                self.preview_panel(ui, left_w);
            });
            ui.add_space(8.0);
            // ---- right: settings tabs ----
            ui.vertical(|ui| {
                segmented(ui, &mut self.tab, &[(Tab::Colors, "Colours"), (Tab::Rain, "Rain"), (Tab::Words, "Words"), (Tab::Art, "ASCII art"), (Tab::Effects, "Effects")]);
                ui.add_space(4.0);
                egui::ScrollArea::vertical().id_salt("tabscroll").auto_shrink([false, false]).show(ui, |ui| match self.tab {
                    Tab::Colors => self.tab_colors(ui),
                    Tab::Rain => self.tab_rain(ui),
                    Tab::Words => self.tab_words(ui),
                    Tab::Art => self.tab_art(ui),
                    Tab::Effects => self.tab_effects(ui),
                });
            });
        });

        // Keep the preview moving at the theme's own frame rate.
        let fps = self.cfg.profiles[self.sel()].fps.clamp(5, 60);
        ctx.request_repaint_after(Duration::from_secs_f32(1.0 / fps as f32));
    }

    fn preview_panel(&mut self, ui: &mut egui::Ui, width: f32) {
        let sel = self.sel();
        let p = self.cfg.profiles[sel].clone();
        self.update_preview(ui.ctx(), &p);
        let size = Vec2::new(width, width * 9.0 / 16.0);
        egui::Frame::new().stroke(Stroke::new(1.5, rgb(p.fg).gamma_multiply(0.6))).corner_radius(10.0).inner_margin(egui::Margin::same(2)).show(ui, |ui| {
            match &self.preview_tex {
                Some(t) => {
                    ui.add(egui::Image::new(egui::load::SizedTexture::new(t.id(), size)).corner_radius(8.0));
                }
                None => {
                    ui.allocate_exact_size(size, Sense::hover());
                }
            }
        });
        hint(ui, "Live preview: exactly what the wallpaper draws, scaled down.");
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            let p = &mut self.cfg.profiles[sel];
            if theme::primary(ui, I_SHUFFLE, "Colours", true).clicked() {
                self.undo = Some(p.clone());
                p.randomize_colors();
            }
            if theme::primary(ui, I_SHUFFLE, "Effects", true).clicked() {
                self.undo = Some(p.clone());
                p.randomize_effects();
            }
            if theme::primary(ui, I_SHUFFLE, "Everything", true).clicked() {
                self.undo = Some(p.clone());
                p.randomize_all();
            }
        });
        ui.horizontal_wrapped(|ui| {
            if theme::ghost(ui, I_UNDO, "Undo", self.undo.is_some()).clicked() {
                if let Some(u) = self.undo.take() {
                    let name = self.cfg.profiles[sel].name.clone();
                    self.cfg.profiles[sel] = Profile { name, ..u };
                }
            }
            if theme::ghost(ui, I_FULL, "Full-size preview", true).on_hover_text("A big window that follows your changes").clicked() {
                self.save_now();
                system::spawn_preview(&self.cfg.profiles[sel].name);
            }
            if theme::ghost(ui, I_DESKTOP, "Use on desktop", true).clicked() {
                self.cfg.desktop_profile = self.cfg.profiles[sel].name.clone();
                self.set_status("This theme is now the desktop theme (a running wallpaper switches within a second).");
            }
        });
    }

    fn tab_colors(&mut self, ui: &mut egui::Ui) {
        let sel = self.sel();
        let p = &mut self.cfg.profiles[sel];
        section(ui, "Colour mode");
        ui.horizontal_wrapped(|ui| {
            segmented(ui, &mut p.color_mode, &[(ColorMode::Single, "Single"), (ColorMode::Rainbow, "Rainbow"), (ColorMode::RandomColumns, "Random neon")]);
            segmented(ui, &mut p.color_mode, &[(ColorMode::NeonCycle, "Neon cycle"), (ColorMode::Gradient, "Gradient"), (ColorMode::Palette, "My palette")]);
        });
        hint(
            ui,
            match p.color_mode {
                ColorMode::Single => "Everything in the rain colour below.",
                ColorMode::Rainbow => "A rainbow drifting across the screen.",
                ColorMode::RandomColumns => "Every column, word and art piece gets its own random neon colour.",
                ColorMode::NeonCycle => "The whole screen glides through the neon colours.",
                ColorMode::Gradient => "The top colour fades into the bottom colour.",
                ColorMode::Palette => "Random picks from your own colour list below.",
            },
        );
        section(ui, "Main colours");
        color_row(ui, if p.color_mode == ColorMode::Gradient { "Top" } else { "Rain" }, &mut p.fg, NEON);
        if p.color_mode == ColorMode::Gradient {
            color_row(ui, "Bottom", &mut p.fg2, NEON);
        }
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(120.0, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(120.0);
                ui.label(RichText::new("Leading glyph").color(SUB));
            });
            toggle(ui, &mut p.auto_head, "auto (brighter rain colour)");
        });
        if !p.auto_head {
            color_row(ui, "", &mut p.head, NEON);
        }
        color_row(ui, "Background", &mut p.bg, DARK);
        if p.color_mode == ColorMode::Palette {
            section(ui, "My palette");
            let mut remove = None;
            ui.horizontal_wrapped(|ui| {
                for (i, c) in p.palette.iter_mut().enumerate() {
                    ui.color_edit_button_srgb(c);
                    if ui.small_button("✕").clicked() {
                        remove = Some(i);
                    }
                    ui.add_space(6.0);
                }
                if ui.button("+ add").clicked() {
                    p.palette.push(config::neon());
                }
                if ui.button("🎲 neon palette").clicked() {
                    p.palette = (0..5).map(|_| config::neon()).collect();
                }
            });
            if let Some(i) = remove {
                p.palette.remove(i);
            }
        }
        section(ui, "Words, art and flash words");
        hint(ui, "Give them their own colour, or leave them following the colour mode.");
        for (label, on, c) in [
            ("Falling words", &mut p.words_color_on, &mut p.words_color),
            ("ASCII art", &mut p.art_color_on, &mut p.art_color),
            ("Flash words", &mut p.flash_color_on, &mut p.flash_color),
        ] {
            toggle(ui, on, &format!("{label}: own colour"));
            if *on {
                color_row(ui, "", c, NEON);
            }
        }
    }

    fn tab_rain(&mut self, ui: &mut egui::Ui) {
        let sel = self.sel();
        let p = &mut self.cfg.profiles[sel];
        section(ui, "Motion");
        egui::Grid::new("rain").num_columns(2).spacing([18.0, 10.0]).show(ui, |ui| {
            ui.label("Speed");
            ui.add(egui::Slider::new(&mut p.speed, 0.1..=4.0));
            ui.end_row();
            ui.label("Density");
            ui.add(egui::Slider::new(&mut p.density, 0.1..=3.0));
            ui.end_row();
            ui.label("Text size");
            ui.add(egui::Slider::new(&mut p.size, 0.4..=3.0));
            ui.end_row();
            ui.label("Trail length");
            ui.add(egui::Slider::new(&mut p.trail, 0.3..=4.0));
            ui.end_row();
            ui.label("Brightness");
            ui.add(egui::Slider::new(&mut p.brightness, 0.1..=1.5));
            ui.end_row();
            ui.label("Frames / sec");
            ui.add(egui::Slider::new(&mut p.fps, 5..=60));
            ui.end_row();
        });
        hint(ui, "Frames per second: lower uses even less CPU. 20 looks smooth at about 0.5% CPU.");
        toggle(ui, &mut p.depth_layers, "3D depth (small slow rain behind, big fast rain in front)");
        section(ui, "Font");
        ui.horizontal_wrapped(|ui| {
            for f in FONTS {
                ui.selectable_value(&mut p.font, f.to_string(), f);
            }
        });
        ui.horizontal(|ui| {
            ui.label("Any installed font:");
            ui.add(egui::TextEdit::singleline(&mut p.font).desired_width(200.0));
        });
        section(ui, "Characters that fall");
        p.glyph_sets.resize(GLYPH_SETS.len(), true);
        ui.horizontal_wrapped(|ui| {
            for (i, (n, g)) in GLYPH_SETS.iter().enumerate() {
                toggle(ui, &mut p.glyph_sets[i], *n).on_hover_text(*g);
            }
        });
    }

    fn tab_words(&mut self, ui: &mut egui::Ui) {
        let sel = self.sel();
        let p = &mut self.cfg.profiles[sel];
        if p.style == Style::Classic {
            hint(ui, "Classic Matrix is rain only. Switch the style to Nerd Gamer or Custom to show words.");
        }
        section(ui, "Words");
        egui::Grid::new("words").num_columns(2).spacing([18.0, 10.0]).show(ui, |ui| {
            ui.label("How many");
            ui.add(egui::Slider::new(&mut p.words_amount, 0.0..=3.0));
            ui.end_row();
        });
        toggle(ui, &mut p.builtin_words, "Built-in nerd words (gamer, Hitchhiker's, programmer jokes, generated loot / hex / maths)");
        toggle(ui, &mut p.flashes, "Big flash words now and then");
        section(ui, "Your words and sentences");
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.new_word).hint_text("type a word or sentence and press Enter").desired_width(380.0));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if (enter || ui.button("Add").clicked()) && !self.new_word.trim().is_empty() {
                p.words.push(self.new_word.trim().to_string());
                self.new_word.clear();
                r.request_focus();
            }
        });
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            for (i, w) in p.words.iter().enumerate() {
                let selected = self.sel_word == Some(i);
                egui::Frame::new()
                    .fill(if selected { ACCENT_DIM } else { Color32::from_rgb(24, 36, 29) })
                    .corner_radius(12.0)
                    .inner_margin(egui::Margin::symmetric(10, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui.add(egui::Label::new(RichText::new(w).color(rgb(p.fg))).sense(Sense::click())).clicked() {
                                self.sel_word = if selected { None } else { Some(i) };
                            }
                            if ui.small_button("✕").on_hover_text("Remove").clicked() {
                                remove = Some(i);
                            }
                        });
                    });
            }
            if p.words.is_empty() {
                hint(ui, "No words yet.");
            }
        });
        if !p.words.is_empty() {
            hint(ui, "Click a word, then press X (or Delete) to remove it, or click its ✕.");
        }
        if let Some(i) = remove {
            p.words.remove(i);
            self.sel_word = None;
        }
        if let Some(i) = self.sel_word {
            let typing = ui.ctx().egui_wants_keyboard_input();
            if !typing && ui.input(|inp| inp.key_pressed(Key::X) || inp.key_pressed(Key::Delete)) && i < p.words.len() {
                p.words.remove(i);
                self.sel_word = None;
            }
        }
    }

    fn tab_art(&mut self, ui: &mut egui::Ui) {
        let sel = self.sel();
        let p = &mut self.cfg.profiles[sel];
        if p.style == Style::Classic {
            hint(ui, "Classic Matrix is rain only. Switch the style to Nerd Gamer or Custom to show ASCII art.");
        }
        section(ui, "ASCII art");
        egui::Grid::new("art").num_columns(2).spacing([18.0, 10.0]).show(ui, |ui| {
            ui.label("How many");
            ui.add(egui::Slider::new(&mut p.art_amount, 0.0..=3.0));
            ui.end_row();
        });
        toggle(ui, &mut p.builtin_art, "Built-in ASCII art");
        toggle(ui, &mut p.art_rotation, "Random rotation (sometimes tilted or sideways)");
        p.art_intros.resize(6, true);
        p.art_outros.resize(6, true);
        ui.label("Ways in:");
        ui.horizontal_wrapped(|ui| {
            for (i, n) in ART_INTROS.iter().enumerate() {
                toggle(ui, &mut p.art_intros[i], *n);
            }
        });
        ui.label("Ways out:");
        ui.horizontal_wrapped(|ui| {
            for (i, n) in ART_OUTROS.iter().enumerate() {
                toggle(ui, &mut p.art_outros[i], *n);
            }
        });

        section(ui, "Your ASCII art");
        // Enter saves the art; Shift+Enter makes a new line.
        let mut add_art = None;
        if self.art_focused && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) && !art_lines(&self.art_input).is_empty() {
            add_art = Some(self.art_input.clone());
            self.art_input.clear();
        }
        let r = ui.add(
            egui::TextEdit::multiline(&mut self.art_input)
                .code_editor()
                .desired_rows(6)
                .desired_width(f32::INFINITY)
                .hint_text("Paste ASCII art here and press Enter to save it (Shift+Enter = new line)"),
        );
        self.art_focused = r.has_focus();
        ui.horizontal(|ui| {
            if theme::ghost(ui, I_SAVE, "Save art", true).clicked() && !art_lines(&self.art_input).is_empty() {
                add_art = Some(self.art_input.clone());
                self.art_input.clear();
            }
            if !p.art.is_empty() {
                hint(ui, "Click a square to turn it on/off, its ✕ removes it.");
            }
        });
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            for (i, a) in p.art.iter_mut().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(96.0), Sense::click());
                let fg = if a.enabled { rgb(if p.art_color_on { p.art_color } else { p.fg }) } else { Color32::from_gray(70) };
                paint_art_tile(ui, rect, &a.text, fg, rgb(p.bg).lerp_to_gamma(Color32::from_gray(20), 0.5));
                let border = if a.enabled { Stroke::new(1.5, fg.gamma_multiply(0.7)) } else { Stroke::new(1.0, Color32::from_gray(60)) };
                ui.painter().rect_stroke(rect, 6.0, border, egui::StrokeKind::Inside);
                let x = egui::Rect::from_min_size(rect.right_top() + Vec2::new(-20.0, 2.0), Vec2::splat(18.0));
                let xr = ui.interact(x, ui.make_persistent_id(("artx", i)), Sense::click());
                ui.painter().rect_filled(x, 9.0, if xr.hovered() { Color32::from_rgb(170, 30, 30) } else { Color32::from_black_alpha(160) });
                ui.painter().text(x.center(), egui::Align2::CENTER_CENTER, "✕", FontId::proportional(11.0), Color32::WHITE);
                if xr.clicked() {
                    remove = Some(i);
                } else if resp.clicked() {
                    a.enabled = !a.enabled;
                }
                let text = a.text.clone();
                resp.on_hover_ui(|ui| {
                    ui.label(RichText::new(art_lines(&text).join("\n")).monospace().size(9.0));
                });
            }
        });
        if let Some(i) = remove {
            p.art.remove(i);
        }
        if let Some(t) = add_art {
            p.art.push(ArtItem { text: t, enabled: true });
        }
    }

    fn tab_effects(&mut self, ui: &mut egui::Ui) {
        let sel = self.sel();
        let p = &mut self.cfg.profiles[sel];
        section(ui, "Neon effects");
        egui::Grid::new("fx").num_columns(2).spacing([18.0, 10.0]).show(ui, |ui| {
            ui.label("Neon glow");
            ui.add(egui::Slider::new(&mut p.glow, 0.0..=1.0));
            ui.end_row();
        });
        toggle(ui, &mut p.pulse, "Pulse (the brightness breathes)");
        toggle(ui, &mut p.glitch, "Glitch bursts (neon bars and garbage glyphs now and then)");
        toggle(ui, &mut p.scanlines, "CRT scanlines");
        toggle(ui, &mut p.sparkles, "Sparkles (little twinkling stars)");
        section(ui, "Auto-shuffle");
        ui.horizontal(|ui| {
            ui.label("New random colours and effects every");
            ui.add(egui::DragValue::new(&mut p.shuffle_minutes).range(0..=240).suffix(" min"));
        });
        hint(ui, "0 = off. Your words, art and speed stay as they are; only the look changes.");
        section(ui, "Randomize now");
        ui.horizontal(|ui| {
            if theme::ghost(ui, I_SHUFFLE, "Colours", true).clicked() {
                self.undo = Some(p.clone());
                p.randomize_colors();
            }
            if theme::ghost(ui, I_SHUFFLE, "Effects", true).clicked() {
                self.undo = Some(p.clone());
                p.randomize_effects();
            }
            if theme::ghost(ui, I_SHUFFLE, "Everything", true).clicked() {
                self.undo = Some(p.clone());
                p.randomize_all();
            }
        });
        hint(ui, "Glow, sparkles and glitches cost a little more drawing; scanlines are free.");
    }

    fn help(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Help").font(fb(26.0)));
        ui.add_space(6.0);
        let ctx = ui.ctx().clone();
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            theme::section(ui, "Updates", &format!("MatrixWall {}", crate::update::VERSION));
            use crate::update::Status;
            let st = self.upd.lock().unwrap().clone();
            hint(
                ui,
                &match &st {
                    Status::Idle => "MatrixWall can update itself from its GitHub releases.".to_string(),
                    Status::Checking => "Checking GitHub for a newer version…".to_string(),
                    Status::UpToDate => "You have the newest version.".to_string(),
                    Status::Downloading(v) => format!("Downloading version {v}…"),
                    Status::Ready(v) => format!("Version {v} is downloaded and checked. Restart to use it (the wallpaper restarts too)."),
                    Status::Failed(e) => format!("Could not check for updates: {e}"),
                },
            );
            ui.horizontal(|ui| {
                if let Status::Ready(_) = st {
                    if theme::primary(ui, I_PLAY, "Restart to update", true).clicked() && crate::update::apply_and_restart() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                let busy = matches!(st, Status::Checking | Status::Downloading(_));
                if theme::ghost(ui, I_SHUFFLE, "Check for updates", !busy).clicked() {
                    self.check_updates(&ctx);
                }
                toggle(ui, &mut self.cfg.auto_update, "Check automatically when MatrixWall opens");
            });
            hint(ui, "Downloads come only from this program's GitHub releases and are checked against a SHA-256 fingerprint before anything is replaced.");
        });
        ui.add_space(10.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            section(ui, "How light it is");
            ui.label("The animated wallpaper draws on the graphics card at 20 frames a second (you can lower it), uses about 0.5% CPU, and draws nothing at all while a fullscreen or maximized window hides the desktop. The still-picture mode keeps nothing running.");
            section(ui, "Lock and sign-in screen");
            ui.label("Windows only shows still pictures there, so MatrixWall draws one frame of your theme. The sign-in screen uses the lock screen picture when \"Show the lock screen background picture on the sign-in screen\" is on in Windows Settings.");
            section(ui, "Where things are kept");
            ui.label(format!("Settings: {}", config::config_path().display()));
            ui.label(format!("Program: {}", system::install_dir().display()));
            section(ui, "Turning it off / removing it");
            ui.label("Home > Desktop > Off, and untick the screensaver. To remove the program: Windows Settings > Apps > Installed apps > MatrixWall > Uninstall (when installed with the setup).");
            section(ui, "Keyboard");
            ui.label("Words: type and press Enter. Click a word and press X to remove it.");
            ui.label("ASCII art: paste and press Enter to save (Shift+Enter for a new line).");
            ui.label("Preview window: Esc closes it.");
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        egui::Panel::left("nav").exact_size(240.0).resizable(false).frame(egui::Frame::new().fill(PANEL)).show(ui, |ui| {
            ui.set_min_height(ui.available_height());
            self.nav(ui);
        });
        egui::Panel::bottom("status").frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(18, 9)).stroke(Stroke::new(1.0, LINE))).show(ui, |ui| {
            let s = self.status.lock().unwrap().clone();
            ui.horizontal(|ui| {
                if *self.busy.lock().unwrap() {
                    ui.spinner();
                }
                ui.label(RichText::new(if s.is_empty() { "Changes save by themselves. A running wallpaper updates within a second.".to_string() } else { s }).color(MUTED));
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::same(24))).show(ui, |ui| {
            theme::dot_grid(ui.painter(), ui.max_rect().expand(24.0));
            match self.page {
                Page::Editor => self.editor(ui),
                page => {
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match page {
                        Page::Home => self.home(ui),
                        Page::Themes => self.themes(ui),
                        _ => self.help(ui),
                    });
                }
            }
        });

        // Save shortly after the last change.
        if self.cfg != self.saved {
            let t = *self.changed_at.get_or_insert_with(Instant::now);
            if t.elapsed().as_millis() > 300 {
                self.save_now();
            } else {
                ctx.request_repaint_after(Duration::from_millis(320));
            }
        }
        if *self.busy.lock().unwrap() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        // Self-healing: the desktop is set to Animated but the wallpaper is not
        // running (it crashed, or something stopped it): start it again.
        if self.saved.desktop_mode == DesktopMode::Animated && !*self.busy.lock().unwrap() && self.running.0.elapsed() > Duration::from_secs(2) {
            if !self.wallpaper_running() {
                system::start_wallpaper();
                self.running = (Instant::now() + Duration::from_secs(3), true);
            }
        }
        ctx.request_repaint_after(Duration::from_secs(2));
        // Keep the thumbnail cache small (old versions of edited themes).
        if self.thumb_tex.len() > 64 {
            self.thumb_tex.clear();
        }
    }
}
