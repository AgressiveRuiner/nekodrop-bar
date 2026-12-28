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
use crate::panel;
use crate::session::{self, Session};
use crate::theme::{Theme, mix};
use crate::{Command, autostart, neko, tr};

pub const CLASS: PCWSTR = w!("NekodropBar");

/// Sizes at 96 DPI. The free gap between the status icons and the clock is about 22 wide.
const HALO: i32 = 16;
/// What stays clear between the cat's halo and the ones beside it.
const RING: i32 = 2;
/// Rounding of the halos beside the cat where it cuts them off, and of the cat's own.
const CUT: i32 = 5;
/// WinRust: distance of the halos from the edge of the bar.
const INSET: i32 = 4;
/// WinRust: air at the end of the bar, beside the clock text, and the least width of the clock.
const BAR_PAD: i32 = 6;
const CLOCK_PAD: i32 = 6;
const CLOCK_MIN: i32 = 72;

const IDLE_MS: u32 = 250;
const SHOWN_MS: u32 = 80;
const MOVING_MS: u32 = 15;
/// The halos beside the cat fade out: keep them cut off a little longer.
const FADE: Duration = Duration::from_millis(500);
const SLOW: Duration = Duration::from_secs(2);
const MENU_W: i32 = 236;

#[derive(Clone, Copy, PartialEq)]
struct Face {
    installed: bool,
    running: bool,
    /// The cat has its halo: it is under the pointer or its panel is open.
    lit: bool,
    /// Colours of the bar at the top and bottom of the button, while the halos beside it have to be cut off.
    cut: Option<(u32, u32)>,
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
    cut: Option<(u32, u32)>,
    near_at: Option<Instant>,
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

/// Where the button goes: its halo is centred in the gap just before the clock, and the window is wider by what
/// it takes to round off the halos beside it.
fn place(bar: RECT, clock: i32, offset: i32, dpi: i32) -> RECT {
    let px = |v: i32| scale(v, dpi);
    let left = bar.right - px(BAR_PAD) - clock - px(6) - px(offset) - px(HALO) / 2 - px(RING) - px(CUT);
    let width = px(HALO) + 2 * (px(RING) + px(CUT));
    RECT { left, top: bar.top + px(INSET), right: left + width, bottom: bar.bottom - px(INSET) }
}

/// The bar's own colour above and below the cat, taken from the narrow strip no halo reaches.
fn bar_colors(at: RECT, x: i32, dpi: i32, fallback: u32) -> (u32, u32) {
    let height = at.bottom - at.top;
    let Some(column) = column(x, at.top, height) else { return (fallback, fallback) };
    let part = scale(8, dpi).min(height / 3) as usize;
    // The middle value: a letter shining through the glass must not tint the whole strip.
    let middle = |rows: &[u32]| {
        let mut rows = rows.to_vec();
        rows.sort_by_key(|c| (c >> 16 & 0xFF) + (c >> 8 & 0xFF) + (c & 0xFF));
        rows.get(rows.len() / 2).copied().unwrap_or(fallback)
    };
    (middle(&column[1..part]), middle(&column[column.len() - part..column.len() - 1]))
}

/// One column of pixels from the screen.
fn column(x: i32, top: i32, height: i32) -> Option<Vec<u32>> {
    let info = bitmap_info(1, height);
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let mut bits = null_mut();
        let pixels = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok().and_then(|bitmap| {
            let old = SelectObject(dc, bitmap.into());
            let copied = BitBlt(dc, 0, 0, 1, height, Some(screen), x, top, SRCCOPY).is_ok();
            let rows = std::slice::from_raw_parts(bits.cast::<u32>(), height as usize);
            let rows = copied.then(|| rows.iter().map(|c| c & 0xFF_FFFF).collect());
            SelectObject(dc, old);
            let _ = DeleteObject(bitmap.into());
            rows
        });
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        pixels
    }
}

fn bitmap_info(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO {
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
    }
}

