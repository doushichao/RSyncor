use chrono::Local;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};

const MAX_LOG_BYTES: u64 = 10 * 1024 * 1024;
const RETENTION_DAYS: u64 = 7;

#[derive(Default)]
struct LogState {
    date: String,
    file: Option<File>,
    bytes: u64,
    limit_warned: bool,
}

static LOGGER: OnceLock<Mutex<LogState>> = OnceLock::new();

pub fn log_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("RSYNCOR_LOG_DIR")
        && !dir.trim().is_empty()
    {
        return PathBuf::from(dir.trim());
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    #[cfg(target_os = "macos")]
    {
        PathBuf::from(home).join("Library/Logs/RSyncor")
    }
    #[cfg(not(target_os = "macos"))]
    {
        if let Ok(state) = std::env::var("XDG_STATE_HOME")
            && !state.trim().is_empty()
        {
            PathBuf::from(state.trim()).join("rsyncor").join("logs")
        } else {
            PathBuf::from(home).join(".local/state/rsyncor/logs")
        }
    }
}

/// Open the log directory in the platform file manager.
pub fn open_log_dir() -> std::io::Result<()> {
    let dir = log_dir();
    let _ = fs::create_dir_all(&dir);
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&dir)
            .spawn()
            .map(|_| ())
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&dir)
            .spawn()
            .map(|_| ())
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "opening the log folder is not supported on this platform",
        ))
    }
}

pub fn init() {
    let dir = log_dir();
    if let Err(err) = fs::create_dir_all(&dir) {
        eprintln!(
            "RSyncor: failed to create log directory {}: {}",
            dir.display(),
            err
        );
        return;
    }
    cleanup_old_logs(&dir);
    let state = LOGGER.get_or_init(|| Mutex::new(LogState::default()));
    if let Ok(mut state) = state.lock() {
        let today = Local::now().format("%Y-%m-%d").to_string();
        state.open(&today);
    }
}

pub fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        error(&format!("panic: {}", info));
        default_hook(info);
    }));
}

pub fn info(message: &str) {
    write_log("INFO", message);
}

pub fn warn(message: &str) {
    write_log("WARN", message);
}

pub fn error(message: &str) {
    write_log("ERROR", message);
}

pub fn command(message: &str) {
    write_log("CMD", message);
}

fn write_log(level: &str, message: &str) {
    let now = Local::now();
    let date = now.format("%Y-%m-%d").to_string();
    let stamp = now.format("%Y-%m-%d %H:%M:%S%.3f").to_string();

    let state = LOGGER.get_or_init(|| Mutex::new(LogState::default()));
    let Ok(mut state) = state.lock() else { return };
    if state.date != date || state.file.is_none() {
        state.open(&date);
    }
    if state.bytes >= MAX_LOG_BYTES {
        if !state.limit_warned {
            state.limit_warned = true;
            let line = format_log_lines(
                "WARN",
                &stamp,
                &format!(
                    "Log size limit reached ({} bytes); no further logs will be written today",
                    MAX_LOG_BYTES
                ),
            );
            if let Some(file) = state.file.as_mut() {
                let _ = file.write_all(line.as_bytes());
                let _ = file.flush();
                state.bytes += line.len() as u64;
            }
        }
        return;
    }

    let out = format_log_lines(level, &stamp, message);
    if let Some(file) = state.file.as_mut()
        && file.write_all(out.as_bytes()).is_ok()
    {
        let _ = file.flush();
        state.bytes += out.len() as u64;
    }
}

fn format_log_lines(level: &str, stamp: &str, message: &str) -> String {
    let cleaned = message.replace('\r', "");
    let mut out = String::new();
    if cleaned.is_empty() {
        out.push_str(&format!("{} [{:<5}] \n", stamp, level));
    } else {
        for line in cleaned.lines() {
            out.push_str(&format!("{} [{:<5}] {}\n", stamp, level, line));
        }
    }
    out
}

impl LogState {
    fn open(&mut self, date: &str) {
        self.date = date.to_string();
        self.bytes = 0;
        self.limit_warned = false;
        self.file = None;
        match open_log_file(&log_dir(), date) {
            Ok(file) => {
                self.bytes = file.metadata().map(|meta| meta.len()).unwrap_or(0);
                self.file = Some(file);
            }
            Err(_) => {
                self.bytes = 0;
            }
        }
    }
}

fn open_log_file(dir: &Path, date: &str) -> std::io::Result<File> {
    fs::create_dir_all(dir)?;
    let path = dir.join(format!("rsyncor-{}.log", date));

    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&path)?;
        // .mode() only applies when creating a new file; tighten existing files too.
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
        Ok(file)
    }
    #[cfg(not(unix))]
    {
        OpenOptions::new().create(true).append(true).open(&path)
    }
}

fn cleanup_old_logs(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let Ok(age) = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH) else {
        return;
    };
    let cutoff = SystemTime::UNIX_EPOCH
        + Duration::from_secs(age.as_secs().saturating_sub(RETENTION_DAYS * 24 * 60 * 60));
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("rsyncor-") || !name.ends_with(".log") {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let Ok(modified) = meta.modified() else {
            continue;
        };
        if modified < cutoff {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_multiline_messages_and_strips_carriage_returns() {
        let out = format_log_lines("INFO", "2026-12-18 10:00:00.000", "line1\r\nline2\n");
        assert_eq!(
            out,
            "2026-12-18 10:00:00.000 [INFO ] line1\n2026-12-18 10:00:00.000 [INFO ] line2\n"
        );
        assert_eq!(format_log_lines("ERROR", "t", ""), "t [ERROR] \n");
    }

    #[cfg(unix)]
    #[test]
    fn open_log_file_tightens_existing_file_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("rsyncor-log-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("rsyncor-2026-12-18.log");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, "").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();

        let _file = open_log_file(&dir, "2026-12-18").unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        let _ = fs::remove_dir_all(&dir);
    }
}
