//! 配置文件键名白名单校验与无效字段值告警（从 `schema.rs` 拆分以维持模块体量清晰）。

use super::schema::{AppConfig, ListDensity};
use crate::core::custom_target::{classify_custom_target, CustomTargetKind};
use crate::core::i18n::LanguagePref;
use crate::core::logger;
use crate::core::qyin_glass::{GlassDensity, GlassReflection};

const TOP_LEVEL_KEYS: &[&str] = &[
    "config_version",
    "onboarding_completed",
    "diagnostic_logging",
    "edge",
    "appearance",
    "favorites",
    "custom_apps",
    "folders",
    "filters",
    "overrides",
    "music",
    "updates",
];
const EDGE_KEYS: &[&str] = &[
    "side",
    "primary_monitor_only",
    "trigger_width_px",
    "vertical_range",
    "release_guard_ms",
    "hover_delay_ms",
    "auto_hide_delay_ms",
    "cooldown_after_launch_ms",
    "ignore_fullscreen",
    "fullscreen_blacklist",
    "hotkey",
    "hotkey_enabled",
    "switch_to_running",
];
const APPEARANCE_KEYS: &[&str] = &[
    "theme",
    "language",
    "scrim_max_opacity",
    "normalize_icons",
    "icon_style",
    "list_density",
    "glass_density",
    "glass_reflection",
    "reduce_motion",
    "desktop_ambient",
    "ambient_clock_format",
    "ambient_clock_only",
    "ambient_position",
    "follow_wallpaper_accent",
    "live_backdrop_refresh",
    "live_backdrop_interval_ms",
    "auto_power_saver",
    "rail_scrub_bubble",
    "wave_max_offset_px",
    "wave_sigma_px",
    "folder_hover_delay_ms",
    "exit_lock_ms",
];
const FAVORITES_KEYS: &[&str] = &["apps"];
const CUSTOM_APP_KEYS: &[&str] = &["name", "path", "args", "working_dir", "run_as_admin"];
const FOLDER_KEYS: &[&str] = &["name", "kind", "path", "app_names", "max_items", "sort_by"];
const FILTERS_KEYS: &[&str] = &["source", "include_uwp", "exclude_keywords", "hidden_apps"];
const OVERRIDE_KEYS: &[&str] = &["display_name", "letter", "aliases", "custom_icon"];
const MUSIC_KEYS: &[&str] = &[
    "enabled",
    "spectrum_enabled",
    "show_in_ambient",
    "paused_hide_minutes",
    "ignored_apps",
];
const UPDATES_KEYS: &[&str] = &["auto_check"];

fn collect_unknown_table_keys(
    table: &toml::Table,
    prefix: &str,
    known: &[&str],
    out: &mut Vec<String>,
) {
    for key in table.keys() {
        if !known.iter().any(|known_key| *known_key == key) {
            out.push(if prefix.is_empty() {
                key.clone()
            } else {
                format!("{prefix}.{key}")
            });
        }
    }
}

fn collect_unknown_array_keys(
    value: &toml::Value,
    prefix: &str,
    known: &[&str],
    out: &mut Vec<String>,
) {
    if let Some(items) = value.as_array() {
        for item in items {
            if let Some(table) = item.as_table() {
                collect_unknown_table_keys(table, &format!("{prefix}[]"), known, out);
            }
        }
    }
}

/// 将原始 TOML 的键名与当前配置 schema 对照，返回未知键的点分路径（只含键名，不含值）。
/// 原始 TOML 无法解析为表时返回 `None`，由调用方记录跳过告警。
pub fn find_unknown_config_keys(content: &str) -> Option<Vec<String>> {
    let value: toml::Value = content.parse().ok()?;
    let root = value.as_table()?;
    let mut out = Vec::new();
    collect_unknown_table_keys(root, "", TOP_LEVEL_KEYS, &mut out);

    for (name, known) in [
        ("edge", EDGE_KEYS),
        ("appearance", APPEARANCE_KEYS),
        ("favorites", FAVORITES_KEYS),
        ("filters", FILTERS_KEYS),
        ("music", MUSIC_KEYS),
        ("updates", UPDATES_KEYS),
    ] {
        if let Some(table) = root.get(name).and_then(toml::Value::as_table) {
            collect_unknown_table_keys(table, name, known, &mut out);
        }
    }
    for (name, known) in [("custom_apps", CUSTOM_APP_KEYS), ("folders", FOLDER_KEYS)] {
        if let Some(array) = root.get(name) {
            collect_unknown_array_keys(array, name, known, &mut out);
        }
    }
    // overrides 的顶层键是用户自定义应用名，不当作 schema 字段；只校验每条覆写内的字段名。
    if let Some(overrides) = root.get("overrides").and_then(toml::Value::as_table) {
        for entry in overrides.values().filter_map(toml::Value::as_table) {
            for key in entry.keys() {
                if !OVERRIDE_KEYS.iter().any(|known| *known == key) {
                    out.push(format!("overrides[].{key}"));
                }
            }
        }
    }
    Some(out)
}

