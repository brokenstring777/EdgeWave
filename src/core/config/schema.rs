use crate::core::logger;
use crate::core::i18n::LanguagePref;
use crate::core::qyin_glass::{GlassDensity, GlassReflection};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 当前配置文件结构版本号（缺省该字段的旧配置自动按版本 1 兼容）。
pub const CURRENT_CONFIG_VERSION: u32 = 1;

fn default_config_version() -> u32 {
    CURRENT_CONFIG_VERSION
}

fn default_onboarding_completed() -> bool {
    true
}

/// 应用来源预设：桌面模式（保持桌面图标一致）与应用模式（覆盖桌面、开始菜单、UWP 与自定义项）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourcePreset {
    Desktop,
    Apps,
}

/// 边缘悬停触发灵敏度预设档位。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SensitivityPreset {
    Fast,
    Standard,
    Guarded,
}

impl SensitivityPreset {
    pub fn from_hover_delay_ms(ms: u64) -> Option<Self> {
        match ms {
            60 => Some(Self::Fast),
            100 => Some(Self::Standard),
            180 => Some(Self::Guarded),
            _ => None,
        }
    }

    pub fn hover_delay_ms(self) -> u64 {
        match self {
            Self::Fast => 60,
            Self::Standard => 100,
            Self::Guarded => 180,
        }
    }
}

/// 边缘悬停触发区垂直范围预设档位（对应 `edge.vertical_range`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerZonePreset {
    /// 常规范围 [0.16, 0.84]（保持现有默认值不变）。
    Standard,
    /// 仅中部防误触 [0.28, 0.72]（进一步避开右上角关闭按钮、滚动条两端与任务栏附近）。
    CenterGuarded,
}

impl TriggerZonePreset {
    /// 仅当配置值与某个预设完全一致时返回该预设；用户自定义区间返回 `None`。
    pub fn from_vertical_range(range: [f32; 2]) -> Option<Self> {
        if range == Self::Standard.vertical_range() {
            Some(Self::Standard)
        } else if range == Self::CenterGuarded.vertical_range() {
            Some(Self::CenterGuarded)
        } else {
            None
        }
    }

    pub fn vertical_range(self) -> [f32; 2] {
        match self {
            Self::Standard => [0.16, 0.84],
            Self::CenterGuarded => [0.28, 0.72],
        }
    }
}

/// 鼠标拖放松手短缓冲默认时长 (ms)。
pub const DEFAULT_RELEASE_GUARD_MS: u64 = 350;
/// 鼠标拖放松手短缓冲上限 (ms)，防止配置误填超大值导致边缘长时间失灵。
pub const MAX_RELEASE_GUARD_MS: u64 = 2000;

fn default_release_guard_ms() -> u64 {
    DEFAULT_RELEASE_GUARD_MS
}

/// 「电池与节能自动省电」默认值：老配置缺省该字段时自动开启（对插电台式机零影响）。
fn default_auto_power_saver() -> bool {
    true
}

