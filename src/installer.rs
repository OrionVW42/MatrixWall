// Install / uninstall, all in Rust. The same exe is the installer: run as
// "MatrixWall-Setup.exe" (or with --install) it copies itself to
// %LOCALAPPDATA%\Programs\MatrixWall, adds Start menu + Desktop shortcuts and
// an entry in Settings > Apps > Installed apps, then opens the settings.

use crate::system;
use std::path::{Path, PathBuf};
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

const UNINSTALL_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\MatrixWall";

fn known_folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

fn shortcut_paths() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = known_folder(&FOLDERID_Programs) {
        v.push(d.join("MatrixWall.lnk"));
    }
    if let Some(d) = known_folder(&FOLDERID_Desktop) {
        v.push(d.join("MatrixWall.lnk"));
    }
    v
}

fn make_shortcut(lnk: &Path, target: &Path) -> Result<()> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(target.as_os_str()))?;
        if let Some(dir) = target.parent() {
            link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
        }
        link.SetDescription(w!("Matrix wallpaper, screensaver and lock screen"))?;
        let file: IPersistFile = link.cast()?;
        file.Save(&HSTRING::from(lnk.as_os_str()), true)?;
    }
    Ok(())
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

fn message(text: &str, error: bool) {
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), w!("MatrixWall"), if error { MB_ICONERROR } else { MB_ICONINFORMATION });
    }
}

/// Setup: install, then open the settings from the installed copy.
pub fn install() {
    if let Some(exe) = install_quiet() {
        let _ = std::process::Command::new(&exe).spawn();
    }
}

/// Install without opening anything (the settings window's Install button).
pub fn install_quiet() -> Option<std::path::PathBuf> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let exe = match system::install() {
        Ok(e) => e,
        Err(e) => {
            message(&format!("Could not install MatrixWall:\n{e}"), true);
            return None;
        }
    };
    for lnk in shortcut_paths() {
        let _ = make_shortcut(&lnk, &exe);
    }
    let dir = system::install_dir();
    let size_kb = std::fs::metadata(&exe).map(|m| (m.len() / 1024) as u32).unwrap_or(0);
    reg_str(UNINSTALL_KEY, "DisplayName", "MatrixWall");
    reg_str(UNINSTALL_KEY, "DisplayVersion", env!("CARGO_PKG_VERSION"));
    reg_str(UNINSTALL_KEY, "Publisher", "MatrixWall");
    reg_str(UNINSTALL_KEY, "DisplayIcon", &exe.display().to_string());
    reg_str(UNINSTALL_KEY, "InstallLocation", &dir.display().to_string());
    reg_str(UNINSTALL_KEY, "UninstallString", &format!("\"{}\" --uninstall", exe.display()));
    reg_dword(UNINSTALL_KEY, "EstimatedSize", size_kb * 2);
    reg_dword(UNINSTALL_KEY, "NoModify", 1);
    reg_dword(UNINSTALL_KEY, "NoRepair", 1);
    Some(exe)
}

/// Keep Settings > Apps showing the right version after a self-update.
pub fn set_display_version(ver: &str) {
    reg_str(UNINSTALL_KEY, "DisplayVersion", ver);
}

/// Step 1 (from the installed exe): undo everything, then hand over to a
/// temporary copy that can delete the program folder once this exe exits.
pub fn uninstall() {
    let ok = unsafe {
        MessageBoxW(None, w!("Remove MatrixWall and put your normal wallpaper and screensaver back?"), w!("MatrixWall"), MB_YESNO | MB_ICONQUESTION)
    } == IDYES;
    if !ok {
        return;
    }
    system::stop_wallpaper();
    system::set_autostart(false);
    system::set_screensaver(false, 10, false);
    system::refresh_desktop();
    for lnk in shortcut_paths() {
        let _ = std::fs::remove_file(lnk);
    }
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(UNINSTALL_KEY));
    }
    let tmp = std::env::temp_dir().join(format!("MatrixWall-uninstall-{}.exe", std::process::id()));
    let me = std::env::current_exe().unwrap_or_default();
    if std::fs::copy(&me, &tmp).is_ok() {
        let _ = std::process::Command::new(&tmp).arg("--uninstall-finish").arg(system::install_dir()).spawn();
    }
}

/// Step 2 (from the temporary copy): delete the program folder.
pub fn uninstall_finish(dir: &str) {
    let dir = PathBuf::from(dir);
    // Only ever delete our own folder.
    if dir.file_name().map(|n| n == "MatrixWall").unwrap_or(false) {
        for _ in 0..40 {
            if std::fs::remove_dir_all(&dir).is_ok() || !dir.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }
    message("MatrixWall has been removed. Your settings are kept in %APPDATA%\\MatrixWall in case you come back.", false);
}
