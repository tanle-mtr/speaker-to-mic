pub mod theme;
pub mod widgets;

use crate::audio::{AudioManager, ForwardState, devices};
use crate::autostart;
use crate::config::{Config, SourceMode, app_dir};
use crate::log;
use crate::processes::ProcessInfo;
use crate::single_instance::ShowWindowSignal;
use crate::updater::ReleaseInfo;
use crate::virtual_device;
use eframe::egui::{self, Color32, RichText, Sense, Stroke, ViewportCommand};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use theme::{Palette, apply_style, install_fonts, palette};
use widgets::{
    ButtonVariant, ConnectedSide, Icon, body, draw_icon, headline, icon_button, m3_button,
    m3_card, m3_slider, m3_switch, m3_wavy_progress, muted,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Home,
    Audio,
    Apps,
    Device,
    Logs,
    Settings,
}

pub struct SpeakerToMicApp {
    manager: Arc<AudioManager>,
    screen: Screen,
    rail_expanded: bool,
    dark: bool,
    notice: Option<String>,
    source_input: String,
    silence_input: String,
    autostart: bool,
    render_devices: Vec<String>,
    own_microphones: Vec<String>,
    testsign_on: bool,
    driver_msg: Arc<Mutex<Option<String>>>,
    driver_busy: Arc<std::sync::atomic::AtomicBool>,
    devices_updated: Instant,
    processes: Vec<ProcessInfo>,
    process_filter: String,
    processes_updated: Instant,
    update_info: Arc<Mutex<Option<ReleaseInfo>>>,
    update_status: String,
    update_checked: Instant,
    show_signal: ShowWindowSignal,
}

impl SpeakerToMicApp {
    pub fn new(manager: Arc<AudioManager>) -> Self {
        let cfg = manager.config();
        let mut render_devices = devices::list_render_devices();
        if render_devices.is_empty() {
            render_devices.push("跟随系统默认输出".into());
        }
        let own_microphones = virtual_device::list_own_microphones();
        let testsign_on = virtual_device::testsigning_enabled();
        let processes = crate::processes::list_processes();
        let update_info = Arc::new(Mutex::new(None));

        if cfg.auto_check_update {
            let shared = update_info.clone();
            std::thread::spawn(move || {
                if let Ok(info) = crate::updater::check_update() {
                    *shared.lock().unwrap() = Some(info);
                }
            });
        }

        Self {
            manager,
            screen: Screen::Home,
            rail_expanded: false,
            dark: cfg.dark_theme,
            notice: None,
            source_input: cfg.source.clone().unwrap_or_default(),
            silence_input: format!("{}", cfg.silence_restart),
            autostart: autostart::is_enabled(),
            render_devices,
            own_microphones,
            testsign_on,
            driver_msg: Arc::new(Mutex::new(None)),
            driver_busy: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            devices_updated: Instant::now(),
            processes,
            process_filter: String::new(),
            processes_updated: Instant::now(),
            update_info,
            update_status: String::new(),
            update_checked: Instant::now(),
            show_signal: ShowWindowSignal::open(),
        }
    }

    fn refresh_devices(&mut self) {
        let mut render = devices::list_render_devices();
        if render.is_empty() {
            render.push("跟随系统默认输出".into());
        }
        self.render_devices = render;
        self.own_microphones = virtual_device::list_own_microphones();
        self.testsign_on = virtual_device::testsigning_enabled();
        self.devices_updated = Instant::now();
    }

    fn refresh_processes(&mut self) {
        self.processes = crate::processes::list_processes();
        self.processes_updated = Instant::now();
    }

    fn check_updates_now(&mut self) {
        self.update_status = "正在检查 GitHub Releases…".into();
        let shared = self.update_info.clone();
        std::thread::spawn(move || match crate::updater::check_update() {
            Ok(info) => {
                *shared.lock().unwrap() = Some(info);
            }
            Err(err) => {
                log::log_line(format!("检查更新失败：{err:#}"));
            }
        });
        self.update_checked = Instant::now();
    }

