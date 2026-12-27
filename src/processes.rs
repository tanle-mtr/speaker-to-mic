//! Enumerate Windows processes and mark which ones currently have an active WASAPI audio session.
//! Used by the "应用音源" screen to capture a single application via PROCESS_LOOPBACK.

use std::collections::HashSet;
use wasapi::{DeviceEnumerator, Direction};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};

#[derive(Debug, Clone)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub active_audio: bool,
}

/// Processes with a live audio session on the default render device.
pub fn active_audio_pids() -> HashSet<u32> {
    let mut out = HashSet::new();
    let Ok(enumerator) = DeviceEnumerator::new() else { return out };
    let Ok(device) = enumerator.get_default_device(Direction::Render) else { return out };
    let Ok(manager) = device.get_iaudiosessionmanager() else { return out };
    let Ok(sessions) = manager.get_audiosessionenumerator() else { return out };
    let Ok(count) = sessions.get_count() else { return out };
    for i in 0..count.max(0) {
        if let Ok(session) = sessions.get_session(i) {
            if let Ok(pid) = session.get_process_id() {
                out.insert(pid);
            }
        }
    }
    out
}

/// Snapshot of running processes, active audio sessions first, then alphabetical by name.
pub fn list_processes() -> Vec<ProcessInfo> {
    let active = active_audio_pids();
    let mut list = Vec::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot.is_null() || (snapshot as isize) == -1 {
            return list;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snapshot, &mut entry) != 0 {
            loop {
                let pid = entry.th32ProcessID;
                let name = String::from_utf16_lossy(&entry.szExeFile)
                    .trim_end_matches('\0')
                    .to_string();
                if pid > 4 && !name.is_empty() {
                    list.push(ProcessInfo {
                        pid,
                        name,
                        active_audio: active.contains(&pid),
                    });
                }
                if Process32NextW(snapshot, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snapshot);
    }
    list.sort_by(|a, b| {
        b.active_audio
            .cmp(&a.active_audio)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    list
}
