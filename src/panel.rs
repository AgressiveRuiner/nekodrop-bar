//! The small panel a click on the cat opens: AirDrop for a few minutes, with the time left.
//! It closes like the menu does, when the focus goes elsewhere.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{DT_CENTER, DT_LEFT, DT_RIGHT, InvalidateRect, UpdateWindow};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use crate::canvas::{self, Canvas, Font, rect, scale};
use crate::session::{self, Service};
use crate::theme::{Theme, mix};
use crate::{Command, neko, tr};

pub const CLASS: PCWSTR = w!("NekodropBarPanel");
const W: i32 = 288;
const H: i32 = 240;
const PAD: i32 = 16;
const MAIN: RECT = RECT { left: PAD, top: 74, right: W - PAD, bottom: 112 };
const OPEN: RECT = RECT { left: 8, top: 168, right: W - 8, bottom: 200 };
const SEND: RECT = RECT { left: 8, top: 200, right: W - 8, bottom: 232 };
/// The service answered: `wparam` holds its state.
const ANSWER: u32 = WM_APP + 1;
/// A click on the cat closes the open panel and must not open it again at once.
const REOPEN: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    /// Nothing known yet.
    Asking,
    NotInstalled,
    /// nekodrop's service does not run.
    NoService,
    /// AirDrop is in a mode the user chose in nekodrop.
    OwnMode,
    Off,
    /// Seconds left.
    On(u64),
    /// The card is on its way back to Windows.
    Returning,
}

impl View {
    fn new(installed: bool, left: Option<u64>, service: Option<Service>) -> Self {
        match (installed, left, service) {
            (false, ..) => Self::NotInstalled,
            (_, Some(left), _) => Self::On(left),
            (_, _, None) => Self::Asking,
            (_, _, Some(Service::Missing)) => Self::NoService,
            (_, _, Some(Service::OwnMode)) => Self::OwnMode,
            (_, _, Some(Service::Returning)) => Self::Returning,
            (_, _, Some(Service::Off)) => Self::Off,
        }
    }

    /// The main button: its text and what it does.
    fn button(self) -> Option<(&'static str, Command)> {
        match self {
            Self::NotInstalled => Some((tr("Official download page", "Официальная страница загрузки", "Pagina oficială de descărcare", "官方下载页面"), Command::Open)),
            Self::Off => Some((tr("Turn on for 5 minutes", "Включить на 5 минут", "Pornește pentru 5 minute", "开启 5 分钟"), Command::AirDropOn)),
            Self::On(_) => Some((tr("Turn off now", "Выключить сейчас", "Oprește acum", "立即关闭"), Command::AirDropOff)),
            _ => None,
        }
    }
}

struct Panel {
    hwnd: HWND,
    dpi: u32,
    theme: Theme,
    installed: bool,
    service: Option<Service>,
    hover: Option<Command>,
}

thread_local! {
    static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) };
    static CLOSED: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Panel) -> R) -> Option<R> {
    PANEL.with(|p| p.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn is_open() -> bool {
    PANEL.with(|p| p.try_borrow().map_or(true, |p| p.is_some()))
}

/// Opens the panel centred on `middle`, its lower edge at `bottom`.
pub fn open(middle: i32, bottom: i32, right: i32, dpi: u32, theme: Theme) {
    if CLOSED.take().is_some_and(|t| t.elapsed() < REOPEN) || is_open() {
        return;
    }
    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else { return };
        // Registering twice fails, which is harmless.
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        });
        let (width, height) = (scale(W, dpi as i32), scale(H, dpi as i32));
        let x = (middle - width / 2).min(right - width);
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW, CLASS, w!("nekodrop"), WS_POPUP, x, bottom - height, width, height,
            None, None, Some(instance.into()), None,
        ) else {
            return;
        };
        let round = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), 4);
        let installed = neko::exe().is_some();
        PANEL.set(Some(Panel { hwnd, dpi, theme: theme.window(), installed, service: None, hover: None }));
        ask(hwnd);
        SetTimer(Some(hwnd), 1, 500, None);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = UpdateWindow(hwnd);
    }
}

