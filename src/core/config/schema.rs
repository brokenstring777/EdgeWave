use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use crate::core::music::MusicConfig;
use crate::core::updater::UpdateConfig;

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

/// 列表视觉密度档位：舒适 Cozy（42 DIP）或紧凑 Compact（36 DIP）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ListDensity {
    #[default]
    Cozy,
    Compact,
}

impl ListDensity {
    pub fn parse(raw: &str) -> Self {
        if raw.trim().eq_ignore_ascii_case("compact") {
            Self::Compact
        } else {
            Self::Cozy
        }
    }

    pub fn is_valid_config_str(raw: &str) -> bool {
        let trimmed = raw.trim();
        trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("cozy")
            || trimmed.eq_ignore_ascii_case("compact")
    }

    pub const fn as_config_str(self) -> &'static str {
        match self {
            Self::Cozy => "cozy",
            Self::Compact => "compact",
        }
    }

    pub const fn row_height_dip(self) -> f32 {
        match self {
            Self::Cozy => 42.0,
            Self::Compact => 36.0,
        }
    }

    pub const fn icon_size_dip(self) -> f32 {
        match self {
            Self::Cozy => 26.0,
            Self::Compact => 22.0,
        }
    }

    pub const fn popover_row_height_dip(self) -> f32 {
        match self {
            Self::Cozy => 36.0,
            Self::Compact => 30.0,
        }
    }

    pub const fn popover_icon_size_dip(self) -> f32 {
        match self {
            Self::Cozy => 22.0,
            Self::Compact => 18.0,
        }
    }
}

fn default_list_density() -> String {
    "cozy".to_string()
}

fn default_ambient_position() -> String {
    "edge".to_string()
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
    pub music: MusicConfig,
    pub updates: UpdateConfig,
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
            music: MusicConfig::default(),
            updates: UpdateConfig::default(),
        }
    }
}

impl AppConfig {
    pub fn resolved_list_density(&self) -> ListDensity {
        ListDensity::parse(&self.appearance.list_density)
    }

    pub fn set_list_density(&mut self, density: ListDensity) {
        self.appearance.list_density = density.as_config_str().to_string();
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
    /// 点击普通桌面应用时优先切回已运行窗口（默认为 `false`；按住 `Shift` 点击强制新开）。
    #[serde(default)]
    pub switch_to_running: bool,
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
            switch_to_running: false,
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
    /// 列表视觉密度："cozy"（默认舒适 42 DIP）| "compact"（紧凑 36 DIP）
    #[serde(default = "default_list_density")]
    pub list_density: String,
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
    /// 空桌面欣赏态水平位置："edge"（默认，同抽屉触发侧）| "center"（居中）| "opposite"（对侧）。
    #[serde(default = "default_ambient_position")]
    pub ambient_position: String,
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
            list_density: default_list_density(),
            glass_density: "crystal".to_string(),
            glass_reflection: "soft".to_string(),
            reduce_motion: None,
            desktop_ambient: false,
            ambient_clock_format: "auto".to_string(),
            ambient_clock_only: false,
            ambient_position: default_ambient_position(),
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

fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CustomAppConfig {
    pub name: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_dir: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub run_as_admin: bool,
}

impl CustomAppConfig {
    pub fn trimmed_args(&self) -> Option<&str> {
        self.args.as_deref().map(str::trim).filter(|s| !s.is_empty())
    }

    pub fn trimmed_working_dir(&self) -> Option<&str> {
        self.working_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    /// 排除 UWP (`shell:...`)、外部 URI、普通文档与目录路径，仅可执行程序/脚本/快捷方式支持默认提权。
    pub fn supports_run_as_admin(&self) -> bool {
        let trimmed = crate::core::custom_target::strip_outer_quotes(&self.path).trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower.is_empty()
            || lower.starts_with("shell:")
            || lower.ends_with('\\')
            || lower.ends_with('/')
            || !crate::core::custom_target::is_local_path_target(trimmed)
        {
            return false;
        }
        std::path::Path::new(trimmed)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "exe" | "lnk" | "bat" | "cmd" | "com" | "msc" | "ps1"
                )
            })
    }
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
