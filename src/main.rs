// MatrixWall: animated Matrix / nerd-gamer wallpaper, screensaver and lock
// screen picture for Windows. One exe does everything:
//   (no args)            settings window
//   --wallpaper          the animated wallpaper behind the desktop icons
//   --window <theme>     live preview window
//   /s  /p <hwnd>  /c    screensaver (the same exe, copied as MatrixWall.scr)
//   --lock-policy <png> | --lock-policy-off   (run as admin by the settings)
//   --install / --uninstall   (named "MatrixWall-Setup.exe" it installs itself)
#![windows_subsystem = "windows"]

mod config;
mod content;
mod engine;
mod gui;
mod host;
mod installer;
mod render;
mod system;
mod theme;
mod update;

use host::Host;

fn main() {
    // Write panics to %APPDATA%\\MatrixWall\\crash.log (there is no console).
    std::panic::set_hook(Box::new(|info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let _ = std::fs::write(config::data_dir().join("crash.log"), format!("{info}\n{bt}"));
    }));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a0 = args.first().map(|s| s.to_lowercase()).unwrap_or_default();
    let next = || args.get(1).cloned();
    // Screensaver arguments come as "/p 1234" or "/p:1234".
    let hwnd_arg = || -> Option<isize> {
        a0.split_once(':').map(|(_, v)| v.to_string()).or_else(next).and_then(|v| v.trim().parse().ok())
    };
    let exe_name = std::env::current_exe().ok().and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_lowercase())).unwrap_or_default();
    // Named "...Setup.exe": install (with /S: silently, nothing opens afterwards).
    if exe_name.contains("setup") {
        if a0 == "/s" {
            installer::install_quiet();
        } else if a0.is_empty() {
            installer::install();
        }
        return;
    }
    match a0.as_str() {
        "--install" => installer::install(),
        "--updated" => {
            update::cleanup_old();
            gui::run()
        }
        "--uninstall" => installer::uninstall(),
        "--uninstall-finish" => installer::uninstall_finish(&next().unwrap_or_default()),
        "--wallpaper" => host::run(Host::Desktop),
        "--window" => host::run(Host::Window(next().unwrap_or_default())),
        "--lock-policy" => system::apply_lock_policy(next().as_deref()),
        "--lock-policy-off" => system::apply_lock_policy(None),
        // Development: draw the app icon.
        "--make-icon" => {
            let _ = render::make_icon(std::path::Path::new(&next().unwrap_or_else(|| "app.ico".into())));
        }
        // --still <theme> <out.png> [width height]: render a picture of a theme.
        "--still" => {
            let p = config::load().profile(&next().unwrap_or_default());
            let out = args.get(2).cloned().unwrap_or_else(|| "matrixwall.png".into());
            let (sw, sh, scale) = system::screen();
            let w = args.get(3).and_then(|v| v.parse().ok()).unwrap_or(sw);
            let h = args.get(4).and_then(|v| v.parse().ok()).unwrap_or(sh);
            let _ = render::render_png(&p, w, h, scale, std::path::Path::new(&out));
        }
        s if s.starts_with("/s") || s.starts_with("-s") => host::run(Host::Saver),
        s if s.starts_with("/p") || s.starts_with("-p") => {
            if let Some(h) = hwnd_arg() {
                host::run(Host::SaverPreview(h))
            }
        }
        _ => gui::run(),
    }
}
