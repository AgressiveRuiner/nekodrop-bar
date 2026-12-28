//! The button. WinRust takes no foreign buttons, so this is a small window of its own right above the bar:
//! it never takes the focus, follows the bar and hides with it. No WinRust file is changed.

use std::cell::RefCell;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
// The GDI+ glob import has an `Ok` of its own.
use std::prelude::v1::Ok;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Globalization::{DATE_SHORTDATE, GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

use crate::canvas::{scale, start_gdiplus};
use crate::menu::{self, Item};
use crate::session::{self, Session};
use crate::theme::Theme;
use crate::{Command, autostart, neko, tr};

pub const CLASS: PCWSTR = w!("NekodropBar");

/// Sizes at 96 DPI. The gap between the status icons and the clock is about 22 wide.
const BUTTON: i32 = 20;
const HEIGHT: i32 = 28;
/// WinRust: air at the end of the bar, beside the clock text, and the least width of the clock.
const BAR_PAD: i32 = 6;
const CLOCK_PAD: i32 = 6;
const CLOCK_MIN: i32 = 72;

const IDLE_MS: u32 = 250;
const MOVING_MS: u32 = 15;
const SLOW: Duration = Duration::from_secs(2);
const MENU_W: i32 = 236;

#[derive(Clone, Copy, PartialEq)]
struct Face {
    installed: bool,
    running: bool,
    hover: bool,
    /// AirDrop is switched on for a while.
    session: bool,
    theme: Theme,
    size: (i32, i32),
    dpi: i32,
}

struct Button {
    hwnd: HWND,
    face: Option<Face>,
    at: Option<RECT>,
    hover: bool,
    checked: Option<Instant>,
    installed: bool,
    running: bool,
    theme: Theme,
    clock: i32,
    offset: i32,
    moved: Instant,
    session: Session,
    session_at: Instant,
}

thread_local!(static BUTTON_STATE: RefCell<Option<Button>> = const { RefCell::new(None) });

fn with<R>(f: impl FnOnce(&mut Button) -> R) -> Option<R> {
    BUTTON_STATE.with(|b| b.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn data_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("nekodrop-bar")
}

fn offset_file() -> PathBuf {
    data_dir().join("offset.txt")
}

/// Moves the button to the left by `value` (at 96 DPI), for a bar with an unusual clock.
pub fn save_offset(value: i32) -> std::io::Result<()> {
    let path = offset_file();
    std::fs::create_dir_all(path.parent().unwrap_or(&path))?;
    std::fs::write(path, value.to_string())
}

fn text_width(text: &[u16], px: i32, weight: i32) -> i32 {
    unsafe {
        let dc = CreateCompatibleDC(None);
        let font = CreateFontW(
            -px, 0, 0, 0, weight, 0, 0, 0,
            DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"),
        );
        let old = SelectObject(dc, font.into());
        let mut size = SIZE::default();
        let _ = GetTextExtentPoint32W(dc, text, &mut size);
        SelectObject(dc, old);
        let _ = DeleteObject(font.into());
        let _ = DeleteDC(dc);
        size.cx
    }
}

/// Width of the clock cell, by the rule WinRust uses: the wider line plus air, but not under the minimum.
fn clock_width(time: i32, date: i32, dpi: i32) -> i32 {
    (time.max(date) + 2 * scale(CLOCK_PAD, dpi)).max(scale(CLOCK_MIN, dpi))
}

fn measure_clock(dpi: i32) -> i32 {
    let (mut time, mut date) = ([0u16; 80], [0u16; 80]);
    let (t, d) = unsafe {
        (
            GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, None, PCWSTR::null(), Some(&mut time)),
            GetDateFormatEx(PCWSTR::null(), DATE_SHORTDATE, None, PCWSTR::null(), Some(&mut date), PCWSTR::null()),
        )
    };
    let font = |size: i32| (size as f32 * dpi as f32 / 96.0).round() as i32;
    let cut = |n: i32| (n.max(1) - 1) as usize;
    clock_width(text_width(&time[..cut(t)], font(13), 600), text_width(&date[..cut(d)], font(12), 400), dpi)
}

/// Where the button goes: centred in the gap just before the clock.
fn place(bar: RECT, clock: i32, offset: i32, dpi: i32) -> RECT {
    let (w, h) = (scale(BUTTON, dpi), scale(HEIGHT, dpi));
    let gap = bar.right - scale(BAR_PAD, dpi) - clock - scale(5, dpi) - scale(offset, dpi);
    let (left, top) = (gap - w / 2, (bar.top + bar.bottom - h) / 2);
    RECT { left, top, right: left + w, bottom: top + h }
}

pub fn run() -> Result<()> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            CLASS, w!("nekodrop"), WS_POPUP, 0, 0, 1, 1, None, None, Some(instance.into()), None,
        )?;
        DragAcceptFiles(hwnd, true);
        let offset = std::fs::read_to_string(offset_file()).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
        BUTTON_STATE.set(Some(Button {
            hwnd,
            face: None,
            at: None,
            hover: false,
            checked: None,
            installed: false,
            running: false,
            theme: Theme::current(),
            clock: 0,
            offset,
            moved: Instant::now(),
            session: Session::load(),
            session_at: Instant::now(),
        }));
        // The bar slides away and back: follow it at once instead of on the next timer step.
        SetWinEventHook(
            EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(on_move), 0, 0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        with(Button::tick);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        session::stop_now();
    }
    Ok(())
}

