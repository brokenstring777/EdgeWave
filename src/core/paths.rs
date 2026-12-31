//! 持久化路径单一真源与绿色便携模式判定（纯逻辑，零 `unsafe` / 零 `windows::`）。

use std::path::{Path, PathBuf};

/// 绿色便携模式标记文件名（与可执行文件同目录且为普通文件时生效）。
pub const PORTABLE_FLAG_FILE: &str = "portable.flag";
/// 绿色便携模式统一数据子目录名（位于可执行文件同级目录下）。
pub const PORTABLE_DATA_DIR: &str = "data";

/// EdgeWave 全部 5 项持久化路径集合与当前运行模式标记。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub portable: bool,
    pub config_file: PathBuf,
    pub backups_dir: PathBuf,
    pub icon_cache_dir: PathBuf,
    pub log_file: PathBuf,
    pub recent_launches_file: PathBuf,
    /// 更新检查时间戳（仅十进制 Unix 秒，绝不写入 `config.toml`）。
    pub update_state_file: PathBuf,
}

impl AppPaths {
    /// 返回配置数据目录（便携模式返回 `exe_dir/data`，标准模式返回 `%APPDATA%\EdgeWave`）。
    pub fn data_dir(&self) -> PathBuf {
        self.config_file
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.config_file.clone())
    }

    /// 返回日志目录（便携模式返回 `exe_dir/data/logs`，标准模式返回 `%LOCALAPPDATA%\EdgeWave\logs`）。
    pub fn logs_dir(&self) -> PathBuf {
        self.log_file
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.log_file.clone())
    }
}

/// 纯逻辑路径解析入口：便于离线单元测试覆盖便携模式与标准回退规则。
pub fn resolve_app_paths(
    exe_dir: Option<&Path>,
    appdata: Option<&Path>,
    local_appdata: Option<&Path>,
    temp_dir: &Path,
) -> AppPaths {
    if let Some(dir) = exe_dir.filter(|d| d.join(PORTABLE_FLAG_FILE).is_file()) {
        let root = dir.join(PORTABLE_DATA_DIR);
        return AppPaths {
            portable: true,
            config_file: root.join("config.toml"),
            backups_dir: root.join("backups"),
            icon_cache_dir: root.join("icon-cache"),
            log_file: root.join("logs").join("edgewave.log"),
            recent_launches_file: root.join("recent_launches.toml"),
            update_state_file: root.join("update_state.txt"),
        };
    }

    let roaming = appdata.unwrap_or(temp_dir).join("EdgeWave");
    let local = local_appdata.unwrap_or(temp_dir).join("EdgeWave");
    AppPaths {
        portable: false,
        config_file: roaming.join("config.toml"),
        backups_dir: roaming.join("backups"),
        icon_cache_dir: local.join("icon-cache"),
        log_file: local.join("logs").join("edgewave.log"),
        recent_launches_file: local.join("recent_launches.toml"),
        update_state_file: local.join("update_state.txt"),
    }
}

/// 基于当前可执行文件目录与环境变量即时解析路径（不做全局缓存，避免干扰测试隔离）。
pub fn resolve_runtime_paths() -> AppPaths {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let appdata = std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let local_appdata = std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let temp_dir = std::env::temp_dir();
    resolve_app_paths(
        exe_dir.as_deref(),
        appdata.as_deref(),
        local_appdata.as_deref(),
        &temp_dir,
    )
}

pub fn is_portable_mode() -> bool {
    resolve_runtime_paths().portable
}

pub fn config_path() -> PathBuf {
    resolve_runtime_paths().config_file
}

pub fn data_dir() -> PathBuf {
    resolve_runtime_paths().data_dir()
}

pub fn backups_dir() -> PathBuf {
    resolve_runtime_paths().backups_dir
}

pub fn icon_cache_dir() -> PathBuf {
    resolve_runtime_paths().icon_cache_dir
}

pub fn log_path() -> PathBuf {
    resolve_runtime_paths().log_file
}

pub fn logs_dir() -> PathBuf {
    resolve_runtime_paths().logs_dir()
}

pub fn recent_launches_path() -> PathBuf {
    resolve_runtime_paths().recent_launches_file
}

/// 更新检查时间戳状态文件路径（标准模式 `%LOCALAPPDATA%\EdgeWave\update_state.txt`，
/// 便携模式 `exe_dir/data/update_state.txt`）。
pub fn update_state_path() -> PathBuf {
    resolve_runtime_paths().update_state_file
}

