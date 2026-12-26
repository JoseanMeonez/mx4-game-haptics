use core::mem::size_of;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

/// Resolves the first running process ID matching `executable` (case-insensitive).
#[must_use]
pub fn find_pid_by_executable(executable: &str) -> Option<u32> {
    let target = executable.to_lowercase();
    // SAFETY: Snapshot creation takes no pointers; the returned handle is checked
    // against INVALID_HANDLE_VALUE and closed exactly once before returning.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return None;
    }

    // SAFETY: PROCESSENTRY32W is a POD C struct, so an all-zero bit pattern is valid.
    let mut entry: PROCESSENTRY32W = unsafe { core::mem::zeroed() };
    entry.dwSize = u32::try_from(size_of::<PROCESSENTRY32W>()).unwrap_or(0);
    let found = scan_snapshot(snapshot, &mut entry, &target);
    // SAFETY: `snapshot` is a live handle from CreateToolhelp32Snapshot and is
    // not used after this call.
    unsafe {
        CloseHandle(snapshot);
    }
    found
}

fn scan_snapshot(snapshot: HANDLE, entry: &mut PROCESSENTRY32W, target_lower: &str) -> Option<u32> {
    // SAFETY: `snapshot` is a valid handle and `entry` points to a writable
    // PROCESSENTRY32W whose dwSize field is initialized as ToolHelp requires.
    let mut ok = unsafe { Process32FirstW(snapshot, entry) };
    while ok != 0 {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
        if name == target_lower {
            return Some(entry.th32ProcessID);
        }
        // SAFETY: `snapshot` remains valid until `scan_snapshot` returns and
        // `entry` is the same initialized PROCESSENTRY32W updated by ToolHelp.
        ok = unsafe { Process32NextW(snapshot, entry) };
    }
    None
}
