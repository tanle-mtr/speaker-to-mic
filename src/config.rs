use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Where the audio is tapped from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SourceMode {
    #[default]
    System,
    Process,
    Device,
}

/// Persisted application settings. Defaults mirror the original headless Python tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Forwarding gain, 0.1..=3.0
    pub gain: f32,
    /// Audio source mode: system loopback, single process, or named render device.
    pub source_mode: SourceMode,
    /// Process ID when `source_mode == Process` (None = system default output).
    pub process_id: Option<u32>,
    /// Display name of the selected process.
    pub process_name: Option<String>,
    /// Include child processes in PROCESS_LOOPBACK capture.
    pub include_child_processes: bool,
    /// Optional playback device name substring for `source_mode == Device`.
    pub source: Option<String>,
    /// Keyword used to locate the VB-Cable render endpoint.
    pub cable: String,
    /// Zero-based index among matched VB-Cable render endpoints (supports multiple cables).
    pub cable_index: usize,
    /// Restart the capture stream after this many seconds without data (0 = disabled).
    pub silence_restart: f32,
    /// Target buffer depth in milliseconds (about 256 ms by default).
    pub target_buffer_ms: u32,
    /// Material 3 Expressive dark theme.
    pub dark_theme: bool,
    /// Launch as a background-only forwarder without opening a window.
    pub headless: bool,
    /// Enable the Windows named mutex that prevents double writes to VB-Cable.
    pub single_instance: bool,
    /// Request 1 ms timer resolution and raise the capture thread priority.
    pub boost_timing: bool,
    /// Check GitHub Releases for updates on startup.
    pub auto_check_update: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            gain: 1.0,
            source_mode: SourceMode::System,
            process_id: None,
            process_name: None,
            include_child_processes: true,
            source: None,
            cable: "VB-Audio".into(),
            cable_index: 0,
            silence_restart: 0.0,
            target_buffer_ms: 256,
            dark_theme: false,
            headless: false,
            single_instance: true,
            boost_timing: true,
            auto_check_update: true,
        }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        app_dir().join("config.toml")
    }

    pub fn load() -> Self {
        let path = Self::path();
        match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).unwrap_or_else(|err| {
                eprintln!("配置文件解析失败（使用默认配置）：{err}");
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path();
        let text = toml::to_string_pretty(self).context("序列化配置失败")?;
        std::fs::write(&path, text).with_context(|| format!("写入配置失败：{}", path.display()))
    }
}

/// Directory next to the executable (or next to the source during development).
pub fn app_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}
