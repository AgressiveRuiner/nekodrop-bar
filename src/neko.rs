//! The installed nekodrop: where it is, whether it runs, and how to ask it for something.
//! A second start of nekodrop.exe hands its arguments to the running one, so starting it is all we need.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, w};

/// The official download page. This program never downloads nekodrop itself.
const RELEASES: &str = "https://github.com/zheznanohana/nekodrop/releases/latest";

fn install_dir() -> Option<PathBuf> {
    let mut buf = [0u16; 512];
    let mut size = size_of_val(&buf) as u32;
    let code = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{6C1F2E7A-4B8E-4E57-9C61-5E2B1D0A9F31}_is1"),
            w!("InstallLocation"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let text = String::from_utf16_lossy(&buf[..(size as usize / 2).min(buf.len())]);
    code.is_ok().then(|| PathBuf::from(text.trim_end_matches('\0')))
}

pub fn exe() -> Option<PathBuf> {
    let standard = std::env::var_os("ProgramFiles").map(|p| Path::new(&p).join("nekodrop"));
    [install_dir(), standard].into_iter().flatten().map(|d| d.join("nekodrop.exe")).find(|p| p.is_file())
}

pub fn running() -> bool {
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, w!(r"Local\nekodrop-ui")) {
            Ok(mutex) => CloseHandle(mutex).is_ok(),
            Err(_) => false,
        }
    }
}

fn browse(url: &str) {
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL) };
}

/// Starts nekodrop with `args`, or opens its official download page when it is not installed.
pub fn launch<S: AsRef<std::ffi::OsStr>>(args: impl IntoIterator<Item = S>) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    match exe() {
        Some(exe) => {
            let _ = Command::new(exe).args(args).creation_flags(CREATE_NO_WINDOW).spawn();
        }
        None => browse(RELEASES),
    }
}

/// Offers nekodrop a theme in the colours of the active WinRust style. nekodrop asks before installing it.
pub fn install_theme() -> std::io::Result<()> {
    let dir = std::env::temp_dir().join("nekodrop-bar");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("winrust.nekotheme");
    std::fs::write(&path, crate::theme::Theme::current().nekotheme())?;
    launch(["--install-theme".as_ref(), path.as_os_str()]);
    Ok(())
}
