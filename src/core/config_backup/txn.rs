//! 配置备份事务：导入前留底备份、原子写入、写后复读校验、自动回滚与恢复（零 `unsafe`）。

use crate::core::config::{AppConfig, CURRENT_CONFIG_VERSION};
use crate::core::logger;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

const PRE_IMPORT_PREFIX: &str = "config.pre-import.";
const PRE_IMPORT_SUFFIX: &str = ".toml";

/// 事务性导入结果回执。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportTransactionReceipt {
    pub pre_import_backup: Option<PathBuf>,
    pub live_config_path: PathBuf,
}

/// 默认导入前留底备份目录：标准模式为 `%APPDATA%\EdgeWave\backups\`，便携模式为 `./data/backups/`。
pub fn pre_import_backup_dir() -> PathBuf {
    crate::core::paths::backups_dir()
}

fn append_suffix_path(path: &Path, suffix: &str) -> PathBuf {
    let mut name: OsString = path
        .file_name()
        .map(OsString::from)
        .unwrap_or_else(|| OsString::from("config.toml"));
    name.push(suffix);
    path.with_file_name(name)
}

fn next_pre_import_backup_path(backup_dir: &Path, stamp: u64) -> PathBuf {
    let first = backup_dir.join(format!("{PRE_IMPORT_PREFIX}{stamp}{PRE_IMPORT_SUFFIX}"));
    if !first.exists() {
        return first;
    }
    for seq in 1..1000u32 {
        let candidate =
            backup_dir.join(format!("{PRE_IMPORT_PREFIX}{stamp}.{seq}{PRE_IMPORT_SUFFIX}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    first
}

fn write_bytes_atomic_with_replace<F>(
    dst: &Path,
    bytes: &[u8],
    replace: F,
) -> Result<(), String>
where
    F: FnOnce(&Path, &Path) -> std::io::Result<()>,
{
    if let Some(parent) = dst.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| {
            format!(
                "创建目录失败 ({}): {e}",
                logger::redact_path(&parent.to_string_lossy())
            )
        })?;
    }
    let tmp = append_suffix_path(dst, ".tmp");
    {
        let mut file = File::create(&tmp).map_err(|e| {
            format!(
                "创建临时文件失败 ({}): {e}",
                logger::redact_path(&tmp.to_string_lossy())
            )
        })?;
        if let Err(err) = file.write_all(bytes) {
            let _ = fs::remove_file(&tmp);
            return Err(format!(
                "写入临时文件失败 ({}): {err}",
                logger::redact_path(&tmp.to_string_lossy())
            ));
        }
        if let Err(err) = file.sync_all() {
            let _ = fs::remove_file(&tmp);
            return Err(format!(
                "同步临时文件到磁盘失败 ({}): {err}",
                logger::redact_path(&tmp.to_string_lossy())
            ));
        }
    }
    replace(&tmp, dst).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!(
            "安全替换目标文件失败 ({}): {e}",
            logger::redact_path(&dst.to_string_lossy())
        )
    })
}

/// 原子写入导出的备份 TOML（临时文件 + `sync_all` + 重命名替换，避免半成品文件）。
pub fn write_backup_file_atomic(dst: &Path, content: &str) -> Result<(), String> {
    write_bytes_atomic_with_replace(dst, content.as_bytes(), |tmp, target| {
        fs::rename(tmp, target)
    })
}

