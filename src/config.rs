// Settings: themes ("profiles") and which theme goes where. Stored as JSON in
// %APPDATA%\MatrixWall\config.json. The wallpaper / screensaver processes
// re-read it when it changes, so edits in the settings window show up live.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    /// The classic green rain, nothing else.
    Classic,
    /// Rain + gamer / Hitchhiker's / programmer words + ASCII art + flash words.
    Nerd,
    /// Rain + only your own words and ASCII art (built-ins optional).
    Custom,
}

/// How the rain (and words / art without their own colour) is coloured.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ColorMode {
    /// One colour.
    Single,
    /// A rainbow that drifts across the screen.
    Rainbow,
    /// Every column gets its own random neon colour.
    RandomColumns,
    /// The whole screen glides through neon colours.
    NeonCycle,
    /// Top colour fades into bottom colour.
    Gradient,
    /// Random picks from your own colour list.
    Palette,
}

impl ColorMode {
    pub const ALL: [ColorMode; 6] = [
        ColorMode::Single,
        ColorMode::Rainbow,
        ColorMode::RandomColumns,
        ColorMode::NeonCycle,
        ColorMode::Gradient,
        ColorMode::Palette,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ColorMode::Single => "Single colour",
            ColorMode::Rainbow => "Rainbow",
            ColorMode::RandomColumns => "Random neon columns",
            ColorMode::NeonCycle => "Neon cycle",
            ColorMode::Gradient => "Gradient",
            ColorMode::Palette => "My palette",
        }
    }
}

/// The neon colour swatches offered everywhere.
pub const NEON: &[([u8; 3], &str)] = &[
    ([57, 255, 20], "Neon green"),
    ([0, 255, 255], "Cyan"),
    ([255, 0, 255], "Magenta"),
    ([255, 7, 58], "Laser red"),
    ([255, 240, 31], "Toxic yellow"),
    ([0, 140, 255], "Electric blue"),
    ([191, 0, 255], "Ultraviolet"),
    ([255, 95, 31], "Hot orange"),
    ([255, 20, 147], "Hot pink"),
    ([204, 255, 0], "Lime"),
    ([0, 255, 170], "Aqua"),
    ([255, 255, 255], "White"),
];

pub const ART_INTROS: [&str; 6] = ["Decode", "Typewriter", "Wipe down", "Rain in", "Fade in", "Grow from centre"];
pub const ART_OUTROS: [&str; 6] = ["Dissolve", "Melt", "Explode", "Wipe away", "Glitch out", "Flicker out"];
pub const FONTS: [&str; 6] = ["Consolas", "Cascadia Mono", "Lucida Console", "Courier New", "MS Gothic", "Segoe UI Mono"];

/// A random neon colour (not white).
pub fn neon() -> [u8; 3] {
    NEON[fastrand::usize(..NEON.len() - 1)].0
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct ArtItem {
    pub text: String,
    pub enabled: bool,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub style: Style,
    // colours
    pub fg: [u8; 3],
    pub bg: [u8; 3],
    pub auto_head: bool,
    pub head: [u8; 3],
    pub color_mode: ColorMode,
    pub fg2: [u8; 3],
    pub palette: Vec<[u8; 3]>,
    pub words_color_on: bool,
    pub words_color: [u8; 3],
    pub art_color_on: bool,
    pub art_color: [u8; 3],
    pub flash_color_on: bool,
    pub flash_color: [u8; 3],
    // rain
    pub fps: u32,
    pub speed: f32,
    pub density: f32,
    pub size: f32,
    pub trail: f32,
    pub brightness: f32,
    pub depth_layers: bool,
    pub glyph_sets: Vec<bool>,
    pub font: String,
    // effects
    pub glow: f32,
    pub pulse: bool,
    pub glitch: bool,
    pub scanlines: bool,
    pub sparkles: bool,
    pub shuffle_minutes: u32,
    // words & art
    pub words_amount: f32,
    pub art_amount: f32,
    pub flashes: bool,
    pub builtin_words: bool,
    pub builtin_art: bool,
    pub art_rotation: bool,
    pub art_intros: Vec<bool>,
    pub art_outros: Vec<bool>,
    pub words: Vec<String>,
    pub art: Vec<ArtItem>,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            name: "Nerd Gamer".into(),
            style: Style::Nerd,
            fg: [0, 255, 70],
            bg: [0, 0, 0],
            auto_head: true,
            head: [200, 255, 210],
            color_mode: ColorMode::Single,
            fg2: [0, 255, 255],
            palette: vec![[57, 255, 20], [0, 255, 255], [255, 0, 255], [255, 240, 31]],
            words_color_on: false,
            words_color: [0, 255, 255],
            art_color_on: false,
            art_color: [255, 255, 255],
            flash_color_on: false,
            flash_color: [255, 0, 255],
            fps: 20,
            speed: 1.0,
            density: 1.0,
            size: 1.0,
            trail: 1.0,
            brightness: 0.85,
            depth_layers: true,
            glyph_sets: vec![true; 8],
            font: "Consolas".into(),
            glow: 0.0,
            pulse: false,
            glitch: false,
            scanlines: false,
            sparkles: false,
            shuffle_minutes: 0,
            words_amount: 1.0,
            art_amount: 1.0,
            flashes: true,
            builtin_words: true,
            builtin_art: true,
            art_rotation: true,
            art_intros: vec![true; 6],
            art_outros: vec![true; 6],
            words: vec![],
            art: vec![],
        }
    }
}

