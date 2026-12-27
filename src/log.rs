use chrono::Local;
use std::sync::{Mutex, OnceLock};

const MAX_MEMORY_LINES: usize = 600;

struct Logger {
    file: Option<std::fs::File>,
    lines: Vec<String>,
}

static LOGGER: OnceLock<Mutex<Logger>> = OnceLock::new();

fn logger() -> &'static Mutex<Logger> {
    LOGGER.get_or_init(|| Mutex::new(Logger { file: None, lines: Vec::new() }))
}

/// Open the log file next to the executable; all subsequent `log_line` calls write there
/// and keep a rolling window in memory for the UI log screen.
pub fn init(path: &std::path::Path) {
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .ok();
    if let Ok(mut guard) = logger().lock() {
        guard.file = file;
    }
}

pub fn log_line(msg: impl AsRef<str>) {
    let line = format!("[{}] {}", Local::now().format("%Y-%m-%d %H:%M:%S"), msg.as_ref());
    if let Ok(mut guard) = logger().lock() {
        use std::io::Write;
        if let Some(f) = guard.file.as_mut() {
            let _ = writeln!(f, "{line}");
            let _ = f.flush();
        }
        guard.lines.push(line.clone());
        if guard.lines.len() > MAX_MEMORY_LINES {
            let drain = guard.lines.len() - MAX_MEMORY_LINES;
            guard.lines.drain(..drain);
        }
    }
    println!("{line}");
}

pub fn lines() -> Vec<String> {
    logger()
        .lock()
        .map(|g| g.lines.clone())
        .unwrap_or_default()
}

pub fn clear() {
    if let Ok(mut guard) = logger().lock() {
        guard.lines.clear();
        if let Some(f) = guard.file.as_mut() {
            let _ = f.set_len(0);
            let _ = std::io::Write::flush(f);
        }
    }
}