fn create_verified_pre_import_backup(
    live_config_path: &Path,
    backup_dir: &Path,
    stamp: u64,
) -> Result<PathBuf, String> {
    fs::create_dir_all(backup_dir).map_err(|e| {
        format!(
            "创建导入前留底目录失败 ({}): {e}",
            logger::redact_path(&backup_dir.to_string_lossy())
        )
    })?;
    let original_bytes = fs::read(live_config_path).map_err(|e| {
        format!(
            "读取当前配置文件以创建留底备份失败 ({}): {e}",
            logger::redact_path(&live_config_path.to_string_lossy())
        )
    })?;
    if original_bytes.is_empty() {
        return Err(format!(
            "当前配置文件为空，无法生成有效留底备份 ({})",
            logger::redact_path(&live_config_path.to_string_lossy())
        ));
    }

    let backup_path = next_pre_import_backup_path(backup_dir, stamp);
    {
        let mut out = File::create(&backup_path).map_err(|e| {
            format!(
                "创建导入前留底文件失败 ({}): {e}",
                logger::redact_path(&backup_path.to_string_lossy())
            )
        })?;
        if let Err(err) = out.write_all(&original_bytes) {
            let _ = fs::remove_file(&backup_path);
            return Err(format!(
                "写入导入前留底文件失败 ({}): {err}",
                logger::redact_path(&backup_path.to_string_lossy())
            ));
        }
        if let Err(err) = out.sync_all() {
            let _ = fs::remove_file(&backup_path);
            return Err(format!(
                "刷新导入前留底文件到磁盘失败 ({}): {err}",
                logger::redact_path(&backup_path.to_string_lossy())
            ));
        }
    }

    let meta = fs::metadata(&backup_path).map_err(|e| {
        format!(
            "校验导入前留底文件失败 ({}): {e}",
            logger::redact_path(&backup_path.to_string_lossy())
        )
    })?;
    if !meta.is_file() || meta.len() == 0 {
        return Err(format!(
            "导入前留底文件校验失败（文件缺失或大小为 0）: {}",
            logger::redact_path(&backup_path.to_string_lossy())
        ));
    }
    Ok(backup_path)
}

fn verify_live_config_file(path: &Path) -> Result<AppConfig, String> {
    let content = fs::read_to_string(path).map_err(|e| {
        format!(
            "写后复读配置文件失败 ({}): {e}",
            logger::redact_path(&path.to_string_lossy())
        )
    })?;
    let cfg = toml::from_str::<AppConfig>(&content).map_err(|e| {
        format!(
            "写后复读解析配置文件失败 ({}): {e}",
            logger::redact_path(&path.to_string_lossy())
        )
    })?;
    if cfg.config_version > CURRENT_CONFIG_VERSION {
        return Err(format!(
            "写后复读发现不支持的配置版本 ({} > {CURRENT_CONFIG_VERSION})",
            cfg.config_version
        ));
    }
    Ok(cfg)
}

fn rollback_from_backup(
    live_config_path: &Path,
    backup_path: Option<&Path>,
    cause: &str,
) -> String {
    let Some(bak) = backup_path else {
        let _ = fs::remove_file(live_config_path);
        return format!("{cause}（此前无原配置，已清理失败产物）");
    };
    let bak_shown = logger::redact_path(&bak.to_string_lossy());
    let restore = fs::read(bak)
        .map_err(|e| format!("读取留底备份失败: {e}"))
        .and_then(|bytes| {
            write_bytes_atomic_with_replace(live_config_path, &bytes, |tmp, dst| {
                fs::rename(tmp, dst)
            })
        })
        .and_then(|()| verify_live_config_file(live_config_path).map(|_| ()));
    match restore {
        Ok(()) => format!("{cause}；已自动从留底备份回滚并校验原配置 ({bak_shown})"),
        Err(rb_err) => format!(
            "{cause}；自动回滚失败（请手动从留底备份恢复 {bak_shown}）: {rb_err}"
        ),
    }
}

/// 事务性导入新配置：序列化往返自检 -> 留底备份 -> 原子替换 -> 写后复读校验 -> 失败自动回滚。
pub fn import_config_transactional(
    live_config_path: &Path,
    backup_dir: &Path,
    incoming: &AppConfig,
    stamp: u64,
) -> Result<ImportTransactionReceipt, String> {
    import_config_transactional_with(
        live_config_path,
        backup_dir,
        incoming,
        stamp,
        |tmp, dst| fs::rename(tmp, dst),
        toml::to_string_pretty,
    )
}

