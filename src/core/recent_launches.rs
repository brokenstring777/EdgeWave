use crate::core::logger;
use crate::core::model::fnv1a64_hex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

const MAX_RECENT_ENTRIES: usize = 64;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentEntry {
    pub count: u32,
    pub last_used_ts: u64,
}

/// 本地隐私哈希启动记录：仅保存目标路径小写的 FNV-1a 64-bit 哈希键、次数与时间戳，
/// 不写入任何原始路径或应用名称，且独立于 `config.toml` 存储以避免触发配置热重载。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RecentLaunches {
    entries: BTreeMap<String, RecentEntry>,
}

pub fn recent_launches_path() -> PathBuf {
    crate::core::paths::recent_launches_path()
}

fn target_hash(target: &str) -> Option<String> {
    let normalized = target.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return None;
    }
    Some(fnv1a64_hex(&normalized))
}

/// 生成带可选启动参数的隐私哈希键：
/// `args` 为空/`None` 时与 `target_hash(target)` 逐字节完全一致（100% 兼容既有哈希文件）；
/// `args` 非空时按 `normalized_target|normalized_args` 计算，避免同 EXE 多 Profile 启动权重串台。
pub fn target_hash_with_args(target: &str, args: Option<&str>) -> Option<String> {
    let normalized_target = target.trim().to_ascii_lowercase();
    if normalized_target.is_empty() {
        return None;
    }
    let norm_args = args
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase());
    match norm_args {
        Some(a) => Some(fnv1a64_hex(&format!("{normalized_target}|{a}"))),
        None => target_hash(target),
    }
}

fn tmp_path_for(path: &Path) -> PathBuf {
    let mut tmp_name = path
        .file_name()
        .map(std::ffi::OsString::from)
        .unwrap_or_else(|| std::ffi::OsString::from("recent_launches.toml"));
    tmp_name.push(".tmp");
    path.with_file_name(tmp_name)
}

impl RecentLaunches {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// 清空内存中的最近启动哈希并删除磁盘文件与可能残留的 `.tmp` 文件（文件不存在时幂等成功）。
    pub fn clear_and_remove_file_at(&mut self, path: &Path) -> Result<(), String> {
        self.clear();
        let tmp = tmp_path_for(path);
        let mut first_err: Option<String> = None;
        for target in [path, tmp.as_path()] {
            if let Err(err) = fs::remove_file(target) {
                if err.kind() != std::io::ErrorKind::NotFound && first_err.is_none() {
                    let shown = logger::redact_path(&target.to_string_lossy());
                    first_err = Some(format!("删除最近启动记录文件失败 ({shown}): {err}"));
                }
            }
        }
        match first_err {
            Some(msg) => Err(msg),
            None => Ok(()),
        }
    }

    /// 清空内存记录并删除当前运行模式对应的 `recent_launches.toml`（自动兼容便携模式）。
    pub fn clear_and_remove_file(&mut self) -> Result<(), String> {
        self.clear_and_remove_file_at(&recent_launches_path())
    }

    pub fn load_or_default() -> Self {
        Self::load_at(&recent_launches_path())
    }

    pub fn load_at(path: &Path) -> Self {
        if !path.exists() {
            return Self::default();
        }
        let shown = logger::redact_path(&path.to_string_lossy());
        match fs::read_to_string(path) {
            Ok(content) => match toml::from_str::<Self>(&content) {
                Ok(mut data) => {
                    data.prune_to_limit();
                    data
                }
                Err(err) => {
                    logger::warn(&format!(
                        "读取最近启动哈希记录失败 ({shown}): {err}；已回退空记录"
                    ));
                    Self::default()
                }
            },
            Err(err) => {
                logger::warn(&format!(
                    "打开最近启动哈希记录失败 ({shown}): {err}；已回退空记录"
                ));
                Self::default()
            }
        }
    }

    pub fn save(&self) {
        self.save_at(&recent_launches_path());
    }

