// Windows plumbing: install location, start with Windows, the screensaver
// registration, the still wallpaper and the lock screen picture.

use crate::config::{self, Profile};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::GetShortPathNameW;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

pub const DESKTOP_MUTEX: &str = "Local\\MatrixWall.Desktop";
pub const QUIT_EVENT: &str = "Local\\MatrixWall.Quit";
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const DESKTOP_KEY: &str = "Control Panel\\Desktop";

pub fn install_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("Programs").join("MatrixWall")
}

pub fn installed_exe() -> PathBuf {
    install_dir().join("MatrixWall.exe")
}

/// Installed with the setup (or the Install button)?
pub fn is_installed() -> bool {
    installed_exe().exists()
}

/// The exe the wallpaper and autostart use: the installed copy when there
/// is one, otherwise this exe right where it is (the standalone never copies
/// itself anywhere on its own).
pub fn program_exe() -> PathBuf {
    if is_installed() { installed_exe() } else { std::env::current_exe().unwrap_or_else(|_| installed_exe()) }
}

/// Copy this exe to %LOCALAPPDATA%\Programs\MatrixWall as MatrixWall.exe and
/// MatrixWall.scr, so autostart and the screensaver keep working wherever
/// the downloaded copy goes. Returns the installed exe.
pub fn install() -> std::result::Result<PathBuf, String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = install_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let exe = installed_exe();
    let scr = dir.join("MatrixWall.scr");
    let same = |a: &Path, b: &Path| std::fs::canonicalize(a).ok() == std::fs::canonicalize(b).ok();
    if !same(&me, &exe) {
        let differs = std::fs::read(&me).ok() != std::fs::read(&exe).ok();
        if differs {
            let was_running = wallpaper_running();
            if was_running {
                stop_wallpaper();
            }
            std::fs::copy(&me, &exe).map_err(|e| format!("could not copy to {}: {e}", exe.display()))?;
            if was_running {
                start_wallpaper();
            }
        }
    }
    if std::fs::read(&exe).ok() != std::fs::read(&scr).ok() {
        let _ = std::fs::copy(&exe, &scr);
    }
    Ok(exe)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn reg_set(root: HKEY, key: &str, name: &str, value: &str) -> bool {
    let data = wide(value);
    unsafe {
        RegSetKeyValueW(root, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(data.as_ptr() as *const _), (data.len() * 2) as u32)
            == ERROR_SUCCESS
    }
}

fn reg_delete(root: HKEY, key: &str, name: &str) {
    unsafe {
        let _ = RegDeleteKeyValueW(root, &HSTRING::from(key), &HSTRING::from(name));
    }
}

pub fn set_autostart(on: bool) {
    if on {
        reg_set(HKEY_CURRENT_USER, RUN_KEY, "MatrixWall", &format!("\"{}\" --wallpaper", program_exe().display()));
    } else {
        reg_delete(HKEY_CURRENT_USER, RUN_KEY, "MatrixWall");
    }
}

pub fn wallpaper_running() -> bool {
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &HSTRING::from(DESKTOP_MUTEX)).map(|h| CloseHandle(h)).is_ok() }
}

pub fn start_wallpaper() {
    if !wallpaper_running() {
        let _ = std::process::Command::new(program_exe()).arg("--wallpaper").spawn();
    }
}

pub fn stop_wallpaper() {
    unsafe {
        if let Ok(e) = CreateEventW(None, false, false, &HSTRING::from(QUIT_EVENT)) {
            let _ = SetEvent(e);
            let t = Instant::now();
            while wallpaper_running() && t.elapsed() < Duration::from_secs(4) {
                std::thread::sleep(Duration::from_millis(50));
            }
            // Nobody took it: do not leave it set for the next start.
            let _ = ResetEvent(e);
            let _ = CloseHandle(e);
        }
    }
}

fn current_wallpaper() -> Vec<u16> {
    let mut buf = [0u16; 520];
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, Some(buf.as_mut_ptr() as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    buf.to_vec()
}

/// Repaint the desktop with the normal wallpaper (after our window goes).
pub fn refresh_desktop() {
    let mut cur = current_wallpaper();
    unsafe {
        let _ = SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(cur.as_mut_ptr() as *mut _), SPIF_SENDCHANGE);
    }
}

pub fn set_static_wallpaper(png: &Path) -> std::result::Result<(), String> {
    reg_set(HKEY_CURRENT_USER, DESKTOP_KEY, "WallpaperStyle", "10"); // Fill
    reg_set(HKEY_CURRENT_USER, DESKTOP_KEY, "TileWallpaper", "0");
    let mut p = wide(&png.display().to_string());
    unsafe {
        SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(p.as_mut_ptr() as *mut _), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE).map_err(|e| e.message())
    }
}

/// Primary screen size in real pixels, and its scale (1.0 = 100%).
pub fn screen() -> (u32, u32, f32) {
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        (
            GetSystemMetrics(SM_CXSCREEN).max(320) as u32,
            GetSystemMetrics(SM_CYSCREEN).max(240) as u32,
            GetDpiForSystem().max(96) as f32 / 96.0,
        )
    }
}

