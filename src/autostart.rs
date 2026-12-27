//! Manage the "SpeakerToMic" logon scheduled task (Windows Task Scheduler).

use std::os::windows::process::CommandExt;
use std::process::Command;

const TASK_NAME: &str = "SpeakerToMic";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn schtasks(args: &[&str]) -> std::io::Result<std::process::Output> {
    let mut cmd = Command::new("schtasks");
    cmd.args(args).creation_flags(CREATE_NO_WINDOW);
    cmd.output()
}

pub fn is_enabled() -> bool {
    schtasks(&["/Query", "/TN", TASK_NAME])
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn enable(exe: &std::path::Path) -> Result<(), String> {
    let exe = exe.to_string_lossy().to_string();
    let cmd_line = format!("\"{exe}\" --headless");
    let out = schtasks(&[
        "/Create", "/TN", TASK_NAME, "/TR", &cmd_line, "/SC", "ONLOGON", "/F",
    ])
    .map_err(|e| format!("无法调用 schtasks：{e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn disable() -> Result<(), String> {
    let out = schtasks(&["/Delete", "/TN", TASK_NAME, "/F"])
        .map_err(|e| format!("无法调用 schtasks：{e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}