impl Profile {
    pub fn classic() -> Self {
        let mut glyphs = vec![false; 8];
        glyphs[0] = true;
        glyphs[1] = true;
        Profile { name: "Classic Matrix".into(), style: Style::Classic, depth_layers: false, glyph_sets: glyphs, ..Default::default() }
    }

    pub fn custom() -> Self {
        Profile {
            name: "My Custom".into(),
            style: Style::Custom,
            fg: [0, 200, 255],
            builtin_words: false,
            builtin_art: false,
            words: vec!["HELLO WORLD".into(), "MY DESKTOP".into()],
            ..Default::default()
        }
    }

    /// Ready-made themes offered by "New theme".
    pub fn presets() -> Vec<Profile> {
        let base = Profile::default;
        vec![
            Profile::classic(),
            Profile::default(),
            Profile {
                name: "Cyberpunk".into(),
                fg: [255, 0, 255],
                fg2: [0, 255, 255],
                color_mode: ColorMode::Gradient,
                bg: [8, 0, 14],
                glow: 0.7,
                glitch: true,
                scanlines: true,
                words_color_on: true,
                words_color: [0, 255, 255],
                ..base()
            },
            Profile {
                name: "Synthwave".into(),
                fg: [255, 20, 147],
                fg2: [255, 95, 31],
                color_mode: ColorMode::Gradient,
                bg: [18, 4, 30],
                glow: 0.6,
                scanlines: true,
                pulse: true,
                art_color_on: true,
                art_color: [0, 255, 255],
                ..base()
            },
            Profile {
                name: "Toxic Waste".into(),
                fg: [204, 255, 0],
                bg: [4, 10, 0],
                sparkles: true,
                glow: 0.4,
                flash_color_on: true,
                flash_color: [255, 240, 31],
                ..base()
            },
            Profile {
                name: "Blood Rain".into(),
                fg: [255, 7, 58],
                bg: [0, 0, 0],
                glow: 0.5,
                words_color_on: true,
                words_color: [255, 120, 120],
                ..base()
            },
            Profile {
                name: "Ice Storm".into(),
                fg: [0, 200, 255],
                bg: [0, 6, 14],
                sparkles: true,
                auto_head: false,
                head: [255, 255, 255],
                ..base()
            },
            Profile { name: "Neon Party".into(), color_mode: ColorMode::RandomColumns, glow: 0.6, sparkles: true, ..base() },
            Profile {
                name: "Rainbow Chaos".into(),
                color_mode: ColorMode::Rainbow,
                glitch: true,
                sparkles: true,
                pulse: true,
                shuffle_minutes: 5,
                ..base()
            },
            Profile::custom(),
        ]
    }

    /// New random colours (keeps everything else).
    pub fn randomize_colors(&mut self) {
        self.color_mode = ColorMode::ALL[fastrand::usize(..ColorMode::ALL.len())];
        self.fg = neon();
        self.fg2 = loop {
            let c = neon();
            if c != self.fg {
                break c;
            }
        };
        self.bg = hsv(fastrand::f32() * 360.0, 0.7, 0.02 + fastrand::f32() * 0.07);
        self.palette = (0..3 + fastrand::usize(..3)).map(|_| neon()).collect();
        self.auto_head = fastrand::f32() < 0.7;
        self.head = if fastrand::bool() { [255, 255, 255] } else { neon() };
        self.words_color_on = fastrand::f32() < 0.4;
        self.words_color = neon();
        self.art_color_on = fastrand::f32() < 0.4;
        self.art_color = neon();
        self.flash_color_on = fastrand::f32() < 0.4;
        self.flash_color = neon();
    }

