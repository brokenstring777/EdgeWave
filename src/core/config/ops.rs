use super::expand_env_vars;
use super::schema::CustomAppConfig;
use std::path::Path;

pub const DEFAULT_LIVE_BACKDROP_INTERVAL_MS: u64 = 850;
pub const MIN_LIVE_BACKDROP_INTERVAL_MS: u64 = 150;
pub const MAX_LIVE_BACKDROP_INTERVAL_MS: u64 = 5000;

mod appearance_ops;
mod favorites_ops;
mod live_backdrop;
pub use live_backdrop::LiveBackdropIntervalPreset;

pub fn custom_app_display_name(entry: &CustomAppConfig) -> String {
    let trimmed = entry.name.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    let raw_path = entry.path.trim();
    if raw_path.is_empty() {
        return "未命名快捷方式".to_string();
    }
    if crate::core::custom_target::parse_allowed_uri(raw_path).is_ok() {
        return crate::core::custom_target::redact_target_for_log(raw_path);
    }
    if raw_path.to_ascii_lowercase().starts_with("shell:appsfolder\\") {
        let leaf = raw_path
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or("")
            .trim();
        return if leaf.is_empty() {
            "未命名快捷方式".to_string()
        } else {
            leaf.to_string()
        };
    }
    let expanded = expand_env_vars(crate::core::custom_target::strip_outer_quotes(raw_path));
    let path = Path::new(&expanded);
    path.file_stem()
        .or_else(|| path.file_name())
        .map(|s| s.to_string_lossy().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "未命名快捷方式".to_string())
}
