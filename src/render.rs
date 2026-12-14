// Direct2D + DirectWrite drawing. The GPU does the blending and the fade, and
// every piece of text is laid out once and cached, so a frame costs the CPU
// little more than a few hundred draw calls.

use crate::config::Profile;
use crate::engine::{Canvas, Rgb, Scene};
use std::collections::HashMap;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Gdi::{GetDC, ReleaseDC};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::*;

pub struct Gfx {
    pub d2d: ID2D1Factory,
    dw: IDWriteFactory,
    formats: HashMap<(u32, bool), IDWriteTextFormat>,
    layouts: HashMap<(String, u32, bool), IDWriteTextLayout>,
    font: String,
}

impl Gfx {
    pub fn new() -> Result<Gfx> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            Ok(Gfx { d2d, dw, formats: HashMap::new(), layouts: HashMap::new(), font: "Consolas".into() })
        }
    }

    fn set_font(&mut self, family: &str) {
        let family = if family.trim().is_empty() { "Consolas" } else { family.trim() };
        if self.font != family {
            self.font = family.to_string();
            self.formats.clear();
            self.layouts.clear();
        }
    }

    fn layout(&mut self, s: &str, px: f32, bold: bool) -> Option<IDWriteTextLayout> {
        let key_px = (px * 4.0).round() as u32;
        if let Some(l) = self.layouts.get(&(s.to_string(), key_px, bold)) {
            return Some(l.clone());
        }
        if self.layouts.len() > 6000 {
            self.layouts.clear();
        }
        let fmt = match self.formats.get(&(key_px, bold)) {
            Some(f) => f.clone(),
            None => unsafe {
                let f = self
                    .dw
                    .CreateTextFormat(
                        &HSTRING::from(self.font.as_str()),
                        None,
                        if bold { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL },
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        key_px as f32 / 4.0,
                        w!("en-us"),
                    )
                    .ok()?;
                let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                self.formats.insert((key_px, bold), f.clone());
                f
            },
        };
        let wide: Vec<u16> = s.encode_utf16().collect();
        let l = unsafe { self.dw.CreateTextLayout(&wide, &fmt, 100000.0, 100000.0).ok()? };
        self.layouts.insert((s.to_string(), key_px, bold), l.clone());
        Some(l)
    }
}

fn color(c: Rgb, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c[0] as f32 / 255.0, g: c[1] as f32 / 255.0, b: c[2] as f32 / 255.0, a: a.clamp(0.0, 1.0) }
}

struct D2DCanvas<'a> {
    rt: &'a ID2D1RenderTarget,
    brush: &'a ID2D1SolidColorBrush,
    gfx: &'a mut Gfx,
    w: f32,
    h: f32,
}

impl Canvas for D2DCanvas<'_> {
    fn set_font(&mut self, family: &str) {
        self.gfx.set_font(family);
    }
    fn transform(&mut self, deg: f32, cx: f32, cy: f32) {
        let m = if deg == 0.0 {
            windows_numerics::Matrix3x2::identity()
        } else {
            windows_numerics::Matrix3x2::rotation_around(deg, windows_numerics::Vector2 { x: cx, y: cy })
        };
        unsafe { self.rt.SetTransform(&m) };
    }
    fn fill(&mut self, c: Rgb, a: f32) {
        self.rect(0.0, 0.0, self.w, self.h, c, a);
    }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgb, a: f32) {
        unsafe {
            self.brush.SetColor(&color(c, a));
            self.rt.FillRectangle(&D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }, self.brush);
        }
    }
    fn text(&mut self, s: &str, px: f32, bold: bool, x: f32, y: f32, c: Rgb, a: f32) {
        if a <= 0.004 || s.trim().is_empty() {
            return;
        }
        if let Some(l) = self.gfx.layout(s, px, bold) {
            unsafe {
                self.brush.SetColor(&color(c, a));
                self.rt.DrawTextLayout(windows_numerics::Vector2 { x, y }, &l, self.brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
            }
        }
    }
}

