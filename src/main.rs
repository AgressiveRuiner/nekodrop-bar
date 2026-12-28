//! A nekodrop button in the gap before the clock of the WinRust taskbar.
#![windows_subsystem = "windows"]

mod autostart;
mod bar;
mod canvas;
mod menu;
mod neko;
mod panel;
mod session;
mod theme;

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Open,
    Send,
    AirDropOn,
    AirDropOff,
    Theme,
    Autostart,
    Quit,
}

pub fn execute(command: Command) {
    match command {
        Command::Open => neko::launch::<&str>([]),
        Command::Send => neko::launch(["--send"]),
        Command::AirDropOn => session::start(),
        Command::AirDropOff => session::stop(),
        Command::Theme => {
            let _ = neko::install_theme();
        }
        Command::Autostart => {
            let _ = autostart::set(!autostart::enabled());
        }
        Command::Quit => unsafe { PostQuitMessage(0) },
    }
}

/// `en` or `ru`, by the Windows display language as WinRust does it.
pub fn tr(en: &'static str, ru: &'static str) -> &'static str {
    if unsafe { GetUserDefaultUILanguage() } & 0x3FF == 0x19 { ru } else { en }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let running = unsafe { FindWindowW(bar::CLASS, None) }.ok();
    match args.first().map(String::as_str) {
        Some("--quit") => {
            if let Some(window) = running {
                let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
        }
        Some("--autostart") => {
            let ok = autostart::set(args.get(1).is_none_or(|v| v != "off")).is_ok();
            std::process::exit(i32::from(!ok));
        }
        // Ending the session is the button's job, so it has to be there.
        Some("--airdrop") if running.is_some() => {
            if args.get(1).is_some_and(|v| v == "off") {
                session::stop_now();
            } else if !session::begin() {
                std::process::exit(1);
            }
        }
        Some("--airdrop") => std::process::exit(1),
        Some("--theme") => {
            let path = args.get(1).map_or("winrust.nekotheme", String::as_str);
            let ok = std::fs::write(path, theme::Theme::current().nekotheme()).is_ok();
            std::process::exit(i32::from(!ok));
        }
        Some("--offset") => {
            let value = args.get(1).and_then(|v| v.parse().ok()).unwrap_or(0);
            let ok = bar::save_offset(value).is_ok();
            std::process::exit(i32::from(!ok));
        }
        _ if running.is_some() => {}
        _ => {
            if let Err(e) = bar::run() {
                unsafe { MessageBoxW(None, &windows::core::HSTRING::from(e.message()), w!("nekodrop-bar"), MB_ICONERROR) };
            }
        }
    }
}