pub fn render_still(p: &Profile, name: &str) -> std::result::Result<PathBuf, String> {
    let (w, h, s) = screen();
    // A new file name each time: Windows caches wallpaper / lock pictures by path.
    let dir = config::data_dir();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with(name) && n.ends_with(".png") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let path = dir.join(format!("{name}-{stamp}.png"));
    crate::render::render_png(p, w, h, s, &path).map_err(|e| e.message())?;
    Ok(path)
}

/// The lock screen picture (also shown behind the sign-in box when that
/// option is on in Windows). Windows only allows a still picture here.
pub fn set_lock_screen(png: &Path) -> std::result::Result<(), String> {
    use windows::Storage::StorageFile;
    use windows::System::UserProfile::LockScreen;
    let png = png.to_path_buf();
    std::thread::spawn(move || -> std::result::Result<(), String> {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let f = StorageFile::GetFileFromPathAsync(&HSTRING::from(png.as_os_str())).and_then(|op| op.join()).map_err(|e| e.message())?;
        LockScreen::SetImageFileAsync(&f).and_then(|op| op.join()).map_err(|e| e.message())?;
        Ok(())
    })
    .join()
    .map_err(|_| "lock screen thread crashed".to_string())?
}

const CSP_KEY: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\PersonalizationCSP";

/// Run as admin (`--lock-policy <png>` / `--lock-policy-off`): force the
/// lock picture machine-wide. For PCs where the normal way is refused.
pub fn apply_lock_policy(png: Option<&str>) {
    match png {
        Some(p) => {
            reg_set(HKEY_LOCAL_MACHINE, CSP_KEY, "LockScreenImagePath", p);
            reg_set(HKEY_LOCAL_MACHINE, CSP_KEY, "LockScreenImageUrl", p);
            let one = 1u32.to_le_bytes();
            unsafe {
                let _ = RegSetKeyValueW(HKEY_LOCAL_MACHINE, &HSTRING::from(CSP_KEY), w!("LockScreenImageStatus"), REG_DWORD.0, Some(one.as_ptr() as *const _), 4);
            }
        }
        None => {
            for n in ["LockScreenImagePath", "LockScreenImageUrl", "LockScreenImageStatus"] {
                reg_delete(HKEY_LOCAL_MACHINE, CSP_KEY, n);
            }
        }
    }
}

pub fn run_elevated(args: &str) -> bool {
    let exe = std::env::current_exe().unwrap_or_default();
    unsafe {
        let r = ShellExecuteW(None, w!("runas"), &HSTRING::from(exe.as_os_str()), &HSTRING::from(args), None, SW_HIDE);
        r.0 as isize > 32
    }
}

fn short_path(p: &Path) -> String {
    let w = wide(&p.display().to_string());
    let mut buf = [0u16; 520];
    let n = unsafe { GetShortPathNameW(PCWSTR(w.as_ptr()), Some(&mut buf)) } as usize;
    if n > 0 && n < buf.len() { String::from_utf16_lossy(&buf[..n]) } else { p.display().to_string() }
}

pub fn set_screensaver(on: bool, minutes: u32, secure: bool) {
    let scr = install_dir().join("MatrixWall.scr");
    unsafe {
        if on {
            reg_set(HKEY_CURRENT_USER, DESKTOP_KEY, "SCRNSAVE.EXE", &short_path(&scr));
            reg_set(HKEY_CURRENT_USER, DESKTOP_KEY, "ScreenSaveActive", "1");
            reg_set(HKEY_CURRENT_USER, DESKTOP_KEY, "ScreenSaveTimeOut", &(minutes.max(1) * 60).to_string());
            reg_set(HKEY_CURRENT_USER, DESKTOP_KEY, "ScreenSaverIsSecure", if secure { "1" } else { "0" });
            let _ = SystemParametersInfoW(SPI_SETSCREENSAVETIMEOUT, minutes.max(1) * 60, None, SPIF_SENDCHANGE);
            let _ = SystemParametersInfoW(SPI_SETSCREENSAVEACTIVE, 1, None, SPIF_SENDCHANGE);
        } else {
            reg_delete(HKEY_CURRENT_USER, DESKTOP_KEY, "SCRNSAVE.EXE");
            reg_set(HKEY_CURRENT_USER, DESKTOP_KEY, "ScreenSaveActive", "0");
            let _ = SystemParametersInfoW(SPI_SETSCREENSAVEACTIVE, 0, None, SPIF_SENDCHANGE);
        }
    }
}

pub fn spawn_preview(profile: &str) {
    let exe = std::env::current_exe().unwrap_or_default();
    let _ = std::process::Command::new(exe).arg("--window").arg(profile).spawn();
}

pub fn spawn_saver_test() {
    let _ = std::process::Command::new(program_exe()).arg("/s").spawn();
}
