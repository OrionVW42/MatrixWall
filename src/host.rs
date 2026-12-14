// Where the animation runs: behind the desktop icons, as the screensaver,
// in the little preview box of Windows' screensaver settings, or in a normal
// window (live preview from the settings app).

use crate::config::{self, DesktopMode, Profile, Target};
use crate::engine::Scene;
use crate::render::WindowRenderer;
use crate::system;
use std::cell::Cell;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// Debug log (%APPDATA%\\MatrixWall\\debug.log), only when MW_LOG is set.
pub fn log(msg: &str) {
    if std::env::var_os("MW_LOG").is_some() {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(config::data_dir().join("debug.log")) {
            let _ = writeln!(f, "{:?} {msg}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0));
        }
    }
}

#[derive(Clone, PartialEq)]
pub enum Host {
    Desktop,
    Saver,
    SaverPreview(isize),
    Window(String),
}

thread_local! {
    static QUIT: Cell<bool> = const { Cell::new(false) };
    static SAVER: Cell<bool> = const { Cell::new(false) };
    static MOUSE0: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    static STARTED: Cell<Option<Instant>> = const { Cell::new(None) };
    static RESIZED: Cell<Option<(u32, u32)>> = const { Cell::new(None) };
}

fn quit() {
    QUIT.with(|q| q.set(true));
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let saver = SAVER.with(|s| s.get());
        // The screensaver ignores input for its first half second (the click
        // or key that started it can arrive late).
        let settled = STARTED.with(|s| s.get()).is_some_and(|t| t.elapsed() > Duration::from_millis(600));
        match msg {
            WM_DESTROY | WM_CLOSE => {
                quit();
                if msg == WM_DESTROY {
                    PostQuitMessage(0);
                }
                return LRESULT(0);
            }
            WM_SIZE => {
                let (w, h) = ((lp.0 & 0xffff) as u32, ((lp.0 >> 16) & 0xffff) as u32);
                RESIZED.with(|r| r.set(Some((w, h))));
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_SETCURSOR if saver => {
                SetCursor(None);
                return LRESULT(1);
            }
            WM_MOUSEMOVE if saver => {
                let (x, y) = ((lp.0 & 0xffff) as i16 as i32, ((lp.0 >> 16) & 0xffff) as i16 as i32);
                match MOUSE0.with(|m| m.get()) {
                    None => MOUSE0.with(|m| m.set(Some((x, y)))),
                    Some((x0, y0)) if settled && ((x - x0).abs() > 10 || (y - y0).abs() > 10) => quit(),
                    _ => {}
                }
            }
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_MOUSEWHEEL if saver && settled => quit(),
            WM_KEYDOWN if wp.0 == 0x1B => quit(), // Esc closes the preview window
            WM_ACTIVATEAPP if saver && settled && wp.0 == 0 => quit(),
            WM_SYSCOMMAND if saver && (wp.0 & 0xfff0) as u32 == SC_SCREENSAVE => return LRESULT(0),
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

fn virtual_screen() -> RECT {
    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        RECT { left: x, top: y, right: x + GetSystemMetrics(SM_CXVIRTUALSCREEN), bottom: y + GetSystemMetrics(SM_CYVIRTUALSCREEN) }
    }
}

/// Put our window behind the desktop icons.
///
/// The recipe follows what working live-wallpaper apps do (Lively, rexpaper,
/// kirie; see README "How it reaches the desktop"):
/// - Ask Progman ONCE with 0x052C (wParam 0xD, lParam 1) to split off the
///   wallpaper WorkerW. Explorer reference-counts that request and lParam 0
///   RELEASES it again, so never send a second (.., 0) message.
/// - Windows 11 24H2+ ("raised desktop"): the icons (SHELLDLL_DefView) and the
///   WorkerW are children of Progman, which has no redirection bitmap, so only
///   LAYERED children are drawn. We become a layered (alpha 255) child of
///   Progman directly below the icons, with Explorer's WorkerW at the bottom.
///   Layered child windows also need the Windows 8+ manifest (build.rs).
/// - Older Windows: the WorkerW is a separate top-level window behind the
///   one holding the icons; we become its child.
/// - Never RedrawWindow(Progman) on a raised desktop: that drops the layer.
unsafe fn attach_to_desktop(hwnd: HWND) -> bool {
    unsafe {
        let Ok(progman) = FindWindowW(w!("Progman"), None) else { return false };
        let vs = virtual_screen();
        let full = (vs.right - vs.left, vs.bottom - vs.top);
        let raised = || {
            (
                FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), None).ok(),
                FindWindowExW(Some(progman), None, w!("WorkerW"), None).ok(),
            )
        };
        let classic_worker = || {
            let mut worker = HWND::default();
            unsafe extern "system" fn find(top: HWND, lp: LPARAM) -> BOOL {
                unsafe {
                    if FindWindowExW(Some(top), None, w!("SHELLDLL_DefView"), None).is_ok() {
                        if let Ok(w) = FindWindowExW(None, Some(top), w!("WorkerW"), None) {
                            *(lp.0 as *mut HWND) = w;
                        }
                    }
                    TRUE
                }
            }
            let _ = EnumWindows(Some(find), LPARAM(&mut worker as *mut HWND as isize));
            (!worker.0.is_null()).then_some(worker)
        };
        let have_worker = |r: &(Option<HWND>, Option<HWND>)| r.1.is_some() || classic_worker().is_some();

        // Always ask once. On builds below 27000 this is also what makes the
        // icon layer (DefView) transparent: Microsoft: "the DefView does not
        // render with transparency today unless you have HDR enabled ... or
        // there is a slideshow animation going" (quoted in Lively #2074).
        // It is reference-counted; we release our reference when we exit.
        let _ = SendMessageTimeoutW(progman, 0x052C, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, None);
        for _ in 0..20 {
            if have_worker(&raised()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }

        match raised() {
            (Some(defview), worker) => {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (WS_EX_LAYERED.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize);
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
                SetWindowLongPtrW(hwnd, GWL_STYLE, (WS_CHILD.0 | WS_VISIBLE.0) as isize);
                let _ = SetParent(hwnd, Some(progman));
                let mut pt = POINT { x: vs.left, y: vs.top };
                let _ = ScreenToClient(progman, &mut pt);
                let _ = SetWindowPos(hwnd, Some(defview), pt.x, pt.y, full.0, full.1, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                if let Some(worker) = worker {
                    let _ = SetWindowPos(worker, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
                }
                GetParent(hwnd).ok() == Some(progman)
            }
            _ => {
                let Some(worker) = classic_worker() else { return false };
                SetWindowLongPtrW(hwnd, GWL_STYLE, (WS_CHILD.0 | WS_VISIBLE.0) as isize);
                let _ = SetParent(hwnd, Some(worker));
                let mut pt = POINT { x: vs.left, y: vs.top };
                let _ = ScreenToClient(worker, &mut pt);
                let _ = SetWindowPos(hwnd, Some(HWND_TOP), pt.x, pt.y, full.0, full.1, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                GetParent(hwnd).ok() == Some(worker)
            }
        }
    }
}

/// On a raised desktop Explorer can reshuffle Progman's children (or lose
/// our window when it restarts). True when we are still right below the icons.
fn still_attached(hwnd: HWND) -> bool {
    unsafe {
        let Ok(progman) = FindWindowW(w!("Progman"), None) else { return false };
        let Ok(parent) = GetParent(hwnd) else { return false };
        if parent != progman {
            // Classic layout: being a child of a live window is enough.
            return IsWindow(Some(parent)).as_bool() && parent != GetDesktopWindow();
        }
        match FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), None) {
            Ok(defview) => GetWindow(defview, GW_HWNDNEXT).ok() == Some(hwnd),
            Err(_) => true,
        }
    }
}

/// The window you are using hides the desktop: it is fullscreen, or it is
/// maximized and there is only one monitor. Then nobody can see the
/// wallpaper and we draw nothing. When the desktop itself (or nothing) is in
/// front, we always draw.
fn front_window_hides_desktop() -> bool {
    unsafe {
        if fullscreen_app_in_front() {
            return true;
        }
        let fg = GetForegroundWindow();
        if fg.0.is_null() || !IsZoomed(fg).as_bool() || IsIconic(fg).as_bool() {
            return false;
        }
        GetSystemMetrics(SM_CMONITORS) <= 1
    }
}

/// A game or video is fullscreen in front: no one can see the desktop, so
/// stop drawing until it goes away.
fn fullscreen_app_in_front() -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return false;
        }
        let mut cls = [0u16; 64];
        let n = GetClassNameW(fg, &mut cls) as usize;
        let cls = String::from_utf16_lossy(&cls[..n]);
        if cls == "Progman" || cls == "WorkerW" || cls == "Shell_TrayWnd" {
            return false;
        }
        let mut r = RECT::default();
        if GetWindowRect(fg, &mut r).is_err() {
            return false;
        }
        let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(mon, &mut mi).as_bool() {
            return false;
        }
        let m = mi.rcMonitor;
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

fn screensaver_running() -> bool {
    let mut on = BOOL(0);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETSCREENSAVERRUNNING, 0, Some(&mut on as *mut BOOL as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    on.as_bool()
}

pub fn run(host: Host) {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let saver = host == Host::Saver;
        SAVER.with(|s| s.set(saver));

        // One desktop wallpaper at a time; the settings app can ask it to quit.
        let mut quit_event = None;
        let mut _mutex = None;
        if host == Host::Desktop {
            let m = CreateMutexW(None, false, &HSTRING::from(system::DESKTOP_MUTEX));
            if GetLastError() == ERROR_ALREADY_EXISTS {
                return;
            }
            _mutex = m.ok();
            if let Ok(e) = CreateEventW(None, false, false, &HSTRING::from(system::QUIT_EVENT)) {
                let _ = ResetEvent(e);
                quit_event = Some(e);
            }
        }

        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let class = w!("MatrixWallSurface");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let vs = virtual_screen();
        let (vw, vh) = (vs.right - vs.left, vs.bottom - vs.top);
        // Raised desktop (24H2+): create the window directly as a layered child
        // of Progman instead of re-parenting a popup (cross-process SetParent).
        let direct_parent = if host == Host::Desktop && std::env::var_os("MW_REPARENT").is_none() {
            FindWindowW(w!("Progman"), None).ok().filter(|p| (GetWindowLongPtrW(*p, GWL_EXSTYLE) as u32) & WS_EX_NOREDIRECTIONBITMAP.0 != 0)
        } else {
            None
        };
        if let Some(progman) = direct_parent {
            let _ = SendMessageTimeoutW(progman, 0x052C, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, None);
        }
        let hwnd = match &host {
            Host::Desktop if direct_parent.is_some() => {
                let progman = direct_parent.unwrap();
                let mut pt = POINT { x: vs.left, y: vs.top };
                let _ = ScreenToClient(progman, &mut pt);
                CreateWindowExW(WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, class, w!("MatrixWall"), WS_CHILD | WS_VISIBLE, pt.x, pt.y, vw, vh, Some(progman), None, Some(hinst), None)
            }
            Host::Desktop => CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class, w!("MatrixWall"), WS_POPUP, vs.left, vs.top, vw, vh, None, None, Some(hinst), None),
            Host::Saver => CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, class, w!("MatrixWall"), WS_POPUP | WS_VISIBLE, vs.left, vs.top, vw, vh, None, None, Some(hinst), None),
            Host::SaverPreview(parent) => {
                let parent = HWND(*parent as *mut _);
                let mut r = RECT::default();
                let _ = GetClientRect(parent, &mut r);
                CreateWindowExW(WINDOW_EX_STYLE(0), class, w!("MatrixWall"), WS_CHILD | WS_VISIBLE, 0, 0, r.right, r.bottom, Some(parent), None, Some(hinst), None)
            }
            Host::Window(name) => CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                &HSTRING::from(format!("MatrixWall preview: {name}  (Esc closes)")),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                1200,
                700,
                None,
                None,
                Some(hinst),
                None,
            ),
        };
        let Ok(hwnd) = hwnd else { return };

        if host == Host::Desktop {
            // Layered from the start (as working wallpaper apps do), fully opaque.
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            let ok = if let Some(progman) = direct_parent {
                // Directly below the icons; Explorer's WorkerW to the bottom.
                if let Ok(defview) = FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), None) {
                    let _ = SetWindowPos(hwnd, Some(defview), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
                if let Ok(worker) = FindWindowExW(Some(progman), None, w!("WorkerW"), None) {
                    let _ = SetWindowPos(worker, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
                true
            } else {
                attach_to_desktop(hwnd)
            };
            log(&format!("attach_to_desktop -> {ok}, parent={:?}", GetParent(hwnd)));
            if !ok {
                return;
            }
        }
        if saver {
            let _ = SetForegroundWindow(hwnd);
            let _ = ShowCursor(false);
        }
        STARTED.with(|s| s.set(Some(Instant::now())));

        let mut cr = RECT::default();
        let _ = GetClientRect(hwnd, &mut cr);
        let (mut w, mut h) = (cr.right.max(1) as u32, cr.bottom.max(1) as u32);
        let dpi_scale = match host {
            Host::SaverPreview(_) => 0.35,
            _ => GetDpiForWindow(hwnd).max(96) as f32 / 96.0,
        };

        let target = match host {
            Host::Desktop => Target::Desktop,
            _ => Target::Screensaver,
        };
        let profile_of = |c: &config::Config| -> Profile {
            match &host {
                Host::Window(name) => c.profile(name),
                _ => c.profile_for(target),
            }
        };
        let mut cfg = config::load();
        let mut mtime = config::config_mtime();
        let Ok(mut renderer) = WindowRenderer::new(hwnd, w, h, host == Host::Desktop && std::env::var("MW_PRESENT").as_deref() != Ok("hwnd")) else { return };
        let mut scene = Scene::new(&profile_of(&cfg), w as f32, h as f32, dpi_scale);

        let mut last_check = Instant::now();
        let mut paused = false;
        let mut frames_drawn = 0u64;
        let mut next = Instant::now();
        let mut msg = MSG::default();
        // False when our window vanished on its own (Explorer restarted).
        let mut deliberate = host != Host::Desktop;
        loop {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    quit();
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if QUIT.with(|q| q.get()) {
                break;
            }
            if let Some(e) = quit_event {
                if WaitForSingleObject(e, 0) == WAIT_OBJECT_0 {
                    deliberate = true;
                    break;
                }
            }
            if let Host::SaverPreview(p) = host {
                if !IsWindow(Some(HWND(p as *mut _))).as_bool() {
                    break;
                }
            }
            if let Some((nw, nh)) = RESIZED.with(|r| r.take()) {
                if (nw, nh) != (w, h) && nw > 0 && nh > 0 {
                    (w, h) = (nw, nh);
                    renderer.resize(w, h);
                    scene = Scene::new(scene.profile(), w as f32, h as f32, dpi_scale);
                }
            }

            // Once a second: settings changed? screen layout changed? paused?
            if last_check.elapsed() >= Duration::from_secs(1) {
                last_check = Instant::now();
                let m = config::config_mtime();
                if m != mtime {
                    mtime = m;
                    cfg = config::load();
                    if host == Host::Desktop && cfg.desktop_mode != DesktopMode::Animated {
                        deliberate = true;
                        break;
                    }
                    let p = profile_of(&cfg);
                    if &p != scene.profile() {
                        scene = Scene::new(&p, w as f32, h as f32, dpi_scale);
                    }
                }
                if host == Host::Desktop {
                    let vs2 = virtual_screen();
                    if vs2 != vs && (vs2.right - vs2.left, vs2.bottom - vs2.top) != (w as i32, h as i32) {
                        // Monitors changed: start over with the new layout.
                        let _ = DestroyWindow(hwnd);
                        if let Some(m) = _mutex.take() {
                            let _ = CloseHandle(m);
                        }
                        let exe = std::env::current_exe().unwrap_or_default();
                        let _ = std::process::Command::new(exe).arg("--wallpaper").spawn();
                        return;
                    }
                    if !still_attached(hwnd) {
                        if let Some(progman) = direct_parent {
                            if let Ok(defview) = FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), None) {
                                let _ = SetWindowPos(hwnd, Some(defview), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                            }
                            if let Ok(worker) = FindWindowExW(Some(progman), None, w!("WorkerW"), None) {
                                let _ = SetWindowPos(worker, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                            }
                        } else {
                            attach_to_desktop(hwnd);
                        }
                    }
                    // Draw nothing while no one can see the desktop.
                    let was = paused;
                    paused = (cfg.pause_fullscreen && front_window_hides_desktop()) || screensaver_running();
                    if paused != was {
                        log(&format!("paused={paused}"));
                    }
                }
            }

            let fps = scene.profile().fps.clamp(5, 60);
            let frame_time = Duration::from_secs_f64(1.0 / fps as f64);
            if !paused {
                let ok = renderer.frame(&mut scene);
                if !ok || frames_drawn < 3 {
                    log(&format!("frame {frames_drawn} ok={ok} err={:?}", renderer.last_error()));
                }
                frames_drawn += 1;
            }
            next += frame_time;
            let now = Instant::now();
            if next < now {
                next = now;
            }
            let wait = if paused { Duration::from_millis(250) } else { next - now };
            // Sleep, but wake up for window messages (input, close).
            let _ = MsgWaitForMultipleObjects(None, false, wait.as_millis() as u32, QS_ALLINPUT);
        }

        if saver {
            let _ = ShowCursor(true);
        }
        let _ = DestroyWindow(hwnd);
        if host == Host::Desktop && !deliberate {
            // Explorer restarted and took our window with it: wait for the new
            // desktop and start again.
            if let Some(m) = _mutex.take() {
                let _ = CloseHandle(m);
            }
            for _ in 0..60 {
                std::thread::sleep(Duration::from_millis(500));
                if FindWindowW(w!("Progman"), None).is_ok() {
                    break;
                }
            }
            std::thread::sleep(Duration::from_secs(2));
            let exe = std::env::current_exe().unwrap_or_default();
            let _ = std::process::Command::new(exe).arg("--wallpaper").spawn();
            return;
        }
        if host == Host::Desktop {
            if let Ok(progman) = FindWindowW(w!("Progman"), None) {
                let raised = (GetWindowLongPtrW(progman, GWL_EXSTYLE) as u32) & WS_EX_NOREDIRECTIONBITMAP.0 != 0;
                // Classic desktops need a repaint to drop our last frame; on a
                // raised desktop a repaint destroys Explorer's WorkerW (Lively).
                if !raised {
                    system::refresh_desktop();
                }
            }
        }
    }
}