fn find_bar() -> Option<HWND> {
    unsafe { FindWindowW(w!("topbar"), None).ok().filter(|b| IsWindowVisible(*b).as_bool()) }
}

unsafe extern "system" fn on_move(_: HWINEVENTHOOK, _: u32, hwnd: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object == OBJID_WINDOW.0 && find_bar() == Some(hwnd) {
        with(Button::tick);
    }
}

impl Button {
    fn tick(&mut self) {
        // Also while the bar is hidden: the session has to end on time.
        if self.session_at.elapsed() >= SLOW {
            self.session_at = Instant::now();
            self.session.tick();
        }
        let shown = self.follow().is_some();
        if !shown && self.at.take().is_some() {
            let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
            self.hover = false;
        }
        let pace = if self.moved.elapsed() < Duration::from_millis(400) { MOVING_MS } else { IDLE_MS };
        unsafe { SetTimer(Some(self.hwnd), 1, pace, None) };
    }

    /// Puts the button on the bar; `None` when there is no room or no bar.
    fn follow(&mut self) -> Option<()> {
        let bar = find_bar()?;
        let mut r = RECT::default();
        unsafe { GetWindowRect(bar, &mut r).ok()? };
        // A bar on the left or right edge has no gap beside its clock.
        if r.right - r.left < (r.bottom - r.top) * 4 {
            return None;
        }
        let dpi = unsafe { GetDpiForWindow(bar) }.max(96) as i32;
        if self.checked.is_none_or(|t| t.elapsed() >= SLOW) || self.face.is_some_and(|f| f.dpi != dpi) {
            self.checked = Some(Instant::now());
            self.installed = neko::exe().is_some();
            self.running = neko::running();
            self.theme = Theme::current();
            self.clock = measure_clock(dpi);
        }
        let at = place(r, self.clock, self.offset, dpi);
        let first = self.at.is_none();
        if self.at != Some(at) {
            self.moved = Instant::now();
        }
        let face = Face {
            installed: self.installed,
            running: self.running,
            hover: self.hover,
            session: self.session.minutes_left().is_some(),
            theme: self.theme,
            size: (at.right - at.left, at.bottom - at.top),
            dpi,
        };
        if self.face != Some(face) {
            draw(self.hwnd, &face);
            self.face = Some(face);
        }
        if first || self.at != Some(at) || !self.above(bar) {
            // The bar runs elevated and Windows refuses to insert a window next to it, so go to the top of the
            // topmost windows, but only when the bar is not already below: what opens later stays above us.
            let mut flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
            if !first && self.above(bar) {
                flags |= SWP_NOZORDER;
            }
            unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), at.left, at.top, face.size.0, face.size.1, flags).ok()? };
        }
        self.at = Some(at);
        Some(())
    }

    fn above(&self, bar: HWND) -> bool {
        let mut hwnd = bar;
        for _ in 0..64 {
            match unsafe { GetWindow(hwnd, GW_HWNDPREV) } {
                Ok(h) if h == self.hwnd => return true,
                Ok(h) if !h.is_invalid() => hwnd = h,
                _ => break,
            }
        }
        false
    }
}

/// Paints the button with per-pixel transparency, so the bar's own glass shows through.
fn draw(hwnd: HWND, face: &Face) {
    let (w, h) = face.size;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        let dc = CreateCompatibleDC(None);
        let mut bits = null_mut();
        if let Ok(bitmap) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            let old = SelectObject(dc, bitmap.into());
            render(face, std::slice::from_raw_parts_mut(bits.cast::<u32>(), (w * h) as usize));
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let (size, origin) = (SIZE { cx: w, cy: h }, POINT::default());
            let _ = UpdateLayeredWindow(hwnd, None, None, Some(&size), Some(dc), Some(&origin), COLORREF(0), Some(&blend), ULW_ALPHA);
            SelectObject(dc, old);
            let _ = DeleteObject(bitmap.into());
        }
        let _ = DeleteDC(dc);
    }
}