    fn screen_title(&self) -> &'static str {
        match self.screen {
            Screen::Home => "SpeakerToMic",
            Screen::Audio => "音频路由",
            Screen::Apps => "应用音源",
            Screen::Device => "虚拟麦克风",
            Screen::Logs => "运行日志",
            Screen::Settings => "设置",
        }
    }

    fn draw_rail(&mut self, ui: &mut egui::Ui, p: Palette) {
        let rail_w = if self.rail_expanded { 200.0 } else { 88.0 };
        let (rect, _) = ui.allocate_exact_size(egui::vec2(rail_w, ui.available_height()), Sense::hover());
        ui.painter().rect_filled(rect, 0.0, p.surface_container);

        let mut child = ui.child_ui(rect, egui::Layout::top_down(egui::Align::Center), None);
        child.add_space(12.0);
        child.horizontal(|h| {
            h.add_space(12.0);
            if icon_button(h, Icon::Menu, p) {
                self.rail_expanded = !self.rail_expanded;
            }
        });
        child.add_space(14.0);

        let items = [
            (Screen::Home, Icon::Wave, "控制台"),
            (Screen::Audio, Icon::Sliders, "音频"),
            (Screen::Apps, Icon::Apps, "应用"),
            (Screen::Device, Icon::Mic, "虚拟麦"),
            (Screen::Logs, Icon::Document, "日志"),
            (Screen::Settings, Icon::Gear, "设置"),
        ];
        for (target, icon, label) in items {
            let selected = self.screen == target;
            let w = if self.rail_expanded { 176.0 } else { 72.0 };
            let (item_rect, resp) = child.allocate_exact_size(egui::vec2(w, 50.0), Sense::click());
            let fill = if selected { p.secondary_container } else { Color32::TRANSPARENT };
            widgets::paint_round_rect(child.painter(), item_rect, widgets::corner(25.0), fill, Stroke::NONE);
            let fg = if selected { p.on_secondary_container } else { p.on_surface_variant };
            if self.rail_expanded {
                draw_icon(child.painter(), egui::Rect::from_min_size(
                    egui::Pos2::new(item_rect.left() + 16.0, item_rect.center().y - 10.0),
                    egui::vec2(20.0, 20.0),
                ), icon, fg);
                child.painter().text(
                    egui::Pos2::new(item_rect.left() + 46.0, item_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    label,
                    egui::FontId::proportional(14.0),
                    if selected { p.on_secondary_container } else { p.on_surface },
                );
            } else {
                draw_icon(child.painter(), egui::Rect::from_center_size(
                    egui::Pos2::new(item_rect.center().x, item_rect.center().y - 8.0),
                    egui::vec2(20.0, 20.0),
                ), icon, fg);
                child.painter().text(
                    egui::Pos2::new(item_rect.center().x, item_rect.center().y + 12.0),
                    egui::Align2::CENTER_CENTER,
                    label,
                    egui::FontId::proportional(10.0),
                    if selected { p.on_secondary_container } else { p.on_surface },
                );
            }
            if resp.clicked() {
                self.screen = target;
            }
            child.add_space(2.0);
        }
    }

    fn draw_top_bar(&mut self, ui: &mut egui::Ui, p: Palette) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 60.0), Sense::hover());
        ui.painter().rect_filled(rect, 0.0, p.surface);
        let mut child = ui.child_ui(rect, egui::Layout::left_to_right(egui::Align::Center), None);
        child.add_space(16.0);
        if self.screen != Screen::Home {
            if icon_button(&mut child, Icon::Back, p) {
                self.screen = Screen::Home;
            }
            child.add_space(8.0);
        } else {
            let (ir, _) = child.allocate_exact_size(egui::vec2(22.0, 22.0), Sense::hover());
            draw_icon(child.painter(), ir, Icon::Wave, p.primary);
            child.add_space(12.0);
        }
        child.label(RichText::new(self.screen_title()).size(19.0).strong().color(p.on_surface));
        child.add_space(child.available_width() - 48.0);
        if icon_button(&mut child, Icon::Gear, p) {
            self.screen = Screen::Settings;
        }
        ui.add_space(6.0);
    }

    fn draw_home(&mut self, ui: &mut egui::Ui, p: Palette) {
        let cfg = self.manager.config();
        let st = self.manager.stats();
        ui.add_space(8.0);
        headline(ui, "系统声音 / 指定应用 → 虚拟麦克风", p);
        ui.add_space(10.0);
        if self.own_microphones.is_empty() {
            muted(ui, "尚未检测到自研麦克风端点：请到左侧「虚拟麦」页一键安装自研驱动（无需 VB-Cable）", p, 12.5);
            ui.add_space(8.0);
        }

        let (title, supporting, icon, fill) = match st.state {
            ForwardState::Running => (
                "转发运行中".to_string(),
                format!("音源：{}\n写入：{}", st.source_name, st.cable_name),
                Icon::Check,
                p.surface_container_highest,
            ),
            ForwardState::Stopped => (
                "转发已暂停".to_string(),
                "点击下方的总开关恢复回环转发".into(),
                Icon::Power,
                p.surface_container_low,
            ),
            ForwardState::Waiting => (
                "正在连接音频设备…".to_string(),
                "按设备名匹配回环并喂入自研麦克风".into(),
                Icon::Refresh,
                p.surface_container_low,
            ),
            ForwardState::Error => (
                "等待设备 / 自动重连中".to_string(),
                st.last_error.clone().unwrap_or_else(|| "请在「虚拟麦」页安装自研驱动".into()),
                Icon::Info,
                p.error_container,
            ),
        };
        m3_card(ui, p, fill, false, |ui| {
            ui.horizontal(|ui| {
                let (ir, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), Sense::hover());
                draw_icon(ui.painter(), ir, icon, p.primary);
                ui.vertical(|ui| {
                    body(ui, &title, p, 18.0);
                    ui.add_space(4.0);
                    muted(ui, &supporting, p, 13.0);
                });
            });
        });
        ui.add_space(12.0);

        let enabled = self.manager.is_enabled();
        if m3_switch(ui, "开始转发 / 暂停转发", enabled, p) {
            self.manager.set_enabled(!enabled);
        }
        ui.add_space(8.0);

        let mut gain = cfg.gain;
        if m3_slider(ui, &mut gain, 0.1..=3.0, p) {
            let mut next = self.manager.config();
            next.gain = gain;
            if let Err(e) = self.manager.apply_config(next) {
                self.notice = Some(format!("{e:#}"));
            }
        }
        ui.horizontal(|ui| {
            muted(ui, "转发增益", p, 13.0);
            ui.label(RichText::new(format!("{:.1}×", cfg.gain)).size(15.0).strong().color(p.primary));
            ui.add_space(ui.available_width());
            muted(ui, "0.1×  ·  3.0×", p, 12.0);
        });
        ui.add_space(10.0);

        let level = if st.state == ForwardState::Running {
            st.level.max(st.buffer_ms / 600.0).min(1.0)
        } else {
            0.0
        };
        muted(ui, "实时电平 / 缓冲水位（目标约 256 ms）", p, 12.5);
        m3_wavy_progress(ui, level, p);
        ui.add_space(12.0);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 0.0);
            if m3_button(ui, "重新连接", Some(Icon::Refresh), ButtonVariant::Tonal, p, ConnectedSide::Left, Some(160.0)) {
                self.manager.reconnect_now();
            }
            if m3_button(ui, "选应用", Some(Icon::Apps), ButtonVariant::Tonal, p, ConnectedSide::Middle, Some(160.0)) {
                self.screen = Screen::Apps;
            }
            if m3_button(ui, "查看日志", Some(Icon::Document), ButtonVariant::Outlined, p, ConnectedSide::Right, Some(160.0)) {
                self.screen = Screen::Logs;
            }
        });
        ui.add_space(14.0);

        m3_card(ui, p, p.secondary_container, false, |ui| {
            body(ui, &format!("缓冲 {:.0} ms · 欠载 {} 次 · 重连 {} 次", st.buffer_ms, st.underruns, st.reconnects), p, 15.0);
            ui.add_space(4.0);
            muted(ui, "按设备名匹配回环 · 单实例互斥 · ±1.5% 自适应重采样", p, 13.0);
        });
        if let Some(notice) = &self.notice {
            ui.add_space(8.0);
            muted(ui, notice, p, 12.5);
        }
    }

    fn draw_audio(&mut self, ui: &mut egui::Ui, p: Palette) {
        let cfg = self.manager.config();
        ui.add_space(8.0);
        headline(ui, "选择音源与虚拟麦克风", p);
        ui.add_space(10.0);
        if self.devices_updated.elapsed() > Duration::from_secs(5) {
            self.refresh_devices();
        }

        let mode_text = match cfg.source_mode {
            SourceMode::System => "系统默认输出",
            SourceMode::Process => "指定应用录音",
            SourceMode::Device => "指定播放设备",
        };
        muted(ui, "音源模式", p, 13.0);
        if let Some(chosen) = dropdown(ui, p, mode_text, &[
            "系统默认输出".to_string(),
            "指定应用录音".to_string(),
            "指定播放设备".to_string(),
        ]) {
            let mut next = self.manager.config();
            next.source_mode = match chosen.as_str() {
                "指定应用录音" => SourceMode::Process,
                "指定播放设备" => SourceMode::Device,
                _ => SourceMode::System,
            };
            if let Err(e) = self.manager.apply_config(next) {
                self.notice = Some(format!("{e:#}"));
            }
            if chosen == "指定应用录音" {
                self.refresh_processes();
                self.screen = Screen::Apps;
            }
        }
        muted(ui, "指定应用使用 Windows 进程级 WASAPI 回环，只转发该应用播放的声音", p, 12.0);
        ui.add_space(12.0);

        if cfg.source_mode == SourceMode::Process {
            let label = match (cfg.process_name.as_deref(), cfg.process_id) {
                (Some(n), Some(pid)) => format!("{n} (PID {pid})"),
                _ => "尚未选择应用，点击「选择应用」".into(),
            };
            muted(ui, "当前采集应用", p, 13.0);
            if m3_button(ui, &label, Some(Icon::Apps), ButtonVariant::Tonal, p, ConnectedSide::None, Some(420.0)) {
                self.refresh_processes();
                self.screen = Screen::Apps;
            }
            ui.add_space(12.0);
        }

        if cfg.source_mode == SourceMode::Device {
            muted(ui, "采集源（指定播放设备）", p, 13.0);
            if let Some(chosen) = dropdown(ui, p,
                if self.source_input.trim().is_empty() { "跟随系统默认输出" } else { &self.source_input },
                &self.render_devices)
            {
                self.source_input = if chosen == "跟随系统默认输出" { String::new() } else { chosen };
            }
            muted(ui, "按设备名匹配同名 WASAPI 回环，不依赖设备索引", p, 12.0);
            ui.add_space(12.0);
        }

        muted(ui, "输出目标（内置自研 Rust 驱动）", p, 13.0);
        m3_card(ui, p, p.surface_container_low, false, |ui| {
            body(ui, "SpeakerToMic 自研虚拟麦克风", p, 16.0);
            ui.add_space(4.0);
            let state_txt = if self.own_microphones.is_empty() {
                "尚未检测到驱动端点，请前往「管理虚拟麦」安装自研驱动".to_string()
            } else {
                format!("已就绪：{}", self.own_microphones.join(" / "))
            };
            muted(ui, &state_txt, p, 12.5);
        });
        muted(ui, "其他会议/直播软件在麦克风列表选择 SpeakerToMic 即可；无需第三方虚拟声卡", p, 12.0);
        ui.add_space(12.0);

        muted(ui, "静音重启阈值（秒，0 = 关闭）", p, 13.0);
        ui.add(egui::TextEdit::singleline(&mut self.silence_input)
            .desired_width(ui.available_width().min(560.0))
            .font(egui::FontId::proportional(14.0)));
        muted(ui, "超过阈值未收到采集数据时重启采集流；默认 0", p, 12.0);
        ui.add_space(10.0);

        if m3_switch(ui, "单实例保护（防止重复运行）", cfg.single_instance, p) {
            let mut next = self.manager.config();
            next.single_instance = !next.single_instance;
            let _ = self.manager.apply_config(next);
        }
        ui.add_space(12.0);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 0.0);
            if m3_button(ui, "保存并应用", Some(Icon::Check), ButtonVariant::Filled, p, ConnectedSide::Left, Some(160.0)) {
                let silence: f32 = self.silence_input.trim().parse().unwrap_or(0.0);
                let mut next = self.manager.config();
                next.source = Some(self.source_input.trim().to_string()).filter(|s| !s.is_empty());
                next.silence_restart = silence.max(0.0);
                match self.manager.apply_config(next) {
                    Ok(()) => self.notice = Some("配置已保存到 config.toml 并重建音频流".into()),
                    Err(e) => self.notice = Some(format!("保存失败：{e:#}")),
                }
            }
            if m3_button(ui, "恢复默认", Some(Icon::Refresh), ButtonVariant::Outlined, p, ConnectedSide::Middle, Some(160.0)) {
                let def = Config::default();
                self.source_input.clear();
                self.silence_input = "0".into();
                match self.manager.apply_config(def) {
                    Ok(()) => self.notice = Some("已恢复默认配置".into()),
                    Err(e) => self.notice = Some(format!("{e:#}")),
                }
            }
            if m3_button(ui, "管理虚拟麦", Some(Icon::Mic), ButtonVariant::Tonal, p, ConnectedSide::Right, Some(160.0)) {
                self.screen = Screen::Device;
            }
        });
        ui.add_space(10.0);
        if let Some(n) = &self.notice {
            muted(ui, n, p, 13.0);
        }
    }

    fn draw_apps(&mut self, ui: &mut egui::Ui, p: Palette) {
        let cfg = self.manager.config();
        ui.add_space(8.0);
        headline(ui, "仅转发指定应用的声音", p);
        ui.add_space(10.0);
        if self.processes_updated.elapsed() > Duration::from_secs(4) {
            self.refresh_processes();
        }

        let filter = self.process_filter.to_lowercase();
        let shown: Vec<ProcessInfo> = self.processes.iter()
            .filter(|pr| filter.is_empty() || pr.name.to_lowercase().contains(&filter))
            .cloned()
            .collect();
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.process_filter)
                .hint_text("搜索进程名，如 chrome.exe / msedge.exe")
                .desired_width(ui.available_width() - 130.0)
                .font(egui::FontId::proportional(14.0)));
            if m3_button(ui, "刷新", Some(Icon::Refresh), ButtonVariant::Outlined, p, ConnectedSide::None, Some(96.0)) {
                self.refresh_processes();
            }
        });
        ui.add_space(6.0);
        muted(ui, "标注「正在播放」的进程当前有活跃音频会话；点击选择即切换为进程级回环", p, 12.0);
        ui.add_space(8.0);

        let list_h = ui.available_height() - 76.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), list_h.max(180.0)), Sense::hover());
        widgets::paint_round_rect(ui.painter(), rect, widgets::corner(20.0), p.surface_container_low, Stroke::NONE);
        let mut child = ui.child_ui(rect.shrink(12.0), egui::Layout::top_down(egui::Align::LEFT), None);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut child, |ui| {
            for pr in shown {
                let selected = cfg.source_mode == SourceMode::Process && cfg.process_id == Some(pr.pid);
                let row = egui::Frame::default()
                    .fill(if selected { p.secondary_container } else { Color32::TRANSPARENT })
                    .corner_radius(12.0)
                    .inner_margin(egui::Margin::symmetric(12, 8));
                row.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&pr.name).size(14.0).strong().color(p.on_surface));
                        ui.add_space(10.0);
                        let tag = if pr.active_audio { "● 正在播放" } else { "运行中" };
                        muted(ui, &format!("PID {} · {tag}", pr.pid), p, 12.0);
                        ui.add_space(ui.available_width());
                        if ui.button(if selected { "已选中" } else { "选择" }).clicked() {
                            let mut next = self.manager.config();
                            next.source_mode = SourceMode::Process;
                            next.process_id = Some(pr.pid);
                            next.process_name = Some(pr.name.clone());
                            match self.manager.apply_config(next) {
                                Ok(()) => self.notice = Some(format!("已切换为仅采集 {} 的声音", pr.name)),
                                Err(e) => self.notice = Some(format!("{e:#}")),
                            }
                        }
                    });
                });
            }
        });
        ui.add_space(10.0);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 0.0);
            if m3_button(ui, "切回系统音源", Some(Icon::Wave), ButtonVariant::Filled, p, ConnectedSide::Left, Some(180.0)) {
                let mut next = self.manager.config();
                next.source_mode = SourceMode::System;
                next.process_id = None;
                next.process_name = None;
                match self.manager.apply_config(next) {
                    Ok(()) => self.notice = Some("已恢复跟随系统默认输出".into()),
                    Err(e) => self.notice = Some(format!("{e:#}")),
                }
            }
            if m3_button(ui, "包含子进程", Some(Icon::Check), ButtonVariant::Outlined, p, ConnectedSide::Right, Some(180.0)) {
                let mut next = self.manager.config();
                next.include_child_processes = !next.include_child_processes;
                let _ = self.manager.apply_config(next);
            }
        });
        ui.add_space(6.0);
        muted(ui, &format!("子进程回环：{}", if cfg.include_child_processes { "开启" } else { "关闭" }), p, 12.0);
        if let Some(n) = &self.notice {
            muted(ui, n, p, 12.5);
        }
    }

    fn draw_device(&mut self, ui: &mut egui::Ui, p: Palette) {
        ui.add_space(8.0);
        headline(ui, "自研 Rust 虚拟麦克风驱动", p);
        ui.add_space(10.0);
        self.refresh_devices();

        let count = self.own_microphones.len();
        let test_str = if self.testsign_on { "已开启" } else { "未开启" };
        let (title, supporting, icon, fill) = if count > 0 {
            (
                format!("自研驱动已就绪（{count} 个麦克风端点）"),
                format!("{}\n测试签名状态：{}", self.own_microphones.join(" · "), test_str),
                Icon::Check,
                p.surface_container_highest,
            )
        } else {
            (
                "自研虚拟麦克风尚未安装 / 未加载".to_string(),
                format!("点击下方按钮安装内置的 Rust 驱动包（无需联网）· 当前测试签名：{}", test_str),
                Icon::Info,
                p.surface_container_low,
            )
        };
        m3_card(ui, p, fill, false, |ui| {
            ui.horizontal(|ui| {
                let (ir, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), Sense::hover());
                draw_icon(ui.painter(), ir, icon, p.primary);
                ui.vertical(|ui| {
                    body(ui, &title, p, 17.5);
                    ui.add_space(4.0);
                    muted(ui, &supporting, p, 12.5);
                });
            });
        });
        ui.add_space(12.0);

        let busy = self.driver_busy.load(std::sync::atomic::Ordering::SeqCst);
        let label = if busy { "正在安装内置自研驱动…（请确认 UAC 弹窗）" } else { "一键安装内置自研驱动" };
        if m3_button(ui, label, Some(Icon::Mic), ButtonVariant::Filled, p, ConnectedSide::None, Some(420.0)) && !busy {
            self.driver_busy.store(true, std::sync::atomic::Ordering::SeqCst);
            let busy_flag = self.driver_busy.clone();
            let msg_slot = self.driver_msg.clone();
            std::thread::spawn(move || {
                let result = virtual_device::install_self_driver(None);
                let text = match result {
                    Ok(msg) => format!("{msg}"),
                    Err(err) => format!("安装自研驱动失败：{err:#}"),
                };
                log::log_line(&text);
                *msg_slot.lock().unwrap() = Some(text);
                busy_flag.store(false, std::sync::atomic::Ordering::SeqCst);
            });
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if m3_button(ui, "选择本地驱动包(.zip)", Some(Icon::Folder), ButtonVariant::Outlined, p, ConnectedSide::Left, Some(220.0)) && !busy {
                if let Some(path) = rfd::FileDialog::new().add_filter("驱动包", &["zip"]).pick_file() {
                    self.driver_busy.store(true, std::sync::atomic::Ordering::SeqCst);
                    let busy_flag = self.driver_busy.clone();
                    let msg_slot = self.driver_msg.clone();
                    std::thread::spawn(move || {
                        let text = match virtual_device::install_self_driver(Some(&path)) {
                            Ok(msg) => msg,
                            Err(err) => format!("安装自研驱动失败：{err:#}"),
                        };
                        log::log_line(&text);
                        *msg_slot.lock().unwrap() = Some(text);
                        busy_flag.store(false, std::sync::atomic::Ordering::SeqCst);
                    });
                }
            }
            if m3_button(ui, "刷新状态", Some(Icon::Refresh), ButtonVariant::Tonal, p, ConnectedSide::Right, Some(160.0)) {
                self.refresh_devices();
                self.manager.reconnect_now();
            }
        });
        ui.add_space(10.0);

        if !self.testsign_on {
            if m3_button(ui, "开启测试签名并重启电脑", Some(Icon::Refresh), ButtonVariant::Tonal, p, ConnectedSide::None, Some(300.0)) {
                match virtual_device::enable_testsigning_and_reboot() {
                    Ok(msg) => *self.driver_msg.lock().unwrap() = Some(msg),
                    Err(e) => *self.driver_msg.lock().unwrap() = Some(format!("{e:#}")),
                }
            }
            ui.add_space(4.0);
            muted(ui, "自签内核驱动需要：BIOS 关闭 Secure Boot + 开启测试签名后重启（45 秒倒计时，可运行 shutdown /a 取消）", p, 12.0);
            ui.add_space(8.0);
        }

        m3_card(ui, p, p.surface_container_highest, true, |ui| {
            body(ui, "纯自研说明", p, 15.5);
            ui.add_space(4.0);
            muted(ui, "本驱动（stmic_driver.sys）由仓库 driver/ 目录中的 Rust 源码在本项目 GitHub Actions 云端编译签名，不安装 VB-Cable 或任何第三方驱动。", p, 12.0);
            ui.add_space(3.0);
            muted(ui, "已签名的驱动包直接内置于本程序（约 39 KB），一键安装全程离线完成，不依赖网络下载。", p, 12.0);
            ui.add_space(3.0);
            muted(ui, "工作原理：内核驱动创建真实捕获端点（麦克风），本程序把采集到的声音通过共享环形缓冲直写进去；会议/直播/游戏选 SpeakerToMic 即可。", p, 12.0);
        });
        if let Ok(msg) = self.driver_msg.try_lock() {
            if let Some(m) = msg.as_ref() {
                ui.add_space(6.0);
                muted(ui, m, p, 12.0);
            }
        }
    }

    fn draw_logs(&mut self, ui: &mut egui::Ui, p: Palette) {
        let st = self.manager.stats();
        ui.add_space(8.0);
        headline(ui, "实时诊断", p);
        ui.add_space(10.0);

        m3_card(ui, p, p.secondary_container, false, |ui| {
            body(ui, &format!("回调 {} 次 · 平均块 {:.0} 帧 · 欠载 {} 次",
                st.callbacks, st.avg_frames, st.underruns), p, 16.0);
            ui.add_space(4.0);
            muted(ui, &format!("峰值积压 {} 帧 · 丢弃 {} 帧 · 重连 {} 次 · 运行 {} 秒",
                st.max_queue, st.dropped_frames, st.reconnects, st.uptime_secs), p, 13.0);
        });
        ui.add_space(12.0);

        let lines = log::lines();
        let available = ui.available_size();
        let (rect, _) = ui.allocate_exact_size(available, Sense::hover());
        widgets::paint_round_rect(ui.painter(), rect, widgets::corner(20.0), p.surface_container_low, Stroke::NONE);
        let mut child = ui.child_ui(rect.shrink(14.0), egui::Layout::top_down(egui::Align::LEFT), None);
        egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false])
            .show(&mut child, |ui| {
                for line in lines.iter().rev() {
                    ui.label(RichText::new(line).size(11.5).color(p.on_surface_variant));
                }
            });
        ui.add_space(10.0);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 0.0);
            if m3_button(ui, "清空日志", Some(Icon::Trash), ButtonVariant::Outlined, p, ConnectedSide::Left, Some(170.0)) {
                log::clear();
                self.notice = Some("日志已清空".into());
            }
            if m3_button(ui, "导出日志", Some(Icon::Download), ButtonVariant::Tonal, p, ConnectedSide::Right, Some(170.0)) {
                let path = app_dir().join("speaker_to_mic_export.log");
                let text = log::lines().join("\n");
                match std::fs::write(&path, text) {
                    Ok(()) => self.notice = Some(format!("已导出到 {}", path.display())),
                    Err(e) => self.notice = Some(format!("导出失败：{e}")),
                }
            }
        });
        ui.add_space(6.0);
        if let Some(n) = &self.notice {
            muted(ui, n, p, 12.5);
        }
    }

    fn draw_settings(&mut self, ui: &mut egui::Ui, p: Palette) {
        let cfg = self.manager.config();
        ui.add_space(8.0);
        headline(ui, "偏好、自启与应用内更新", p);
        ui.add_space(10.0);

        if m3_switch(ui, "深色主题", self.dark, p) {
            self.dark = !self.dark;
            let mut next = self.manager.config();
            next.dark_theme = self.dark;
            let _ = self.manager.apply_config(next);
        }
        if m3_switch(ui, "开机自启（当前用户的登录计划任务）", self.autostart, p) {
            let result = if self.autostart {
                autostart::disable()
            } else {
                autostart::enable(&std::env::current_exe().unwrap_or_default())
            };
            match result {
                Ok(()) => {
                    self.autostart = !self.autostart;
                    self.notice = Some(if self.autostart { "已创建登录自启计划任务" } else { "已删除登录自启计划任务" }.into());
                }
                Err(e) => self.notice = Some(format!("操作计划任务失败（可尝试以管理员运行）：{e}")),
            }
        }
        if m3_switch(ui, "后台常驻（启动时隐藏窗口，仅保留转发）", cfg.headless, p) {
            let mut next = self.manager.config();
            next.headless = !next.headless;
            let _ = self.manager.apply_config(next);
        }
        let mut boost = cfg.boost_timing;
        if ui.checkbox(&mut boost, "降低定时器抖动（1ms 高精度 + 高优先级线程）").changed() {
            let mut next = self.manager.config();
            next.boost_timing = boost;
            let _ = self.manager.apply_config(next);
        }
        ui.add_space(8.0);

        let info = self.update_info.lock().unwrap().clone();
        let update_desc = match &info {
            Some(rel) if rel.newer => format!("发现新版本 {}：{}\n{}", rel.tag, rel.name, rel.body.lines().next().unwrap_or("")),
            Some(rel) => format!("当前已是最新版本（{}）", rel.tag),
            None => format!("当前版本 v{} · 启动时自动检查 GitHub Releases", env!("CARGO_PKG_VERSION")),
        };
        m3_card(ui, p, p.secondary_container, false, |ui| {
            ui.horizontal(|ui| {
                let (ir, _) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), Sense::hover());
                draw_icon(ui.painter(), ir, Icon::Download, p.primary);
                ui.add_space(6.0);
                body(ui, "应用内更新", p, 16.0);
            });
            ui.add_space(4.0);
            muted(ui, &update_desc, p, 12.5);
        });
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 0.0);
            if m3_button(ui, "检查更新", Some(Icon::Refresh), ButtonVariant::Outlined, p, ConnectedSide::Left, Some(170.0)) {
                self.check_updates_now();
            }
            if m3_button(ui, "立即更新", Some(Icon::Download), ButtonVariant::Filled, p, ConnectedSide::Right, Some(170.0)) {
                match &info {
                    Some(rel) if rel.newer => {
                        if let Some(url) = &rel.asset_url {
                            match crate::updater::apply_update(url) {
                                Ok(()) => {
                                    log::log_line("已下载新版，正在自动替换并重启…");
                                    std::process::exit(0);
                                }
                                Err(e) => self.notice = Some(format!("更新失败：{e:#}")),
                            }
                        } else {
                            self.notice = Some("最新 Release 未附带 Windows exe".into());
                        }
                    }
                    Some(_) => self.notice = Some("当前已是最新版本".into()),
                    None => {
                        self.check_updates_now();
                        self.notice = Some("正在检查更新，请稍后再点「立即更新」".into());
                    }
                }
            }
        });
        ui.add_space(6.0);
        muted(ui, &self.update_status, p, 12.0);
        if let Some(n) = &self.notice {
            ui.add_space(4.0);
            muted(ui, n, p, 12.5);
        }
        ui.add_space(8.0);
        if m3_button(ui, "隐藏到后台", Some(Icon::Power), ButtonVariant::Tonal, p, ConnectedSide::None, Some(170.0)) {
            ui.ctx().send_viewport_cmd(ViewportCommand::Visible(false));
        }
        ui.add_space(4.0);
        muted(ui, "隐藏后双击程序或再次运行即可唤回窗口", p, 12.0);
    }
}

