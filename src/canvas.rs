//! Drawing in memory: smooth shapes with GDI+, text with GDI. Taken from Leveler.

use std::cell::Cell;
use std::ptr::null_mut;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::*;
use windows::core::{PCWSTR, w};

use crate::theme::{Theme, rgb};

pub const CHECK: &str = "\u{E73E}";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Font {
    Text,
    Semi,
    Title,
    Tiny,
    SmallIcon,
}

pub fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT { left, top, right, bottom }
}

pub fn start_gdiplus() {
    thread_local!(static STARTED: Cell<bool> = const { Cell::new(false) });
    if !STARTED.replace(true) {
        let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
        let mut token = 0;
        // Never shut down: GDI+ lives as long as the process.
        let _ = unsafe { GdiplusStartup(&mut token, &input, null_mut()) };
    }
}

/// Windows 10 has the icon font under its older name.
fn icon_face() -> PCWSTR {
    thread_local!(static FLUENT: Cell<Option<bool>> = const { Cell::new(None) });
    let fluent = FLUENT.get().unwrap_or_else(|| {
        let windir = std::env::var_os("windir").unwrap_or_else(|| r"C:\Windows".into());
        let found = std::path::Path::new(&windir).join(r"Fonts\SegoeIcons.ttf").exists();
        FLUENT.set(Some(found));
        found
    });
    if fluent { w!("Segoe Fluent Icons") } else { w!("Segoe MDL2 Assets") }
}

pub struct Canvas<'a> {
    dc: HDC,
    dpi: i32,
    pub theme: &'a Theme,
}

impl Canvas<'_> {
    pub fn px(&self, v: i32) -> i32 {
        scale(v, self.dpi)
    }

    fn device(&self, r: RECT) -> RECT {
        rect(self.px(r.left), self.px(r.top), self.px(r.right), self.px(r.bottom))
    }

    /// A rounded rectangle; `diameter`: of its corners.
    pub fn fill(&self, r: RECT, color: u32, diameter: i32) {
        self.fill_device(self.device(r), color, self.px(diameter));
    }

    fn fill_device(&self, r: RECT, color: u32, diameter: i32) {
        let (x, y) = (r.left as f32, r.top as f32);
        let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let d = if self.theme.square { 0.0 } else { (diameter as f32).min(w).min(h) };
        unsafe {
            if d < 2.0 {
                let brush = CreateSolidBrush(rgb(color));
                FillRect(self.dc, &r, brush);
                let _ = DeleteObject(brush.into());
                return;
            }
            let (mut graphics, mut path, mut brush) = (null_mut(), null_mut(), null_mut());
            GdipCreateFromHDC(self.dc, &mut graphics);
            if graphics.is_null() {
                return;
            }
            GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(graphics, PixelOffsetModeHalf);
            GdipCreatePath(FillModeAlternate, &mut path);
            GdipCreateSolidFill(0xFF00_0000 | color, &mut brush);
            if !path.is_null() && !brush.is_null() {
                GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
                GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
                GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
                GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
                GdipClosePathFigure(path);
                GdipFillPath(graphics, brush.cast(), path);
            }
            GdipDeleteBrush(brush.cast());
            GdipDeletePath(path);
            GdipDeleteGraphics(graphics);
        }
    }

    /// A surface with an edge one pixel wide.
    pub fn panel(&self, r: RECT, base: u32, edge: u32, diameter: i32) {
        let r = self.device(r);
        self.fill_device(r, edge, self.px(diameter));
        self.fill_device(rect(r.left + 1, r.top + 1, r.right - 1, r.bottom - 1), base, self.px(diameter) - 2);
    }

    pub fn text(&self, r: RECT, text: &str, font: Font, color: u32, align: DRAW_TEXT_FORMAT) {
        let mut utf16: Vec<u16> = text.encode_utf16().collect();
        if utf16.is_empty() {
            return;
        }
        let ui = w!("Segoe UI");
        let semi = w!("Segoe UI Semibold");
        let (face, size, weight) = match font {
            Font::Text => (ui, 13, 400),
            Font::Semi => (semi, 13, 600),
            Font::Title => (semi, 16, 600),
            Font::Tiny => (ui, 11, 400),
            Font::SmallIcon => (icon_face(), 11, 400),
        };
        unsafe {
            let handle = CreateFontW(
                -self.px(size), 0, 0, 0, weight, 0, 0, 0,
                DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, face,
            );
            let old = SelectObject(self.dc, handle.into());
            SetTextColor(self.dc, rgb(color));
            let flags = align | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX;
            DrawTextW(self.dc, &mut utf16, &mut self.device(r), flags);
            SelectObject(self.dc, old);
            let _ = DeleteObject(handle.into());
        }
    }

}

pub fn scale(v: i32, dpi: i32) -> i32 {
    v * dpi / 96
}

/// Draws the whole window through a buffer so it does not flicker. Call from WM_PAINT.
pub fn paint(hwnd: HWND, dpi: u32, theme: &Theme, draw: impl FnOnce(&Canvas)) {
    start_gdiplus();
    let mut ps = PAINTSTRUCT::default();
    let mut client = RECT::default();
    unsafe {
        let dc = BeginPaint(hwnd, &mut ps);
        let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut client);
        let memory = CreateCompatibleDC(Some(dc));
        let bitmap = CreateCompatibleBitmap(dc, client.right.max(1), client.bottom.max(1));
        let old = SelectObject(memory, bitmap.into());
        SetBkMode(memory, TRANSPARENT);
        let brush = CreateSolidBrush(rgb(theme.bg));
        FillRect(memory, &client, brush);
        let _ = DeleteObject(brush.into());
        draw(&Canvas { dc: memory, dpi: dpi as i32, theme });
        let _ = BitBlt(dc, 0, 0, client.right, client.bottom, Some(memory), 0, 0, SRCCOPY);
        SelectObject(memory, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        let _ = EndPaint(hwnd, &ps);
    }
}

