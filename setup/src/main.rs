#![windows_subsystem = "windows"]
//! MatrixWall installer. Per user (no administrator prompt): asks first, then
//! copies MatrixWall to %LocalAppData%\Programs\MatrixWall, adds the
//! shortcuts you ticked, registers in Settings > Apps (the app carries its own
//! uninstaller), and optionally starts with Windows / turns the wallpaper on.
//! `MatrixWall-Setup.exe /S` installs silently with the default options.

#[path = "../../src/theme.rs"]
#[allow(dead_code)]
mod theme;

use eframe::egui::{self, Align2, Color32, Pos2, RichText, Sense, Stroke, Vec2};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use theme::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::GetShortPathNameW;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// The real MatrixWall.exe, packed inside this installer by `cargo ship`.
const APP: &[u8] = include_bytes!(env!("MW_APP_EXE"));
const VERSION: &str = env!("CARGO_PKG_VERSION");
const UNINSTALL_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\MatrixWall";
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const DESKTOP_KEY: &str = "Control Panel\\Desktop";

// ---------------- what gets installed ----------------

#[derive(Clone, Copy)]
struct Opts {
    desktop_shortcut: bool,
    start_menu: bool,
    startup: bool,
    wallpaper_now: bool,
    screensaver: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Opts { desktop_shortcut: true, start_menu: true, startup: true, wallpaper_now: true, screensaver: false }
    }
}

fn install_dir() -> PathBuf {
    PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("Programs").join("MatrixWall")
}

fn data_dir() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("MatrixWall")
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

fn reg_str(key: &str, name: &str, value: &str) {
    let data: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(data.as_ptr() as *const _), (data.len() * 2) as u32);
    }
}

fn reg_dword(key: &str, name: &str, value: u32) {
    let b = value.to_le_bytes();
    unsafe {
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_DWORD.0, Some(b.as_ptr() as *const _), 4);
    }
}

fn reg_delete(key: &str, name: &str) {
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name));
    }
}

/// The version already installed, if any.
fn installed_version() -> Option<String> {
    let mut buf = [0u16; 64];
    let mut len = (buf.len() * 2) as u32;
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(UNINSTALL_KEY), w!("DisplayVersion"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len))
            .ok()
            .ok()?;
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&buf[..n])).filter(|s| !s.is_empty())
}

fn make_shortcut(lnk: &Path, target: &Path) -> Result<()> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(target.as_os_str()))?;
        if let Some(dir) = target.parent() {
            link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
        }
        link.SetIconLocation(&HSTRING::from(target.as_os_str()), 0)?;
        link.SetDescription(w!("Animated Matrix wallpaper, screensaver and lock screen"))?;
        let file: IPersistFile = link.cast()?;
        file.Save(&HSTRING::from(lnk.as_os_str()), true)?;
    }
    Ok(())
}

/// Ask a running MatrixWall wallpaper to quit (the app listens for this).
fn stop_wallpaper() {
    unsafe {
        let running = || OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, w!("Local\\MatrixWall.Desktop")).map(|h| CloseHandle(h)).is_ok();
        if !running() {
            return;
        }
        if let Ok(e) = CreateEventW(None, false, false, w!("Local\\MatrixWall.Quit")) {
            let _ = SetEvent(e);
            let t = Instant::now();
            while running() && t.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(50));
            }
            let _ = ResetEvent(e);
            let _ = CloseHandle(e);
        }
    }
}

/// Write a file that may be in use: a running exe can be renamed, not overwritten.
fn write_exe(path: &Path, data: &[u8]) -> std::result::Result<(), String> {
    if std::fs::write(path, data).is_ok() {
        return Ok(());
    }
    let old = path.with_extension("old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(path, &old).map_err(|e| format!("{} is in use ({e}). Close MatrixWall and try again.", path.display()))?;
    std::fs::write(path, data).map_err(|e| format!("could not write {}: {e}", path.display()))
}

fn short_path(p: &Path) -> String {
    let w: Vec<u16> = p.as_os_str().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf = [0u16; 520];
    let n = unsafe { GetShortPathNameW(PCWSTR(w.as_ptr()), Some(&mut buf)) } as usize;
    if n > 0 && n < buf.len() { String::from_utf16_lossy(&buf[..n]) } else { p.display().to_string() }
}

/// Update MatrixWall's own settings file (keeps everything already in it).
fn update_config(f: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>)) {
    let path = data_dir().join("config.json");
    let _ = std::fs::create_dir_all(data_dir());
    let mut v: serde_json::Value = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| serde_json::json!({}));
    if let Some(m) = v.as_object_mut() {
        f(m);
    }
    if let Ok(s) = serde_json::to_string_pretty(&v) {
        let _ = std::fs::write(&path, s);
    }
}

