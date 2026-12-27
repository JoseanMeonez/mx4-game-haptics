use std::fs;

use haptics_core::ports::ActiveAppDetector;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};

use crate::profiles::proc_name::{executable_from_proc_comm, executable_from_proc_exe};

x11rb::atom_manager! {
    EwmhAtoms: EwmhAtomsCookie {
        _NET_ACTIVE_WINDOW,
        _NET_WM_PID,
    }
}

/// Linux foreground executable detector using X11 EWMH atoms and `/proc/<pid>`.
#[derive(Debug, Default, Clone, Copy)]
pub struct LinuxActiveAppDetector;

impl ActiveAppDetector for LinuxActiveAppDetector {
    fn foreground_executable(&self) -> Option<String> {
        let pid = active_x11_pid()?;
        proc_executable(pid)
    }
}

fn active_x11_pid() -> Option<u32> {
    let (conn, screen_num) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots.get(screen_num)?.root;
    let atoms = EwmhAtoms::new(&conn).ok()?.reply().ok()?;
    let win_reply = conn
        .get_property(
            false,
            root,
            atoms._NET_ACTIVE_WINDOW,
            AtomEnum::WINDOW,
            0,
            1,
        )
        .ok()?
        .reply()
        .ok()?;
    let window = win_reply.value32()?.next()?;
    if window == 0 {
        return None;
    }
    let pid_reply = conn
        .get_property(false, window, atoms._NET_WM_PID, AtomEnum::CARDINAL, 0, 1)
        .ok()?
        .reply()
        .ok()?;
    let pid = pid_reply.value32()?.next().filter(|&pid| pid != 0);
    pid
}

fn proc_executable(pid: u32) -> Option<String> {
    let exe_name = fs::read_link(format!("/proc/{pid}/exe"))
        .ok()
        .and_then(|path| {
            path.file_name()
                .and_then(|name| executable_from_proc_exe(&name.to_string_lossy()))
        });
    exe_name.or_else(|| {
        let comm = fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
        executable_from_proc_comm(&comm)
    })
}
