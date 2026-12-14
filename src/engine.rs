// The animation. It only decides WHAT to draw; a Canvas (Direct2D, see
// render.rs) does the drawing. Speeds are written per 60 fps frame like the
// Star Hub original and scaled by `k = 60 / fps`, so a 20 fps wallpaper moves
// at the same speed as a 60 fps one, it just draws a third as often.

use crate::config::{hsv, lighten, ColorMode, Profile, Style};
use crate::content::{ART, GLYPH_SETS, WORDS};

pub type Rgb = [u8; 3];

pub trait Canvas {
    /// Rotate everything drawn after this by `deg` degrees around (cx, cy); 0 resets.
    fn transform(&mut self, deg: f32, cx: f32, cy: f32);
    /// Font family for the text that follows.
    fn set_font(&mut self, family: &str);
    fn fill(&mut self, c: Rgb, a: f32);
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgb, a: f32);
    fn text(&mut self, s: &str, px: f32, bold: bool, x: f32, y: f32, c: Rgb, a: f32);
}

fn rnd() -> f32 {
    fastrand::f32()
}
fn pick<T: Clone>(v: &[T]) -> T {
    v[fastrand::usize(..v.len())].clone()
}
/// Chance that something with per-60fps-frame probability `p` happens in a
/// frame that stands for `k` such frames.
fn chance(p: f32, k: f32) -> bool {
    rnd() < 1.0 - (1.0 - p.clamp(0.0, 1.0)).powf(k)
}
fn hex(n: usize) -> String {
    (0..n).map(|_| b"0123456789ABCDEF"[fastrand::usize(..16)] as char).collect()
}
fn lerp(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

fn generated() -> String {
    let p = |a: &[&str]| pick(a).to_string();
    match fastrand::usize(..14) {
        0 => format!("0x{}", hex(8)),
        1 => (0..8).map(|_| if fastrand::bool() { '1' } else { '0' }).collect(),
        2 => format!("LVL {}", 1 + fastrand::u32(..99)),
        3 => format!("XP +{}", fastrand::u32(100..9100)),
        4 => format!("-{} HP", fastrand::u32(1..1000)),
        5 => {
            let (a, b) = (fastrand::u32(2..14), fastrand::u32(2..14));
            format!("{a} x {b} = {}", a * b)
        }
        6 => format!(
            "{} {} OF {}",
            p(&["+1", "+2", "+3", "+5"]),
            p(&["SWORD", "TOWEL", "KEYBOARD", "RUBBER DUCK", "BABEL FISH", "SPOON", "CAPE"]),
            p(&["DEBUGGING", "IMPROBABILITY", "LAG", "REFACTORING", "PANIC", "SNACKS", "VIM"])
        ),
        7 => format!("PING {}ms", fastrand::u32(..400)),
        8 => format!("FPS {}", p(&["30", "42", "60", "144", "240", "9001"])),
        9 => format!("PLAYER_{} WAS FRAGGED", hex(4)),
        10 => format!(
            "{} {}",
            p(&["[OK]", "[WARN]", "[ERR]", "[INFO]"]),
            p(&["towel located", "reticulating splines", "compiling shaders", "summoning boss", "calculating answer", "feeding babel fish", "brewing coffee"])
        ),
        11 => format!("{:.1}% IMPROBABLE", rnd() * 100.0),
        12 => format!("PID {}", fastrand::u32(..65535)),
        _ => format!("$ {}", p(&["ls -la", "make", "npm i", "cargo build", "git blame", "whoami", "cat towel.txt", "echo 42"])),
    }
}

const FLASH_WORDS: &[&str] = &[
    "DON'T PANIC", "42", "GG", "LEVEL UP", "CRIT!", "GAME OVER", "PWNED", "ACCESS GRANTED", "TOWEL", "RESPAWN", "NAT 20",
    "HACK THE PLANET", "MOSTLY HARMLESS", "1UP", "COMBO!", "BOSS INCOMING", "SEGFAULT", "0x2A",
];

/// Turn pasted ASCII art into clean lines: tabs to spaces, no trailing
/// spaces, no blank lines above or below.
pub fn art_lines(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text.replace('\t', "    ").lines().map(|l| l.trim_end().to_string()).collect();
    while lines.first().is_some_and(|l| l.is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    // Strip the common left indent so the art is not shifted right.
    let indent = lines.iter().filter(|l| !l.is_empty()).map(|l| l.len() - l.trim_start().len()).min().unwrap_or(0);
    lines.iter().map(|l| l.chars().skip(indent).collect()).collect()
}

/// Width of one monospace character, as a share of its size.
const CW: f32 = 0.55;

struct Layer {
    size: f32,
    speed: f32,
    alpha: f32,
}

struct Column {
    layer: usize,
    x: f32,
    y: f32,
    last_row: i32,
    set: usize,
    v: f32,
    head: Option<char>,
    tint: Rgb,
}

#[derive(Clone, Copy, PartialEq)]
enum WordKind {
    /// Letters stacked vertically, falling like the rain.
    Fall,
    /// A horizontal word sinking slowly.
    Drift,
    /// A horizontal word sliding sideways across the screen.
    Slide,
}

struct Word {
    text: Vec<char>,
    full: String,
    kind: WordKind,
    size: f32,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    wobble: f32,
    alpha: f32,
    tint: Rgb,
}

struct Art {
    lines: Vec<Vec<char>>,
    size: f32,
    x: f32,
    y: f32,
    t: f32,
    life: f32,
    drift: f32,
    intro: u8,
    outro: u8,
    intro_len: f32,
    angle: f32,
    /// Per visible character: a random delay and a direction away from the centre.
    fx: Vec<(f32, f32, f32)>,
    total: usize,
    tint: Rgb,
}

struct Flash {
    text: String,
    size: f32,
    x: f32,
    y: f32,
    t: f32,
    life: f32,
    tint: Rgb,
}

pub struct Scene {
    /// The theme as saved (what the caller compares against).
    base: Profile,
    /// The theme as drawn (auto-shuffle changes its colours and effects).
    p: Profile,
    w: f32,
    h: f32,
    scale: f32,
    layers: Vec<Layer>,
    cols: Vec<Column>,
    sets: Vec<Vec<char>>,
    scramble: Vec<char>,
    words: Vec<Word>,
    arts: Vec<Art>,
    flashes: Vec<Flash>,
    word_pool: Vec<String>,
    use_generated: bool,
    art_pool: Vec<Vec<Vec<char>>>,
    flash_pool: Vec<String>,
    frame: f32,
    next_shuffle: f32,
    glitch_t: f32,
    cleared: bool,
}

impl Scene {
    pub fn new(p: &Profile, w: f32, h: f32, dpi_scale: f32) -> Scene {
        let scale = (dpi_scale * p.size).max(0.2);
        let layers = if p.depth_layers {
            vec![
                Layer { size: 11.0 * scale, speed: 0.25, alpha: 0.35 },
                Layer { size: 15.0 * scale, speed: 0.45, alpha: 0.6 },
                Layer { size: 20.0 * scale, speed: 0.7, alpha: 0.85 },
            ]
        } else {
            vec![Layer { size: 16.0 * scale, speed: 0.5, alpha: 0.95 }]
        };
        let mut sets: Vec<Vec<char>> = GLYPH_SETS
            .iter()
            .enumerate()
            .filter(|(i, _)| p.glyph_sets.get(*i).copied().unwrap_or(true))
            .map(|(_, (_, g))| g.chars().collect())
            .collect();
        if sets.is_empty() {
            sets.push(GLYPH_SETS[0].1.chars().collect());
        }
        if p.style == Style::Classic {
            // One mixed pool: classic columns change glyph family freely.
            sets = vec![sets.concat()];
        }
        let scramble: Vec<char> = format!("{}{}", GLYPH_SETS[0].1, GLYPH_SETS[5].1).chars().collect();

        let customs: Vec<String> = p.words.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        let mut word_pool = Vec::new();
        let mut art_pool: Vec<Vec<Vec<char>>> = Vec::new();
        let mut flash_pool = Vec::new();
        let mut use_generated = false;
        if p.style != Style::Classic {
            let (builtin_w, builtin_a) = (p.builtin_words, p.builtin_art);
            if builtin_w {
                word_pool.extend(WORDS.iter().map(|s| s.to_string()));
                flash_pool.extend(FLASH_WORDS.iter().map(|s| s.to_string()));
                use_generated = true;
            }
            word_pool.extend(customs.iter().cloned());
            // Your own words show up more often than the big built-in list.
            if builtin_w && !customs.is_empty() {
                for _ in 0..(WORDS.len() / customs.len().max(1) / 3) {
                    word_pool.extend(customs.iter().cloned());
                }
            }
            flash_pool.extend(customs.iter().filter(|s| s.chars().count() <= 18).cloned());
            if builtin_a {
                art_pool.extend(ART.iter().map(|a| a.iter().map(|l| l.chars().collect()).collect()));
            }
            for a in p.art.iter().filter(|a| a.enabled) {
                let lines = art_lines(&a.text);
                if !lines.is_empty() {
                    let art: Vec<Vec<char>> = lines.iter().map(|l| l.chars().collect()).collect();
                    // Custom art turns up more often too.
                    for _ in 0..if builtin_a { 4 } else { 1 } {
                        art_pool.push(art.clone());
                    }
                }
            }
        }

        let mut s = Scene {
            base: p.clone(),
            p: p.clone(),
            w,
            h,
            scale,
            layers,
            cols: vec![],
            sets,
            scramble,
            words: vec![],
            arts: vec![],
            flashes: vec![],
            word_pool,
            use_generated,
            art_pool,
            flash_pool,
            frame: 0.0,
            next_shuffle: p.shuffle_minutes as f32 * 3600.0,
            glitch_t: 0.0,
            cleared: false,
        };
        s.reseed();
        s
    }

    pub fn profile(&self) -> &Profile {
        &self.base
    }

    /// Start again from a plain background (new GPU target, new colours).
    pub fn clear(&mut self) {
        self.cleared = false;
    }

    // ----- colours -----

    /// A colour for a new column / word / art piece (used by the per-item modes).
    fn new_tint(&self) -> Rgb {
        match self.p.color_mode {
            ColorMode::RandomColumns => hsv(rnd() * 360.0, 0.9, 1.0),
            ColorMode::Palette if !self.p.palette.is_empty() => pick(&self.p.palette),
            _ => self.p.fg,
        }
    }

    /// The colour of something at (x, y) that was given `tint` when it appeared.
    fn color(&self, tint: Rgb, x: f32, y: f32) -> Rgb {
        match self.p.color_mode {
            ColorMode::Single => self.p.fg,
            ColorMode::Rainbow => hsv((x / self.w.max(1.0)) * 360.0 + self.frame * 0.3, 0.85, 1.0),
            ColorMode::RandomColumns | ColorMode::Palette => tint,
            ColorMode::NeonCycle => {
                // Glide through the neon list, a few seconds per colour.
                let n = crate::config::NEON.len() - 1;
                let t = self.frame / 240.0;
                let i = t.floor() as usize;
                lerp(crate::config::NEON[i % n].0, crate::config::NEON[(i + 1) % n].0, t.fract())
            }
            ColorMode::Gradient => lerp(self.p.fg, self.p.fg2, y / self.h.max(1.0)),
        }
    }

    /// The bright leading-glyph colour for a base colour.
    fn head(&self, c: Rgb) -> Rgb {
        if self.p.auto_head { lighten(c) } else { self.p.head }
    }

    /// Text with an optional neon glow (soft copies around it).
    fn glow_text(&self, c: &mut dyn Canvas, s: &str, px: f32, bold: bool, x: f32, y: f32, col: Rgb, a: f32) {
        let g = self.p.glow.clamp(0.0, 1.0);
        if g > 0.01 {
            let r = 1.0 + px * 0.07 * g;
            for (dx, dy) in [(-r, 0.0), (r, 0.0), (0.0, -r), (0.0, r)] {
                c.text(s, px, bold, x + dx, y + dy, col, a * 0.22 * g);
            }
        }
        c.text(s, px, bold, x, y, col, a);
    }

    // ----- still pictures -----

    /// For still pictures: draw one piece of art fully decoded, so the
    /// picture shows what the theme is about. Custom art wins over built-in.
    pub fn paint_showcase(&mut self, c: &mut dyn Canvas) {
        if self.p.style == Style::Classic || self.art_pool.is_empty() {
            return;
        }
        let custom: Vec<Vec<String>> = self.p.art.iter().filter(|a| a.enabled).map(|a| art_lines(&a.text)).filter(|l| !l.is_empty()).collect();
        let lines: Vec<Vec<char>> = if !custom.is_empty() {
            pick(&custom).iter().map(|l| l.chars().collect()).collect()
        } else {
            pick(&self.art_pool)
        };
        let cols = lines.iter().map(|l| l.len()).max().unwrap_or(1).max(1) as f32;
        let rows = lines.len().max(1) as f32;
        let size = (16.0 * self.scale).min(self.h * 0.5 / (rows * 1.15)).min(self.w * 0.5 / (cols * CW)).max(4.0);
        let (bw, bh) = (cols * size * CW, rows * size * 1.15);
        let x = (self.w * (0.15 + rnd() * 0.7) - bw / 2.0).clamp(10.0, (self.w - bw - 10.0).max(10.0));
        let y = (self.h * (0.2 + rnd() * 0.6) - bh / 2.0).clamp(10.0, (self.h - bh - 10.0).max(10.0));
        c.rect(x - 6.0, y - 4.0, bw + 12.0, bh + 8.0, self.p.bg, 0.6);
        let tint = self.new_tint();
        let col = if self.p.art_color_on { self.p.art_color } else { self.head(self.color(tint, x, y)) };
        for (row, l) in lines.iter().enumerate() {
            let s: String = l.iter().collect();
            self.glow_text(c, &s, size, true, x, y + row as f32 * size * 1.15, col, 0.95 * self.p.brightness.clamp(0.05, 1.5));
        }
    }

    fn reseed(&mut self) {
        self.cols.clear();
        let classic = self.p.style == Style::Classic;
        for li in 0..self.layers.len() {
            let (size, speed) = (self.layers[li].size, self.layers[li].speed);
            let n = if classic || self.layers.len() == 1 {
                (self.w / size * 0.9 * self.p.density) as usize
            } else {
                (self.w / size / if size > 15.0 * self.scale { 3.0 } else { 1.6 } * self.p.density) as usize
            };
            for i in 0..n {
                let x = if self.layers.len() == 1 { (i as f32 / 0.9) * size } else { rnd() * self.w };
                let y = rnd() * -self.h / size;
                let tint = self.new_tint();
                self.cols.push(Column {
                    layer: li,
                    x,
                    y,
                    last_row: y.floor() as i32,
                    set: fastrand::usize(..self.sets.len()),
                    v: speed * (0.6 + rnd() * 0.8),
                    head: None,
                    tint,
                });
            }
        }
    }

    /// Auto-shuffle: new random colours and effects, same words and art.
    fn shuffle(&mut self) {
        self.p.randomize_colors();
        self.p.randomize_effects();
        for i in 0..self.cols.len() {
            self.cols[i].tint = self.new_tint();
        }
    }

    /// Drawn on top of the finished frame (not into the fading layer).
    pub fn overlay(&self, c: &mut dyn Canvas) {
        if self.p.scanlines {
            let step = (3.0 * self.scale.max(0.5)).max(2.0);
            let mut y = 0.0;
            while y < self.h {
                c.rect(0.0, y, self.w, (step / 3.0).max(1.0), [0, 0, 0], 0.28);
                y += step;
            }
        }
    }

    pub fn has_overlay(&self) -> bool {
        self.p.scanlines
    }

    /// Advance one drawn frame and draw it. Call at `p.fps` frames a second.
    pub fn frame(&mut self, c: &mut dyn Canvas) {
        let k = 60.0 / self.p.fps.clamp(5, 60) as f32;
        let mv = k * self.p.speed;
        self.frame += k;
        if self.p.shuffle_minutes > 0 && self.frame >= self.next_shuffle {
            self.next_shuffle = self.frame + self.p.shuffle_minutes as f32 * 3600.0;
            self.shuffle();
        }
        let mut bright = self.p.brightness.clamp(0.05, 1.5);
        if self.p.pulse {
            bright *= 0.72 + 0.28 * (self.frame * 0.035).sin().abs();
        }
        let (w, h, bg) = (self.w, self.h, self.p.bg);
        c.set_font(&self.p.font);

        if !self.cleared {
            c.fill(bg, 1.0);
            self.cleared = true;
        }
        // The fade trail: cover the last frame with the background colour.
        let base = (0.07 / self.p.trail.max(0.2)).min(0.9);
        c.fill(bg, 1.0 - (1.0 - base).powf(k));

        // 1) rain
        for i in 0..self.cols.len() {
            let (size, alpha) = (self.layers[self.cols[i].layer].size, self.layers[self.cols[i].layer].alpha);
            let x = self.cols[i].x;
            let fg = self.color(self.cols[i].tint, x, self.cols[i].y * size);
            let hi = self.head(fg);
            let glow = self.p.glow > 0.01;
            let col = &mut self.cols[i];
            col.y += col.v * mv;
            let row = col.y.floor() as i32;
            let set = &self.sets[col.set];
            let from = (col.last_row + 1).max(row - 6);
            let mut buf = [0u8; 4];
            if row > col.last_row {
                // The head moves on: repaint where it was in the rain colour,
                // so the trail is coloured and only the leading glyph is bright.
                if let Some(ch) = col.head.take() {
                    c.text(ch.encode_utf8(&mut buf), size, false, x, col.last_row as f32 * size, fg, (alpha + 0.2).min(1.0) * bright);
                }
            }
            // Draw every row the head crossed, so low fps leaves no gaps.
            for r in from..=row {
                let ch = set[fastrand::usize(..set.len())];
                let y = r as f32 * size;
                if y < -size || y > h {
                    continue;
                }
                if r == row {
                    col.head = Some(ch);
                    let s = ch.encode_utf8(&mut buf);
                    if glow {
                        let g = self.p.glow.clamp(0.0, 1.0);
                        let rr = 1.0 + size * 0.07 * g;
                        for (dx, dy) in [(-rr, 0.0), (rr, 0.0), (0.0, -rr), (0.0, rr)] {
                            c.text(s, size, false, x + dx, y + dy, hi, 0.22 * g * bright);
                        }
                    }
                    c.text(s, size, false, x, y, hi, (alpha + 0.3).min(1.0) * bright);
                } else {
                    c.text(ch.encode_utf8(&mut buf), size, false, x, y, fg, alpha * bright);
                }
            }
            if row > col.last_row && self.layers.len() > 1 && rnd() < 0.3 {
                let ch = set[fastrand::usize(..set.len())];
                c.text(ch.encode_utf8(&mut buf), size, false, x, (row - 1) as f32 * size, fg, alpha * bright);
            }
            col.last_row = col.last_row.max(row);
            if row as f32 * size > h + size * 4.0 && chance(0.03, k) {
                col.y = rnd() * -20.0;
                col.last_row = col.y.floor() as i32;
                if self.layers.len() > 1 {
                    col.x = rnd() * w;
                }
                col.set = fastrand::usize(..self.sets.len());
                col.v = self.layers[col.layer].speed * (0.6 + rnd() * 0.8);
                col.head = None;
                let t = self.new_tint();
                self.cols[i].tint = t;
            }
        }

        // sparkles: bright little stars that twinkle and fade with the trail
        if self.p.sparkles {
            let n = (w * h / 400_000.0 * k).max(1.0) as usize;
            for _ in 0..n {
                if rnd() < 0.5 {
                    let size = (8.0 + rnd() * 10.0) * self.scale;
                    let star = pick(&["✦", "✧", "·", "+", "*", "⋆"]);
                    let tint = self.new_tint();
                    let col = self.head(self.color(tint, rnd() * w, rnd() * h));
                    c.text(star, size, false, rnd() * w, rnd() * h, col, 0.9 * bright);
                }
            }
        }

        // glitch bursts: neon bars and garbage glyphs for a moment
        if self.p.glitch {
            if self.glitch_t <= 0.0 && chance(0.003, k) {
                self.glitch_t = 8.0 + rnd() * 14.0;
            }
            if self.glitch_t > 0.0 {
                self.glitch_t -= k;
                for _ in 0..2 + fastrand::usize(..4) {
                    let bh = (2.0 + rnd() * 14.0) * self.scale;
                    let bx = if rnd() < 0.5 { 0.0 } else { rnd() * w * 0.6 };
                    c.rect(bx, rnd() * h, w - bx, bh, hsv(rnd() * 360.0, 1.0, 1.0), 0.12 + rnd() * 0.25);
                }
                for _ in 0..6 {
                    let size = (14.0 + rnd() * 26.0) * self.scale;
                    let ch = self.scramble[fastrand::usize(..self.scramble.len())];
                    let mut buf = [0u8; 4];
                    c.text(ch.encode_utf8(&mut buf), size, true, rnd() * w, rnd() * h, hsv(rnd() * 360.0, 0.9, 1.0), 0.8 * bright);
                }
            }
        }

        if self.p.style == Style::Classic {
            return;
        }
        let s = self.scale;

        // 2) words: vertical ones fall, horizontal ones sink or slide sideways
        let wa = self.p.words_amount.max(0.0);
        let have_words = !self.word_pool.is_empty() || self.use_generated;
        // A short word list fills the screen with copies: fewer at once then.
        let max_words = if self.use_generated { 26.0 * wa } else { (26.0 * wa).min(3.0 + self.word_pool.len() as f32 * 2.0) };
        if have_words && (self.words.len() as f32) < max_words && chance(0.09 * wa, k) {
            let text = if self.use_generated && (self.word_pool.is_empty() || rnd() < 0.3) { generated() } else { pick(&self.word_pool) };
            let chars: Vec<char> = text.chars().collect();
            let size = pick(&[12.0, 13.0, 14.0, 16.0, 18.0, 22.0]) * s;
            let tw = chars.len() as f32 * size * CW;
            let r = rnd();
            let kind = if r < 0.4 && chars.len() <= 22 {
                WordKind::Fall
            } else if r < 0.72 {
                WordKind::Drift
            } else {
                WordKind::Slide
            };
            let (x, y, vx, vy) = match kind {
                WordKind::Fall => (rnd() * (w - size).max(10.0), -size * chars.len() as f32, 0.0, 0.8 + rnd() * 2.2),
                WordKind::Drift => (rnd() * (w - tw).max(10.0), -size, (rnd() - 0.5) * 0.3, 0.15 + rnd() * 0.45),
                WordKind::Slide => {
                    let from_left = fastrand::bool();
                    let v = 0.8 + rnd() * 3.2;
                    (if from_left { -tw } else { w }, rnd() * (h - size).max(10.0), if from_left { v } else { -v }, (rnd() - 0.5) * 0.15)
                }
            };
            let tint = self.new_tint();
            self.words.push(Word { kind, size, x, y, vx, vy, wobble: rnd() * 6.28, alpha: 0.45 + rnd() * 0.5, full: text, text: chars, tint });
        }
        let mut i = 0;
        while i < self.words.len() {
            let (x0, y0, tint) = (self.words[i].x, self.words[i].y, self.words[i].tint);
            let base_c = if self.p.words_color_on { self.p.words_color } else { self.color(tint, x0, y0) };
            let hi = self.head(base_c);
            let wd = &mut self.words[i];
            wd.wobble += 0.03 * k;
            let wob = wd.wobble.sin() * 2.0 * s;
            let (col, a) = if rnd() < 0.04 { (hi, 0.95) } else { (base_c, wd.alpha) };
            let (kind, size, x, y) = (wd.kind, wd.size, wd.x, wd.y);
            let text = std::mem::take(&mut wd.text);
            let full = std::mem::take(&mut wd.full);
            match kind {
                WordKind::Fall => {
                    let mut buf = [0u8; 4];
                    for (j, ch) in text.iter().enumerate() {
                        c.text(ch.encode_utf8(&mut buf), size, true, x + wob, y + j as f32 * size, col, a * bright);
                    }
                }
                WordKind::Drift => self.glow_text(c, &full, size, true, x + wob, y, col, a * bright),
                WordKind::Slide => self.glow_text(c, &full, size, true, x, y + wob, col, a * bright),
            }
            let wd = &mut self.words[i];
            wd.text = text;
            wd.full = full;
            wd.x += wd.vx * mv;
            wd.y += wd.vy * mv;
            let tw = wd.text.len() as f32 * wd.size * CW;
            let gone = match wd.kind {
                WordKind::Slide => wd.x < -tw - 20.0 || wd.x > w + 20.0,
                _ => wd.y > h + 10.0,
            };
            if gone {
                self.words.swap_remove(i);
            } else {
                i += 1;
            }
        }

        // 3) ASCII art: a random way in, a hold, a random way out; sometimes tilted
        let aa = self.p.art_amount.max(0.0);
        let max_arts = (3.0 * aa).round().max(if aa > 0.0 { 1.0 } else { 0.0 }) as usize;
        let first = self.frame >= 60.0 && self.frame - k < 60.0;
        if !self.art_pool.is_empty() && self.arts.len() < max_arts && (first || chance(0.012 * aa, k)) {
            self.spawn_art();
        }
        let mut i = 0;
        while i < self.arts.len() {
            self.draw_art(c, i, k, bright);
            if self.arts[i].t >= self.arts[i].life {
                self.arts.swap_remove(i);
            } else {
                i += 1;
            }
        }

        // 4) big flash words, now and then
        if self.p.flashes && !self.flash_pool.is_empty() && self.flashes.is_empty() && chance(0.004, k) {
            let text = pick(&self.flash_pool);
            let size = (40.0 + rnd() * 60.0) * s;
            let tw = text.chars().count() as f32 * size * CW;
            let tint = self.new_tint();
            self.flashes.push(Flash { size, x: rnd() * (w - tw).max(10.0), y: rnd() * (h - size * 1.5).max(10.0), t: 0.0, life: 40.0 + rnd() * 60.0, text, tint });
        }
        let mut i = 0;
        while i < self.flashes.len() {
            let f = &self.flashes[i];
            let col = if self.p.flash_color_on { self.p.flash_color } else { self.head(self.color(f.tint, f.x, f.y)) };
            let t = f.t + k;
            let on = t < f.life && (t > 8.0 || (t as i32) % 4 < 2);
            if on {
                let jitter = if rnd() < 0.1 { (rnd() - 0.5) * 6.0 } else { 0.0 };
                let (text, size, x, y) = (f.text.clone(), f.size, f.x, f.y);
                self.glow_text(c, &text, size, true, x + jitter, y, col, (0.12 + 0.1 * (t / 5.0).sin()) * bright * 1.5);
            }
            let f = &mut self.flashes[i];
            f.t = t;
            if f.t >= f.life {
                self.flashes.swap_remove(i);
            } else {
                i += 1;
            }
        }
    }

    fn spawn_art(&mut self) {
        let (w, h, s) = (self.w, self.h, self.scale);
        let lines = pick(&self.art_pool);
        let cols = lines.iter().map(|l| l.len()).max().unwrap_or(1).max(1) as f32;
        let rows = lines.len().max(1) as f32;
        // Big pasted art is shrunk to fit; small art uses the hub sizes.
        let size = (pick(&[11.0, 12.0, 13.0, 14.0, 16.0, 18.0]) * s).min(h * 0.6 / (rows * 1.15)).min(w * 0.6 / (cols * CW)).max(4.0);
        let (bw, bh) = (cols * size * CW, rows * size * 1.15);
        let r = rnd();
        let angle = if !self.p.art_rotation || r < 0.62 {
            0.0
        } else if r < 0.92 {
            (rnd() - 0.5) * 44.0
        } else if fastrand::bool() {
            90.0
        } else {
            -90.0
        };
        // Keep the (possibly rotated) art on screen.
        let (ew, eh) = if angle.abs() > 45.0 { (bh, bw) } else { (bw, bh) };
        let cx = ew / 2.0 + rnd() * (w - ew).max(1.0);
        let cy = eh / 2.0 + rnd() * (h - eh).max(1.0);
        let mut fx = Vec::new();
        for (row, l) in lines.iter().enumerate() {
            for (col, &ch) in l.iter().enumerate() {
                if ch != ' ' {
                    let (dx, dy) = (col as f32 - cols / 2.0, (row as f32 - rows / 2.0) * 1.9);
                    let len = (dx * dx + dy * dy).sqrt().max(0.5);
                    fx.push((rnd(), dx / len + (rnd() - 0.5) * 0.6, dy / len + (rnd() - 0.5) * 0.6));
                }
            }
        }
        // Only the entrance / exit effects the theme allows.
        let choose = |allowed: &[bool]| -> u8 {
            let ok: Vec<u8> = (0..6u8).filter(|i| allowed.get(*i as usize).copied().unwrap_or(true)).collect();
            if ok.is_empty() { fastrand::u8(..6) } else { pick(&ok) }
        };
        let intro = choose(&self.p.art_intros);
        let outro = choose(&self.p.art_outros);
        let total = fx.len();
        let intro_len = match intro {
            1 => (total as f32 * 0.5).clamp(40.0, 150.0),
            0 => 40.0,
            _ => 55.0,
        };
        let life = intro_len + (130.0 + rnd() * 220.0) * if rows > 10.0 { 1.6 } else { 1.0 };
        let tint = self.new_tint();
        self.arts.push(Art {
            lines,
            size,
            x: cx - bw / 2.0,
            y: cy - bh / 2.0,
            t: 0.0,
            life,
            drift: (rnd() - 0.5) * 0.3,
            intro,
            outro,
            intro_len,
            angle,
            fx,
            total,
            tint,
        });
    }

    fn draw_art(&mut self, c: &mut dyn Canvas, i: usize, k: f32, bright: f32) {
        let (w, h, bg) = (self.w, self.h, self.p.bg);
        let (x0, y0, tint) = (self.arts[i].x, self.arts[i].y, self.arts[i].tint);
        let hi = if self.p.art_color_on { self.p.art_color } else { self.head(self.color(tint, x0, y0)) };
        let glow = self.p.glow;
        let a = &mut self.arts[i];
        a.t += k;
        a.y += a.drift * k;
        let ip = (a.t / a.intro_len).min(1.0);
        let out_start = a.life * 0.75;
        let d = if a.t > out_start { ((a.t - out_start) / (a.life - out_start)).min(1.0) } else { 0.0 };
        let rows = a.lines.len() as f32;
        let cols = a.lines.iter().map(|l| l.len()).max().unwrap_or(1) as f32;
        let (cw, lh) = (a.size * CW, a.size * 1.15);
        let (bw, bh) = (cols * cw, rows * lh);
        c.transform(a.angle, a.x + bw / 2.0, a.y + bh / 2.0);
        c.rect(a.x - 4.0, a.y - 3.0, bw + 8.0, bh + 6.0, bg, 0.35 * (ip * 2.0).min(1.0) * (1.0 - d));
        let base = 0.95 * bright;
        let scramble = &self.scramble;
        let scr = || scramble[fastrand::usize(..scramble.len())];
        if ip >= 1.0 && d == 0.0 {
            // Holding: whole lines, from the layout cache.
            let mut line = String::new();
            for (row, l) in a.lines.iter().enumerate() {
                line.clear();
                line.extend(l.iter());
                let y = a.y + row as f32 * lh;
                if glow > 0.01 {
                    let r = 1.0 + a.size * 0.07 * glow;
                    for (dx, dy) in [(-r, 0.0), (r, 0.0), (0.0, -r), (0.0, r)] {
                        c.text(&line, a.size, true, a.x + dx, y + dy, hi, base * 0.22 * glow);
                    }
                }
                c.text(&line, a.size, true, a.x, y, hi, base);
            }
        } else {
            let ease = |t: f32| 1.0 - (1.0 - t) * (1.0 - t);
            let mut idx = 0usize;
            for (row, l) in a.lines.iter().enumerate() {
                let rowf = row as f32;
                let jitter = if a.outro == 4 && d > 0.0 && rnd() < 0.5 { (rnd() - 0.5) * d * cw * 12.0 } else { 0.0 };
                for (col, &ch) in l.iter().enumerate() {
                    if ch == ' ' {
                        continue;
                    }
                    let (delay, dx, dy) = a.fx[idx.min(a.fx.len() - 1)];
                    let (mut show, mut g, mut ox, mut oy, mut am) = (true, ch, jitter, 0.0f32, 1.0f32);
                    if ip < 1.0 {
                        match a.intro {
                            // decode: scrambled glyphs settle into the art
                            0 => {
                                if rnd() >= ip {
                                    if rnd() < 0.5 { show = false } else { g = scr() }
                                }
                            }
                            // typewriter, with a block cursor
                            1 => {
                                let n = ip * a.total as f32;
                                if idx as f32 > n {
                                    show = false
                                } else if idx as f32 > n - 1.0 {
                                    g = '█'
                                }
                            }
                            // wipe down from the top
                            2 => {
                                let edge = ip * (rows + 1.0);
                                if rowf > edge {
                                    show = false
                                } else if rowf > edge - 1.0 {
                                    g = scr()
                                }
                            }
                            // letters rain down into place
                            3 => {
                                let rc = (ip * 1.6 - delay * 0.6).clamp(0.0, 1.0);
                                if rc <= 0.0 {
                                    show = false
                                } else {
                                    oy -= (1.0 - ease(rc)) * h * 0.35;
                                    am = rc;
                                    if rc < 1.0 && rnd() < 0.3 {
                                        g = scr()
                                    }
                                }
                            }
                            // fade in with a flicker
                            4 => am = ip * (0.6 + 0.4 * rnd()),
                            // grows out from the centre
                            _ => {
                                let (nx, ny) = ((col as f32 - cols / 2.0) / (cols / 2.0).max(1.0), (rowf - rows / 2.0) / (rows / 2.0).max(1.0));
                                let dist = (nx * nx + ny * ny).sqrt() / 1.42;
                                if dist > ip {
                                    show = false
                                } else if dist > ip - 0.1 {
                                    g = scr()
                                }
                            }
                        }
                    }
                    if d > 0.0 {
                        match a.outro {
                            // dissolve into random glyphs
                            0 => {
                                if rnd() < d {
                                    if rnd() < 0.5 { show = false } else { g = scr() }
                                }
                            }
                            // melt: letters drop away
                            1 => {
                                let dd = (d * 1.5 - delay * 0.5).clamp(0.0, 1.0);
                                oy += dd * dd * h * 0.7;
                                am *= 1.0 - dd * 0.85;
                            }
                            // explode outwards
                            2 => {
                                ox += dx * d * d * w * 0.35;
                                oy += dy * d * d * h * 0.35;
                                am *= 1.0 - d;
                                if rnd() < d {
                                    g = scr()
                                }
                            }
                            // wipe away from the bottom
                            3 => {
                                if rowf > (1.0 - d) * rows {
                                    show = false
                                }
                            }
                            // glitch out
                            4 => {
                                if rnd() < d * 0.7 {
                                    show = false
                                } else if rnd() < 0.2 {
                                    g = scr()
                                }
                            }
                            // flicker out
                            _ => am *= (1.0 - d) * if rnd() < 0.3 { 0.15 } else { 1.0 },
                        }
                    }
                    idx += 1;
                    if show && am > 0.01 {
                        let mut buf = [0u8; 4];
                        c.text(g.encode_utf8(&mut buf), a.size, true, a.x + col as f32 * cw + ox, a.y + rowf * lh + oy, hi, base * am);
                    }
                }
            }
        }
        c.transform(0.0, 0.0, 0.0);
    }
}
