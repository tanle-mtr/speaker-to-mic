#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod autostart;
mod config;
mod log;
mod processes;
mod resample;
mod single_instance;
mod ui;
mod updater;
mod virtual_device;

use anyhow::Result;
use config::{Config, app_dir};
use single_instance::{ShowWindowSignal, SingleInstance};
use std::sync::Arc;
use std::time::Duration;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print_help();
        return Ok(());
    }
    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("SpeakerToMic {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    log::init(&app_dir().join("speaker_to_mic.log"));
    let mut cfg = Config::load();
    if let Err(err) = parse_cli(&args, &mut cfg) {
        eprintln!("参数错误：{err}");
        log::log_line(format!("参数错误：{err}"));
        return Err(err);
    }

    let _guard = if cfg.single_instance {
        match SingleInstance::acquire() {
            Some(g) => Some(g),
            None => {
                log::log_line("已有实例在运行，唤回窗口后本实例退出");
                ShowWindowSignal::open().notify();
                return Ok(());
            }
        }
    } else {
        None
    };

    log::log_line(format!("=== SpeakerToMic {} 启动 ===", env!("CARGO_PKG_VERSION")));
    let manager = Arc::new(audio::AudioManager::start(cfg.clone()));

    if cfg.headless {
        log::log_line("后台常驻模式运行（无窗口）");
        loop {
            std::thread::sleep(Duration::from_secs(3600));
        }
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 620.0])
            .with_title("SpeakerToMic"),
        default_theme: eframe::Theme::Light,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let mgr = manager.clone();
    eframe::run_native(
        "SpeakerToMic",
        options,
        Box::new(move |_cc| Ok(Box::new(ui::SpeakerToMicApp::new(mgr.clone())) as Box<dyn eframe::App>)),
    )
    .map_err(|e| anyhow::anyhow!("GUI 启动失败：{e}"))
}

fn parse_cli(args: &[String], cfg: &mut Config) -> Result<()> {
    let mut i = 0;
    while i < args.len() {
        let key = args[i].as_str();
        let next = |i: &mut usize| -> Result<String> {
            *i += 1;
            args.get(*i)
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("{key} 缺少取值"))
        };
        match key {
            "--gain" => cfg.gain = next(&mut i)?.parse()?,
            "--source" => cfg.source = Some(next(&mut i)?),
            "--source-mode" => {
                cfg.source_mode = match next(&mut i)?.to_lowercase().as_str() {
                    "system" => config::SourceMode::System,
                    "process" => config::SourceMode::Process,
                    "device" => config::SourceMode::Device,
                    other => return Err(anyhow::anyhow!("未知音源模式：{other}")),
                }
            }
            "--process" => {
                cfg.process_id = Some(next(&mut i)?.parse()?);
                cfg.source_mode = config::SourceMode::Process;
            }
            "--cable" => cfg.cable = next(&mut i)?,
            "--cable-index" => cfg.cable_index = next(&mut i)?.parse()?,
            "--silence-restart" => cfg.silence_restart = next(&mut i)?.parse()?,
            "--headless" => cfg.headless = true,
            "--no-update-check" => cfg.auto_check_update = false,
            other => return Err(anyhow::anyhow!("未知参数：{other}")),
        }
        i += 1;
    }
    Ok(())
}

fn print_help() {
    println!(
        "SpeakerToMic {} — 把 Windows 系统声音经 VB-Cable 转发为虚拟麦克风\n\n\
         用法：SpeakerToMic.exe [选项]\n\
           --gain <1.0>              转发音量增益（0.1–3.0）\n\
           --source-mode <模式>      音源模式：system / process / device\n\
           --process <PID>           仅采集指定进程播放的声音（进程级回环）\n\
           --source <设备名>         指定采集的播放设备名（默认跟随系统默认输出）\n\
           --cable <VB-Audio>        虚拟声卡写入端名称关键字\n\
           --cable-index <0>         使用第 N 个虚拟声卡写入端（0 起）\n\
           --silence-restart <秒>    静音超过该秒数重启采集流（0=关闭）\n\
           --headless                后台常驻，不显示窗口\n\
           --no-update-check         启动时跳过检查更新\n\
           -h, --help                显示帮助\n\
           -V, --version             显示版本\n\n\
         图形界面可在「设置」中调整主题、开机自启与后台常驻。",
        env!("CARGO_PKG_VERSION")
    );
}
