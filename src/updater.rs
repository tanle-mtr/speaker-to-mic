//! In-app update against GitHub Releases (the release workflow publishes SpeakerToMic.exe).

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::process::Command;

const LATEST_URL: &str = "https://api.github.com/repos/tanle-mtr/speaker-to-mic/releases/latest";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub tag: String,
    pub name: String,
    pub body: String,
    pub asset_url: Option<String>,
    pub asset_name: Option<String>,
    pub newer: bool,
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

pub fn check_update() -> Result<ReleaseInfo> {
    let resp = ureq::get(LATEST_URL)
        .header("User-Agent", "SpeakerToMic-Updater")
        .header("Accept", "application/vnd.github+json")
        .call()
        .context("无法连接 GitHub Releases")?;
    let mut text = String::new();
    resp.into_body().into_reader().read_to_string(&mut text)?;
    let rel: GithubRelease = serde_json::from_str(&text).context("解析 Release 信息失败")?;

    let asset = rel
        .assets
        .iter()
        .find(|a| a.name.to_lowercase().contains("speakertomic") && a.name.to_lowercase().ends_with(".exe"))
        .or_else(|| rel.assets.iter().find(|a| a.name.to_lowercase().ends_with(".exe")));

    Ok(ReleaseInfo {
        newer: version_newer(&rel.tag_name, env!("CARGO_PKG_VERSION")),
        tag: rel.tag_name,
        name: rel.name,
        body: rel.body,
        asset_url: asset.map(|a| a.browser_download_url.clone()),
        asset_name: asset.map(|a| a.name.clone()),
    })
}

fn version_newer(tag: &str, current: &str) -> bool {
    let parse = |s: &str| -> (u32, u32, u32) {
        let nums: Vec<u32> = s
            .trim_start_matches(|c: char| !c.is_ascii_digit())
            .split('.')
            .take(3)
            .filter_map(|p| p.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().ok())
            .collect();
        (nums.first().copied().unwrap_or(0), nums.get(1).copied().unwrap_or(0), nums.get(2).copied().unwrap_or(0))
    };
    parse(tag) > parse(current)
}

/// Download the newest exe and spawn an independent helper that swaps it in after this
/// process exits, then relaunches the app. Returns once the helper is running.
pub fn apply_update(asset_url: &str) -> Result<()> {
    let exe = std::env::current_exe().context("无法确定当前程序路径")?;
    let new_exe = exe.with_extension("exe.new");
    let resp = ureq::get(asset_url)
        .header("User-Agent", "SpeakerToMic-Updater")
        .call()
        .context("下载新版程序失败")?;
    let mut reader = resp.into_body().into_reader();
    let mut file = std::fs::File::create(&new_exe)?;
    std::io::copy(&mut reader, &mut file).context("写入新版程序失败")?;
    drop(file);

    let script = std::env::temp_dir().join("speaker_to_mic_update.ps1");
    let ps = format!(
        "param([int]$TargetPid, [string]$ExePath, [string]$NewPath)\n\
         for ($i = 0; $i -lt 100 -and (Get-Process -Id $TargetPid -ErrorAction SilentlyContinue); $i++) {{ Start-Sleep -Milliseconds 300 }}\n\
         $backup = \"$($ExePath).bak\"\n\
         try {{\n\
           if (Test-Path $backup) {{ Remove-Item -Force $backup }}\n\
           Move-Item -Force $ExePath $backup\n\
           Move-Item -Force $NewPath $ExePath\n\
           Start-Process -FilePath $ExePath\n\
         }} catch {{\n\
           if (Test-Path $backup) {{ Move-Item -Force $backup $ExePath }}\n\
           exit 1\n\
         }}\n"
    );
    std::fs::write(&script, ps)?;
    let pid = std::process::id().to_string();
    Command::new("powershell.exe")
        .args([
            "-NoProfile", "-WindowStyle", "Hidden", "-ExecutionPolicy", "Bypass",
            "-File", &script.to_string_lossy(), &pid,
            &exe.to_string_lossy(), &new_exe.to_string_lossy(),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .context("启动更新替换脚本失败")?;
    Ok(())
}