fn rt_props() -> D2D1_RENDER_TARGET_PROPERTIES {
    D2D1_RENDER_TARGET_PROPERTIES {
        r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.0,
        dpiY: 96.0,
        usage: D2D1_RENDER_TARGET_USAGE_NONE,
        minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
    }
}

enum Out {
    /// Normal windows: Direct2D presents straight to the window.
    Hwnd(ID2D1HwndRenderTarget),
    /// The desktop layer (a layered child window on Windows 11 24H2+): only
    /// GDI drawing reaches it, so the frame is handed over through the
    /// window's device context. Drawing itself still happens on the GPU.
    Dc(ID2D1DCRenderTarget),
}

struct Targets {
    out: Out,
    layer: ID2D1BitmapRenderTarget,
    brush: ID2D1SolidColorBrush,
}

/// Draws a Scene into a window. The scene draws into an offscreen layer that
/// keeps its pixels between frames (that is what makes the fade trail), and
/// the layer is copied to the window.
pub struct WindowRenderer {
    gfx: Gfx,
    hwnd: HWND,
    w: u32,
    h: u32,
    gdi: bool,
    t: Option<Targets>,
    err: Option<String>,
}

impl WindowRenderer {
    pub fn new(hwnd: HWND, w: u32, h: u32, gdi: bool) -> Result<WindowRenderer> {
        Ok(WindowRenderer { gfx: Gfx::new()?, hwnd, w: w.max(1), h: h.max(1), gdi, t: None, err: None })
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        self.w = w.max(1);
        self.h = h.max(1);
        self.drop_targets();
    }

    fn drop_targets(&mut self) {
        self.t = None;
    }

    fn rect(&self) -> RECT {
        RECT { left: 0, top: 0, right: self.w as i32, bottom: self.h as i32 }
    }

    fn ensure(&mut self) -> Result<()> {
        if self.t.is_some() {
            return Ok(());
        }
        unsafe {
            let mut props = rt_props();
            props.pixelFormat.alphaMode = D2D1_ALPHA_MODE_IGNORE;
            let (out, rt): (Out, ID2D1RenderTarget) = if self.gdi {
                let dc_rt = self.gfx.d2d.CreateDCRenderTarget(&props)?;
                let hdc = GetDC(Some(self.hwnd));
                let bound = dc_rt.BindDC(hdc, &self.rect());
                ReleaseDC(Some(self.hwnd), hdc);
                bound?;
                let rt = dc_rt.cast()?;
                (Out::Dc(dc_rt), rt)
            } else {
                let hp = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd: self.hwnd,
                    pixelSize: D2D_SIZE_U { width: self.w, height: self.h },
                    presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
                };
                let hwnd_rt = self.gfx.d2d.CreateHwndRenderTarget(&props, &hp)?;
                let rt = hwnd_rt.cast()?;
                (Out::Hwnd(hwnd_rt), rt)
            };
            let size = D2D_SIZE_F { width: self.w as f32, height: self.h as f32 };
            let layer = rt.CreateCompatibleRenderTarget(Some(&size), None, None, D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE)?;
            layer.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = layer.CreateSolidColorBrush(&color([0, 255, 0], 1.0), None)?;
            self.t = Some(Targets { out, layer, brush });
        }
        Ok(())
    }

    /// Draw one frame. Returns false when the GPU target was lost (the next
    /// call recreates it and the scene starts from a cleared screen).
    pub fn frame(&mut self, scene: &mut Scene) -> bool {
        let fresh = self.t.is_none();
        if let Err(e) = self.ensure() {
            self.err = Some(format!("create targets: {e}"));
            self.drop_targets();
            return false;
        }
        if fresh {
            scene.clear();
        }
        let r = self.rect();
        let t = self.t.as_ref().unwrap();
        let ok = unsafe {
            let rt: ID2D1RenderTarget = t.layer.cast().unwrap();
            rt.BeginDraw();
            {
                let mut c = D2DCanvas { rt: &rt, brush: &t.brush, gfx: &mut self.gfx, w: self.w as f32, h: self.h as f32 };
                scene.frame(&mut c);
            }
            let a = rt.EndDraw(None, None);
            let bmp = t.layer.GetBitmap();
            // A fresh device context every frame (a kept one can point at a
            // surface the window no longer uses once it became layered).
            let hdc = if matches!(t.out, Out::Dc(_)) { Some(GetDC(Some(self.hwnd))) } else { None };
            let out: ID2D1RenderTarget = match &t.out {
                Out::Hwnd(h) => h.cast().unwrap(),
                Out::Dc(d) => {
                    let _ = d.BindDC(hdc.unwrap(), &r);
                    d.cast().unwrap()
                }
            };
            out.BeginDraw();
            if let Ok(bmp) = bmp {
                out.DrawBitmap(&bmp, None, 1.0, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None);
            }
            if scene.has_overlay() {
                let mut c = D2DCanvas { rt: &out, brush: &t.brush, gfx: &mut self.gfx, w: self.w as f32, h: self.h as f32 };
                scene.overlay(&mut c);
            }
            let b = out.EndDraw(None, None);
            if let Some(hdc) = hdc {
                ReleaseDC(Some(self.hwnd), hdc);
            }
            if let Err(e) = &a {
                self.err = Some(format!("layer EndDraw: {e}"));
            }
            if let Err(e) = &b {
                self.err = Some(format!("present EndDraw: {e}"));
            }
            a.is_ok() && b.is_ok()
        };
        if !ok {
            self.drop_targets();
        }
        ok
    }
}

