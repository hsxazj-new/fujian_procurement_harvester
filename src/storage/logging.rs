//! 日志：文件按天 + 单文件 10MB 轮转 + 保留 7 天。

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Local, NaiveDate};
use log::{Level, LevelFilter, Log, Metadata, Record};

use crate::error::AppError;
use crate::storage::paths::AppPaths;

const DEFAULT_MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;
const RETENTION: Duration = Duration::from_secs(7 * 24 * 60 * 60);

static GLOBAL_LOGGER: OnceLock<&'static Logger> = OnceLock::new();

struct FileState {
    date: NaiveDate,
    index: u32,
    size: u64,
    file: File,
}

pub struct Logger {
    log_dir: PathBuf,
    file: Mutex<Option<FileState>>,
    console: bool,
    max_file_bytes: u64,
}

fn level_padded(level: Level) -> String {
    format!("{:<8}", level.as_str())
}

fn module_name(file: Option<&str>) -> &str {
    file.and_then(|f| f.rsplit(['\\', '/']).next())
        .filter(|s| !s.is_empty())
        .unwrap_or("unknown")
}

fn log_file_name(date: NaiveDate, index: u32) -> String {
    let date = date.format("%Y-%m-%d");
    if index == 0 {
        format!("app_{date}.log")
    } else {
        format!("app_{date}.{index}.log")
    }
}

fn open_file(
    log_dir: &Path,
    date: NaiveDate,
    start_index: u32,
    min_bytes: u64,
    max_file_bytes: u64,
) -> io::Result<FileState> {
    for index in start_index..=start_index.saturating_add(10_000) {
        let path = log_dir.join(log_file_name(date, index));
        let existing = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if existing > 0 && existing.saturating_add(min_bytes) > max_file_bytes {
            continue;
        }
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let size = file.metadata().map(|m| m.len()).unwrap_or(existing);
        return Ok(FileState {
            date,
            index,
            size,
            file,
        });
    }
    Err(io::Error::new(
        io::ErrorKind::Other,
        "无法找到可写入的日志文件",
    ))
}

impl Logger {
    fn new(log_dir: PathBuf, console: bool, max_file_bytes: u64) -> io::Result<Self> {
        fs::create_dir_all(&log_dir)?;
        let today = Local::now().date_naive();
        let state = open_file(&log_dir, today, 0, 0, max_file_bytes)?;
        Ok(Self {
            log_dir,
            file: Mutex::new(Some(state)),
            console,
            max_file_bytes,
        })
    }

    fn format_file_line(
        now: DateTime<Local>,
        level: Level,
        file: Option<&str>,
        line: Option<u32>,
        message: &str,
    ) -> String {
        format!(
            "{} | {} | {}:{} - {}",
            now.format("%Y-%m-%d %H:%M:%S%.3f"),
            level_padded(level),
            module_name(file),
            line.unwrap_or(0),
            message
        )
    }

    fn write_entry(
        &self,
        now: DateTime<Local>,
        level: Level,
        file: Option<&str>,
        line: Option<u32>,
        message: &str,
    ) {
        let file_line = format!(
            "{}\n",
            Self::format_file_line(now, level, file, line, message)
        );
        {
            let mut guard = self.file.lock().unwrap_or_else(|p| p.into_inner());
            let date = now.date_naive();
            let need_rotate = match guard.as_ref() {
                None => true,
                Some(state) => {
                    state.date != date
                        || state.size.saturating_add(file_line.len() as u64) > self.max_file_bytes
                }
            };
            if need_rotate {
                let start_index = match guard.as_ref() {
                    Some(state) if state.date == date => state.index.saturating_add(1),
                    _ => 0,
                };
                match open_file(
                    &self.log_dir,
                    date,
                    start_index,
                    file_line.len() as u64,
                    self.max_file_bytes,
                ) {
                    Ok(state) => *guard = Some(state),
                    Err(e) => {
                        eprintln!("无法轮转日志文件：{e}");
                        return;
                    }
                }
            }
            if let Some(state) = guard.as_mut() {
                if state.file.write_all(file_line.as_bytes()).is_ok() {
                    state.size = state.size.saturating_add(file_line.len() as u64);
                }
            }
        }

        if self.console && level <= Level::Info {
            eprintln!(
                "{} | {} | {}",
                now.format("%H:%M:%S"),
                level_padded(level),
                message
            );
        }
    }
}

impl Log for Logger {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let is_app_target = record.target().starts_with("fujian_zfcg");
        // 第三方库（GPUI / ONNX Runtime 等）只记录 INFO 及以上，避免调试日志淹没应用日志。
        if record.level() >= Level::Debug && !is_app_target {
            return;
        }
        let message = format!("{}", record.args());
        self.write_entry(
            Local::now(),
            record.level(),
            record.file(),
            record.line(),
            &message,
        );
    }

    fn flush(&self) {
        if let Some(state) = self.file.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
            let _ = state.file.flush();
        }
    }
}

/// 初始化全局日志：写文件 + 可选控制台。多次调用时保持已有 logger。
pub fn init_logging(paths: &AppPaths, console: bool) -> Result<(), AppError> {
    if GLOBAL_LOGGER.get().is_some() {
        return Ok(());
    }
    let log_dir = paths.log_dir();
    fs::create_dir_all(&log_dir).map_err(|e| AppError::io(&log_dir, e))?;
    cleanup_old_logs(&log_dir);
    let logger: &'static Logger = Box::leak(Box::new(
        Logger::new(log_dir, console, DEFAULT_MAX_FILE_BYTES)
            .map_err(|e| AppError::Startup(format!("初始化日志失败：{e}")))?,
    ));
    if GLOBAL_LOGGER.set(logger).is_ok() {
        if log::set_logger(logger).is_err() {
            // 已有其它 logger（例如测试框架）时仍保留文件 logger 的引用，但不覆盖。
        }
        log::set_max_level(LevelFilter::Debug);
    }
    Ok(())
}

fn cleanup_old_logs(log_dir: &Path) {
    let Ok(entries) = fs::read_dir(log_dir) else {
        return;
    };
    let cutoff = SystemTime::now()
        .checked_sub(RETENTION)
        .unwrap_or(SystemTime::UNIX_EPOCH);
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !(name.starts_with("app_") && name.ends_with(".log")) {
            continue;
        }
        if let Ok(metadata) = entry.metadata() {
            if metadata.is_file() {
                if let Ok(modified) = metadata.modified() {
                    if modified < cutoff {
                        let _ = fs::remove_file(entry.path());
                    }
                }
            }
        }
    }
}
