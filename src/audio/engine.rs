use super::devices;
use crate::config::{Config, SourceMode};
use crate::resample::linear_resample;
use crate::single_instance::boost_audio_timing;
use anyhow::{Context, Result};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wasapi::{WaveFormat, initialize_mta};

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

/// Run one capture -> jitter buffer -> self-developed SpeakerToMic kernel driver session.
/// The kernel driver exposes a real capture endpoint (microphone); our host player feeds it
/// directly through the driver's shared ring buffer — no third-party virtual cable involved.
pub fn run_session(
    cfg: &Config,
    live: Arc<Mutex<LiveStats>>,
    stop: Arc<AtomicBool>,
) -> Result<SessionInfo> {
    initialize_mta().ok();
    let source_label = source_label(cfg)?;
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

    let target_frames = ((sample_rate as u64 * cfg.target_buffer_ms as u64) / 1000).max(512) as usize;
    let chunk_frames = (sample_rate as usize / 48).max(512);
    let gain = cfg.gain.clamp(0.1, 3.0);
    let silence_restart = cfg.silence_restart.max(0.0);

    let underrun_frames = Arc::new(AtomicU64::new(0));
    let peak_level = Arc::new(AtomicU32::new(0));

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

    // Player callback: runs on an MMCSS real-time thread driven by our kernel driver's clock.
    // Only try_lock on the queue (never blocks) and fills from pre-allocated scratch (never allocates).
    let buf_cb = bufq.clone();
    let under_cb = underrun_frames.clone();
    let peak_cb = peak_level.clone();
    let formats = hostmic::FormatRange {
        min_rate: 16_000,
        max_rate: 192_000,
        min_channels: 2,
        max_channels: 2,
        sample_types: hostmic::SampleType::Int16.bit(),
    };
    let mut scratch = vec![0.0f32; 32768]; // pre-allocated once, never resized inside callback

    let player = hostmic::Player::follow(formats, move |block| {
        let channels = block.channels().max(1);
        let out_rate = block.format().rate.max(1) as f32;
        let in_rate = sample_rate as f32;
        let want_out_frames = block.frames();
        let max_src_frames = (scratch.len() / 2).min(want_out_frames * 2 + 64).max(16);
        let want_src_frames = (((want_out_frames as f32 * in_rate / out_rate).ceil() as usize) + 2)
            .min(max_src_frames);

        let mut avail = 0usize;
        if let Ok(mut q) = buf_cb.try_lock() {
            let take = want_src_frames.min(q.len() / 2).min(scratch.len() / 2);
            for s in scratch[..take * 2].iter_mut() {
                *s = q.pop_front().unwrap_or(0.0);
            }
            avail = take;
        }

        let mut pk = 0.0f32;
        for s in &scratch[..avail * 2] {
            pk = pk.max(s.abs());
        }
        peak_cb.store(pk.to_bits(), Ordering::Relaxed);

        let out = block.samples_mut();
        for f in 0..want_out_frames {
            if avail == 0 {
                out[f * channels..(f + 1) * channels].fill(0.0);
                continue;
            }
            let pos = (f as f32 * in_rate / out_rate).min((avail - 1) as f32);
            let i0 = pos.floor() as usize;
            let i1 = (i0 + 1).min(avail - 1);
            let w = pos - i0 as f32;
            for c in 0..channels {
                let ch = if channels == 1 { 0 } else { c.min(1) };
                out[f * channels + c] = scratch[i0 * 2 + ch] * (1.0 - w) + scratch[i1 * 2 + ch] * w;
            }
        }
        if avail < want_src_frames {
            under_cb.fetch_add((want_src_frames - avail) as u64, Ordering::Relaxed);
        }
    });

    let player = match player {
        Ok(p) => p,
        Err(e) => {
            stop.store(true, Ordering::SeqCst);
            let _ = capture_handle.join();
            return Err(anyhow::anyhow!("启动自研虚拟麦克风喂流失败：{e}"));
        }
    };

    let mut last_stat = Instant::now();
    while !stop.load(Ordering::SeqCst) {
        if let Some(err) = cap_err.lock().unwrap().clone() {
            let _ = player.stop();
            stop.store(true, Ordering::SeqCst);
            let _ = capture_handle.join();
            return Err(anyhow::anyhow!("采集线程异常：{err}"));
        }
        if player.stats().finished {
            let _ = player.stop();
            stop.store(true, Ordering::SeqCst);
            let _ = capture_handle.join();
            return Err(anyhow::anyhow!("自研麦克风喂流循环意外结束，正在重建"));
        }

        if last_stat.elapsed() >= Duration::from_millis(250) {
            last_stat = Instant::now();
            let st_p = player.stats();
            let q_len = bufq.lock().unwrap().len() / 2;
            let mut l = live.lock().unwrap();
            l.callbacks = st_p.frames_written / (sample_rate.max(1) as u64 / 1000).max(1);
            l.frames_sum = st_p.frames_written;
            l.underruns = underrun_frames.load(Ordering::Relaxed);
            l.max_queue = l.max_queue.max(q_len);
            l.buffer_ms = q_len as f32 * 1000.0 / sample_rate.max(1) as f32;
            if st_p.attached {
                l.level = l.level * 0.5 + f32::from_bits(peak_level.load(Ordering::Relaxed)) * 0.5;
            } else {
                l.level = 0.0;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    let _ = player.stop();
    stop.store(true, Ordering::SeqCst);
    let _ = capture_handle.join();
    bufq.lock().unwrap().clear();

    if let Some(err) = cap_err.lock().unwrap().take() {
        return Err(anyhow::anyhow!("采集线程异常：{err}"));
    }

    Ok(SessionInfo {
        source_label,
        cable_name: "SpeakerToMic 自研虚拟麦克风".to_string(),
        sample_rate,
        channels,
    })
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

            // Absorb clock drift between capture and the kernel microphone clock (±1.5%).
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