impl WindowRenderer {
    pub fn last_error(&self) -> Option<&str> {
        self.err.as_deref()
    }
}

impl Drop for WindowRenderer {
    fn drop(&mut self) {
        self.drop_targets();
    }
}

/// Render a still picture of a profile (for the lock screen, or the zero-CPU
/// "still image" wallpaper) and save it as PNG.
pub fn render_png(p: &Profile, w: u32, h: u32, dpi_scale: f32, path: &std::path::Path) -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let mut gfx = Gfx::new()?;
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let bmp = wic.CreateBitmap(w, h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
        let rt = gfx.d2d.CreateWicBitmapRenderTarget(&bmp, &rt_props())?;
        rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let brush = rt.CreateSolidColorBrush(&color([0, 255, 0], 1.0), None)?;
        let mut scene = Scene::new(p, w as f32, h as f32, dpi_scale);
        // Let the rain fill the screen and some words / art appear first.
        let frames = p.fps.clamp(5, 60) * 14;
        for i in 0..frames {
            rt.BeginDraw();
            {
                let mut c = D2DCanvas { rt: &rt, brush: &brush, gfx: &mut gfx, w: w as f32, h: h as f32 };
                scene.frame(&mut c);
                if i + 1 == frames {
                    // Make sure the picture shows the theme's art, held, not dissolving.
                    scene.paint_showcase(&mut c);
                }
            }
            rt.EndDraw(None, None)?;
        }
        if scene.has_overlay() {
            rt.BeginDraw();
            let mut c = D2DCanvas { rt: &rt, brush: &brush, gfx: &mut gfx, w: w as f32, h: h as f32 };
            scene.overlay(&mut c);
            rt.EndDraw(None, None)?;
        }

        let _ = std::fs::remove_file(path);
        let stream = wic.CreateStream()?;
        let wpath = HSTRING::from(path.as_os_str());
        stream.InitializeFromFilename(&wpath, GENERIC_WRITE.0)?;
        let enc = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        enc.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(|| Error::from(E_FAIL))?;
        frame.Initialize(None)?;
        frame.SetSize(w, h)?;
        let mut fmt = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut fmt)?;
        frame.WriteSource(&bmp, std::ptr::null())?;
        frame.Commit()?;
        enc.Commit()?;
    }
    Ok(())
}

