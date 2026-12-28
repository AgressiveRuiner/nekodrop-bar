//! Start at sign-in through Task Scheduler, without administrator rights. Taken from Leveler.

use windows::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::TaskScheduler::{
    ITaskFolder, ITaskService, TASK_CREATE_OR_UPDATE, TASK_LOGON_INTERACTIVE_TOKEN, TaskScheduler,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{BSTR, PWSTR, Result};

fn user_sid() -> Result<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        // u64 gives the alignment TOKEN_USER needs.
        let mut buf = [0u64; 32];
        let mut len = 0;
        let info = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr().cast()), 256, &mut len);
        let _ = CloseHandle(token);
        info?;
        let user = &*buf.as_ptr().cast::<TOKEN_USER>();
        let mut raw = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut raw)?;
        let sid = raw.to_string().unwrap_or_default();
        LocalFree(Some(HLOCAL(raw.0.cast())));
        Ok(sid)
    }
}

/// Task names are shared by all users, so ours carries the user's number.
fn task_name(sid: &str) -> BSTR {
    BSTR::from(format!("nekodrop-bar-{}", sid.rsplit('-').next().unwrap_or("user")))
}

fn task_xml(exe: &str, sid: &str) -> String {
    let exe = exe.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>nekodrop button for the WinRust taskbar</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{sid}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command></Exec></Actions>
</Task>"#
    )
}

fn folder() -> Result<ITaskFolder> {
    unsafe {
        // Already initialised on this thread is fine too.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let empty = VARIANT::default();
        service.Connect(&empty, &empty, &empty, &empty)?;
        service.GetFolder(&BSTR::from("\\"))
    }
}

pub fn enabled() -> bool {
    user_sid().and_then(|sid| unsafe { folder()?.GetTask(&task_name(&sid)) }).is_ok()
}

pub fn set(on: bool) -> Result<()> {
    let sid = user_sid()?;
    let name = task_name(&sid);
    unsafe {
        if on {
            let exe = std::env::current_exe().unwrap_or_default();
            let xml = BSTR::from(task_xml(&exe.to_string_lossy(), &sid));
            let empty = VARIANT::default();
            folder()?.RegisterTask(
                &name, &xml, TASK_CREATE_OR_UPDATE.0, &empty, &empty, TASK_LOGON_INTERACTIVE_TOKEN, &empty,
            )?;
            return Ok(());
        }
        match folder()?.DeleteTask(&name, 0) {
            Err(e) if e.code() != ERROR_FILE_NOT_FOUND.to_hresult() => Err(e),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_is_unprivileged_and_escaped() {
        let xml = task_xml(r"C:\R&D\nekodrop-bar.exe", "S-1-5-21-1-2-3-1001");
        assert!(xml.contains(r"C:\R&amp;D\nekodrop-bar.exe") && xml.contains("LeastPrivilege"));
        assert_eq!(task_name("S-1-5-21-1-2-3-1001"), "nekodrop-bar-1001");
        assert!(user_sid().unwrap().starts_with("S-1-"));
    }
}
