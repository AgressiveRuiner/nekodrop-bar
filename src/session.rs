//! "AirDrop for 5 minutes". In its on-demand mode nekodrop takes the Wi-Fi card whenever any iPhone nearby
//! opens AirDrop, which in a busy place means losing Wi-Fi at random. So AirDrop stays off in nekodrop and is
//! switched on for a while only. The end time is kept in a file: it is removed only after nekodrop's service
//! has confirmed that AirDrop is off, so a crash or a restart cannot leave it on for good once we run again.

use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetProcessIoCounters, IO_COUNTERS, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

/// The control pipe of nekodrop's service: one JSON object per line.
const PIPE: &str = r"\\.\pipe\nekodrop";

/// Debug builds can talk to a stand-in instead of the real service.
fn pipe_name() -> String {
    let test = cfg!(debug_assertions).then(|| std::env::var("NEKODROP_BAR_PIPE").ok()).flatten();
    test.unwrap_or_else(|| PIPE.into())
}
const MINUTES: u64 = 5;
/// Moving more than this between two looks means a file is on its way.
const BUSY_BYTES: u64 = 256 * 1024;
/// A transfer counts as over after this long without data.
const QUIET: Duration = Duration::from_secs(15);

fn file() -> PathBuf {
    crate::bar::data_dir().join("airdrop-until.txt")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// How long a session lasts, in seconds.
pub fn length() -> u64 {
    // Debug builds can shorten the session for a test.
    let test = cfg!(debug_assertions).then(|| std::env::var("NEKODROP_BAR_SECONDS").ok()?.parse().ok()).flatten();
    test.unwrap_or(MINUTES * 60)
}

/// What the service says about AirDrop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Service {
    Missing,
    Off,
    /// Off, but the card is not back with Windows yet.
    Returning,
    /// On by the user's choice in nekodrop.
    OwnMode,
}

impl From<usize> for Service {
    fn from(value: usize) -> Self {
        [Self::Missing, Self::Off, Self::Returning, Self::OwnMode].get(value).copied().unwrap_or(Self::Missing)
    }
}

impl Service {
    fn of(state: Option<&(String, bool)>) -> Self {
        match state {
            None => Self::Missing,
            Some((mode, _)) if mode != "off" => Self::OwnMode,
            Some((_, true)) => Self::Returning,
            Some(_) => Self::Off,
        }
    }
}

/// The networking mode in a state line of the service, and whether the radio still runs.
fn state_of(line: &str) -> Option<(String, bool)> {
    let value = |key: &str| line.split_once(&format!("\"{key}\":\""))?.1.split('"').next();
    let mode = (value("event") == Some("state")).then(|| value("mode")).flatten()?;
    Some((mode.to_owned(), value("radio").is_some_and(|r| r != "off" && r != "error")))
}

/// Sends `command` and waits until the service reports `want`, or any mode for `None`.
fn ask(command: Option<&str>, want: Option<&'static str>, patience: Duration) -> Option<(String, bool)> {
    let text = format!("{}{{\"do\":\"status\"}}\n", command.map(|c| format!("{c}\n")).unwrap_or_default());
    let (tx, rx) = mpsc::channel();
    // Reading a pipe blocks, so it happens on a thread of its own.
    std::thread::spawn(move || {
        const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;
        let mut options = OpenOptions::new();
        let pipe = options.read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION).open(pipe_name());
        let Ok(mut pipe) = pipe else { return };
        if pipe.write_all(text.as_bytes()).is_err() {
            return;
        }
        for line in BufReader::new(pipe).lines().map_while(Result::ok) {
            if let Some(state) = state_of(&line)
                && want.is_none_or(|w| w == state.0)
            {
                let _ = tx.send(state);
                return;
            }
        }
    });
    rx.recv_timeout(patience).ok()
}

fn switch(mode: &'static str, patience: Duration) -> bool {
    ask(Some(&format!("{{\"do\":\"mode\",\"mode\":\"{mode}\"}}")), Some(mode), patience).is_some()
}

pub fn service() -> Service {
    Service::of(ask(None, None, Duration::from_millis(800)).as_ref())
}

/// Seconds left of the running session. Zero while it waits for a transfer to end.
pub fn seconds_left() -> Option<u64> {
    let text = std::fs::read_to_string(file()).ok()?;
    Some(text.trim().parse::<u64>().unwrap_or(0).saturating_sub(now()).min(length()))
}