/// Offscreen renderer for the settings window: the live preview and the
/// theme thumbnails. Draws with Direct2D into a WIC bitmap and hands back
/// RGBA pixels. Lives on the UI thread.
pub struct Offscreen {
    gfx: Gfx,
    bmp: IWICBitmap,
    rt: ID2D1RenderTarget,
    brush: ID2D1SolidColorBrush,
    pub w: u32,
    pub h: u32,
    scale: f32,
    scene: Option<Scene>,
}

impl Offscreen {
    pub fn new(w: u32, h: u32, scale: f32) -> Result<Offscreen> {
        unsafe {
            let gfx = Gfx::new()?;
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let bmp = wic.CreateBitmap(w, h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
            let rt: ID2D1RenderTarget = gfx.d2d.CreateWicBitmapRenderTarget(&bmp, &rt_props())?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = rt.CreateSolidColorBrush(&color([0, 255, 0], 1.0), None)?;
            Ok(Offscreen { gfx, bmp, rt, brush, w, h, scale, scene: None })
        }
    }

    /// Next animation frame of `p` (restarts when the theme changes).
    pub fn frame(&mut self, p: &Profile) -> Option<Vec<u8>> {
        if self.scene.as_ref().map(|s| s.profile() != p).unwrap_or(true) {
            self.scene = Some(Scene::new(p, self.w as f32, self.h as f32, self.scale));
        }
        let mut scene = self.scene.take()?;
        self.draw(&mut scene, 1, false);
        let px = self.pixels(&scene);
        self.scene = Some(scene);
        px
    }

    /// A still picture of `p` (for theme cards).
    pub fn snapshot(&mut self, p: &Profile) -> Option<Vec<u8>> {
        let mut scene = Scene::new(p, self.w as f32, self.h as f32, self.scale);
        self.draw(&mut scene, p.fps.clamp(5, 60) * 8, true);
        self.pixels(&scene)
    }

    fn draw(&mut self, scene: &mut Scene, frames: u32, showcase: bool) {
        unsafe {
            for i in 0..frames {
                self.rt.BeginDraw();
                {
                    let mut c = D2DCanvas { rt: &self.rt, brush: &self.brush, gfx: &mut self.gfx, w: self.w as f32, h: self.h as f32 };
                    scene.frame(&mut c);
                    if showcase && i + 1 == frames {
                        scene.paint_showcase(&mut c);
                    }
                }
                let _ = self.rt.EndDraw(None, None);
            }
        }
    }

    fn pixels(&mut self, scene: &Scene) -> Option<Vec<u8>> {
        unsafe {
            // Copy, add the overlay on the copy... simpler: read the layer,
            // then darken scanline rows in the pixel buffer.
            let stride = self.w * 4;
            let mut buf = vec![0u8; (stride * self.h) as usize];
            self.bmp.CopyPixels(std::ptr::null(), stride, &mut buf).ok()?;
            for px in buf.chunks_exact_mut(4) {
                px.swap(0, 2); // BGRA -> RGBA
                px[3] = 255;
            }
            if scene.has_overlay() {
                for y in (0..self.h as usize).step_by(3) {
                    for v in &mut buf[y * stride as usize..(y + 1) * stride as usize] {
                        *v = (*v as f32 * 0.72) as u8;
                    }
                }
            }
            Some(buf)
        }
    }
}

/// Draw the MatrixWall icon at several sizes and save it as a .ico
/// (PNG-compressed entries, as Windows Vista and later read them).
pub fn make_icon(path: &std::path::Path) -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let mut gfx = Gfx::new()?;
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let mut entries: Vec<(u32, Vec<u8>)> = Vec::new();
        for &s in &[256u32, 64, 48, 32, 24, 16] {
            let bmp = wic.CreateBitmap(s, s, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
            let rt = gfx.d2d.CreateWicBitmapRenderTarget(&bmp, &rt_props())?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = rt.CreateSolidColorBrush(&color([0, 0, 0], 1.0), None)?;
            let f = s as f32;
            rt.BeginDraw();
            rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            let rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: f * 0.04, top: f * 0.04, right: f * 0.96, bottom: f * 0.96 }, radiusX: f * 0.2, radiusY: f * 0.2 };
            brush.SetColor(&color([4, 14, 8], 1.0));
            rt.FillRoundedRectangle(&rr, &brush);
            {
                let mut c = D2DCanvas { rt: &rt, brush: &brush, gfx: &mut gfx, w: f, h: f };
                // rain columns behind the letter
                if s >= 32 {
                    let glyphs = ['ﾊ', '1', 'ﾐ', '0', 'ﾋ', '7', 'ｰ', 'ｳ'];
                    let px = f * 0.12;
                    for col in 0..6 {
                        let x = f * (0.12 + col as f32 * 0.13);
                        let len = 3 + (col * 5 % 4);
                        let start = (col * 3 % 5) as f32 * px * 0.6;
                        for row in 0..len {
                            let a = 0.15 + 0.45 * (row as f32 / len as f32);
                            let mut b = [0u8; 4];
                            let ch = glyphs[(col + row) % glyphs.len()];
                            crate::engine::Canvas::text(&mut c, ch.encode_utf8(&mut b), px, false, x, f * 0.1 + start + row as f32 * px * 1.05, [57, 255, 20], a);
                        }
                    }
                }
                // the M, with a soft neon glow
                let size = f * 0.62;
                let (x, y) = (f * 0.5 - size * 0.30, f * 0.5 - size * 0.66);
                if s >= 24 {
                    for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                        let r = f * 0.025;
                        crate::engine::Canvas::text(&mut c, "M", size, true, x + dx * r, y + dy * r, [57, 255, 20], 0.35);
                    }
                }
                crate::engine::Canvas::text(&mut c, "M", size, true, x, y, [200, 255, 210], 1.0);
            }
            brush.SetColor(&color([57, 255, 20], 0.9));
            rt.DrawRoundedRectangle(&rr, &brush, (f * 0.03).max(1.0), None);
            rt.EndDraw(None, None)?;
            // encode as PNG through a temp file
            let tmp = std::env::temp_dir().join(format!("mw_icon_{s}.png"));
            let _ = std::fs::remove_file(&tmp);
            let stream = wic.CreateStream()?;
            stream.InitializeFromFilename(&HSTRING::from(tmp.as_os_str()), GENERIC_WRITE.0)?;
            let enc = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
            enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut frame = None;
            enc.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
            let frame = frame.ok_or_else(|| Error::from(E_FAIL))?;
            frame.Initialize(None)?;
            frame.SetSize(s, s)?;
            let mut fmt = GUID_WICPixelFormat32bppBGRA;
            frame.SetPixelFormat(&mut fmt)?;
            frame.WriteSource(&bmp, std::ptr::null())?;
            frame.Commit()?;
            enc.Commit()?;
            drop(stream);
            entries.push((s, std::fs::read(&tmp).map_err(|_| Error::from(E_FAIL))?));
            let _ = std::fs::remove_file(&tmp);
        }
        // ICO container
        let mut out = vec![0u8, 0, 1, 0];
        out.extend((entries.len() as u16).to_le_bytes());
        let mut offset = 6 + 16 * entries.len() as u32;
        for (s, data) in &entries {
            let d = if *s >= 256 { 0u8 } else { *s as u8 };
            out.extend([d, d, 0, 0]);
            out.extend(1u16.to_le_bytes());
            out.extend(32u16.to_le_bytes());
            out.extend((data.len() as u32).to_le_bytes());
            out.extend(offset.to_le_bytes());
            offset += data.len() as u32;
        }
        for (_, data) in &entries {
            out.extend(data);
        }
        std::fs::write(path, out).map_err(|_| Error::from(E_FAIL))?;
    }
    Ok(())
}