/// 启动加载成功后校验未知键：逐个写 WARN，只记键名；失败不阻止启动、不改写配置文件。
pub fn warn_unknown_config_keys(content: &str) {
    let Some(unknown_keys) = find_unknown_config_keys(content) else {
        logger::warn("配置键名校验跳过：原始 TOML 无法解析为表（不影响启动，不改写配置文件）");
        return;
    };
    for key in unknown_keys {
        logger::warn(&format!(
            "配置键名校验：发现未知键 {key}（已忽略；不影响启动，不改写配置文件）"
        ));
    }
}

/// 校验 `glass_density` / `glass_reflection` 是否为已知档位，返回需提示的告警文本（只含键名与回退档位，不含原始值）。
pub fn invalid_glass_config_warnings(cfg: &AppConfig) -> Vec<&'static str> {
    let mut out = Vec::new();
    if GlassDensity::parse_known(&cfg.appearance.glass_density).is_none() {
        out.push("配置项 glass_density 的值无效，已回退极简档 (minimal，不做折射抓屏)");
    }
    if GlassReflection::parse_known(&cfg.appearance.glass_reflection).is_none() {
        out.push("配置项 glass_reflection 的值无效，已回退柔和档 (soft)");
    }
    out
}

/// 仅在配置加载/热重载边界记录一次无效玻璃档位 WARN，避免运行期高频读取重复刷屏。
pub fn warn_invalid_glass_config(cfg: &AppConfig) {
    for msg in invalid_glass_config_warnings(cfg) {
        logger::warn(msg);
    }
}

/// 校验 `language` 是否为已知语言偏好，告警只含键名与回退值，不含原始配置值。
pub fn invalid_language_config_warnings(cfg: &AppConfig) -> Vec<&'static str> {
    if LanguagePref::parse_known(&cfg.appearance.language).is_none() {
        vec!["配置项 language 的值无效，已回退跟随系统 (auto)"]
    } else {
        Vec::new()
    }
}

/// 仅在配置加载/热重载边界记录一次无效语言偏好 WARN，不改写用户配置文件。
pub fn warn_invalid_language_config(cfg: &AppConfig) {
    for msg in invalid_language_config_warnings(cfg) {
        logger::warn(msg);
    }
}

/// 校验 `list_density` 是否为已知列表密度档位，告警只含键名与回退值，不含原始配置值。
pub fn invalid_list_density_config_warnings(cfg: &AppConfig) -> Vec<&'static str> {
    if !ListDensity::is_valid_config_str(&cfg.appearance.list_density) {
        vec!["配置项 list_density 的值无效，已回退舒适档 (cozy)"]
    } else {
        Vec::new()
    }
}

/// 仅在配置加载/热重载边界记录一次无效列表密度 WARN，不改写用户配置文件。
pub fn warn_invalid_list_density_config(cfg: &AppConfig) {
    for msg in invalid_list_density_config_warnings(cfg) {
        logger::warn(msg);
    }
}

/// 校验 `custom_apps` 中的外部 `scheme:` 目标：仅告警并跳过非法协议，不改写用户配置文件。
pub fn warn_invalid_custom_app_uris(cfg: &AppConfig) {
    for entry in &cfg.custom_apps {
        let raw = entry.path.trim();
        if entry.is_uwp_path() || !raw.contains(':') {
            continue;
        }
        let is_local = raw.starts_with("\\\\")
            || (raw.len() >= 3
                && raw.as_bytes()[0].is_ascii_alphabetic()
                && raw.as_bytes()[1] == b':'
                && (raw.as_bytes()[2] == b'\\' || raw.as_bytes()[2] == b'/'));
        if is_local {
            continue;
        }
        if !matches!(classify_custom_target(raw), Ok(CustomTargetKind::AllowedUri(_))) {
            logger::warn(&format!(
                "自定义快捷方式包含非白名单协议或非法链接，已跳过（配置未改写）: {}",
                crate::core::custom_target::redact_target_for_log(raw)
            ));
        }
    }
}