/// The service answers through a pipe, which can take a moment: never on the window's thread.
fn ask(hwnd: HWND) {
    let window = hwnd.0 as isize;
    std::thread::spawn(move || {
        let state = session::service() as usize;
        let _ = unsafe { PostMessageW(Some(HWND(window as _)), ANSWER, WPARAM(state), LPARAM(0)) };
    });
}

fn close() {
    // Take the state before DestroyWindow, which sends WM_ACTIVATE.
    let Some(panel) = PANEL.with(|p| p.try_borrow_mut().ok().and_then(|mut p| p.take())) else { return };
    CLOSED.set(Some(Instant::now()));
    let _ = unsafe { DestroyWindow(panel.hwnd) };
}

fn clock(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

impl Panel {
    fn view(&self) -> View {
        View::new(self.installed, session::seconds_left(), self.service)
    }

    fn command_at(&self, p: POINT) -> Option<Command> {
        let inside = |r: &RECT| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom;
        if inside(&MAIN) {
            self.view().button().map(|b| b.1)
        } else if self.installed && inside(&OPEN) {
            Some(Command::Open)
        } else if self.installed && inside(&SEND) {
            Some(Command::Send)
        } else {
            None
        }
    }

    fn repaint(&self) {
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
    }

    fn draw(&self, c: &Canvas) {
        let t = c.theme;
        let view = self.view();
        let on = matches!(view, View::On(_));
        let (toward, amount) = if t.light { (t.dim, 0.3) } else { (t.text, 0.16) };
        c.panel(rect(0, 0, W, H), t.card, mix(t.card, toward, amount), 16);

        c.text(rect(PAD, 12, 160, 36), "AirDrop", Font::Title, t.text, DT_LEFT);
        let state = match view {
            View::On(left) => clock(left),
            View::Off | View::Returning => tr("Off", "Выключен", "Oprit", "已关闭").into(),
            _ => String::new(),
        };
        c.text(rect(150, 12, W - PAD, 36), &state, Font::Semi, if on { t.accent } else { t.dim }, DT_RIGHT);

        let line = match view {
            View::Asking => "",
            View::NotInstalled => tr("nekodrop is not installed", "nekodrop не установлен", "nekodrop nu este instalat", "未安装 nekodrop"),
            View::NoService => tr("nekodrop's service is not running", "Служба nekodrop не запущена", "Serviciul nekodrop nu rulează", "nekodrop 服务未运行"),
            View::OwnMode => tr("Turned on in nekodrop's settings", "Включён в настройках nekodrop", "Pornit în setările nekodrop", "已在 nekodrop 设置中开启"),
            View::Off => tr("Exchange files with an iPhone or a Mac", "Обмен файлами с iPhone и Mac", "Schimb de fișiere cu iPhone și Mac", "与 iPhone 或 Mac 互传文件"),
            View::On(_) => tr("On. Choose this PC on the iPhone", "Включён. Выберите этот ПК на iPhone", "Pornit. Alegeți acest PC pe iPhone", "已开启，请在 iPhone 上选择此电脑"),
            View::Returning => tr("Giving Wi-Fi back to Windows…", "Возвращаю Wi-Fi…", "Se readuce Wi-Fi…", "正在将 Wi-Fi 交还给 Windows…"),
        };
        c.text(rect(PAD, 36, W - PAD, 56), line, Font::Text, t.dim, DT_LEFT);
        if let View::On(left) = view {
            let share = (left as f64 / session::length() as f64).clamp(0.0, 1.0);
            c.fill(rect(PAD, 62, W - PAD, 66), t.track(), 4);
            c.fill(rect(PAD, 62, PAD + (f64::from(W - 2 * PAD) * share) as i32, 66), t.accent, 4);
        }

        if let Some((label, command)) = view.button() {
            let hover = self.hover == Some(command);
            let (fill, ink) = if on {
                (mix(t.card, t.text, if hover { 0.16 } else { 0.10 }), t.text)
            } else {
                (if hover { mix(t.accent, t.text, 0.14) } else { t.accent }, t.on_accent)
            };
            c.fill(MAIN, fill, 16);
            c.text(MAIN, label, Font::Semi, ink, DT_CENTER);
        }
        let hints = match view {
            View::Off => [
                tr("Wi-Fi may drop during this time", "Wi-Fi на это время может пропасть", "Wi-Fi se poate întrerupe în acest timp", "在此期间 Wi-Fi 可能会断开"),
                tr("and comes back by itself", "и потом включится сам", "și revine singur", "之后会自动恢复"),
            ],
            View::On(_) => [
                tr("Then Wi-Fi comes back by itself.", "Потом Wi-Fi включится сам.", "Apoi Wi-Fi revine singur.", "之后 Wi-Fi 会自动恢复。"),
                tr("A running transfer is not cut off.", "Начатая передача не оборвётся.", "Un transfer început nu se întrerupe.", "正在进行的传输不会中断。"),
            ],
            _ => ["", ""],
        };
        c.text(rect(8, 116, W - 8, 134), hints[0], Font::Tiny, t.dim, DT_CENTER);
        c.text(rect(8, 134, W - 8, 152), hints[1], Font::Tiny, t.dim, DT_CENTER);

        if self.installed {
            c.fill(rect(PAD, 159, W - PAD, 160), mix(t.card, t.text, 0.12), 0);
            for (row, label, command) in [
                (OPEN, tr("Open nekodrop", "Открыть nekodrop", "Deschide nekodrop", "打开 nekodrop"), Command::Open),
                (SEND, tr("Send files…", "Отправить файлы…", "Trimite fișiere…", "发送文件…"), Command::Send),
            ] {
                if self.hover == Some(command) {
                    c.fill(row, mix(t.card, t.text, 0.08), 12);
                }
                c.text(rect(PAD, row.top, W - PAD, row.bottom), label, Font::Text, t.text, DT_LEFT);
            }
        }
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let at = |p: &Panel| {
        let v = |v: isize| i32::from(v as u16 as i16) * 96 / p.dpi as i32;
        p.command_at(POINT { x: v(lparam.0), y: v(lparam.0 >> 16) })
    };
    match msg {
        WM_PAINT if with(|p| canvas::paint(p.hwnd, p.dpi, &p.theme, |c| p.draw(c))).is_some() => {}
        WM_ERASEBKGND => return LRESULT(1),
        WM_TIMER => {
            with(|p| p.repaint());
            ask(hwnd);
        }
        ANSWER => {
            with(|p| {
                p.service = Some(Service::from(wparam.0));
                p.repaint();
            });
        }
        WM_MOUSEMOVE => {
            with(|p| {
                let hover = at(p);
                if p.hover != hover {
                    p.hover = hover;
                    p.repaint();
                }
            });
        }
        WM_LBUTTONUP => {
            if let Some(command) = with(|p| at(p)).flatten() {
                // The countdown takes over in place; everything else opens a window of its own.
                if !matches!(command, Command::AirDropOn | Command::AirDropOff) {
                    close();
                }
                crate::execute(command);
            }
        }
        WM_KEYDOWN if VIRTUAL_KEY(wparam.0 as u16) == VK_ESCAPE => close(),
        WM_ACTIVATE if wparam.0 & 0xFFFF == 0 && with(|p| p.hwnd == hwnd) == Some(true) => close(),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offers_only_what_can_be_done() {
        let command = |v: View| v.button().map(|b| b.1);
        assert_eq!(command(View::new(true, None, Some(Service::Off))), Some(Command::AirDropOn));
        assert_eq!(command(View::new(true, Some(90), Some(Service::OwnMode))), Some(Command::AirDropOff));
        assert_eq!(command(View::new(true, None, Some(Service::OwnMode))), None);
        assert_eq!(command(View::new(true, None, Some(Service::Missing))), None);
        assert_eq!(command(View::new(true, None, None)), None);
        assert_eq!(command(View::new(false, None, None)), Some(Command::Open));
    }

    #[test]
    fn the_clock_reads_minutes_and_seconds() {
        assert_eq!((clock(300), clock(61), clock(5)), ("5:00".into(), "1:01".into(), "0:05".into()));
    }
}