const STEPS: [&str; 5] = ["Closing a running MatrixWall", "Copying MatrixWall", "Creating shortcuts", "Registering with Windows", "Startup and wallpaper settings"];

fn install(o: Opts, step: &dyn Fn(usize)) -> std::result::Result<PathBuf, String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    step(0);
    stop_wallpaper();

    step(1);
    let dir = install_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    let exe = dir.join("MatrixWall.exe");
    write_exe(&exe, APP)?;
    write_exe(&dir.join("MatrixWall.scr"), APP)?;

    step(2);
    for (want, folder) in [(o.start_menu, known_folder(&FOLDERID_Programs)), (o.desktop_shortcut, known_folder(&FOLDERID_Desktop))] {
        if let Some(folder) = folder {
            let lnk = folder.join("MatrixWall.lnk");
            if want {
                let _ = make_shortcut(&lnk, &exe);
            } else {
                let _ = std::fs::remove_file(&lnk);
            }
        }
    }

    step(3);
    reg_str(UNINSTALL_KEY, "DisplayName", "MatrixWall");
    reg_str(UNINSTALL_KEY, "DisplayVersion", VERSION);
    reg_str(UNINSTALL_KEY, "Publisher", "OrionVW42");
    reg_str(UNINSTALL_KEY, "DisplayIcon", &exe.display().to_string());
    reg_str(UNINSTALL_KEY, "InstallLocation", &dir.display().to_string());
    reg_str(UNINSTALL_KEY, "UninstallString", &format!("\"{}\" --uninstall", exe.display()));
    reg_str(UNINSTALL_KEY, "URLInfoAbout", "https://github.com/OrionVW42/MatrixWall");
    reg_dword(UNINSTALL_KEY, "EstimatedSize", (APP.len() / 1024 * 2) as u32);
    reg_dword(UNINSTALL_KEY, "NoModify", 1);
    reg_dword(UNINSTALL_KEY, "NoRepair", 1);

    step(4);
    if o.startup {
        reg_str(RUN_KEY, "MatrixWall", &format!("\"{}\" --wallpaper", exe.display()));
    } else {
        reg_delete(RUN_KEY, "MatrixWall");
    }
    update_config(|m| {
        m.insert("start_with_windows".into(), o.startup.into());
        if o.wallpaper_now {
            m.insert("desktop_mode".into(), "Animated".into());
        }
        if o.screensaver {
            m.insert("screensaver_enabled".into(), true.into());
        }
    });
    if o.screensaver {
        let minutes = 10u32;
        reg_str(DESKTOP_KEY, "SCRNSAVE.EXE", &short_path(&dir.join("MatrixWall.scr")));
        reg_str(DESKTOP_KEY, "ScreenSaveActive", "1");
        reg_str(DESKTOP_KEY, "ScreenSaveTimeOut", &(minutes * 60).to_string());
        unsafe {
            let _ = SystemParametersInfoW(SPI_SETSCREENSAVETIMEOUT, minutes * 60, None, SPIF_SENDCHANGE);
            let _ = SystemParametersInfoW(SPI_SETSCREENSAVEACTIVE, 1, None, SPIF_SENDCHANGE);
        }
    }
    if o.wallpaper_now {
        let _ = std::process::Command::new(&exe).arg("--wallpaper").spawn();
    }
    let _ = std::fs::remove_file(exe.with_extension("old"));
    Ok(exe)
}

// ---------------- the window ----------------

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Welcome,
    Options,
    Installing,
    Done,
}

#[derive(Default)]
struct Progress {
    step: usize,
    finished: bool,
    result: Option<std::result::Result<PathBuf, String>>,
}

struct Setup {
    page: Page,
    opts: Opts,
    launch: bool,
    previous: Option<String>,
    progress: Arc<Mutex<Progress>>,
}

fn steps_bar(ui: &egui::Ui, p: &egui::Painter, pos: Pos2, current: Page) {
    let pages = [(Page::Welcome, "Welcome"), (Page::Options, "Options"), (Page::Installing, "Install"), (Page::Done, "Finish")];
    let idx = pages.iter().position(|(p, _)| *p == current).unwrap_or(0);
    let mut x = pos.x;
    for (i, (_, label)) in pages.iter().enumerate() {
        let on = i <= idx;
        let c = Pos2::new(x, pos.y);
        if i == idx {
            glow(p, c, 16.0, ACCENT, 1.4);
        }
        p.circle_filled(c, 5.0, if on { ACCENT } else { LINE });
        p.text(Pos2::new(x + 12.0, pos.y), Align2::LEFT_CENTER, *label, fsb(12.0), if i == idx { TEXT } else if on { SUB } else { DIM });
        x += 24.0 + text_w(ui, label, fsb(12.0)) + 18.0;
    }
}

