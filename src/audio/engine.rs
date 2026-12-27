use super::devices;
use crate::config::{Config, SourceMode};
use crate::resample::linear_resample;
use crate::single_instance::boost_audio_timing;
use anyhow::{Context, Result};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wasapi::{Direction, StreamMode, WaveFormat, initialize_mta};

const FRAME_BYTES: usize = 8; // f32 stereo = 2 * 4 bytes

/// Live telemetry shared between the audio threads and the UI.
#[derive(Debug, Default, Clone)]
pub struct LiveStats {
    pub callbacks: u64,
    pub frames_sum: u64,
    pub underruns: u64,
    pub max_queue: usize,
    pub dropped_frames: u64,
    pub level: f32,
    pub buffer_ms: f32,
}

pub struct SessionInfo {
    pub source_label: String,
    pub cable_name: String,
    pub sample_rate: u32,
    pub channels: u16,
}

fn source_label(cfg: &Config) -> Result<String> {
    match cfg.source_mode {
        SourceMode::Process => {
            let pid = cfg.process_id.context("未指定要采集的应用进程")?;
            let name = cfg.process_name.as_deref().unwrap_or("应用");
            Ok(format!("{name} (PID {pid}) · 进程级回环"))
        }
        SourceMode::Device => {
            let dev = devices::find_source_device(cfg.source.as_deref())?;
            Ok(dev.get_friendlyname()?)
        }
        SourceMode::System => {
            let dev = devices::find_source_device(None)?;
            Ok(format!("{}（系统默认输出回环）", dev.get_friendlyname()?))
        }
    }
}

/// Run one capture -> jitter buffer -> VB-Cable render session until `stop` is set
/// or either audio thread hits an unrecoverable error.
pub fn run_session(
    cfg: &Config,
    live: Arc<Mutex<LiveStats>>,
    stop: Arc<AtomicBool>,
) -> Result<SessionInfo> {
    initialize_mta().ok();
    let source_label = source_label(cfg)?;
    let cable = devices::find_cable_device(&cfg.cable, cfg.cable_index)?;
    let cable_name = cable.get_friendlyname().context("读取虚拟声卡名称失败")?;
    let format = if cfg.source_mode == SourceMode::Process {
        devices::engine_format()?
    } else {
        let source = devices::find_source_device(if cfg.source_mode == SourceMode::Device {
            cfg.source.as_deref()
        } else {
            None
        })?;
        devices::common_format(&source)?
    };
    let sample_rate = format.get_samplespersec();
    let channels = format.get_nchannels();

    let bufq: Arc<Mutex<VecDeque<f32>>> = Arc::new(Mutex::new(VecDeque::new()));
    let last_rx = Arc::new(Mutex::new(Instant::now()));
    let cap_err: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let ren_err: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));

    let target_frames = ((sample_rate as u64 * cfg.target_buffer_ms as u64) / 1000).max(512) as usize;
    let chunk_frames = (sample_rate as usize / 48).max(512); // ~1024 frames at 48 kHz
    let gain = cfg.gain.clamp(0.1, 3.0);
    let silence_restart = cfg.silence_restart.max(0.0);

    let cap_stop = stop.clone();
    let cap_buf = bufq.clone();
    let cap_rx = last_rx.clone();
    let cap_err_t = cap_err.clone();
    let cap_live = live.clone();
    let cap_cfg = cfg.clone();
    let cap_format = format.clone();
    let capture_handle = std::thread::Builder::new()
        .name("stmcapture".into())
        .spawn(move || {
            if cap_cfg.boost_timing {
                boost_audio_timing();
            }
            if let Err(err) = capture_loop(cap_cfg, cap_format, cap_buf, cap_rx, cap_live, chunk_frames, target_frames, gain, silence_restart, &cap_stop) {
                *cap_err_t.lock().unwrap() = Some(format!("{err:#}"));
                cap_stop.store(true, Ordering::SeqCst);
            }
        })
        .context("启动采集线程失败")?;

    let ren_stop = stop.clone();
    let ren_buf = bufq.clone();
    let ren_err_t = ren_err.clone();
    let ren_live = live.clone();
    let ren_cfg = cfg.clone();
    let render_handle = std::thread::Builder::new()
        .name("stmrender".into())
        .spawn(move || {
            if let Err(err) = render_loop(ren_cfg, format, ren_buf, ren_live, chunk_frames, target_frames, &ren_stop) {
                *ren_err_t.lock().unwrap() = Some(format!("{err:#}"));
                ren_stop.store(true, Ordering::SeqCst);
            }
        })
        .context("启动写入线程失败")?;

    let _ = capture_handle.join();
    let _ = render_handle.join();
    bufq.lock().unwrap().clear();

    if let Some(err) = cap_err.lock().unwrap().take() {
        return Err(anyhow::anyhow!("采集线程异常：{err}"));
    }
    if let Some(err) = ren_err.lock().unwrap().take() {
        return Err(anyhow::anyhow!("写入线程异常：{err}"));
    }
    Ok(SessionInfo { source_label, cable_name, sample_rate: sample_rate as u32, channels })
}