impl eframe::App for SpeakerToMicApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        palette(self.dark).surface.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.show_signal.poll() {
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        }
        if self.dark != self.manager.config().dark_theme {
            self.dark = self.manager.config().dark_theme;
        }
        if self.update_info.lock().unwrap().is_some() && self.update_status.is_empty() {
            self.update_status = "更新检查已完成".into();
        }
        install_fonts(ctx);
        apply_style(ctx, self.dark);
        let p = palette(self.dark);

        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(p.surface).inner_margin(egui::Margin::ZERO))
            .show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                self.draw_rail(ui, p);
                ui.vertical(|ui| {
                    self.draw_top_bar(ui, p);
                    let content = ui.available_size();
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(ui.cursor().min, content),
                        0.0,
                        p.surface,
                    );
                    let mut body_ui = ui.child_ui(
                        egui::Rect::from_min_size(ui.cursor().min, content),
                        egui::Layout::top_down(egui::Align::LEFT),
                        None,
                    );
                    body_ui.set_width((content.x - 32.0).max(320.0));
                    body_ui.set_clip_rect(egui::Rect::from_min_max(
                        body_ui.cursor().min,
                        egui::pos2(body_ui.cursor().min.x + content.x, body_ui.cursor().min.y + content.y),
                    ));
                    match self.screen {
                        Screen::Home => self.draw_home(&mut body_ui, p),
                        Screen::Audio => self.draw_audio(&mut body_ui, p),
                        Screen::Apps => self.draw_apps(&mut body_ui, p),
                        Screen::Device => self.draw_device(&mut body_ui, p),
                        Screen::Logs => self.draw_logs(&mut body_ui, p),
                        Screen::Settings => self.draw_settings(&mut body_ui, p),
                    }
                });
            });
        });
        ctx.request_repaint_after(Duration::from_millis(120));
    }
}

/// Exposed dropdown menu styled like an M3 outlined text field.
fn dropdown(ui: &mut egui::Ui, p: Palette, current: &str, options: &[String]) -> Option<String> {
    let mut chosen = None;
    let width = ui.available_width().min(560.0);
    let resp = ui.add_sized(
        [width, 44.0],
        egui::Button::new(RichText::new(current).size(14.0).color(p.on_surface))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::new(1.0_f32, p.outline))
            .corner_radius(16.0),
    );
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(width);
        for opt in options {
            if ui.selectable_label(false, opt.as_str()).clicked() {
                chosen = Some(opt.clone());
            }
        }
    });
    chosen
}