    /// New random effects (glow, glitch, scanlines...).
    pub fn randomize_effects(&mut self) {
        self.glow = if fastrand::bool() { 0.0 } else { 0.3 + fastrand::f32() * 0.7 };
        self.pulse = fastrand::f32() < 0.35;
        self.glitch = fastrand::f32() < 0.35;
        self.scanlines = fastrand::f32() < 0.3;
        self.sparkles = fastrand::f32() < 0.4;
        self.art_rotation = fastrand::f32() < 0.8;
    }

    /// Randomize the whole look (colours, effects, motion, characters).
    /// Your words, art, name and style are kept.
    pub fn randomize_all(&mut self) {
        self.randomize_colors();
        self.randomize_effects();
        self.speed = 0.6 + fastrand::f32() * 1.2;
        self.density = 0.6 + fastrand::f32() * 1.0;
        self.size = 0.8 + fastrand::f32() * 0.6;
        self.trail = 0.6 + fastrand::f32() * 1.9;
        self.depth_layers = fastrand::f32() < 0.7;
        self.glyph_sets = (0..8).map(|_| fastrand::f32() < 0.6).collect();
        if self.glyph_sets.iter().filter(|g| **g).count() < 2 {
            self.glyph_sets[0] = true;
            self.glyph_sets[1] = true;
        }
        self.font = FONTS[fastrand::usize(..FONTS.len())].to_string();
    }

    pub fn head_color(&self) -> [u8; 3] {
        if self.auto_head { lighten(self.fg) } else { self.head }
    }
}

/// A brighter tint of a colour (used for the leading glyph of the rain).
pub fn lighten(c: [u8; 3]) -> [u8; 3] {
    let l = |v: u8| (v as f32 + (255.0 - v as f32) * 0.6) as u8;
    [l(c[0]), l(c[1]), l(c[2])]
}

pub fn hsv(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = h.rem_euclid(360.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [((r + m) * 255.0) as u8, ((g + m) * 255.0) as u8, ((b + m) * 255.0) as u8]
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum DesktopMode {
    Off,
    Animated,
    Still,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Config {
    pub profiles: Vec<Profile>,
    pub same_everywhere: bool,
    pub desktop_profile: String,
    pub desktop_mode: DesktopMode,
    pub start_with_windows: bool,
    pub pause_fullscreen: bool,
    pub screensaver_enabled: bool,
    pub screensaver_profile: String,
    pub screensaver_minutes: u32,
    pub screensaver_lock: bool,
    pub lock_profile: String,
    pub auto_update: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            profiles: Profile::presets(),
            same_everywhere: false,
            desktop_profile: "Nerd Gamer".into(),
            desktop_mode: DesktopMode::Off,
            start_with_windows: true,
            pause_fullscreen: true,
            screensaver_enabled: false,
            screensaver_profile: "Classic Matrix".into(),
            screensaver_minutes: 10,
            screensaver_lock: false,
            lock_profile: "Nerd Gamer".into(),
            auto_update: true,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Desktop,
    Screensaver,
    Lock,
}

impl Config {
    pub fn profile(&self, name: &str) -> Profile {
        self.profiles.iter().find(|p| p.name == name).or(self.profiles.first()).cloned().unwrap_or_default()
    }
    pub fn profile_for(&self, t: Target) -> Profile {
        let name = match (self.same_everywhere, t) {
            (true, _) | (_, Target::Desktop) => &self.desktop_profile,
            (_, Target::Screensaver) => &self.screensaver_profile,
            (_, Target::Lock) => &self.lock_profile,
        };
        self.profile(name)
    }
    /// A name not used by any theme yet ("Cyberpunk", "Cyberpunk 2", ...).
    pub fn unique_name(&self, base: &str) -> String {
        let mut name = base.to_string();
        let mut n = 2;
        while self.profiles.iter().any(|p| p.name == name) {
            name = format!("{base} {n}");
            n += 1;
        }
        name
    }
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let d = base.join("MatrixWall");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn config_path() -> PathBuf {
    data_dir().join("config.json")
}

pub fn load() -> Config {
    std::fs::read_to_string(config_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save(c: &Config) {
    if let Ok(s) = serde_json::to_string_pretty(c) {
        let tmp = config_path().with_extension("tmp");
        if std::fs::write(&tmp, s).is_ok() {
            let _ = std::fs::rename(&tmp, config_path());
        }
    }
}

pub fn config_mtime() -> Option<std::time::SystemTime> {
    std::fs::metadata(config_path()).and_then(|m| m.modified()).ok()
}