/// 归一化松手短缓冲：0 表示关闭，非零值夹紧到 [1, MAX_RELEASE_GUARD_MS]。
pub fn normalize_release_guard_ms(ms: u64) -> u64 {
    if ms == 0 {
        0
    } else {
        ms.min(MAX_RELEASE_GUARD_MS)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    #[serde(default = "default_config_version")]
    pub config_version: u32,
    #[serde(default = "default_onboarding_completed")]
    pub onboarding_completed: bool,
    #[serde(default)]
    pub diagnostic_logging: bool,
    pub edge: EdgeConfig,
    pub appearance: AppearanceConfig,
    pub favorites: FavoritesConfig,
    pub custom_apps: Vec<CustomAppConfig>,
    pub folders: Vec<FolderConfig>,
    pub filters: FiltersConfig,
    pub overrides: BTreeMap<String, OverrideEntry>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            config_version: CURRENT_CONFIG_VERSION,
            onboarding_completed: true,
            diagnostic_logging: false,
            edge: EdgeConfig::default(),
            appearance: AppearanceConfig::default(),
            favorites: FavoritesConfig::default(),
            custom_apps: Vec::new(),
            folders: Vec::new(),
            filters: FiltersConfig::default(),
            overrides: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EdgeConfig {
    pub side: String,
    pub primary_monitor_only: bool,
    pub trigger_width_px: i32,
    pub vertical_range: [f32; 2],
    /// 鼠标按键松开后的短缓冲 (ms)：0 关闭；缺省回退 350；超过上限按 2000 夹紧。
    #[serde(default = "default_release_guard_ms")]
    pub release_guard_ms: u64,
    pub hover_delay_ms: u64,
    pub auto_hide_delay_ms: u64,
    pub cooldown_after_launch_ms: u64,
    pub ignore_fullscreen: bool,
    pub fullscreen_blacklist: Vec<String>,
    pub hotkey: String,
    #[serde(default)]
    pub hotkey_enabled: Option<bool>,
}

impl Default for EdgeConfig {
    fn default() -> Self {
        Self {
            side: "left".to_string(),
            primary_monitor_only: false,
            trigger_width_px: 2,
            vertical_range: [0.16, 0.84],
            release_guard_ms: DEFAULT_RELEASE_GUARD_MS,
            hover_delay_ms: 100,
            auto_hide_delay_ms: 250,
            cooldown_after_launch_ms: 400,
            ignore_fullscreen: true,
            fullscreen_blacklist: Vec::new(),
            hotkey: "Alt+Z".to_string(),
            hotkey_enabled: Some(false),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceConfig {
    pub theme: String,
    /// 界面语言："auto"（跟随系统，默认）| "zh-CN" | "en-US"
    pub language: String,
    pub scrim_max_opacity: f32,
    pub normalize_icons: bool,
    /// 图标美学风格："liquid_glass"（默认液态玻璃超椭圆底座）| "squircle"（简洁超椭圆）| "original"（原始）
    pub icon_style: String,
    /// 视觉密度档位："crystal"（默认晶莹玻璃）| "balanced"（轻盈玻璃）| "minimal"（极简羽化，不做折射抓屏）
    pub glass_density: String,
    /// 青音液态玻璃 2.0 反光档位："soft"（默认柔和融合）| "crystal"（晶莹反光）| "subtle"（低调微光）
    pub glass_reflection: String,
    /// 减少动态效果覆盖：None 时自动跟随 Windows 系统设置，Some(true/false) 显式覆盖
    #[serde(default)]
    pub reduce_motion: Option<bool>,
    pub desktop_ambient: bool,
    /// 空桌面时钟制式："auto"（跟随系统，默认）| "24h" | "12h"；非法值回退 auto。
    pub ambient_clock_format: String,
    /// 空桌面纯时钟档：true 只显示时钟与日期，隐藏分割线与常用应用列表。
    pub ambient_clock_only: bool,
    pub follow_wallpaper_accent: bool,
    pub live_backdrop_refresh: bool,
    pub live_backdrop_interval_ms: u64,
    /// 电池与节能自动省电总开关：电池供电放慢动态刷新与取色轮询，系统节能模式强制极简玻璃并暂停动态刷新；绝不写回用户保存的玻璃档位。
    #[serde(default = "default_auto_power_saver")]
    pub auto_power_saver: bool,
    #[serde(default)]
    pub rail_scrub_bubble: bool,
    pub wave_max_offset_px: f32,
    pub wave_sigma_px: f32,
    pub folder_hover_delay_ms: u64,
    pub exit_lock_ms: u64,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            theme: "auto".to_string(),
            language: "auto".to_string(),
            scrim_max_opacity: 0.56,
            normalize_icons: true,
            icon_style: "liquid_glass".to_string(),
            glass_density: "crystal".to_string(),
            glass_reflection: "soft".to_string(),
            reduce_motion: None,
            desktop_ambient: false,
            ambient_clock_format: "auto".to_string(),
            ambient_clock_only: false,
            follow_wallpaper_accent: false,
            live_backdrop_refresh: false,
            live_backdrop_interval_ms: 850,
            auto_power_saver: true,
            rail_scrub_bubble: false,
            wave_max_offset_px: 6.0,
            wave_sigma_px: 46.0,
            folder_hover_delay_ms: 150,
            exit_lock_ms: 180,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct FavoritesConfig {
    pub apps: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CustomAppConfig {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct FolderConfig {
    pub name: String,
    pub kind: String,
    pub path: Option<String>,
    pub app_names: Vec<String>,
    pub max_items: usize,
    #[serde(default)]
    pub sort_by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FiltersConfig {
    /// 应用来源："desktop"（桌面模式，默认）| "apps" / "all"（应用模式）| 兼容旧值 "desktop+uwp" | "start_menu" | "both" | "uwp"
    pub source: String,
    pub include_uwp: bool,
    pub exclude_keywords: Vec<String>,
    pub hidden_apps: Vec<String>,
}

impl Default for FiltersConfig {
    fn default() -> Self {
        Self {
            source: "desktop".to_string(),
            include_uwp: true,
            exclude_keywords: vec![
                "Uninstall",
                "卸载",
                "Help",
                "帮助",
                "README",
                "说明",
                "Release Notes",
                "Documentation",
                "文档",
                "Repair",
                "修复",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            hidden_apps: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct OverrideEntry {
    pub display_name: Option<String>,
    pub letter: Option<String>,
    /// 自定义搜索别名（最多 12 条、单条最长 24 字符，大小写无关去重）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// 自选图标路径（支持 .png / .ico / .exe，可含环境变量）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_icon: Option<String>,
}

impl OverrideEntry {
    /// 所有字段均为空时视为空条目，可在清除别名/自选图标后顺手移除，保持配置整洁。
    pub fn is_empty(&self) -> bool {
        self.display_name
            .as_deref()
            .is_none_or(|s| s.trim().is_empty())
            && self.letter.as_deref().is_none_or(|s| s.trim().is_empty())
            && self.aliases.is_empty()
            && self
                .custom_icon
                .as_deref()
                .is_none_or(|s| s.trim().is_empty())
    }
}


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
];
const APPEARANCE_KEYS: &[&str] = &[
    "theme",
    "language",
    "scrim_max_opacity",
    "normalize_icons",
    "icon_style",
    "glass_density",
    "glass_reflection",
    "reduce_motion",
    "desktop_ambient",
    "ambient_clock_format",
    "ambient_clock_only",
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
const CUSTOM_APP_KEYS: &[&str] = &["name", "path"];
const FOLDER_KEYS: &[&str] = &["name", "kind", "path", "app_names", "max_items", "sort_by"];
const FILTERS_KEYS: &[&str] = &["source", "include_uwp", "exclude_keywords", "hidden_apps"];
const OVERRIDE_KEYS: &[&str] = &["display_name", "letter", "aliases", "custom_icon"];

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
