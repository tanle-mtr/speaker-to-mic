pub mod devices;
pub mod engine;

use crate::config::Config;
use crate::log::log_line;
use anyhow::Result;
use engine::LiveStats;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForwardState {
    Running,
    Stopped,
    Waiting,
    Error,
}

/// Snapshot consumed by the UI at each frame.
#[derive(Debug, Clone)]
pub struct AudioStats {
    pub state: ForwardState,
    pub source_name: String,
    pub cable_name: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub callbacks: u64,
    pub avg_frames: f32,
    pub underruns: u64,
    pub max_queue: usize,
    pub dropped_frames: u64,
    pub reconnects: u64,
    pub level: f32,
    pub buffer_ms: f32,
    pub uptime_secs: u64,
    pub last_error: Option<String>,
}

impl Default for AudioStats {
    fn default() -> Self {
        Self {
            state: ForwardState::Waiting,
            source_name: "检测中…".into(),
            cable_name: "检测中…".into(),
            sample_rate: 0,
            channels: 0,
            callbacks: 0,
            avg_frames: 0.0,
            underruns: 0,
            max_queue: 0,
            dropped_frames: 0,
            reconnects: 0,
            level: 0.0,
            buffer_ms: 0.0,
            uptime_secs: 0,
            last_error: None,
        }
    }
}

/// Owns the background forwarding loop and exposes control/statistics to the UI.
pub struct AudioManager {
    config: Arc<RwLock<Config>>,
    stats: Arc<RwLock<AudioStats>>,
    live: Arc<Mutex<LiveStats>>,
    enabled: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    session_stop: Arc<AtomicBool>,
    reconnect: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl AudioManager {
    pub fn start(config: Config) -> Self {
        let enabled = Arc::new(AtomicBool::new(true));
        let shutdown = Arc::new(AtomicBool::new(false));
        let session_stop = Arc::new(AtomicBool::new(false));
        let reconnect = Arc::new(AtomicBool::new(false));
        let config = Arc::new(RwLock::new(config));
        let stats = Arc::new(RwLock::new(AudioStats::default()));
        let live = Arc::new(Mutex::new(LiveStats::default()));

        let c = config.clone();
        let s = stats.clone();
        let l = live.clone();
        let en = enabled.clone();
        let sh = shutdown.clone();
        let st = session_stop.clone();
        let rc = reconnect.clone();
        let thread = std::thread::Builder::new()
            .name("stm-session".into())
            .spawn(move || manager_loop(c, s, l, en, sh, st, rc))
            .expect("启动转发管理线程失败");

        Self {
            config,
            stats,
            live,
            enabled,
            shutdown,
            session_stop,
            reconnect,
            thread: Some(thread),
        }
    }

    pub fn stats(&self) -> AudioStats {
        self.stats.read().unwrap().clone()
    }

    pub fn config(&self) -> Config {
        self.config.read().unwrap().clone()
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::SeqCst);
        if !on {
            self.session_stop.store(true, Ordering::SeqCst);
        }
        log_line(if on { "用户开启转发" } else { "用户暂停转发" });
    }

    pub fn apply_config(&self, cfg: Config) -> Result<()> {
        cfg.save()?;
        *self.config.write().unwrap() = cfg;
        self.reconnect.store(true, Ordering::SeqCst);
        self.session_stop.store(true, Ordering::SeqCst);
        log_line("配置已保存，正在重建音频流");
        Ok(())
    }

    pub fn reconnect_now(&self) {
        self.reconnect.store(true, Ordering::SeqCst);
        self.session_stop.store(true, Ordering::SeqCst);
        log_line("手动触发重新连接");
    }
}