fn row(ui: &mut egui::Ui, on: &mut bool, title: &str, sub: &str) {
    toggle(ui, on, title);
    ui.horizontal(|ui| {
        ui.add_space(54.0);
        ui.label(RichText::new(sub).font(f(12.0)).color(MUTED));
    });
    ui.add_space(4.0);
}

impl eframe::App for Setup {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // footer with the buttons
        egui::Panel::bottom("buttons").frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(24, 14)).stroke(Stroke::new(1.0, LINE))).show(ui, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match self.page {
                Page::Welcome => {
                    if primary(ui, "", "Next", true).clicked() {
                        self.page = Page::Options;
                    }
                    if ghost(ui, "", "Cancel", true).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                Page::Options => {
                    let label = match &self.previous { Some(v) if v != VERSION => "Update", _ => "Install" };
                    if primary(ui, I_CHECK, label, true).clicked() {
                        self.page = Page::Installing;
                        let (o, prog, ctx2) = (self.opts, self.progress.clone(), ctx.clone());
                        std::thread::spawn(move || {
                            let r = install(o, &|s| {
                                prog.lock().unwrap().step = s;
                                ctx2.request_repaint();
                                std::thread::sleep(Duration::from_millis(250));
                            });
                            let mut p = prog.lock().unwrap();
                            p.finished = true;
                            p.result = Some(r);
                            ctx2.request_repaint();
                        });
                    }
                    if ghost(ui, "", "Back", true).clicked() {
                        self.page = Page::Welcome;
                    }
                }
                Page::Installing => {
                    let done = self.progress.lock().unwrap().finished;
                    if done {
                        self.page = Page::Done;
                    }
                    let _ = primary(ui, "", "Installing…", false);
                }
                Page::Done => {
                    let result = self.progress.lock().unwrap().result.clone();
                    if primary(ui, I_CHECK, "Finish", true).clicked() {
                        if let (true, Some(Ok(exe))) = (self.launch, &result) {
                            let _ = std::process::Command::new(exe).spawn();
                        }
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            });
        });

        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::same(28))).show(ui, |ui| {
            let full = ui.max_rect();
            let p = ui.painter().clone();
            dot_grid(&p, full.expand(28.0));
            // header: logo + title + steps
            let lc = Pos2::new(full.left() + 22.0, full.top() + 22.0);
            glow(&p, lc, 40.0, ACCENT, 1.0);
            ring(&p, lc, 17.0, 3.5, 0.74, ACCENT, alpha(ACCENT2, 0.35));
            p.text(lc, Align2::CENTER_CENTER, "M", fb(15.0), ACCENT2);
            p.text(Pos2::new(full.left() + 52.0, full.top() + 13.0), Align2::LEFT_CENTER, "MatrixWall Setup", fb(19.0), TEXT);
            p.text(Pos2::new(full.left() + 53.0, full.top() + 33.0), Align2::LEFT_CENTER, format!("VERSION {VERSION}  ·  JUST FOR YOU, NO ADMIN NEEDED"), fsb(9.5), alpha(ACCENT, 0.85));
            steps_bar(ui, &p, Pos2::new(full.left() + 6.0, full.top() + 72.0), self.page);
            ui.add_space(100.0);

            match self.page {
                Page::Welcome => {
                    let (title, sub) = match &self.previous {
                        Some(v) if v == VERSION => ("Reinstall MatrixWall".to_string(), format!("Version {VERSION} is already installed. Setup can repair it or change your options.")),
                        Some(v) => ("Update MatrixWall".to_string(), format!("Version {v} is installed; this updates it to {VERSION}. Your themes, words and art are kept.")),
                        None => ("Bring your desktop to life".to_string(), "MatrixWall puts animated Matrix rain behind your desktop icons, with nerdy gamer words, ASCII art and neon effects. It also works as your screensaver and lock screen picture.".to_string()),
                    };
                    ui.label(RichText::new(title).font(fb(28.0)).color(TEXT));
                    ui.add_space(4.0);
                    ui.label(RichText::new(sub).font(f(14.0)).color(SUB));
                    ui.add_space(14.0);
                    card(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for line in [
                            "About 0.5% CPU, and it stops drawing when a game or maximized window covers the desktop",
                            "Ten themes, neon colours and effects, your own words and ASCII art",
                            "Updates itself from GitHub; remove it any time from Settings > Apps",
                        ] {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(I_CHECK).font(ficon(12.0)).color(ACCENT));
                                ui.label(RichText::new(line).font(f(13.5)));
                            });
                        }
                        ui.add_space(6.0);
                        ui.label(RichText::new(format!("Installs to {}", install_dir().display())).font(f(12.0)).color(MUTED));
                    });
                }
                Page::Options => {
                    ui.label(RichText::new("Choose what Setup does").font(fb(24.0)).color(TEXT));
                    ui.add_space(10.0);
                    card(ui, |ui| {
                        ui.set_width(ui.available_width());
                        row(ui, &mut self.opts.desktop_shortcut, "Desktop shortcut", "An icon on your desktop to open MatrixWall.");
                        row(ui, &mut self.opts.start_menu, "Start menu shortcut", "Find MatrixWall in the Start menu.");
                        row(ui, &mut self.opts.startup, "Start with Windows", "The animated wallpaper comes back every time you sign in.");
                        row(ui, &mut self.opts.wallpaper_now, "Turn on the animated wallpaper now", "Starts the moving wallpaper behind your icons as soon as Setup finishes.");
                        row(ui, &mut self.opts.screensaver, "Use as screensaver", "Shows MatrixWall after 10 minutes without activity (change it in the app).");
                    });
                }
                Page::Installing | Page::Done => {
                    let pr = self.progress.lock().unwrap();
                    let failed = matches!(pr.result, Some(Err(_)));
                    let c = Pos2::new(full.left() + 70.0, full.top() + 190.0);
                    let frac = if pr.finished { 1.0 } else { (pr.step as f32 + 0.5) / STEPS.len() as f32 };
                    glow(&p, c, 90.0, if failed { DANGER } else { ACCENT }, 0.9);
                    ring(&p, c, 44.0, 7.0, frac, if failed { DANGER } else { ACCENT }, alpha(LINE, 0.9));
                    if pr.finished {
                        p.text(c, Align2::CENTER_CENTER, if failed { "!" } else { I_CHECK }, if failed { fb(30.0) } else { ficon(28.0) }, if failed { DANGER } else { ACCENT });
                    } else {
                        p.text(c, Align2::CENTER_CENTER, format!("{}%", (frac * 100.0) as u32), fb(17.0), TEXT);
                        ctx.request_repaint_after(Duration::from_millis(60));
                    }
                    let x = full.left() + 150.0;
                    let mut y = full.top() + 120.0;
                    let title = match (&pr.result, pr.finished) {
                        (Some(Err(_)), _) => "Setup could not finish",
                        (_, true) => "MatrixWall is installed",
                        _ => "Installing MatrixWall…",
                    };
                    p.text(Pos2::new(x, y), Align2::LEFT_CENTER, title, fb(22.0), TEXT);
                    y += 34.0;
                    for (i, s) in STEPS.iter().enumerate() {
                        let done = pr.finished && !failed || i < pr.step;
                        let now = !pr.finished && i == pr.step;
                        let col = if done { ACCENT } else if now { TEXT } else { DIM };
                        p.text(Pos2::new(x + 8.0, y), Align2::CENTER_CENTER, if done { I_CHECK } else { "\u{E915}" }, ficon(11.0), col);
                        p.text(Pos2::new(x + 24.0, y), Align2::LEFT_CENTER, *s, f(13.5), if done || now { TEXT } else { DIM });
                        y += 24.0;
                    }
                    if let Some(Err(e)) = &pr.result {
                        ui.add_space(270.0);
                        ui.label(RichText::new(e).color(DANGER));
                    }
                    let done_ok = pr.finished && !failed;
                    drop(pr);
                    if self.page == Page::Done && done_ok {
                        ui.add_space(270.0);
                        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                        p.line_segment([r.left_center(), r.right_center()], Stroke::new(1.0, LINE));
                        ui.add_space(8.0);
                        toggle(ui, &mut self.launch, "Open MatrixWall now");
                        ui.label(
                            RichText::new(if self.opts.wallpaper_now { "The animated wallpaper is already running behind your icons." } else { "Turn on the wallpaper any time from MatrixWall's Home page." })
                                .font(f(12.0))
                                .color(MUTED),
                        );
                    }
                }
            }
            let _ = Color32::WHITE;
        });
    }
}

fn main() {
    let silent = std::env::args().skip(1).any(|a| a.eq_ignore_ascii_case("/s") || a.eq_ignore_ascii_case("-s") || a.eq_ignore_ascii_case("--silent"));
    if silent {
        let _ = install(Opts::default(), &|_| {});
        return;
    }
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([720.0, 660.0]).with_resizable(false).with_maximize_button(false).with_title("MatrixWall Setup"),
        ..Default::default()
    };
    let previous = installed_version();
    let _ = eframe::run_native(
        "MatrixWall Setup",
        opts,
        Box::new(move |cc| {
            apply_style(&cc.egui_ctx);
            let page = if std::env::var("MW_SETUP_PAGE").as_deref() == Ok("options") { Page::Options } else { Page::Welcome };
            Ok(Box::new(Setup { page, opts: Opts::default(), launch: true, previous, progress: Arc::new(Mutex::new(Progress::default())) }))
        }),
    );
}
