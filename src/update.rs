//! Self-update from GitHub Releases (same design as SpaceMaster): check at
//! start (or from Help > Check for updates), download the new MatrixWall.exe
//! in the background, verify its SHA-256 against the release's
//! matrixwall-update.json, and swap it in on restart. Downloads go through
//! Windows' own WinHTTP inside this process: no helper programs are started.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

pub const REPO: &str = "OrionVW42/MatrixWall";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const MAX_EXE: u64 = 200 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Idle,
    Checking,
    UpToDate,
    Downloading(String),
    Ready(String),
    Failed(String),
}

fn update_dir() -> PathBuf {
    crate::config::data_dir().join("update")
}

// ---------- HTTPS through WinHTTP ----------

#[link(name = "winhttp", kind = "raw-dylib")]
unsafe extern "system" {
    fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> isize;
    fn WinHttpSetTimeouts(h: isize, resolve: i32, connect: i32, send: i32, recv: i32) -> i32;
    fn WinHttpConnect(s: isize, host: *const u16, port: u16, r: u32) -> isize;
    fn WinHttpOpenRequest(c: isize, verb: *const u16, path: *const u16, ver: *const u16, refer: *const u16, accept: *const *const u16, flags: u32) -> isize;
    fn WinHttpSendRequest(r: isize, headers: *const u16, hlen: u32, opt: *const c_void, olen: u32, total: u32, ctx: usize) -> i32;
    fn WinHttpReceiveResponse(r: isize, res: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(r: isize, level: u32, name: *const u16, buf: *mut c_void, len: *mut u32, index: *mut u32) -> i32;
    fn WinHttpQueryOption(h: isize, opt: u32, buf: *mut c_void, len: *mut u32) -> i32;
    fn WinHttpQueryDataAvailable(r: isize, n: *mut u32) -> i32;
    fn WinHttpReadData(r: isize, buf: *mut c_void, n: u32, read: *mut u32) -> i32;
    fn WinHttpCloseHandle(h: isize) -> i32;
}

#[link(name = "bcrypt", kind = "raw-dylib")]
unsafe extern "system" {
    fn BCryptCreateHash(alg: isize, h: *mut isize, obj: *mut u8, objlen: u32, secret: *const u8, slen: u32, flags: u32) -> i32;
    fn BCryptHashData(h: isize, d: *const u8, n: u32, flags: u32) -> i32;
    fn BCryptFinishHash(h: isize, out: *mut u8, n: u32, flags: u32) -> i32;
    fn BCryptDestroyHash(h: isize) -> i32;
}
const SHA256_PSEUDO: isize = 0x41;

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

struct Hnd(isize);
impl Drop for Hnd {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

fn host_ok(url: &str) -> bool {
    let u = url.to_lowercase();
    [
        "https://github.com/",
        "https://api.github.com/",
        "https://objects.githubusercontent.com/",
        "https://release-assets.githubusercontent.com/",
        "https://github-releases.githubusercontent.com/",
    ]
    .iter()
    .any(|h| u.starts_with(h))
}

/// GET an https:// URL from GitHub. With `out`, the body is streamed into that file.
fn https_get(url: &str, out: Option<&Path>) -> Result<Vec<u8>, String> {
    if !host_ok(url) {
        return Err(format!("refused to download from {url}"));
    }
    let rest = url.strip_prefix("https://").ok_or("only https is allowed")?;
    let (host, path) = rest.split_once('/').map(|(h, p)| (h, format!("/{p}"))).unwrap_or((rest, "/".into()));
    unsafe {
        let s = Hnd(WinHttpOpen(w("MatrixWall-updater").as_ptr(), 4, null(), null(), 0));
        if s.0 == 0 {
            return Err("could not start a web connection".into());
        }
        WinHttpSetTimeouts(s.0, 15_000, 15_000, 30_000, 60_000);
        let c = Hnd(WinHttpConnect(s.0, w(host).as_ptr(), 443, 0));
        if c.0 == 0 {
            return Err("could not reach GitHub".into());
        }
        let r = Hnd(WinHttpOpenRequest(c.0, w("GET").as_ptr(), w(&path).as_ptr(), null(), null(), null(), 0x0080_0000));
        if r.0 == 0 {
            return Err("could not reach GitHub".into());
        }
        let headers = w("Accept: application/vnd.github+json, application/octet-stream\r\n");
        if WinHttpSendRequest(r.0, headers.as_ptr(), u32::MAX, null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(r.0, null_mut()) == 0 {
            return Err("no connection to GitHub".into());
        }
        let mut status = 0u32;
        let mut len = 4u32;
        WinHttpQueryHeaders(r.0, 19 | 0x2000_0000, null(), &mut status as *mut u32 as *mut c_void, &mut len, null_mut());
        if status != 200 {
            return Err(format!("GitHub answered {status}"));
        }
        // Redirects must stay on GitHub.
        let mut ubuf = [0u16; 2048];
        let mut ulen = (ubuf.len() * 2) as u32;
        if WinHttpQueryOption(r.0, 34, ubuf.as_mut_ptr() as *mut c_void, &mut ulen) != 0 {
            let n = ubuf.iter().position(|&c| c == 0).unwrap_or(ubuf.len());
            let final_url = String::from_utf16_lossy(&ubuf[..n]);
            if !host_ok(&final_url) {
                return Err(format!("refused to download from {final_url}"));
            }
        }
        let mut file = match out {
            Some(p) => Some(std::fs::File::create(p).map_err(|e| e.to_string())?),
            None => None,
        };
        let mut body = Vec::new();
        let mut total = 0u64;
        let mut chunk = vec![0u8; 1 << 16];
        loop {
            let mut avail = 0u32;
            if WinHttpQueryDataAvailable(r.0, &mut avail) == 0 {
                return Err("the download was interrupted".into());
            }
            if avail == 0 {
                break;
            }
            let mut read = 0u32;
            if WinHttpReadData(r.0, chunk.as_mut_ptr() as *mut c_void, avail.min(chunk.len() as u32), &mut read) == 0 {
                return Err("the download was interrupted".into());
            }
            total += read as u64;
            if total > MAX_EXE {
                return Err("the download is unexpectedly large".into());
            }
            match &mut file {
                Some(f) => std::io::Write::write_all(f, &chunk[..read as usize]).map_err(|e| e.to_string())?,
                None => body.extend_from_slice(&chunk[..read as usize]),
            }
        }
        Ok(body)
    }
}

pub fn sha256_file(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = 0isize;
    unsafe {
        if BCryptCreateHash(SHA256_PSEUDO, &mut h, null_mut(), 0, null(), 0, 0) != 0 || h == 0 {
            return None;
        }
    }
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = match f.read(&mut buf) {
            Ok(n) => n,
            Err(_) => {
                unsafe { BCryptDestroyHash(h) };
                return None;
            }
        };
        if n == 0 {
            break;
        }
        unsafe { BCryptHashData(h, buf.as_ptr(), n as u32, 0) };
    }
    let mut out = [0u8; 32];
    unsafe {
        BCryptFinishHash(h, out.as_mut_ptr(), 32, 0);
        BCryptDestroyHash(h);
    }
    Some(out.iter().map(|b| format!("{b:02x}")).collect())
}

// ---------- releases ----------

fn parse_ver(s: &str) -> Vec<u32> {
    s.trim_start_matches(['v', 'V']).split(['.', '-']).map(|x| x.parse().unwrap_or(0)).collect()
}

fn newer(a: &str, b: &str) -> bool {
    let (x, y) = (parse_ver(a), parse_ver(b));
    for i in 0..x.len().max(y.len()) {
        let (m, n) = (*x.get(i).unwrap_or(&0), *y.get(i).unwrap_or(&0));
        if m != n {
            return m > n;
        }
    }
    false
}

pub struct Release {
    pub version: String,
    exe_url: String,
    manifest_url: String,
}

/// The newest release, if it is newer than this build.
pub fn latest() -> Result<Option<Release>, String> {
    let body = match https_get(&format!("https://api.github.com/repos/{REPO}/releases/latest"), None) {
        Err(e) if e.ends_with("404") => return Err("no releases on GitHub yet".into()),
        r => r?,
    };
    let v: serde_json::Value = serde_json::from_slice(&body).map_err(|_| "GitHub sent an unexpected answer")?;
    let tag = v["tag_name"].as_str().ok_or("GitHub sent an unexpected answer")?;
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    if !newer(&version, VERSION) {
        return Ok(None);
    }
    let find = |name: &str| {
        v["assets"].as_array()?.iter().find(|a| a["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name)))?["browser_download_url"].as_str().map(String::from)
    };
    match (find("MatrixWall.exe"), find("matrixwall-update.json")) {
        (Some(exe_url), Some(manifest_url)) => Ok(Some(Release { version, exe_url, manifest_url })),
        _ => Err(format!("version {version} is on GitHub but its files are incomplete")),
    }
}

/// Downloads and verifies the new version into %APPDATA%\MatrixWall\update. Nothing is replaced yet.
pub fn download(rel: &Release) -> Result<(), String> {
    let m = https_get(&rel.manifest_url, None)?;
    let mv: serde_json::Value = serde_json::from_slice(&m).map_err(|_| "update manifest is unreadable")?;
    let sha = mv["sha256"].as_str().ok_or("update manifest has no checksum")?.to_lowercase();
    let size = mv["size"].as_u64().unwrap_or(0);
    if size > MAX_EXE {
        return Err("update file is unexpectedly large".into());
    }
    let dir = update_dir();
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join("MatrixWall.exe");
    https_get(&rel.exe_url, Some(&file))?;
    let got = sha256_file(&file).unwrap_or_default();
    let len = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
    if got != sha || (size > 0 && len != size) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err("the download did not match its checksum, so it was thrown away".into());
    }
    std::fs::write(dir.join("ready.txt"), format!("{}\n{}\n", rel.version, sha)).map_err(|e| e.to_string())?;
    Ok(())
}

/// A downloaded, verified update waiting to be swapped in: (version, file).
pub fn pending() -> Option<(String, PathBuf)> {
    let dir = update_dir();
    let txt = std::fs::read_to_string(dir.join("ready.txt")).ok()?;
    let mut l = txt.lines();
    let (ver, sha) = (l.next()?.trim().to_string(), l.next()?.trim().to_string());
    let file = dir.join("MatrixWall.exe");
    if !newer(&ver, VERSION) || sha256_file(&file)? != sha {
        let _ = std::fs::remove_dir_all(&dir);
        return None;
    }
    Some((ver, file))
}

/// A running exe can be renamed but not overwritten: rename it to .old, copy
/// the new one in. Puts the old one back if anything goes wrong.
fn swap(target: &Path, new: &Path) -> bool {
    let old = target.with_extension("exe.old");
    let _ = std::fs::remove_file(&old);
    if target.exists() && std::fs::rename(target, &old).is_err() {
        return false;
    }
    if std::fs::copy(new, target).is_err() || sha256_file(target) != sha256_file(new) {
        let _ = std::fs::remove_file(target);
        let _ = std::fs::rename(&old, target);
        return false;
    }
    true
}

/// Swaps the verified update in (this exe, and the installed copy + screensaver
/// when there is one), restarts the wallpaper on the new version and opens
/// the settings again. Returns false (and changes nothing) if it can't.
pub fn apply_and_restart() -> bool {
    let Some((ver, file)) = pending() else { return false };
    let Ok(me) = std::env::current_exe() else { return false };
    let wallpaper_was_running = crate::system::wallpaper_running();
    if wallpaper_was_running {
        crate::system::stop_wallpaper();
    }
    if !swap(&me, &file) {
        if wallpaper_was_running {
            crate::system::start_wallpaper();
        }
        return false;
    }
    let installed = crate::system::installed_exe();
    if installed.exists() && std::fs::canonicalize(&installed).ok() != std::fs::canonicalize(&me).ok() {
        let _ = swap(&installed, &file);
    }
    if installed.exists() {
        let scr = crate::system::install_dir().join("MatrixWall.scr");
        let _ = std::fs::copy(&installed, &scr);
        crate::installer::set_display_version(&ver);
    }
    let _ = std::fs::remove_dir_all(update_dir());
    if wallpaper_was_running {
        crate::system::start_wallpaper();
    }
    std::process::Command::new(&me).arg("--updated").spawn().is_ok()
}

/// Removes previous versions left behind by an update.
pub fn cleanup_old() {
    let mut targets = vec![crate::system::installed_exe()];
    if let Ok(me) = std::env::current_exe() {
        targets.push(me);
    }
    for t in targets {
        let old = t.with_extension("exe.old");
        for _ in 0..10 {
            if !old.exists() || std::fs::remove_file(&old).is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
    }
}

/// Check, and download when there is something newer. Runs on a background thread.
pub fn check_and_download(set: &dyn Fn(Status)) {
    set(Status::Checking);
    if let Some((v, _)) = pending() {
        set(Status::Ready(v));
        return;
    }
    match latest() {
        Ok(None) => set(Status::UpToDate),
        Ok(Some(rel)) => {
            set(Status::Downloading(rel.version.clone()));
            match download(&rel) {
                Ok(()) => set(Status::Ready(rel.version)),
                Err(e) => set(Status::Failed(e)),
            }
        }
        Err(e) => set(Status::Failed(e)),
    }
}