/// The button as premultiplied BGRA pixels, top row first.
fn render(face: &Face, pixels: &mut [u32]) {
    const PARGB32: i32 = 0x000E_200B;
    let (w, h) = face.size;
    assert_eq!(pixels.len(), (w * h) as usize);
    start_gdiplus();
    let (mut image, mut g) = (null_mut(), null_mut());
    unsafe {
        GdipCreateBitmapFromScan0(w, h, w * 4, PARGB32, Some(pixels.as_mut_ptr().cast::<u8>()), &mut image);
        GdipGetImageGraphicsContext(image.cast(), &mut g);
        if !g.is_null() {
            paint(g, face);
            GdipDeleteGraphics(g);
        }
        GdipDisposeImage(image.cast());
    }
}

unsafe fn paint(g: *mut GpGraphics, face: &Face) {
    let (w, h) = (face.size.0 as f32, face.size.1 as f32);
    let k = face.dpi as f32 / 96.0;
    let t = &face.theme;
    let argb = |alpha: u32, c: u32| (alpha << 24) | c;
    // Awake and bright while nekodrop runs, asleep and dimmed otherwise.
    // The outline takes the accent while AirDrop is on for a while.
    let ink = if face.session {
        t.accent
    } else if face.running || face.hover {
        t.text
    } else {
        t.dim
    };
    let ink = argb(255, ink);
    unsafe {
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        // Fully transparent pixels let clicks fall through to the bar: keep them barely there.
        GdipGraphicsClear(g, argb(1, t.bg));

        let (mut path, mut brush, mut pen) = (null_mut(), null_mut(), null_mut());
        if face.hover {
            let d = if t.square { 0.1 } else { 10.0 * k };
            GdipCreatePath(FillModeAlternate, &mut path);
            GdipAddPathArc(path, 0.0, 0.0, d, d, 180.0, 90.0);
            GdipAddPathArc(path, w - d, 0.0, d, d, 270.0, 90.0);
            GdipAddPathArc(path, w - d, h - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, 0.0, h - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(path);
            GdipCreateSolidFill(argb(26, t.text), &mut brush);
            GdipFillPath(g, brush.cast(), path);
            GdipDeleteBrush(brush.cast());
            GdipDeletePath(path);
        }

        // A cat's head on a 16 × 16 grid, in the line weight of the icons beside it.
        let (x0, y0) = ((w - 16.0 * k) / 2.0, (h - 16.0 * k) / 2.0);
        let x = |v: f32| x0 + v * k;
        let y = |v: f32| y0 + v * k;
        GdipCreatePath(FillModeAlternate, &mut path);
        GdipAddPathLine(path, x(1.8), y(8.8), x(2.1), y(2.2));
        GdipAddPathLine(path, x(2.1), y(2.2), x(5.6), y(4.5));
        GdipAddPathBezier(path, x(5.6), y(4.5), x(7.1), y(4.0), x(8.9), y(4.0), x(10.4), y(4.5));
        GdipAddPathLine(path, x(10.4), y(4.5), x(13.9), y(2.2));
        GdipAddPathLine(path, x(13.9), y(2.2), x(14.2), y(8.8));
        GdipAddPathBezier(path, x(14.2), y(8.8), x(14.2), y(12.2), x(11.4), y(14.2), x(8.0), y(14.2));
        GdipAddPathBezier(path, x(8.0), y(14.2), x(4.6), y(14.2), x(1.8), y(12.2), x(1.8), y(8.8));
        GdipClosePathFigure(path);
        GdipCreatePen1(ink, 1.5 * k, UnitPixel, &mut pen);
        GdipSetPenLineJoin(pen, LineJoinRound);
        GdipDrawPath(g, pen, path);
        GdipDeletePath(path);

        if face.running {
            GdipCreateSolidFill(argb(255, t.accent), &mut brush);
            for eye in [5.5, 10.5] {
                GdipFillEllipse(g, brush.cast(), x(eye - 1.05), y(7.2), 2.1 * k, 3.4 * k);
            }
            GdipDeleteBrush(brush.cast());
        } else {
            for eye in [5.5, 10.5] {
                GdipDrawArc(g, pen, x(eye - 1.3), y(7.6), 2.6 * k, 2.2 * k, 20.0, 140.0);
            }
        }
        GdipDeletePen(pen);
    }
}

fn open_menu() {
    let Some((hwnd, at, face)) = with(|b| Some((b.hwnd, b.at?, b.face?))).flatten() else { return };
    let mut items = Vec::new();
    if face.installed {
        items.push(Item::action(Command::Open, tr("Open nekodrop", "Открыть nekodrop"), false));
        items.push(Item::action(Command::Send, tr("Send files…", "Отправить файлы…"), false));
        if let Some(left) = with(|b| b.session.minutes_left()).flatten() {
            let label = tr("Turn AirDrop off · {} min left", "Выключить AirDrop · ещё {} мин");
            items.push(Item::action(Command::AirDropOff, label.replace("{}", &left.to_string()), true));
        } else if session::mode().as_deref() == Some("off") {
            let label = tr("AirDrop for 10 min (no Wi-Fi)", "AirDrop на 10 мин (без Wi-Fi)");
            items.push(Item::action(Command::AirDropOn, label, false));
        }
        items.push(Item::action(Command::Theme, tr("Match the bar's style…", "Оформить как панель…"), false));
    } else {
        items.push(Item::Caption(tr("nekodrop is not installed", "nekodrop не установлен").into()));
        items.push(Item::action(Command::Open, tr("Official download page", "Официальная страница загрузки"), false));
    }
    items.push(Item::Line);
    items.push(Item::action(Command::Autostart, tr("Start with Windows", "Запускать с Windows"), autostart::enabled()));
    items.push(Item::action(Command::Quit, tr("Remove from the bar", "Убрать с панели"), false));
    let dpi = face.dpi;
    let x = (at.left + at.right - scale(MENU_W, dpi)) / 2;
    // `at.y` below the screen makes the menu open upwards, clear of the bar.
    let point = POINT { x, y: at.bottom + scale(400, dpi) };
    menu::open(hwnd, items, MENU_W, point, at.top - scale(14, dpi), dpi as u32, face.theme);
}

fn dropped_files(drop: HDROP) -> Vec<OsString> {
    unsafe {
        let count = DragQueryFileW(drop, u32::MAX, None);
        let files = (0..count)
            .map(|i| {
                let mut buf = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                let n = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
                OsString::from_wide(&buf[..n])
            })
            .collect();
        DragFinish(drop);
        files
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            with(Button::tick);
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            if with(|b| std::mem::replace(&mut b.hover, true)) == Some(false) {
                with(Button::tick);
                let mut leave = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = unsafe { TrackMouseEvent(&mut leave) };
            }
        }
        WM_MOUSELEAVE => {
            with(|b| {
                b.hover = false;
                b.tick();
            });
        }
        WM_LBUTTONUP => crate::execute(Command::Open),
        WM_RBUTTONUP => open_menu(),
        WM_DROPFILES => {
            let files = dropped_files(HDROP(wparam.0 as _));
            neko::launch(std::iter::once(OsString::from("--send")).chain(files));
        }
        WM_CLOSE => unsafe { PostQuitMessage(0) },
        // Windows is shutting down: AirDrop must not be on after the restart.
        WM_ENDSESSION if wparam.0 != 0 => session::stop_now(),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sits_in_the_measured_gap() {
        // Measured on a real bar at 120 DPI: "52%" ends at 1418, the date starts at 1446.
        let bar = RECT { left: 384, top: 1130, right: 1536, bottom: 1190 };
        let r = place(bar, clock_width(45, 74, 120), 0, 120);
        assert!(r.left >= 1418 && r.right <= 1446, "{r:?}");
        assert!(((r.top + r.bottom) / 2 - 1160).abs() <= 1, "{r:?}");
    }

    #[test]
    fn every_state_is_drawn_and_clickable() {
        let size = (25, 35);
        let mut seen: Vec<Vec<u32>> = Vec::new();
        for (running, hover, session) in [(true, false, false), (false, false, false), (true, true, false), (true, false, true)] {
            let face = Face { installed: true, running, hover, session, theme: Theme::current(), size, dpi: 120 };
            let mut pixels = vec![0u32; (size.0 * size.1) as usize];
            render(&face, &mut pixels);
            // For looking at: raw pixels, 25 × 35.
            let bytes: Vec<u8> = pixels.iter().flat_map(|p| p.to_le_bytes()).collect();
            let _ = std::fs::write(format!("target/face-{}.bgra", seen.len()), bytes);
            // Clicks fall through a layered window where it is fully transparent.
            assert!(pixels.iter().all(|p| p >> 24 > 0));
            assert!(pixels.iter().filter(|p| *p >> 24 > 150).count() > 40);
            assert!(!seen.contains(&pixels));
            seen.push(pixels);
        }
    }

    #[test]
    fn long_dates_push_the_button_left() {
        assert_eq!(clock_width(45, 74, 120), 90);
        assert_eq!(clock_width(45, 120, 120), 134);
    }
}