/// 可注入替换器与序列化器的事务导入核心（便于离线验证留底失败中止与写后损坏自动回滚）。
pub(crate) fn import_config_transactional_with<R, S>(
    live_config_path: &Path,
    backup_dir: &Path,
    incoming: &AppConfig,
    stamp: u64,
    replace_live: R,
    serialize_live: S,
) -> Result<ImportTransactionReceipt, String>
where
    R: FnOnce(&Path, &Path) -> std::io::Result<()>,
    S: FnOnce(&AppConfig) -> Result<String, toml::ser::Error>,
{
    if incoming.config_version > CURRENT_CONFIG_VERSION {
        return Err(format!(
            "待导入配置版本 ({}) 高于当前支持上限 ({CURRENT_CONFIG_VERSION})，已中止导入",
            incoming.config_version
        ));
    }
    // 1. 先用真实序列化 + 反序列化验证待导入配置往返合法，失败不碰原文件也不创建无意义留底。
    let preflight =
        toml::to_string_pretty(incoming).map_err(|e| format!("待导入配置序列化失败: {e}"))?;
    toml::from_str::<AppConfig>(&preflight)
        .map_err(|e| format!("待导入配置往返校验失败: {e}"))?;

    // 2. 若原文件存在且非空，必须先成功生成非空留底备份；留底失败立即中止导入（允许 0 字节空文件直接导入）。
    let pre_import_backup = if live_config_path.exists()
        && fs::metadata(live_config_path)
            .map(|m| m.len() > 0)
            .unwrap_or(true)
    {
        Some(create_verified_pre_import_backup(
            live_config_path,
            backup_dir,
            stamp,
        )?)
    } else {
        None
    };

    // 3. 序列化并原子写入目标配置文件。
    let body = match serialize_live(incoming) {
        Ok(text) => text,
        Err(err) => {
            let cause = format!("序列化待写入配置失败: {err}");
            return Err(rollback_from_backup(
                live_config_path,
                pre_import_backup.as_deref(),
                &cause,
            ));
        }
    };
    if let Err(err) =
        write_bytes_atomic_with_replace(live_config_path, body.as_bytes(), replace_live)
    {
        return Err(rollback_from_backup(
            live_config_path,
            pre_import_backup.as_deref(),
            &err,
        ));
    }

    // 4. 写后立即复读并解析校验；任何失败都自动从留底备份原子回滚。
    if let Err(err) = verify_live_config_file(live_config_path) {
        return Err(rollback_from_backup(
            live_config_path,
            pre_import_backup.as_deref(),
            &err,
        ));
    }

    Ok(ImportTransactionReceipt {
        pre_import_backup,
        live_config_path: live_config_path.to_path_buf(),
    })
}

fn parse_pre_import_sort_key(file_name: &str) -> Option<(u64, u32)> {
    let middle = file_name
        .strip_prefix(PRE_IMPORT_PREFIX)?
        .strip_suffix(PRE_IMPORT_SUFFIX)?;
    if let Some((stamp_str, seq_str)) = middle.split_once('.') {
        let stamp = stamp_str.parse::<u64>().ok()?;
        let seq = seq_str.parse::<u32>().ok()?;
        Some((stamp, seq))
    } else {
        let stamp = middle.parse::<u64>().ok()?;
        Some((stamp, 0))
    }
}

/// 查找留底目录中最新一份有效（非空）的 `config.pre-import.<stamp>[.<seq>].toml`。
pub fn latest_pre_import_backup(backup_dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(backup_dir).ok()?;
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let meta = entry.metadata().ok()?;
            if !meta.is_file() || meta.len() == 0 {
                return None;
            }
            let name = entry.file_name().into_string().ok()?;
            let key = parse_pre_import_sort_key(&name)?;
            Some((key, path))
        })
        .max_by_key(|(key, _)| *key)
        .map(|(_, path)| path)
}

/// 校验指定留底备份并原子恢复到 `live_config_path`。
pub fn restore_from_pre_import_backup(
    live_config_path: &Path,
    backup_file: &Path,
) -> Result<AppConfig, String> {
    let raw = fs::read_to_string(backup_file).map_err(|e| {
        format!(
            "读取导入前备份失败 ({}): {e}",
            logger::redact_path(&backup_file.to_string_lossy())
        )
    })?;
    let parsed = toml::from_str::<AppConfig>(&raw).map_err(|e| {
        format!(
            "导入前备份已损坏或无法解析 ({}): {e}",
            logger::redact_path(&backup_file.to_string_lossy())
        )
    })?;
    if parsed.config_version > CURRENT_CONFIG_VERSION {
        return Err(format!(
            "导入前备份版本 ({}) 高于当前支持上限 ({CURRENT_CONFIG_VERSION})",
            parsed.config_version
        ));
    }
    write_bytes_atomic_with_replace(live_config_path, raw.as_bytes(), |tmp, dst| {
        fs::rename(tmp, dst)
    })?;
    verify_live_config_file(live_config_path)
}
