use anyhow::{Context, Result, bail};
use wasapi::{AudioClient, Device, DeviceEnumerator, Direction, StreamMode, WaveFormat};

/// Return the system default render (playback) endpoint name.
pub fn default_output_name() -> Option<String> {
    let enumerator = DeviceEnumerator::new().ok()?;
    enumerator
        .get_default_device(Direction::Render)
        .ok()?
        .get_friendlyname()
        .ok()
}

/// All render endpoints, useful for the device pickers in the UI.
pub fn list_render_devices() -> Vec<String> {
    render_devices()
        .into_iter()
        .filter_map(|d| d.get_friendlyname().ok())
        .collect()
}

fn render_devices() -> Vec<Device> {
    let Ok(enumerator) = DeviceEnumerator::new() else {
        return Vec::new();
    };
    let Ok(collection) = enumerator.get_device_collection(Direction::Render) else {
        return Vec::new();
    };
    (0..collection.get_nbr_devices().unwrap_or(0))
        .filter_map(|i| collection.get_device_at_index(i).ok())
        .collect()
}

/// All installed VB-Cable render endpoints (CABLE Input, CABLE Input 2, ...),
/// excluding the CABLE Output capture endpoint.
pub fn list_cable_devices(keyword: &str) -> Vec<String> {
    let kw = keyword.to_lowercase();
    render_devices()
        .into_iter()
        .filter_map(|d| d.get_friendlyname().ok())
        .filter(|n| n.to_lowercase().contains(&kw) && !n.to_lowercase().contains("cable output"))
        .collect()
}

/// Locate the playback endpoint to tap via WASAPI loopback.
/// When `source` is None, follow the system default output by device name.
pub fn find_source_device(source: Option<&str>) -> Result<Device> {
    let enumerator = DeviceEnumerator::new().context("枚举 WASAPI 设备失败")?;
    if let Some(keyword) = source.map(str::trim).filter(|s| !s.is_empty()) {
        let kw = keyword.to_lowercase();
        let collection = enumerator.get_device_collection(Direction::Render)?;
        let mut exact = None;
        let mut contains = None;
        for i in 0..collection.get_nbr_devices()? {
            let dev = collection.get_device_at_index(i)?;
            let name = dev.get_friendlyname()?.to_lowercase();
            if name == kw {
                exact = Some(dev);
                break;
            }
            if contains.is_none() && name.contains(&kw) {
                contains = Some(dev);
            }
        }
        return exact.or(contains).with_context(|| format!("找不到匹配的播放设备：{keyword}"));
    }
    enumerator
        .get_default_device(Direction::Render)
        .context("找不到系统默认输出设备")
}

/// Locate the VB-Cable render endpoint by keyword and zero-based index.
pub fn find_cable_device(keyword: &str, index: usize) -> Result<Device> {
    let kw = keyword.to_lowercase();
    let candidates: Vec<Device> = render_devices()
        .into_iter()
        .filter(|d| {
            d.get_friendlyname()
                .map(|n| n.to_lowercase().contains(&kw) && !n.to_lowercase().contains("cable output"))
                .unwrap_or(false)
        })
        .collect();
    if let Some(dev) = candidates.get(index) {
        return Ok(dev.clone());
    }
    bail!("未检测到第 {} 个虚拟声卡写入端（关键字 {keyword}），请先安装 VB-Cable", index + 1)
}

/// Common float32 stereo format at the shared engine's sample rate.
pub fn common_format(source: &Device) -> Result<WaveFormat> {
    let mut client = source.get_iaudioclient()?;
    let mix = client.get_mixformat()?;
    let rate = mix.get_samplespersec() as usize;
    Ok(WaveFormat::new(32, 32, wasapi::SampleType::Float, rate, 2, Some(0x3)))
}

/// Sample rate of the default render engine (used for PROCESS_LOOPBACK captures).
pub fn engine_format() -> Result<WaveFormat> {
    let source = find_source_device(None)?;
    common_format(&source)
}

/// Open a Windows PROCESS_LOOPBACK audio client that captures only `pid`'s playback.
pub fn open_process_loopback(pid: u32, include_tree: bool) -> Result<AudioClient> {
    AudioClient::new_application_loopback_client(pid, include_tree)
        .with_context(|| format!("无法打开进程 {pid} 的音频回环（该进程可能未播放声音或权限不足）"))
}

/// Initialize a capture client with the shared float32 stereo format.
pub fn init_capture(client: &mut AudioClient, format: &WaveFormat) -> Result<()> {
    let (default_period, _) = client.get_device_period()?;
    client.initialize_client(
        format,
        Direction::Capture,
        StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: default_period },
        None,
    )
    .context("初始化 WASAPI 采集流失败")
}
