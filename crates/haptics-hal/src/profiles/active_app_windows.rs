use haptics_core::ports::ActiveAppDetector;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use crate::audio::process_lookup::find_executable_by_pid;
use crate::profiles::proc_name::executable_from_path_str;

const MAX_PATH_UTF16: usize = 1024;

/// Windows foreground executable detector backed by Win32 user32/kernel32 APIs.
#[derive(Debug, Default, Clone, Copy)]
pub struct Win32ActiveAppDetector;

impl ActiveAppDetector for Win32ActiveAppDetector {
    fn foreground_executable(&self) -> Option<String> {
        let pid = foreground_pid()?;
        query_image_name(pid).or_else(|| {
            find_executable_by_pid(pid).and_then(|name| executable_from_path_str(&name))
        })
    }
}

fn foreground_pid() -> Option<u32> {
    // SAFETY: GetForegroundWindow takes no arguments and returns null when none is active.
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return None;
    }
    let mut pid = 0u32;
    // SAFETY: `hwnd` is non-null and `pid` is a valid writable u32 pointer.
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    (pid != 0).then_some(pid)
}

fn query_image_name(pid: u32) -> Option<String> {
    // SAFETY: OpenProcess accepts plain integers and returns null on failure.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return None;
    }
    let mut buf = [0u16; MAX_PATH_UTF16];
    let mut len = u32::try_from(buf.len()).unwrap_or(0);
    // SAFETY: `handle` is live, `buf` holds `len` writable UTF-16 code units,
    // and `len` is updated with the written count excluding the terminator.
    let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) };
    // SAFETY: `handle` is closed exactly once and never used afterward.
    unsafe {
        CloseHandle(handle);
    }
    if ok == 0 {
        return None;
    }
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    executable_from_path_str(&path)
}