/// Bytes read and written so far by the nekodrop processes of this user.
fn traffic() -> u64 {
    let mut total = 0;
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return 0 };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            if String::from_utf16_lossy(&entry.szExeFile[..end]).eq_ignore_ascii_case("nekodrop-engine.exe")
                && let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, entry.th32ProcessID)
            {
                let mut io = IO_COUNTERS::default();
                if GetProcessIoCounters(process, &mut io).is_ok() {
                    total += io.ReadTransferCount + io.WriteTransferCount + io.OtherTransferCount;
                }
                let _ = CloseHandle(process);
            }
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    total
}

fn due(until: u64, now: u64, since_data: Option<Duration>) -> bool {
    now >= until && since_data.is_none_or(|t| t >= QUIET)
}

static WORKING: AtomicBool = AtomicBool::new(false);

/// Runs `job` off the window's thread, one at a time.
fn work(job: impl FnOnce() + Send + 'static) {
    if !WORKING.swap(true, Ordering::AcqRel) {
        std::thread::spawn(move || {
            job();
            WORKING.store(false, Ordering::Release);
        });
    }
}

pub struct Session {
    until: Option<u64>,
    bytes: u64,
    data_at: Option<Instant>,
}

impl Session {
    /// Picks up a session an earlier run left behind.
    pub fn load() -> Self {
        let mut session = Self { until: None, bytes: 0, data_at: None };
        session.reload();
        session
    }

    fn reload(&mut self) {
        let text = std::fs::read_to_string(file()).ok();
        // A file that cannot be read as a time still means AirDrop may be on: end it now.
        // The clock may have been set back meanwhile, so never wait longer than one session.
        self.until = text.map(|t| t.trim().parse().unwrap_or(0).min(now() + length()));
    }

    pub fn active(&self) -> bool {
        self.until.is_some()
    }

    /// Call every few seconds.
    pub fn tick(&mut self) {
        self.reload();
        let Some(until) = self.until else {
            self.data_at = None;
            return;
        };
        let bytes = traffic();
        if self.bytes != 0 && bytes.saturating_sub(self.bytes) > BUSY_BYTES {
            self.data_at = Some(Instant::now());
        }
        self.bytes = bytes;
        if due(until, now(), self.data_at.map(|t| t.elapsed())) {
            work(|| finish(Duration::from_secs(5)));
        }
    }
}

/// Switches AirDrop on for a while and opens nekodrop, which has to run to receive.
pub fn begin() -> bool {
    // Another mode is the user's own choice: leave it alone.
    if !matches!(service(), Service::Off | Service::Returning) {
        return false;
    }
    let path = file();
    let saved = path.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok())
        && std::fs::write(&path, (now() + length()).to_string()).is_ok();
    // Without the file nothing would switch AirDrop off again.
    if !saved {
        return false;
    }
    let on = switch("ondemand", Duration::from_secs(5));
    // A shortened test session has nothing to receive.
    let test = cfg!(debug_assertions) && std::env::var_os("NEKODROP_BAR_SECONDS").is_some();
    if on && test {
        return true;
    }
    if on {
        crate::neko::launch::<&str>([]);
    } else {
        finish(Duration::from_secs(5));
    }
    on
}

pub fn start() {
    work(|| {
        begin();
    });
}

pub fn stop() {
    work(|| finish(Duration::from_secs(5)));
}

/// Ends a running session before this program or Windows exits.
pub fn stop_now() {
    if file().exists() {
        finish(Duration::from_secs(3));
    }
}

fn finish(patience: Duration) {
    if switch("off", patience) {
        let _ = std::fs::remove_file(file());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_mode_from_state_lines_only() {
        let state = r#"{"event":"state","radio":"off","mode":"ondemand","modeChanging":false,"effectiveMode":"off"}"#;
        assert_eq!(state_of(state), Some(("ondemand".into(), false)));
        assert_eq!(state_of(r#"{"event":"log","mode":"off"}"#), None);
        assert_eq!(state_of("garbage"), None);
        let service = |line: &str| Service::of(state_of(line).as_ref());
        assert_eq!(service(state), Service::OwnMode);
        assert_eq!(service(r#"{"event":"state","radio":"stopping","mode":"off"}"#), Service::Returning);
        assert_eq!(service(r#"{"mode":"off","radio":"off","event":"state"}"#), Service::Off);
        assert_eq!(service(""), Service::Missing);
    }

    #[test]
    fn ends_on_time_but_not_during_a_transfer() {
        assert!(!due(100, 99, None));
        assert!(due(100, 100, None));
        assert!(!due(100, 200, Some(Duration::from_secs(3))));
        assert!(due(100, 200, Some(QUIET)));
    }
}