impl Drop for AudioManager {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.session_stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn manager_loop(
    config: Arc<RwLock<Config>>,
    stats: Arc<RwLock<AudioStats>>,
    live: Arc<Mutex<LiveStats>>,
    enabled: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    session_stop: Arc<AtomicBool>,
    reconnect: Arc<AtomicBool>,
) {
    let _ = wasapi::initialize_mta();
    let mut last_default = devices::default_output_name();
    let mut last_drift_check = Instant::now();
    let mut last_stat_log = Instant::now();

    while !shutdown.load(Ordering::SeqCst) {
        if !enabled.load(Ordering::SeqCst) {
            stats.write().unwrap().state = ForwardState::Stopped;
            std::thread::sleep(Duration::from_millis(150));
            continue;
        }
        session_stop.store(false, Ordering::SeqCst);
        reconnect.store(false, Ordering::SeqCst);
        *live.lock().unwrap() = LiveStats::default();
        stats.write().unwrap().state = ForwardState::Waiting;
        stats.write().unwrap().last_error = None;

        let started = Instant::now();
        let cfg = config.read().unwrap().clone();
        let result = engine::run_session(&cfg, live.clone(), session_stop.clone());

        match result {
            Ok(info) => {
                {
                    let mut st = stats.write().unwrap();
                    st.state = ForwardState::Running;
                    st.source_name = info.source_label.clone();
                    st.cable_name = info.cable_name.clone();
                    st.sample_rate = info.sample_rate;
                    st.channels = info.channels;
                }
                log_line(format!(
                    "转发已建立：回环 {} @ {}Hz/{}ch -> 虚拟声卡 {}",
                    info.source_label, info.sample_rate, info.channels, info.cable_name
                ));
                last_default = devices::default_output_name();
                let mut wait_until = Instant::now() + Duration::from_millis(500);
                while !shutdown.load(Ordering::SeqCst)
                    && enabled.load(Ordering::SeqCst)
                    && !session_stop.load(Ordering::SeqCst)
                {
                    let now = Instant::now();
                    if now >= wait_until {
                        wait_until = now + Duration::from_millis(500);
                        // Detect default output changes by device name, not by index.
                        let cur = devices::default_output_name();
                        if last_drift_check.elapsed() >= Duration::from_secs(2) {
                            last_drift_check = Instant::now();
                            if cur != last_default {
                                log_line(format!("默认输出已变化 {:?} -> {:?}，重建流", last_default, cur));
                                session_stop.store(true, Ordering::SeqCst);
                                break;
                            }
                        }
                        let l = live.lock().unwrap();
                        let mut st = stats.write().unwrap();
                        st.callbacks = l.callbacks;
                        st.avg_frames = if l.callbacks > 0 {
                            l.frames_sum as f32 / l.callbacks as f32
                        } else {
                            0.0
                        };
                        st.underruns = l.underruns;
                        st.max_queue = l.max_queue;
                        st.dropped_frames = l.dropped_frames;
                        st.level = l.level;
                        st.buffer_ms = l.buffer_ms;
                        st.uptime_secs = started.elapsed().as_secs();

                        if last_stat_log.elapsed() >= Duration::from_secs(30) {
                            last_stat_log = Instant::now();
                            log_line(format!(
                                "转发统计: 回调{}次 平均块{:.0}帧 欠载{}次 峰值积压{}帧",
                                l.callbacks, st.avg_frames, l.underruns, l.max_queue
                            ));
                        }
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                if enabled.load(Ordering::SeqCst) && !shutdown.load(Ordering::SeqCst) {
                    stats.write().unwrap().reconnects += 1;
                }
                reconnect.store(true, Ordering::SeqCst);
            }
            Err(err) => {
                let msg = format!("{err:#}");
                log_line(format!("会话异常，1 秒后重连：{msg}"));
                {
                    let mut st = stats.write().unwrap();
                    st.state = ForwardState::Error;
                    st.last_error = Some(msg);
                    st.reconnects += 1;
                }
                if shutdown.load(Ordering::SeqCst) || !enabled.load(Ordering::SeqCst) {
                    continue;
                }
                std::thread::sleep(Duration::from_millis(1000));
            }
        }
    }
    stats.write().unwrap().state = ForwardState::Stopped;
}
