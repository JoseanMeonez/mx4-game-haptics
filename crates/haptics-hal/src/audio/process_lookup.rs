use core::mem::size_of;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

/// Resolves the first running process ID matching `executable` (case-insensitive).
#[must_use]
pub fn find_pid_by_executable(executable: &str) -> Option<u32> {
    let target = executable.to_lowercase();
    with_process_entries(|entry| {
        if entry_exe_name(entry).to_lowercase() == target {
            Some(entry.th32ProcessID)
        } else {
            None
        }
    })
}

/// Resolves the executable basename for a running process ID.
#[must_use]
pub fn find_executable_by_pid(pid: u32) -> Option<String> {
    with_process_entries(|entry| {
        if entry.th32ProcessID == pid {
            Some(entry_exe_name(entry))
        } else {
            None
        }
    })
}

/// Lists deduplicated, sorted executable names for currently running processes.
#[must_use]
pub fn list_running_executables() -> Vec<String> {
    let mut names = Vec::new();
    let _ = with_process_entries(|entry| {
        let name = entry_exe_name(entry);
        if !name.is_empty() {
            names.push(name);
        }
        None::<()>
    });
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup_by(|a, b| a.to_lowercase() == b.to_lowercase());
    names
}

fn with_process_entries<T>(mut visit: impl FnMut(&PROCESSENTRY32W) -> Option<T>) -> Option<T> {
    // SAFETY: Snapshot creation takes no pointers; the handle is checked
    // against INVALID_HANDLE_VALUE and closed exactly once before returning.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return None;
    }
    // SAFETY: PROCESSENTRY32W is a POD C struct, so an all-zero bit pattern is valid.
    let mut entry: PROCESSENTRY32W = unsafe { core::mem::zeroed() };
    entry.dwSize = u32::try_from(size_of::<PROCESSENTRY32W>()).unwrap_or(0);
    let found = scan_snapshot(snapshot, &mut entry, &mut visit);
    // SAFETY: `snapshot` is a live handle and is not used after CloseHandle.
    unsafe {
        CloseHandle(snapshot);
    }
    found
}

fn scan_snapshot<T>(
    snapshot: HANDLE,
    entry: &mut PROCESSENTRY32W,
    visit: &mut impl FnMut(&PROCESSENTRY32W) -> Option<T>,
) -> Option<T> {
    // SAFETY: `snapshot` is valid and `entry` has dwSize initialized for ToolHelp.
    let mut ok = unsafe { Process32FirstW(snapshot, entry) };
    while ok != 0 {
        if let Some(value) = visit(entry) {
            return Some(value);
        }
        // SAFETY: `snapshot` and `entry` remain valid for the duration of the loop.
        ok = unsafe { Process32NextW(snapshot, entry) };
    }
    None
}

fn entry_exe_name(entry: &PROCESSENTRY32W) -> String {
    let len = entry
        .szExeFile
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(entry.szExeFile.len());
    String::from_utf16_lossy(&entry.szExeFile[..len])
}