/// Whether the bar may be showing a halo: the pointer is on it, or one of its panels is open.
fn halos_possible(bar: RECT) -> bool {
    let mut p = POINT::default();
    let on_bar = unsafe { GetCursorPos(&mut p) }.is_ok()
        && p.x >= bar.left && p.x < bar.right && p.y >= bar.top && p.y < bar.bottom;
    on_bar || unsafe { FindWindowW(w!("topbar_fly"), None).is_ok_and(|f| IsWindowVisible(f).as_bool()) }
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
            cut: None,
            near_at: None,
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
        let pace = if self.moved.elapsed() < Duration::from_millis(400) {
            MOVING_MS
        } else if shown {
            SHOWN_MS
        } else {
            IDLE_MS
        };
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
        if halos_possible(r) {
            self.near_at = Some(Instant::now());
        }
        if self.near_at.is_none_or(|t| t.elapsed() > FADE) {
            self.cut = None;
        } else if self.cut.is_none() && !first {
            let px = |v: i32| scale(v, dpi);
            // Between the halo of the status icons and that of the clock.
            let x = r.right - px(BAR_PAD) - self.clock - px(4) / 2;
            self.cut = Some(bar_colors(at, x, dpi, self.theme.bg));
        }
        let face = Face {
            installed: self.installed,
            running: self.running,
            lit: self.hover || panel::is_open(),
            cut: self.cut,
            session: self.session.active(),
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
    let info = bitmap_info(w, h);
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
    let (cut, ring) = (scale(CUT, face.dpi) as f32, scale(RING, face.dpi) as f32);
    let argb = |alpha: u32, c: u32| (alpha << 24) | c;
    unsafe {
        let fill = |color: u32, shape: &dyn Fn(*mut GpPath)| {
            let (mut path, mut brush) = (null_mut(), null_mut());
            GdipCreatePath(FillModeAlternate, &mut path);
            shape(path);
            GdipCreateSolidFill(color, &mut brush);
            GdipFillPath(g, brush.cast(), path);
            GdipDeleteBrush(brush.cast());
            GdipDeletePath(path);
        };
        GdipGraphicsClear(g, 0);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        if let Some((top, bottom)) = face.cut {
            // The bar's halos reach under the cat. Cover them with the bar's colour...
            for row in 0..face.size.1 {
                let color = mix(top, bottom, f64::from(row) / f64::from(face.size.1));
                fill(argb(255, color), &|p| {
                    GdipAddPathRectangle(p, cut, row as f32, w - 2.0 * cut, 1.0);
                });
            }
            // ...and round off the ends that are left of them.
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            let d = 2.0 * cut;
            for (x, arc_x, y, arc_y, start, color) in [
                (cut, -cut, 0.0, 0.0, 270.0, top),
                (w - cut, w - cut, 0.0, 0.0, 180.0, top),
                (cut, -cut, h, h - d, 0.0, bottom),
                (w - cut, w - cut, h, h - d, 90.0, bottom),
            ] {
                fill(argb(255, color), &|p| {
                    GdipAddPathArc(p, arc_x, arc_y, d, d, start, 90.0);
                    GdipAddPathLine(p, x, y, x, y);
                    GdipClosePathFigure(p);
                });
            }
        } else {
            // Fully transparent pixels let clicks fall through to the bar: keep them barely there.
            fill(argb(1, t.bg), &|p| {
                GdipAddPathRectangle(p, cut, 0.0, w - 2.0 * cut, h);
            });
        }
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        if face.lit {
            let (l, r) = (cut + ring, w - cut - ring);
            let d = if t.square { 0.1 } else { 12.0 * k };
            fill(argb(255, t.halo()), &|p| {
                GdipAddPathArc(p, l, 0.0, d, d, 180.0, 90.0);
                GdipAddPathArc(p, r - d, 0.0, d, d, 270.0, 90.0);
                GdipAddPathArc(p, r - d, h - d, d, d, 0.0, 90.0);
                GdipAddPathArc(p, l, h - d, d, d, 90.0, 90.0);
                GdipClosePathFigure(p);
            });
        }

        // Awake and bright while nekodrop runs, asleep and dimmed otherwise.
        // The outline takes the accent while AirDrop is on for a while.
        let ink = if face.session {
            t.accent
        } else if face.running || face.lit {
            t.text
        } else {
            t.dim
        };
        // A cat's head on a 16 × 16 grid, drawn 14 high, in the line weight of the icons beside it.
        let s = k * 14.0 / 16.0;
        let (x0, y0) = ((w - 16.0 * s) / 2.0, (h - 16.0 * s) / 2.0);
        let x = |v: f32| x0 + v * s;
        let y = |v: f32| y0 + v * s;
        let (mut path, mut brush, mut pen) = (null_mut(), null_mut(), null_mut());
        GdipCreatePath(FillModeAlternate, &mut path);
        GdipAddPathLine(path, x(1.2), y(8.8), x(1.5), y(1.8));
        GdipAddPathLine(path, x(1.5), y(1.8), x(5.4), y(4.3));
        GdipAddPathBezier(path, x(5.4), y(4.3), x(7.1), y(3.8), x(8.9), y(3.8), x(10.6), y(4.3));
        GdipAddPathLine(path, x(10.6), y(4.3), x(14.5), y(1.8));
        GdipAddPathLine(path, x(14.5), y(1.8), x(14.8), y(8.8));
        GdipAddPathBezier(path, x(14.8), y(8.8), x(14.8), y(12.6), x(11.6), y(14.8), x(8.0), y(14.8));
        GdipAddPathBezier(path, x(8.0), y(14.8), x(4.4), y(14.8), x(1.2), y(12.6), x(1.2), y(8.8));
        GdipClosePathFigure(path);
        GdipCreatePen1(argb(255, ink), 1.45 * k, UnitPixel, &mut pen);
        GdipSetPenLineJoin(pen, LineJoinRound);
        GdipDrawPath(g, pen, path);
        GdipDeletePath(path);

        if face.running || face.session {
            GdipCreateSolidFill(argb(255, t.accent), &mut brush);
            for eye in [5.3, 10.7] {
                GdipFillEllipse(g, brush.cast(), x(eye - 1.2), y(7.2), 2.4 * s, 3.8 * s);
            }
            GdipDeleteBrush(brush.cast());
        } else {
            for eye in [5.3, 10.7] {
                GdipDrawArc(g, pen, x(eye - 1.4), y(7.6), 2.8 * s, 2.4 * s, 20.0, 140.0);
            }
        }
        GdipDeletePen(pen);
    }
}

fn open_panel() {
    let Some((at, face)) = with(|b| Some((b.at?, b.face?))).flatten() else { return };
    let mut bar = RECT::default();
    if find_bar().is_none_or(|b| unsafe { GetWindowRect(b, &mut bar) }.is_err()) {
        return;
    }
    let gap = scale(INSET + 6, face.dpi);
    panel::open((at.left + at.right) / 2, at.top - gap, bar.right, face.dpi as u32, face.theme);
}

fn open_menu() {
    let Some((hwnd, at, face)) = with(|b| Some((b.hwnd, b.at?, b.face?))).flatten() else { return };
    let mut items = Vec::new();
    if face.installed {
        items.push(Item::action(Command::Open, tr("Open nekodrop", "Открыть nekodrop", "Deschide nekodrop", "打开 nekodrop"), false));
        items.push(Item::action(Command::Send, tr("Send files…", "Отправить файлы…", "Trimite fișiere…", "发送文件…"), false));
        items.push(Item::action(Command::Theme, tr("Match the bar's style…", "Оформить как панель…", "Stil ca al barei…", "匹配任务栏风格…"), false));
    } else {
        items.push(Item::Caption(tr("nekodrop is not installed", "nekodrop не установлен", "nekodrop nu este instalat", "未安装 nekodrop").into()));
        items.push(Item::action(Command::Open, tr("Official download page", "Официальная страница загрузки", "Pagina oficială de descărcare", "官方下载页面"), false));
    }
    items.push(Item::Line);
    items.push(Item::action(Command::Autostart, tr("Start with Windows", "Запускать с Windows", "Pornește cu Windows", "随 Windows 启动"), autostart::enabled()));
    items.push(Item::action(Command::Quit, tr("Remove from the bar", "Убрать с панели", "Elimină de pe bară", "从任务栏移除"), false));
    let dpi = face.dpi;
    let x = (at.left + at.right - scale(MENU_W, dpi)) / 2;
    // `at.y` below the screen makes the menu open upwards, clear of the bar.
    let point = POINT { x, y: at.bottom + scale(400, dpi) };
    menu::open(hwnd, items, MENU_W, point, at.top - scale(INSET + 6, dpi), dpi as u32, face.theme);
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
        WM_LBUTTONUP => open_panel(),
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
        let covered = (r.left + scale(CUT, 120), r.right - scale(CUT, 120));
        assert!(covered.0 >= 1419 && covered.1 <= 1446, "{covered:?}");
        // As high as the halos of the bar.
        assert_eq!((r.top, r.bottom), (1135, 1185));
    }

    #[test]
    fn every_state_is_drawn_and_clickable() {
        let bar = RECT { left: 384, top: 1130, right: 1536, bottom: 1190 };
        let r = place(bar, 90, 0, 120);
        let size = (r.right - r.left, r.bottom - r.top);
        let base = Face { installed: true, running: true, lit: false, cut: None, session: false, theme: Theme::current(), size, dpi: 120 };
        let cut = Some((0x17191F, 0x101219));
        let mut seen: Vec<Vec<u32>> = Vec::new();
        for face in [
            base,
            Face { running: false, ..base },
            Face { cut, ..base },
            Face { cut, lit: true, ..base },
            Face { session: true, ..base },
        ] {
            let mut pixels = vec![0u32; (size.0 * size.1) as usize];
            render(&face, &mut pixels);
            // For looking at: raw pixels, 37 × 50.
            let bytes: Vec<u8> = pixels.iter().flat_map(|p| p.to_le_bytes()).collect();
            let _ = std::fs::write(format!("target/face-{}.bgra", seen.len()), bytes);
            // Clicks fall through a layered window where it is fully transparent.
            let edge = scale(CUT, 120);
            let inside = |i: usize| (edge..size.0 - edge).contains(&(i as i32 % size.0));
            assert!(pixels.iter().enumerate().all(|(i, p)| !inside(i) || p >> 24 > 0));
            // The text beside the cat stays free: only the corners of the halos are touched there.
            let middle = |i: usize| (12..38).contains(&(i as i32 / size.0));
            assert!(pixels.iter().enumerate().all(|(i, p)| inside(i) || !middle(i) || p >> 24 == 0));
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