fn capture_loop(
    cfg: Config,
    format: WaveFormat,
    bufq: Arc<Mutex<VecDeque<f32>>>,
    last_rx: Arc<Mutex<Instant>>,
    live: Arc<Mutex<LiveStats>>,
    chunk_frames: usize,
    target_frames: usize,
    gain: f32,
    silence_restart: f32,
    stop: &AtomicBool,
) -> Result<()> {
    let _ = initialize_mta();
    let mut client = match cfg.source_mode {
        SourceMode::Process => {
            let pid = cfg.process_id.context("未指定要采集的应用进程")?;
            devices::open_process_loopback(pid, cfg.include_child_processes)?
        }
        SourceMode::Device => {
            let dev = devices::find_source_device(cfg.source.as_deref())?;
            dev.get_iaudioclient()?
        }
        SourceMode::System => {
            let dev = devices::find_source_device(None)?;
            dev.get_iaudioclient()?
        }
    };
    devices::init_capture(&mut client, &format)?;
    let event = client.set_get_eventhandle()?;
    let capture = client.get_audiocaptureclient()?;
    client.start_stream()?;

    let mut scratch = vec![0u8; 8192 * FRAME_BYTES];
    while !stop.load(Ordering::SeqCst) {
        let _ = event.wait_for_event(1000);
        let mut got_any = false;
        loop {
            let Some(pkt) = capture.get_next_packet_size()? else { break };
            if pkt == 0 {
                break;
            }
            let need = (pkt as usize) * FRAME_BYTES;
            if need > scratch.len() {
                scratch.resize(need, 0);
            }
            let (frames, _info) = capture.read_from_device(&mut scratch)?;
            if frames == 0 {
                break;
            }
            got_any = true;
            let sample_count = frames as usize * 2;
            let mut samples = Vec::with_capacity(sample_count);
            for chunk in scratch[..sample_count * 4].chunks_exact(4) {
                let s = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                samples.push((s * gain).clamp(-1.0, 1.0));
            }
            let peak = samples.iter().fold(0.0f32, |acc, &v| acc.max(v.abs()));
            {
                let mut st = live.lock().unwrap();
                st.level = st.level * 0.7 + peak * 0.3;
            }

            // Absorb clock drift between capture and render endpoints (±1.5%).
            let q_frames = { bufq.lock().unwrap().len() / 2 };
            let ratio = (1.0 - (q_frames as f32 - target_frames as f32) / target_frames as f32 * 0.4)
                .clamp(0.985, 1.015);
            let n_out = ((frames as f32 * ratio).round() as usize).max(1);
            let out = linear_resample(&samples, n_out * 2);
            {
                let mut q = bufq.lock().unwrap();
                q.extend(out);
                let max_frames = target_frames + 6 * chunk_frames;
                while q.len() / 2 > max_frames {
                    let drop = (q.len() / 2 - max_frames).min(chunk_frames) * 2;
                    q.drain(..drop);
                    live.lock().unwrap().dropped_frames += (drop / 2) as u64;
                }
            }
            *last_rx.lock().unwrap() = Instant::now();
        }
        if !got_any && silence_restart > 0.0 {
            let quiet = last_rx.lock().unwrap().elapsed().as_secs_f32();
            if quiet > silence_restart {
                client.stop_stream()?;
                client.start_stream()?;
                *last_rx.lock().unwrap() = Instant::now();
                crate::log::log_line(format!("静音 {quiet:.0}s，已重启采集流（保护机制）"));
            }
        }
    }
    let _ = client.stop_stream();
    Ok(())
}

fn render_loop(
    cfg: Config,
    format: WaveFormat,
    bufq: Arc<Mutex<VecDeque<f32>>>,
    live: Arc<Mutex<LiveStats>>,
    chunk_frames: usize,
    target_frames: usize,
    stop: &AtomicBool,
) -> Result<()> {
    let _ = initialize_mta();
    let cable = devices::find_cable_device(&cfg.cable, cfg.cable_index)?;
    let mut client = cable.get_iaudioclient()?;
    let (default_period, _) = client.get_device_period()?;
    client.initialize_client(
        &format,
        Direction::Render,
        StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: default_period },
        None,
    )?;
    let event = client.set_get_eventhandle()?;
    let render = client.get_audiorenderclient()?;

    let wait_start = Instant::now();
    while bufq.lock().unwrap().len() / 2 < (target_frames * 7) / 10
        && wait_start.elapsed() < Duration::from_secs(2)
        && !stop.load(Ordering::SeqCst)
    {
        std::thread::sleep(Duration::from_millis(10));
    }
    client.start_stream()?;

    let mut frame_bytes = Vec::new();
    while !stop.load(Ordering::SeqCst) {
        let _ = event.wait_for_event(1000);
        let avail = client.get_available_space_in_frames()? as usize;
        if avail == 0 {
            continue;
        }
        let need = avail.min(2048);
        let need_samples = need * 2;
        let mut frame = Vec::with_capacity(need_samples);
        {
            let mut q = bufq.lock().unwrap();
            let take = need_samples.min(q.len());
            for _ in 0..take {
                frame.push(q.pop_front().unwrap());
            }
            if frame.len() < need_samples {
                frame.resize(need_samples, 0.0);
                live.lock().unwrap().underruns += 1;
            }
            let q_frames = q.len() / 2;
            let mut st = live.lock().unwrap();
            st.max_queue = st.max_queue.max(q_frames);
            st.buffer_ms = q_frames as f32 * 1000.0 / format.get_samplespersec() as f32;
            let soft_cap = target_frames + 4 * chunk_frames;
            if q_frames > soft_cap {
                let drop = (q_frames - soft_cap).min(chunk_frames) * 2;
                q.drain(..drop);
                st.dropped_frames += (drop / 2) as u64;
            }
        }
        frame_bytes.clear();
        frame_bytes.reserve(frame.len() * 4);
        for s in frame {
            frame_bytes.extend_from_slice(&s.to_le_bytes());
        }
        render.write_to_device(&frame_bytes, None)?;
        let mut st = live.lock().unwrap();
        st.callbacks += 1;
        st.frames_sum += need as u64;
    }
    let _ = client.stop_stream();
    Ok(())
}
