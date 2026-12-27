//! Create/install VB-Cable virtual microphone devices from inside the app.
//! Windows virtual microphones require a kernel audio driver, so this module fetches
//! the official VB-Cable driver pack (or uses a local installer) and launches it elevated.

use crate::audio::devices;
use anyhow::{Context, Result, bail};
use std::io::Read;
use std::path::{Path, PathBuf};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

pub const VB_CABLE_ZIP_URL: &str =
    "https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip";

pub fn list_cables(keyword: &str) -> Vec<String> {
    devices::list_cable_devices(keyword)
}

/// Download the official driver pack, extract the 64-bit setup and run it elevated.
/// If `local_installer` is provided, skip the download and run that executable instead.
pub fn create_virtual_microphone(local_installer: Option<&Path>) -> Result<String> {
    let setup = match local_installer {
        Some(path) => path.to_path_buf(),
        None => download_and_extract()?,
    };
    run_elevated(&setup, "/i -h")?;
    Ok(format!(
        "已以管理员权限启动 {}；请在 UAC 弹窗中确认，完成后点击「刷新设备列表」。",
        setup.file_name().unwrap_or_default().to_string_lossy()
    ))
}

fn download_and_extract() -> Result<PathBuf> {
    let _ = wasapi::initialize_mta();
    let temp = std::env::temp_dir().join("speaker_to_mic_vbcable");
    std::fs::create_dir_all(&temp)?;
    let zip_path = temp.join("VBCABLE_Driver_Pack.zip");

    let resp = ureq::get(VB_CABLE_ZIP_URL)
        .header("User-Agent", "SpeakerToMic/2.0")
        .call()
        .context("下载 VB-Cable 驱动包失败，请检查网络或选择本地安装程序")?;
    let mut reader = resp.into_body().into_reader();
    let mut file = std::fs::File::create(&zip_path)?;
    std::io::copy(&mut reader, &mut file).context("写入 VB-Cable 驱动包失败")?;
    drop(file);

    let archive_file = std::fs::File::open(&zip_path)?;
    let mut archive = zip::ZipArchive::new(archive_file).context("解压 VB-Cable 驱动包失败")?;
    let mut setup_name = None;
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        let name = entry.name().to_string();
        let lower = name.to_lowercase();
        if lower.ends_with("setup_x64.exe") {
            setup_name = Some(name);
            break;
        }
        if lower.ends_with(".exe") && lower.contains("setup") && setup_name.is_none() {
            setup_name = Some(name);
        }
    }
    let setup_name = setup_name.context("驱动包中未找到 VBCABLE_Setup_x64.exe")?;
    let mut entry = archive.by_name(&setup_name)?;
    let setup_path = temp.join(&setup_name);
    let mut out = std::fs::File::create(&setup_path)?;
    std::io::copy(&mut entry, &mut out)?;
    Ok(setup_path)
}

fn run_elevated(exe: &Path, params: &str) -> Result<()> {
    if !exe.exists() {
        bail!("安装程序不存在：{}", exe.display());
    }
    let exe_w: Vec<u16> = exe.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    let op_w: Vec<u16> = "runas".encode_utf16().chain(std::iter::once(0)).collect();
    let params_w: Vec<u16> = params.encode_utf16().chain(std::iter::once(0)).collect();
    let ret = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op_w.as_ptr(),
            exe_w.as_ptr(),
            params_w.as_ptr(),
            std::ptr::null(),
            SW_HIDE,
        )
    };
    if ret as usize <= 32 {
        bail!("提权启动安装程序失败（可能取消了 UAC 授权，错误码 {}）", ret as usize);
    }
    Ok(())
}
