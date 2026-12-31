mod aliases;
mod custom_apps;
mod defaults;
mod folders;
mod icon_overrides;
mod ops;
mod reorder;
mod schema;
mod validate;
#[cfg(test)]
mod tests;

pub use self::ops::{custom_app_display_name, LiveBackdropIntervalPreset};
pub use self::aliases::{
    format_alias_input, parse_alias_input, MAX_ALIAS_INPUT_CHARS,
};
pub use self::icon_overrides::{
    expand_custom_icon_path, validate_custom_icon_path,
};
#[allow(unused_imports)]
pub use crate::core::ambient_clock::{warn_invalid_ambient_clock_config, AmbientPosition};
#[cfg(test)]
pub use crate::core::ambient_clock::invalid_ambient_clock_config_warnings;
#[allow(unused_imports)]
pub use self::defaults::{default_config_toml_for_lang, DEFAULT_CONFIG_TOML};
// 保持 `crate::core::config::*` 原路径兼容；部分类型由子模块或测试使用。
#[allow(unused_imports)]
pub use self::schema::{
    normalize_release_guard_ms, AppConfig, AppearanceConfig, CURRENT_CONFIG_VERSION,
    CustomAppConfig, DEFAULT_RELEASE_GUARD_MS, EdgeConfig, FavoritesConfig, FiltersConfig,
    FolderConfig, ListDensity, MAX_RELEASE_GUARD_MS, OverrideEntry, SensitivityPreset,
    SourcePreset, TriggerZonePreset,
};
#[allow(unused_imports)]
pub use crate::core::music::MusicConfig;
#[allow(unused_imports)]
pub use crate::core::updater::UpdateConfig;
#[allow(unused_imports)]
pub use self::validate::{
    find_unknown_config_keys, invalid_glass_config_warnings, invalid_language_config_warnings,
    invalid_list_density_config_warnings, warn_invalid_glass_config, warn_invalid_language_config,
    warn_invalid_custom_app_uris, warn_invalid_list_density_config, warn_unknown_config_keys,
};

use crate::core::i18n::UiLang;
use crate::core::logger;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn config_path() -> PathBuf {
    crate::core::paths::config_path()
}

pub fn icon_cache_dir() -> PathBuf {
    crate::core::paths::icon_cache_dir()
}

fn append_suffix_path(path: &Path, suffix: &str) -> PathBuf {
    let mut name: OsString = path
        .file_name()
        .map(OsString::from)
        .unwrap_or_else(|| OsString::from("config.toml"));
    name.push(suffix);
    path.with_file_name(name)
}