    pub fn save_at(&self, path: &Path) {
        let shown = logger::redact_path(&path.to_string_lossy());
        if let Some(parent) = path.parent() {
            if let Err(err) = fs::create_dir_all(parent) {
                logger::warn(&format!("创建最近启动记录目录失败 ({shown}): {err}"));
                return;
            }
        }
        let body = match toml::to_string_pretty(self) {
            Ok(s) => s,
            Err(err) => {
                logger::warn(&format!("序列化最近启动记录失败: {err}"));
                return;
            }
        };
        let tmp = tmp_path_for(path);

        let write_res = (|| -> std::io::Result<()> {
            let mut file = File::create(&tmp)?;
            file.write_all(body.as_bytes())?;
            file.sync_all()?;
            Ok(())
        })();
        if let Err(err) = write_res {
            let _ = fs::remove_file(&tmp);
            logger::warn(&format!("写入临时最近启动记录失败 ({shown}): {err}"));
            return;
        }
        if let Err(err) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            logger::warn(&format!("原子替换最近启动记录失败 ({shown}): {err}"));
        }
    }

    #[allow(dead_code)]
    pub fn record_launch(&mut self, target: &str, now_ts: u64) {
        self.record_launch_with_args(target, None, now_ts);
    }

    pub fn record_launch_with_args(&mut self, target: &str, args: Option<&str>, now_ts: u64) {
        let Some(key) = target_hash_with_args(target, args) else {
            return;
        };
        let entry = self.entries.entry(key).or_default();
        entry.count = entry.count.saturating_add(1);
        entry.last_used_ts = now_ts;
        self.prune_to_limit();
    }

    #[allow(dead_code)]
    pub fn recency_key(&self, target: &str) -> (u64, u32) {
        self.recency_key_with_args(target, None)
    }

    pub fn recency_key_with_args(&self, target: &str, args: Option<&str>) -> (u64, u32) {
        let Some(key) = target_hash_with_args(target, args) else {
            return (0, 0);
        };
        self.entries
            .get(&key)
            .map(|e| (e.last_used_ts, e.count))
            .unwrap_or((0, 0))
    }

    fn prune_to_limit(&mut self) {
        while self.entries.len() > MAX_RECENT_ENTRIES {
            let oldest_key = self
                .entries
                .iter()
                .min_by_key(|(k, v)| (v.last_used_ts, v.count, (*k).as_str()))
                .map(|(k, _)| k.clone());
            if let Some(key) = oldest_key {
                self.entries.remove(&key);
            } else {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempDirGuard(PathBuf);

    impl TempDirGuard {
        fn new(tag: &str) -> Self {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let dir = std::env::temp_dir().join(format!(
                "edgewave_recent_test_{tag}_{}_{stamp}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).expect("创建临时测试目录失败");
            Self(dir)
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn stores_only_hashes_and_never_plaintext_paths() {
        let mut recent = RecentLaunches::default();
        let secret_path = r"C:\Users\Alice\Desktop\SuperSecretApp.lnk";
        recent.record_launch(secret_path, 1_700_000_010);

        let serialized = toml::to_string_pretty(&recent).expect("序列化应成功");
        assert!(!serialized.contains("Alice"));
        assert!(!serialized.contains("SuperSecretApp"));
        assert!(!serialized.contains(".lnk"));
        assert!(serialized.contains(&fnv1a64_hex(&secret_path.to_ascii_lowercase())));
    }

    #[test]
    fn accumulates_count_case_insensitively_and_evicts_oldest_over_limit() {
        let mut recent = RecentLaunches::default();
        recent.record_launch(r"C:\Apps\WeChat.lnk", 100);
        recent.record_launch(r"  c:\apps\wechat.lnk  ", 250);
        assert_eq!(recent.recency_key(r"C:\APPS\WECHAT.LNK"), (250, 2));
        assert_eq!(recent.recency_key(r"C:\Apps\Missing.lnk"), (0, 0));

        let mut capped = RecentLaunches::default();
        for i in 0..70u64 {
            capped.record_launch(&format!(r"C:\Apps\App{i}.exe"), 1000 + i);
        }
        assert_eq!(capped.entries.len(), MAX_RECENT_ENTRIES);
        // 最旧的 0..6 已被淘汰
        for i in 0..6u64 {
            assert_eq!(capped.recency_key(&format!(r"C:\Apps\App{i}.exe")), (0, 0));
        }
        // 最新的 6..70 保留
        for i in 6..70u64 {
            assert_eq!(
                capped.recency_key(&format!(r"C:\Apps\App{i}.exe")),
                (1000 + i, 1)
            );
        }
    }

    #[test]
    fn roundtrips_file_and_falls_back_on_corrupted_toml() {
        let dir = TempDirGuard::new("roundtrip");
        let path = dir.0.join("recent_launches.toml");

        let mut recent = RecentLaunches::default();
        recent.record_launch(r"C:\Apps\Code.exe", 500);
        recent.record_launch(r"C:\Apps\Code.exe", 900);
        recent.save_at(&path);
        assert!(!dir.0.join("recent_launches.toml.tmp").exists());

        let loaded = RecentLaunches::load_at(&path);
        assert_eq!(loaded.recency_key(r"C:\Apps\Code.exe"), (900, 2));

        let corrupt_path = dir.0.join("corrupt.toml");
        fs::write(&corrupt_path, "[entries\nbroken = true").unwrap();
        let fallback = RecentLaunches::load_at(&corrupt_path);
        assert_eq!(fallback.recency_key(r"C:\Apps\Code.exe"), (0, 0));
    }

    #[test]
    fn clear_and_remove_file_wipes_memory_disk_and_tmp_idempotently() {
        let dir = TempDirGuard::new("clear_remove");
        let path = dir.0.join("recent_launches.toml");
        let tmp = dir.0.join("recent_launches.toml.tmp");

        let mut recent = RecentLaunches::default();
        assert!(recent.is_empty());
        assert_eq!(recent.len(), 0);
        // 文件不存在时幂等成功
        assert!(recent.clear_and_remove_file_at(&path).is_ok());

        recent.record_launch(r"C:\Apps\Code.exe", 500);
        recent.record_launch(r"C:\Apps\WeChat.lnk", 900);
        assert!(!recent.is_empty());
        assert_eq!(recent.len(), 2);
        recent.save_at(&path);
        fs::write(&tmp, "stale tmp").expect("写入模拟残留 .tmp 失败");
        assert!(path.exists());
        assert!(tmp.exists());

        recent
            .clear_and_remove_file_at(&path)
            .expect("清空并删盘应成功");
        assert!(recent.is_empty());
        assert_eq!(recent.len(), 0);
        assert_eq!(recent.recency_key(r"C:\Apps\Code.exe"), (0, 0));
        assert!(!path.exists());
        assert!(!tmp.exists());

        // 二次调用同样幂等成功
        assert!(recent.clear_and_remove_file_at(&path).is_ok());
    }

    #[test]
    fn hash_with_args_keeps_legacy_hash_and_separates_profiles() {
        let exe = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
        let legacy = target_hash(exe);
        assert_eq!(target_hash_with_args(exe, None), legacy);
        assert_eq!(target_hash_with_args(exe, Some("   ")), legacy);

        let mut recent = RecentLaunches::default();
        recent.record_launch_with_args(exe, Some("--profile-directory=Work"), 100);
        recent.record_launch_with_args(exe, Some("--profile-directory=Personal"), 200);
        assert_eq!(
            recent.recency_key_with_args(exe, Some("--profile-directory=Work")),
            (100, 1)
        );
        assert_eq!(
            recent.recency_key_with_args(exe, Some("--profile-directory=Personal")),
            (200, 1)
        );
        assert_eq!(recent.recency_key(exe), (0, 0));
    }
}
