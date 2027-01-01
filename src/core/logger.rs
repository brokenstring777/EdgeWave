use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// 单个日志文件大小上限（1 MiB），超出时滚动归档为 `edgewave.log.1`。
pub const MAX_LOG_FILE_BYTES: u64 = 1024 * 1024;

static LOG_STATE: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
static DIAG_ENV_ENABLED: AtomicBool = AtomicBool::new(false);
static DIAG_CONFIG_ENABLED: AtomicBool = AtomicBool::new(false);

pub fn default_log_path() -> PathBuf {
    crate::core::paths::log_path()
}

pub fn parse_diagnostic_env(val: Option<&str>) -> bool {
    val.is_some_and(|raw| {
        matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

pub fn set_diagnostic_enabled(enabled: bool) {
    DIAG_CONFIG_ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn is_diagnostic_enabled() -> bool {
    DIAG_ENV_ENABLED.load(Ordering::Relaxed) || DIAG_CONFIG_ENABLED.load(Ordering::Relaxed)
}

pub fn redact_path(raw: &str) -> String {
    redact_path_with(raw, is_diagnostic_enabled())
}

pub fn redact_path_with(raw: &str, diagnostic: bool) -> String {
    if diagnostic {
        return raw.to_string();
    }
    let trimmed = raw.trim().trim_matches('"').trim();
    if trimmed.is_empty() {
        return "<空路径>".to_string();
    }
    if trimmed.to_ascii_lowercase().starts_with("shell:appsfolder\\") {
        return "<UWP应用>".to_string();
    }
    if trimmed.len() == 2 && trimmed.as_bytes()[1] == b':' {
        return "[已脱敏]".to_string();
    }
    if trimmed.len() > 2
        && trimmed.as_bytes()[0].is_ascii_alphabetic()
        && trimmed.as_bytes()[1] == b':'
        && !trimmed.contains('\\')
        && !trimmed.contains('/')
    {
        return "[已脱敏]".to_string();
    }
    if !trimmed.contains('\\') && !trimmed.contains('/') {
        return trimmed.to_string();
    }
    let segs: Vec<&str> = trimmed
        .split(['\\', '/'])
        .filter(|seg| !seg.is_empty())
        .collect();
    if segs.len() == 3
        && segs[0].len() == 2
        && segs[0].as_bytes()[1] == b':'
        && segs[1].eq_ignore_ascii_case("users")
    {
        return "[已脱敏]".to_string();
    }
    let leaf = segs.last().copied().unwrap_or("");
    if leaf.is_empty() || (leaf.len() == 2 && leaf.as_bytes()[1] == b':') {
        "[已脱敏]".to_string()
    } else {
        format!("[已脱敏] {leaf}")
    }
}

pub fn rotated_log_path(path: &Path) -> PathBuf {
    let mut name: OsString = path
        .file_name()
        .map(OsString::from)
        .unwrap_or_else(|| OsString::from("edgewave.log"));
    name.push(".1");
    path.with_file_name(name)
}

pub fn rotate_if_needed(path: &Path, incoming_len: u64, max_bytes: u64) -> std::io::Result<bool> {
    let cur_len = match fs::metadata(path) {
        Ok(meta) => meta.len(),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(err),
    };
    if cur_len == 0 || cur_len.saturating_add(incoming_len) <= max_bytes {
        return Ok(false);
    }
    let rotated = rotated_log_path(path);
    if rotated.exists() {
        let _ = fs::remove_file(&rotated);
    }
    fs::rename(path, &rotated)?;
    Ok(true)
}

pub fn init() {
    let env_diag = parse_diagnostic_env(std::env::var("EDGEWAVE_DIAGNOSTIC").ok().as_deref());
    DIAG_ENV_ENABLED.store(env_diag, Ordering::Relaxed);

    let path = default_log_path();
    let prepared = path
        .parent()
        .map(fs::create_dir_all)
        .transpose()
        .ok()
        .flatten()
        .map(|_| path);

    if let Some(ref p) = prepared {
        let _ = rotate_if_needed(p, 0, MAX_LOG_FILE_BYTES);
    }

    let cell = LOG_STATE.get_or_init(|| Mutex::new(prepared.clone()));
    if let Ok(mut guard) = cell.lock() {
        if guard.is_none() {
            *guard = prepared;
        }
    }
}

pub fn info(msg: &str) {
    write_line("INFO", msg);
}

#[allow(dead_code)]
pub fn warn(msg: &str) {
    write_line("WARN", msg);
}

pub fn error(msg: &str) {
    write_line("ERROR", msg);
}

/// 诊断级日志：仅在诊断开关（`diagnostic_logging` 配置或 `EDGEWAVE_DIAGNOSTIC=1`）打开时落盘。
/// 默认关闭，避免高频路径（如动态壁纸实时折射取色）刷屏与触发 1 MiB 日志轮转。
pub fn diagnostic(msg: &str) {
    if !is_diagnostic_enabled() {
        return;
    }
    write_line("DIAG", msg);
}

fn format_record(level: &str, msg: &str, epoch_secs: u64, epoch_millis: u32) -> String {
    format!("[{epoch_secs}.{epoch_millis:03}] [{level}] {msg}\n")
}

fn write_line(level: &str, msg: &str) {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let line = format_record(level, msg, now.as_secs(), now.subsec_millis());

    let Some(cell) = LOG_STATE.get() else {
        return;
    };
    let Ok(guard) = cell.lock() else {
        return;
    };
    let Some(path) = guard.as_ref() else {
        return;
    };

    let _ = rotate_if_needed(path, line.len() as u64, MAX_LOG_FILE_BYTES);
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(line.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDirGuard(PathBuf);

    impl TempDirGuard {
        fn new(tag: &str) -> Self {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let dir = std::env::temp_dir().join(format!(
                "edgewave_log_test_{tag}_{}_{stamp}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).expect("创建临时日志测试目录失败");
            Self(dir)
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn formats_log_line_cleanly() {
        let line = format_record("INFO", "EdgeWave 启动", 1_700_000_000, 42);
        assert_eq!(line, "[1700000000.042] [INFO] EdgeWave 启动\n");
    }

    #[test]
    fn default_log_path_ends_with_expected_segments() {
        let path = default_log_path();
        assert!(path.ends_with(PathBuf::from("EdgeWave").join("logs").join("edgewave.log")));
    }

    #[test]
    fn parse_diagnostic_env_accepts_truthy_values_only() {
        assert!(!parse_diagnostic_env(None));
        assert!(!parse_diagnostic_env(Some("")));
        assert!(!parse_diagnostic_env(Some("0")));
        assert!(!parse_diagnostic_env(Some("false")));
        assert!(parse_diagnostic_env(Some("1")));
        assert!(parse_diagnostic_env(Some(" TRUE ")));
        assert!(parse_diagnostic_env(Some("yes")));
    }

    #[test]
    fn redact_path_hides_personal_dirs_by_default() {
        assert_eq!(
            redact_path_with(r"C:\Users\Alice\Desktop\微信.lnk", false),
            "[已脱敏] 微信.lnk"
        );
        assert_eq!(
            redact_path_with(r#""C:\Users\Alice\edgewave.exe""#, false),
            "[已脱敏] edgewave.exe"
        );
        assert_eq!(
            redact_path_with("C:/Users/Alice/Pictures/bg.jpg", false),
            "[已脱敏] bg.jpg"
        );
        assert_eq!(
            redact_path_with(r"shell:AppsFolder\Microsoft.WindowsCalculator!App", false),
            "<UWP应用>"
        );
        assert_eq!(redact_path_with(r"C:\", false), "[已脱敏]");
        assert_eq!(redact_path_with("   ", false), "<空路径>");
        assert_eq!(redact_path_with("SystemUsesLightTheme+DWM", false), "SystemUsesLightTheme+DWM");
        assert_eq!(
            redact_path_with(r"C:\Users\Alice\Desktop\微信.lnk", true),
            r"C:\Users\Alice\Desktop\微信.lnk"
        );
    }

    #[test]
    fn redact_path_hides_user_root_and_drive_relative_secret() {
        assert_eq!(redact_path_with(r"C:\Users\Alice", false), "[已脱敏]");
        assert_eq!(redact_path_with("C:/Users/Bob/", false), "[已脱敏]");
        assert_eq!(redact_path_with("C:secret.txt", false), "[已脱敏]");
        assert_eq!(
            redact_path_with(r"C:\Users\Alice\Desktop\微信.lnk", false),
            "[已脱敏] 微信.lnk"
        );
    }

    #[test]
    fn rotate_if_needed_rolls_over_and_keeps_single_backup() {
        let dir = TempDirGuard::new("rotate");
        let log_path = dir.0.join("edgewave.log");
        let bak_path = rotated_log_path(&log_path);
        assert_eq!(bak_path, dir.0.join("edgewave.log.1"));

        fs::write(&log_path, vec![b'a'; 64]).unwrap();
        assert!(!rotate_if_needed(&log_path, 16, 128).unwrap());
        assert!(!bak_path.exists());

        assert!(rotate_if_needed(&log_path, 80, 128).unwrap());
        assert!(!log_path.exists());
        assert_eq!(fs::read(&bak_path).unwrap().len(), 64);

        fs::write(&log_path, vec![b'b'; 100]).unwrap();
        assert!(rotate_if_needed(&log_path, 40, 128).unwrap());
        assert_eq!(fs::read(&bak_path).unwrap(), vec![b'b'; 100]);
    }
}