fn next_broken_backup_path(path: &Path, stamp: u64) -> PathBuf {
    let first = append_suffix_path(path, &format!(".broken.{stamp}"));
    if !first.exists() {
        return first;
    }
    for seq in 1..1000u32 {
        let candidate = append_suffix_path(path, &format!(".broken.{stamp}.{seq}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    first
}

/// 仅尝试读取并解析配置文件；失败时不覆写、不删除、不备份原文件（供运行期热重载使用）。
pub fn try_load() -> Result<AppConfig, String> {
    try_load_at(&config_path())
}

pub fn try_load_at(path: &Path) -> Result<AppConfig, String> {
    let content = fs::read_to_string(path).map_err(|e| {
        format!(
            "读取配置文件失败 ({}): {e}",
            logger::redact_path(&path.to_string_lossy())
        )
    })?;
    let cfg = toml::from_str::<AppConfig>(&content).map_err(|e| {
        format!(
            "解析配置文件失败 ({}): {e}",
            logger::redact_path(&path.to_string_lossy())
        )
    })?;
    if cfg.config_version > CURRENT_CONFIG_VERSION {
        return Err(format!(
            "配置文件版本高于当前支持上限 ({} > {CURRENT_CONFIG_VERSION}): {}",
            cfg.config_version,
            logger::redact_path(&path.to_string_lossy())
        ));
    }
    warn_invalid_glass_config(&cfg);
    warn_invalid_language_config(&cfg);
    warn_invalid_list_density_config(&cfg);
    warn_invalid_custom_app_uris(&cfg);
    warn_invalid_ambient_clock_config(&cfg);
    Ok(cfg)
}

#[allow(dead_code)]
pub fn load_or_create() -> AppConfig {
    load_or_create_for_lang(UiLang::ZhCn)
}

pub fn load_or_create_for_lang(lang: UiLang) -> AppConfig {
    let path = config_path();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    load_or_create_at_with_stamp_for_lang(&path, stamp, lang)
}

#[allow(dead_code)]
pub fn load_or_create_at(path: &Path) -> AppConfig {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    load_or_create_at_with_stamp_for_lang(path, stamp, UiLang::ZhCn)
}

#[allow(dead_code)]
pub fn load_or_create_at_with_stamp(path: &Path, stamp: u64) -> AppConfig {
    load_or_create_at_with_stamp_for_lang(path, stamp, UiLang::ZhCn)
}

pub fn load_or_create_at_with_stamp_for_lang(path: &Path, stamp: u64, lang: UiLang) -> AppConfig {
    let shown = logger::redact_path(&path.to_string_lossy());
    if !path.exists() {
        let initial_toml = default_config_toml_for_lang(lang);
        if let Some(parent) = path.parent() {
            if let Err(err) = fs::create_dir_all(parent) {
                logger::warn(&format!(
                    "创建配置目录失败 ({}): {err}",
                    logger::redact_path(&parent.to_string_lossy())
                ));
            }
        }
        if let Err(err) = fs::write(path, &initial_toml) {
            logger::warn(&format!("写入默认配置失败 ({shown}): {err}"));
        } else {
            logger::info(&format!("已自动生成默认配置: {shown}"));
        }
        return toml::from_str(&initial_toml).unwrap_or_default();
    }

    match fs::read_to_string(path) {
        Ok(content) => match toml::from_str::<AppConfig>(&content) {
            Ok(cfg) => {
                if cfg.config_version > CURRENT_CONFIG_VERSION {
                    let broken = next_broken_backup_path(path, stamp);
                    let broken_shown = logger::redact_path(&broken.to_string_lossy());
                    match fs::copy(path, &broken) {
                        Ok(_) => logger::warn(&format!(
                            "配置文件版本高于当前支持上限 ({} > {CURRENT_CONFIG_VERSION}, {shown})；已备份原文件至 {broken_shown}，本次仅在内存使用默认配置且未覆盖原文件",
                            cfg.config_version
                        )),
                        Err(bak_err) => logger::error(&format!(
                            "配置文件版本高于当前支持上限 ({} > {CURRENT_CONFIG_VERSION}, {shown})；备份至 {broken_shown} 也失败: {bak_err}，本次仅在内存使用默认配置且未覆盖原文件",
                            cfg.config_version
                        )),
                    }
                    let mut fallback: AppConfig =
                        toml::from_str(&default_config_toml_for_lang(lang)).unwrap_or_default();
                    fallback.onboarding_completed = true;
                    return fallback;
                }
                warn_unknown_config_keys(&content);
                warn_invalid_glass_config(&cfg);
                warn_invalid_language_config(&cfg);
                warn_invalid_list_density_config(&cfg);
                warn_invalid_custom_app_uris(&cfg);
                warn_invalid_ambient_clock_config(&cfg);
                cfg
            }
            Err(err) => {
                let broken = next_broken_backup_path(path, stamp);
                let broken_shown = logger::redact_path(&broken.to_string_lossy());
                match fs::copy(path, &broken) {
                    Ok(_) => logger::warn(&format!(
                        "配置文件解析失败 ({shown}): {err}；已备份损坏文件至 {broken_shown}，本次仅在内存使用默认配置且未覆盖原文件"
                    )),
                    Err(bak_err) => logger::error(&format!(
                        "配置文件解析失败 ({shown}): {err}；备份至 {broken_shown} 也失败: {bak_err}，本次仅在内存使用默认配置且未覆盖原文件"
                    )),
                }
                let mut fallback: AppConfig =
                    toml::from_str(&default_config_toml_for_lang(lang)).unwrap_or_default();
                fallback.onboarding_completed = true;
                fallback
            }
        },
        Err(err) => {
            logger::error(&format!(
                "读取配置文件失败 ({shown}): {err}；本次仅在内存使用默认配置且未覆盖原文件"
            ));
            let mut fallback: AppConfig =
                toml::from_str(&default_config_toml_for_lang(lang)).unwrap_or_default();
            fallback.onboarding_completed = true;
            fallback
        }
    }
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    let path = config_path();
    save_config_at(&path, cfg)
}

pub fn save_config_at(path: &Path, cfg: &AppConfig) -> Result<(), String> {
    save_config_with_replace(path, cfg, |tmp, dst| fs::rename(tmp, dst))
}

fn save_config_with_replace<F>(path: &Path, cfg: &AppConfig, replace: F) -> Result<(), String>
where
    F: FnOnce(&Path, &Path) -> std::io::Result<()>,
{
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败: {e}"))?;
    }

    // 仅当原文件存在且能成功解析为有效配置时，先复制一份 .bak 备份
    if path.is_file() {
        let valid = fs::read_to_string(path)
            .ok()
            .and_then(|s| toml::from_str::<AppConfig>(&s).ok())
            .is_some();
        if valid {
            let bak = append_suffix_path(path, ".bak");
            if let Err(err) = fs::copy(path, &bak) {
                logger::warn(&format!(
                    "创建配置备份失败 ({}): {err}",
                    logger::redact_path(&bak.to_string_lossy())
                ));
            }
        }
    }

    let body = toml::to_string_pretty(cfg).map_err(|e| format!("序列化 config.toml 失败: {e}"))?;
    let tmp = append_suffix_path(path, ".tmp");
    {
        let mut file = File::create(&tmp).map_err(|e| format!("创建临时配置失败: {e}"))?;
        file.write_all(body.as_bytes()).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("写入临时配置失败: {e}")
        })?;
        file.sync_all().map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("同步临时配置到磁盘失败: {e}")
        })?;
    }

    // 严禁在替换失败时先删除唯一有效的原 config.toml
    replace(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!(
            "安全替换配置文件失败（已保留原文件 {}）: {e}",
            logger::redact_path(&path.to_string_lossy())
        )
    })
}

pub fn expand_env_vars(input: &str) -> String {
    expand_env_vars_with(input, |key| {
        std::env::var(key).ok().or_else(|| {
            std::env::vars()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v)
        })
    })
}

pub fn expand_env_vars_with<F>(input: &str, lookup: F) -> String
where
    F: Fn(&str) -> Option<String>,
{
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' {
            if let Some(rel_end) = chars[i + 1..].iter().position(|&c| c == '%') {
                let end = i + 1 + rel_end;
                let var_name: String = chars[i + 1..end].iter().collect();
                if !var_name.is_empty() {
                    if let Some(val) = lookup(&var_name) {
                        out.push_str(&val);
                        i = end + 1;
                        continue;
                    }
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}