/// 为 Windows Terminal (`wt.exe`) 安全构造 `-d "<dir>"` 参数串：
/// - 去除首尾空白并拒绝空串与任何控制字符（含 `\r` / `\n` / `\0`）；
/// - 遵循 Windows `CommandLineToArgvW` 规则翻倍内嵌双引号前及尾部的连续反斜杠，防引号转义截断或参数注入。
pub fn format_wt_dir_args(dir: &str) -> Option<String> {
    let trimmed = dir.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return None;
    }
    let mut out = String::with_capacity(trimmed.len() + 8);
    out.push_str("-d \"");
    let mut backslashes = 0usize;
    for ch in trimmed.chars() {
        if ch == '\\' {
            backslashes += 1;
        } else if ch == '"' {
            for _ in 0..(backslashes * 2 + 1) {
                out.push('\\');
            }
            out.push('"');
            backslashes = 0;
        } else {
            for _ in 0..backslashes {
                out.push('\\');
            }
            out.push(ch);
            backslashes = 0;
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
    Some(out)
}

/// 规范化交给 Windows Shell 打开的目录路径：
/// - 去除首尾空白并拒绝空串或内嵌 `\0`；
/// - 正斜杠统一为反斜杠，缺少尾反斜杠时追加 1 个（已带尾 `\` 的盘符根、UNC 共享根不重复追加）。
///
/// 尾随反斜杠可让 Shell 明确将其识别为目录，避免同级同名 `.lnk` / `.exe` 抢先匹配。
pub fn format_dir_path_for_shell_open(dir: &str) -> Option<String> {
    let trimmed = dir.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return None;
    }
    let mut out = trimmed.replace('/', "\\");
    if !out.ends_with('\\') {
        out.push('\\');
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempDirGuard(PathBuf);

    impl TempDirGuard {
        fn new(tag: &str) -> Self {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let dir = std::env::temp_dir().join(format!(
                "edgewave_paths_test_{tag}_{}_{stamp}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).expect("创建临时路径测试目录失败");
            Self(dir)
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn portable_flag_file_routes_all_five_paths_under_exe_data_dir() {
        let dir = TempDirGuard::new("portable_file");
        fs::write(dir.0.join(PORTABLE_FLAG_FILE), "").expect("写入 portable.flag 失败");

        let roaming = Path::new(r"C:\Users\Alice\AppData\Roaming");
        let local = Path::new(r"C:\Users\Alice\AppData\Local");
        let temp = Path::new(r"C:\Temp");
        let paths = resolve_app_paths(Some(&dir.0), Some(roaming), Some(local), temp);

        let data_root = dir.0.join(PORTABLE_DATA_DIR);
        assert!(paths.portable);
        assert_eq!(paths.data_dir(), data_root);
        assert_eq!(paths.logs_dir(), data_root.join("logs"));
        assert_eq!(paths.config_file, data_root.join("config.toml"));
        assert_eq!(paths.backups_dir, data_root.join("backups"));
        assert_eq!(paths.icon_cache_dir, data_root.join("icon-cache"));
        assert_eq!(paths.log_file, data_root.join("logs").join("edgewave.log"));
        assert_eq!(
            paths.recent_launches_file,
            data_root.join("recent_launches.toml")
        );
    }

    #[test]
    fn portable_flag_directory_is_not_mistaken_for_portable_mode() {
        let dir = TempDirGuard::new("portable_dir");
        fs::create_dir_all(dir.0.join(PORTABLE_FLAG_FILE)).expect("创建同名目录失败");

        let roaming = Path::new(r"C:\Users\Alice\AppData\Roaming");
        let local = Path::new(r"C:\Users\Alice\AppData\Local");
        let temp = Path::new(r"C:\Temp");
        let paths = resolve_app_paths(Some(&dir.0), Some(roaming), Some(local), temp);

        assert!(!paths.portable);
        assert_eq!(paths.config_file, roaming.join("EdgeWave").join("config.toml"));
        assert_eq!(paths.backups_dir, roaming.join("EdgeWave").join("backups"));
        assert_eq!(paths.icon_cache_dir, local.join("EdgeWave").join("icon-cache"));
        assert_eq!(
            paths.log_file,
            local.join("EdgeWave").join("logs").join("edgewave.log")
        );
        assert_eq!(
            paths.recent_launches_file,
            local.join("EdgeWave").join("recent_launches.toml")
        );
    }

    #[test]
    fn standard_mode_uses_appdata_and_local_appdata_when_flag_absent() {
        let dir = TempDirGuard::new("standard");
        let roaming = Path::new(r"D:\Roaming");
        let local = Path::new(r"D:\Local");
        let temp = Path::new(r"D:\Temp");

        let paths = resolve_app_paths(Some(&dir.0), Some(roaming), Some(local), temp);
        assert!(!paths.portable);
        assert_eq!(paths.data_dir(), roaming.join("EdgeWave"));
        assert_eq!(paths.logs_dir(), local.join("EdgeWave").join("logs"));
        assert_eq!(paths.config_file, roaming.join("EdgeWave").join("config.toml"));
        assert_eq!(paths.backups_dir, roaming.join("EdgeWave").join("backups"));
        assert_eq!(paths.icon_cache_dir, local.join("EdgeWave").join("icon-cache"));
        assert_eq!(
            paths.log_file,
            local.join("EdgeWave").join("logs").join("edgewave.log")
        );
        assert_eq!(
            paths.recent_launches_file,
            local.join("EdgeWave").join("recent_launches.toml")
        );
    }

    #[test]
    fn missing_env_vars_and_exe_dir_fall_back_safely_to_temp_dir() {
        let temp = Path::new(r"E:\FallbackTemp");
        let paths = resolve_app_paths(None, None, None, temp);

        let expected = temp.join("EdgeWave");
        assert!(!paths.portable);
        assert_eq!(paths.config_file, expected.join("config.toml"));
        assert_eq!(paths.backups_dir, expected.join("backups"));
        assert_eq!(paths.icon_cache_dir, expected.join("icon-cache"));
        assert_eq!(paths.log_file, expected.join("logs").join("edgewave.log"));
        assert_eq!(
            paths.recent_launches_file,
            expected.join("recent_launches.toml")
        );
        assert_eq!(paths.data_dir(), expected);
        assert_eq!(paths.logs_dir(), expected.join("logs"));
    }

    #[test]
    fn format_wt_dir_args_escapes_trailing_backslashes_and_rejects_control_chars() {
        assert_eq!(
            format_wt_dir_args(r"D:\Projects\EdgeWave").as_deref(),
            Some(r#"-d "D:\Projects\EdgeWave""#)
        );
        assert_eq!(
            format_wt_dir_args(r"  C:\Users\My User\My Docs  ").as_deref(),
            Some(r#"-d "C:\Users\My User\My Docs""#)
        );
        assert_eq!(
            format_wt_dir_args(r"C:\").as_deref(),
            Some(r#"-d "C:\\""#)
        );
        assert_eq!(
            format_wt_dir_args(r"D:\Work\Sub\").as_deref(),
            Some(r#"-d "D:\Work\Sub\\""#)
        );
        assert_eq!(
            format_wt_dir_args(r"D:\Work\\").as_deref(),
            Some(r#"-d "D:\Work\\\\""#)
        );
        assert_eq!(
            format_wt_dir_args("C:\\a\"b\\").as_deref(),
            Some("-d \"C:\\a\\\"b\\\\\"")
        );
        assert_eq!(
            format_wt_dir_args("C:\\a\\\"b").as_deref(),
            Some("-d \"C:\\a\\\\\\\"b\"")
        );
        for bad in ["", "   ", "C:\\foo\nbar", "C:\\foo\rbar", "C:\\foo\0bar"] {
            assert_eq!(format_wt_dir_args(bad), None, "should reject {bad:?}");
        }
    }

    #[test]
    fn format_dir_path_for_shell_open_normalizes_slashes_and_appends_trailing_separator() {
        assert_eq!(
            format_dir_path_for_shell_open(r"C:\Users\Alice\Desktop\demo").as_deref(),
            Some(r"C:\Users\Alice\Desktop\demo\")
        );
        assert_eq!(
            format_dir_path_for_shell_open("C:/Users/Alice/Desktop/demo").as_deref(),
            Some(r"C:\Users\Alice\Desktop\demo\")
        );
        assert_eq!(
            format_dir_path_for_shell_open(r"C:\Users\Alice\Desktop\demo\").as_deref(),
            Some(r"C:\Users\Alice\Desktop\demo\")
        );
        assert_eq!(
            format_dir_path_for_shell_open(r"C:\").as_deref(),
            Some(r"C:\")
        );
        assert_eq!(
            format_dir_path_for_shell_open(r"\\srv\share\dir").as_deref(),
            Some(r"\\srv\share\dir\")
        );
        assert_eq!(
            format_dir_path_for_shell_open(r"\\srv\share\").as_deref(),
            Some(r"\\srv\share\")
        );
    }

    #[test]
    fn format_dir_path_for_shell_open_trims_and_rejects_empty_or_nul() {
        assert_eq!(
            format_dir_path_for_shell_open("  C:/Users/Alice/Desktop/demo  ").as_deref(),
            Some(r"C:\Users\Alice\Desktop\demo\")
        );
        for bad in ["", "   ", "C:\\foo\0bar", "\0"] {
            assert_eq!(
                format_dir_path_for_shell_open(bad),
                None,
                "should reject {bad:?}"
            );
        }
    }
}
