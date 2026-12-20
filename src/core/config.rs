use crate::core::icon_normalize::IconStyle;
use crate::core::logger;
use crate::core::model::{fnv1a64_hex, FolderKind, FolderSpec};
use crate::core::qyin_glass::{GlassDensity, GlassReflection};
use crate::core::search::HotkeySpec;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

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
    pub trigger_width_px: i32,
    pub vertical_range: [f32; 2],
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
            trigger_width_px: 2,
            vertical_range: [0.16, 0.84],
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
    pub follow_wallpaper_accent: bool,
    pub wave_max_offset_px: f32,
    pub wave_sigma_px: f32,
    pub folder_hover_delay_ms: u64,
    pub exit_lock_ms: u64,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            theme: "auto".to_string(),
            scrim_max_opacity: 0.56,
            normalize_icons: true,
            icon_style: "liquid_glass".to_string(),
            glass_density: "crystal".to_string(),
            glass_reflection: "soft".to_string(),
            reduce_motion: None,
            desktop_ambient: false,
            follow_wallpaper_accent: false,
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
}

pub const DEFAULT_CONFIG_TOML: &str = r#"config_version = 1              # 配置文件结构版本（兼容旧版缺省此字段）
onboarding_completed = false    # 首次运行轻量欢迎引导是否已完成（旧版缺省此字段默认为 true）
diagnostic_logging = false      # 诊断日志开关（默认关闭并脱敏路径；也可设 EDGEWAVE_DIAGNOSTIC=1）

[edge]
side = "left"                   # "left" | "right"
trigger_width_px = 2            # 贴边触发区物理宽度 (px)
vertical_range = [0.16, 0.84]   # 触发区垂直覆盖比例 [上界, 下界]
hover_delay_ms = 100            # 停靠多久后展开 (ms)
auto_hide_delay_ms = 250        # 离开交互区多久后收起 (ms)
cooldown_after_launch_ms = 400  # 启动后防重触发冷却 (ms)
ignore_fullscreen = true        # 全屏游戏/视频自动屏蔽
fullscreen_blacklist = []       # 额外静默进程名，如 ["cs2.exe"]
hotkey = "Alt+Z"                # 全局拼音搜索热键（也可在托盘右键一键开关/录制更换）
hotkey_enabled = false          # 是否启用全局搜索热键

[appearance]
theme = "auto"                  # "auto"（采样触发侧壁纸明暗自适应）| "dark" | "light"
scrim_max_opacity = 0.56        # 贴边最深处羽化幕透明度 (0.2 ~ 0.8)
normalize_icons = true          # 开启图标视觉归一化
icon_style = "liquid_glass"     # "liquid_glass"（超椭圆液态玻璃底座）| "squircle" | "original"
glass_density = "crystal"       # 视觉密度："crystal"（晶莹全常驻）| "balanced"（轻盈）| "minimal"（极简羽化，不做折射抓屏）
glass_reflection = "soft"       # 青音液态玻璃 2.0 反光："crystal"（晶莹）| "soft"（默认，柔和）| "subtle"（微光）
desktop_ambient = false         # 壁纸欣赏模式（纯桌面露出时以无暗幕极简时钟+★常用浮现，托盘可一键开关）
follow_wallpaper_accent = false # 跟随静态/幻灯片/动态壁纸主题色（默认关闭，托盘可一键开启）
wave_max_offset_px = 6.0        # 波浪最大水平弹出距离 (DIP，收敛在字母轨玻璃滑块内)
wave_sigma_px = 46.0            # 波浪高斯扩散半宽 (DIP)
folder_hover_delay_ms = 150     # 悬停文件夹展开延迟 (ms)
exit_lock_ms = 180              # 斜向移出安全通道锁定时长 (ms)

[favorites]
# 右键任意应用可固定到 ★ 常用，并支持上移/下移调序
apps = []

# 手动补充的快捷方式/程序（也可在面板或托盘右键直接选择文件添加）
# [[custom_apps]]
# name = "示例工具"
# path = "D:\\Tools\\demo.exe"

# 首页 ★ 下方的常用弹出文件夹（默认目录运行时通过 Windows KnownFolder 自动解析，兼容 OneDrive 重定向）
[[folders]]
name = "下载"
kind = "directory"
path = "%USERPROFILE%\\Downloads"
max_items = 15

[[folders]]
name = "文档"
kind = "directory"
path = "%USERPROFILE%\\Documents"
max_items = 15

[[folders]]
name = "图片"
kind = "directory"
path = "%USERPROFILE%\\Pictures"
max_items = 15

[filters]
source = "desktop"              # "desktop"（桌面模式）| "apps"/"all"（应用模式）| 兼容 "desktop+uwp" | "start_menu" | "both" | "uwp"
include_uwp = true              # 当 source 含 apps/all/uwp/start_menu/both 时是否扫描微软商店应用
exclude_keywords = [
  "Uninstall", "卸载", "Help", "帮助", "README", "说明",
  "Release Notes", "Documentation", "文档", "Repair", "修复"
]
hidden_apps = []                # 隐藏的应用名

[overrides]
# 按原名覆写展示名或分组字母，例：
# "NetEase Cloud Music" = { display_name = "网易云音乐", letter = "W" }
"#;

pub fn config_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("EdgeWave").join("config.toml")
}

pub fn icon_cache_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("EdgeWave").join("icon-cache")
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
    "trigger_width_px",
    "vertical_range",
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
    "scrim_max_opacity",
    "normalize_icons",
    "icon_style",
    "glass_density",
    "glass_reflection",
    "reduce_motion",
    "desktop_ambient",
    "follow_wallpaper_accent",
    "wave_max_offset_px",
    "wave_sigma_px",
    "folder_hover_delay_ms",
    "exit_lock_ms",
];
const FAVORITES_KEYS: &[&str] = &["apps"];
const CUSTOM_APP_KEYS: &[&str] = &["name", "path"];
const FOLDER_KEYS: &[&str] = &["name", "kind", "path", "app_names", "max_items"];
const FILTERS_KEYS: &[&str] = &["source", "include_uwp", "exclude_keywords", "hidden_apps"];
const OVERRIDE_KEYS: &[&str] = &["display_name", "letter"];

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
    warn_invalid_glass_config(&cfg);
    Ok(cfg)
}

pub fn load_or_create() -> AppConfig {
    let path = config_path();
    load_or_create_at(&path)
}

pub fn load_or_create_at(path: &Path) -> AppConfig {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    load_or_create_at_with_stamp(path, stamp)
}

pub fn load_or_create_at_with_stamp(path: &Path, stamp: u64) -> AppConfig {
    let shown = logger::redact_path(&path.to_string_lossy());
    if !path.exists() {
        if let Some(parent) = path.parent() {
            if let Err(err) = fs::create_dir_all(parent) {
                logger::warn(&format!(
                    "创建配置目录失败 ({}): {err}",
                    logger::redact_path(&parent.to_string_lossy())
                ));
            }
        }
        if let Err(err) = fs::write(path, DEFAULT_CONFIG_TOML) {
            logger::warn(&format!("写入默认配置失败 ({shown}): {err}"));
        } else {
            logger::info(&format!("已自动生成默认配置: {shown}"));
        }
        return toml::from_str(DEFAULT_CONFIG_TOML).unwrap_or_default();
    }

    match fs::read_to_string(path) {
        Ok(content) => match toml::from_str::<AppConfig>(&content) {
            Ok(cfg) => {
                warn_unknown_config_keys(&content);
                warn_invalid_glass_config(&cfg);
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
                let mut fallback: AppConfig = toml::from_str(DEFAULT_CONFIG_TOML).unwrap_or_default();
                fallback.onboarding_completed = true;
                fallback
            }
        },
        Err(err) => {
            logger::error(&format!(
                "读取配置文件失败 ({shown}): {err}；本次仅在内存使用默认配置且未覆盖原文件"
            ));
            let mut fallback: AppConfig = toml::from_str(DEFAULT_CONFIG_TOML).unwrap_or_default();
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
        let _ = file.sync_all();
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

impl AppConfig {
    pub fn is_hotkey_enabled(&self) -> bool {
        // 隐私默认关闭：只有显式写入 true 且键位可解析时才启用；缺字段/None 不注册全局热键。
        self.edge.hotkey_enabled == Some(true) && HotkeySpec::parse(&self.edge.hotkey).is_some()
    }

    pub fn effective_hotkey(&self) -> Option<HotkeySpec> {
        if self.is_hotkey_enabled() {
            HotkeySpec::parse(&self.edge.hotkey)
        } else {
            None
        }
    }

    pub fn hotkey_display_label(&self) -> String {
        HotkeySpec::parse(&self.edge.hotkey)
            .map(|h| h.display_label())
            .unwrap_or_else(|| "Alt+Z".to_string())
    }

    pub fn toggle_hotkey_enabled(&mut self) -> bool {
        if self.is_hotkey_enabled() {
            self.edge.hotkey_enabled = Some(false);
            false
        } else {
            if HotkeySpec::parse(&self.edge.hotkey).is_none() {
                self.edge.hotkey = "Alt+Z".to_string();
            }
            self.edge.hotkey_enabled = Some(true);
            true
        }
    }

    pub fn set_hotkey(&mut self, spec: &HotkeySpec) {
        self.edge.hotkey = spec.display_label();
        self.edge.hotkey_enabled = Some(true);
    }

    pub fn toggle_desktop_ambient(&mut self) -> bool {
        self.appearance.desktop_ambient = !self.appearance.desktop_ambient;
        self.appearance.desktop_ambient
    }

    pub fn toggle_wallpaper_accent(&mut self) -> bool {
        self.appearance.follow_wallpaper_accent = !self.appearance.follow_wallpaper_accent;
        self.appearance.follow_wallpaper_accent
    }

    pub fn set_theme(&mut self, theme: &str) {
        let normalized = match theme.trim().to_ascii_lowercase().as_str() {
            "light" => "light",
            "dark" => "dark",
            _ => "auto",
        };
        self.appearance.theme = normalized.to_string();
    }

    pub fn toggle_ignore_fullscreen(&mut self) -> bool {
        self.edge.ignore_fullscreen = !self.edge.ignore_fullscreen;
        self.edge.ignore_fullscreen
    }

    pub fn resolved_glass_density(&self) -> GlassDensity {
        GlassDensity::from_config(&self.appearance.glass_density)
    }

    pub fn set_glass_density(&mut self, density: GlassDensity) {
        self.appearance.glass_density = density.as_config_str().to_string();
    }

    pub fn resolved_glass_reflection(&self) -> GlassReflection {
        GlassReflection::from_config(&self.appearance.glass_reflection)
    }

    pub fn set_glass_reflection(&mut self, reflection: GlassReflection) {
        self.appearance.glass_reflection = reflection.as_config_str().to_string();
    }

    pub fn resolved_icon_style(&self) -> IconStyle {
        IconStyle::from_config(&self.appearance.icon_style, self.appearance.normalize_icons)
    }

    pub fn toggle_liquid_glass_icons(&mut self) -> bool {
        if self.resolved_icon_style() == IconStyle::LiquidGlass {
            self.appearance.normalize_icons = true;
            self.appearance.icon_style = "squircle".to_string();
            false
        } else {
            self.appearance.normalize_icons = true;
            self.appearance.icon_style = "liquid_glass".to_string();
            true
        }
    }

    pub fn source_preset(&self) -> Option<SourcePreset> {
        let src = self.filters.source.trim().to_ascii_lowercase();
        match src.as_str() {
            "" | "desktop" => Some(SourcePreset::Desktop),
            "apps" | "all" => Some(SourcePreset::Apps),
            _ => None,
        }
    }

    pub fn set_source_preset(&mut self, preset: SourcePreset) {
        match preset {
            SourcePreset::Desktop => {
                self.filters.source = "desktop".to_string();
            }
            SourcePreset::Apps => {
                self.filters.source = "apps".to_string();
                self.filters.include_uwp = true;
            }
        }
    }

    pub fn should_scan_desktop(&self) -> bool {
        let src = self.filters.source.trim().to_ascii_lowercase();
        matches!(
            src.as_str(),
            "" | "desktop" | "desktop+uwp" | "desktop_uwp" | "both" | "apps" | "all"
        )
    }

    pub fn should_scan_start_menu(&self) -> bool {
        let src = self.filters.source.trim().to_ascii_lowercase();
        matches!(src.as_str(), "start_menu" | "both" | "apps" | "all")
    }

    /// 当 `source = "desktop"` 时保持桌面纯净不混入商店应用；
    /// 当 `source` 为 `"apps"` / `"all"` / `"desktop+uwp"` / `"desktop_uwp"` / `"start_menu"` / `"both"` 且 `include_uwp = true`，或 `source = "uwp"` 时扫描 UWP。
    pub fn should_scan_uwp(&self) -> bool {
        let src = self.filters.source.trim().to_ascii_lowercase();
        match src.as_str() {
            "uwp" => true,
            "apps" | "all" | "desktop+uwp" | "desktop_uwp" | "start_menu" | "both" => {
                self.filters.include_uwp
            }
            _ => false,
        }
    }

    /// 托盘一键切换“包含微软商店应用 (UWP)”：返回切换后的启用状态。
    pub fn toggle_uwp_source(&mut self) -> bool {
        if self.should_scan_uwp() {
            let src = self.filters.source.trim().to_ascii_lowercase();
            if src == "desktop+uwp" || src == "desktop_uwp" || src == "uwp" {
                self.filters.source = "desktop".to_string();
            } else {
                self.filters.include_uwp = false;
            }
            false
        } else {
            let src = self.filters.source.trim().to_ascii_lowercase();
            if src.is_empty() || src == "desktop" {
                self.filters.source = "desktop+uwp".to_string();
            }
            self.filters.include_uwp = true;
            true
        }
    }

    pub fn is_excluded(&self, name: &str) -> bool {
        let lower = name.to_lowercase();
        self.filters
            .exclude_keywords
            .iter()
            .any(|kw| !kw.is_empty() && lower.contains(&kw.to_lowercase()))
    }

    pub fn is_hidden(&self, name: &str) -> bool {
        self.filters
            .hidden_apps
            .iter()
            .any(|h| h.eq_ignore_ascii_case(name))
    }

    pub fn hidden_apps(&self) -> &[String] {
        &self.filters.hidden_apps
    }

    pub fn hide_app(&mut self, name: &str) -> bool {
        let trimmed = name.trim();
        if trimmed.is_empty() || self.is_hidden(trimmed) {
            return false;
        }
        self.filters.hidden_apps.push(trimmed.to_string());
        true
    }

    pub fn unhide_app(&mut self, name: &str) -> bool {
        let before = self.filters.hidden_apps.len();
        self.filters
            .hidden_apps
            .retain(|h| !h.eq_ignore_ascii_case(name.trim()));
        self.filters.hidden_apps.len() != before
    }

    pub fn clear_hidden_apps(&mut self) -> usize {
        let count = self.filters.hidden_apps.len();
        self.filters.hidden_apps.clear();
        count
    }

    pub fn toggle_favorite(&mut self, name: &str) -> bool {
        if let Some(pos) = self
            .favorites
            .apps
            .iter()
            .position(|a| a.eq_ignore_ascii_case(name))
        {
            self.favorites.apps.remove(pos);
            false
        } else {
            self.favorites.apps.push(name.to_string());
            true
        }
    }

    pub fn move_favorite_up(&mut self, name: &str) -> bool {
        let Some(pos) = self
            .favorites
            .apps
            .iter()
            .position(|a| a.eq_ignore_ascii_case(name.trim()))
        else {
            return false;
        };
        if pos == 0 {
            return false;
        }
        self.favorites.apps.swap(pos, pos - 1);
        true
    }

    pub fn move_favorite_down(&mut self, name: &str) -> bool {
        let Some(pos) = self
            .favorites
            .apps
            .iter()
            .position(|a| a.eq_ignore_ascii_case(name.trim()))
        else {
            return false;
        };
        if pos + 1 >= self.favorites.apps.len() {
            return false;
        }
        self.favorites.apps.swap(pos, pos + 1);
        true
    }

    pub fn add_custom_app(&mut self, name: String, path: String, pin_to_favorites: bool) {
        if !self
            .custom_apps
            .iter()
            .any(|c| c.path.eq_ignore_ascii_case(&path))
        {
            self.custom_apps.push(CustomAppConfig {
                name: name.clone(),
                path,
            });
        }
        if pin_to_favorites
            && !self
                .favorites
                .apps
                .iter()
                .any(|f| f.eq_ignore_ascii_case(&name))
        {
            self.favorites.apps.push(name);
        }
    }

    pub fn remove_custom_app(&mut self, target_path: &str, name: &str) -> bool {
        let before = self.custom_apps.len();
        self.custom_apps.retain(|c| {
            let expanded = expand_env_vars(&c.path);
            !expanded.eq_ignore_ascii_case(target_path) && !c.path.eq_ignore_ascii_case(target_path)
        });
        let removed = self.custom_apps.len() != before;
        if removed {
            self.favorites.apps.retain(|f| !f.eq_ignore_ascii_case(name));
        }
        removed
    }

    pub fn remove_custom_app_at(&mut self, idx: usize) -> Option<String> {
        if idx >= self.custom_apps.len() {
            return None;
        }
        let removed = self.custom_apps.remove(idx);
        let raw_name = removed.name.trim();
        let display_name = if raw_name.is_empty() {
            custom_app_display_name(&removed)
        } else {
            raw_name.to_string()
        };
        if !raw_name.is_empty()
            && !self
                .custom_apps
                .iter()
                .any(|c| c.name.trim().eq_ignore_ascii_case(raw_name))
        {
            self.favorites
                .apps
                .retain(|f| !f.trim().eq_ignore_ascii_case(raw_name));
        }
        Some(display_name)
    }

    pub fn add_custom_folder(&mut self, name: String, path: String) -> bool {
        let trimmed_path = path.trim();
        if trimmed_path.is_empty() {
            return false;
        }
        let target_expanded = expand_env_vars(trimmed_path);
        let exists = self.folders.iter().any(|f| {
            f.path.as_deref().is_some_and(|p| {
                expand_env_vars(p).eq_ignore_ascii_case(&target_expanded)
                    || p.eq_ignore_ascii_case(trimmed_path)
            })
        });
        if exists {
            return false;
        }
        let final_name = if name.trim().is_empty() {
            Path::new(&target_expanded)
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| target_expanded.clone())
        } else {
            name.trim().to_string()
        };
        self.folders.push(FolderConfig {
            name: final_name,
            kind: "directory".to_string(),
            path: Some(trimmed_path.to_string()),
            app_names: Vec::new(),
            max_items: 15,
        });
        true
    }

    pub fn remove_folder_by_id(&mut self, folder_id: &str) -> bool {
        if let Some(pos) = self
            .folders
            .iter()
            .position(|f| folder_config_id(f) == folder_id)
        {
            self.folders.remove(pos);
            true
        } else {
            false
        }
    }

    pub fn move_folder_by_id(&mut self, folder_id: &str, delta: isize) -> bool {
        let Some(pos) = self
            .folders
            .iter()
            .position(|f| folder_config_id(f) == folder_id)
        else {
            return false;
        };
        let target = pos as isize + delta;
        if target < 0 || (target as usize) >= self.folders.len() {
            return false;
        }
        self.folders.swap(pos, target as usize);
        true
    }

    pub fn resolved_folders(&self) -> Vec<FolderSpec> {
        self.folders
            .iter()
            .map(|f| {
                let kind = if f.kind.eq_ignore_ascii_case("app_group") {
                    FolderKind::AppGroup
                } else {
                    FolderKind::Directory
                };
                let expanded_path = f.path.as_deref().map(expand_env_vars);
                FolderSpec {
                    id: folder_config_id(f),
                    name: f.name.clone(),
                    kind,
                    path: expanded_path,
                    app_names: f.app_names.clone(),
                    max_items: if f.max_items == 0 { 15 } else { f.max_items },
                }
            })
            .collect()
    }
}

pub fn custom_app_display_name(entry: &CustomAppConfig) -> String {
    let trimmed = entry.name.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    let raw_path = entry.path.trim();
    if raw_path.is_empty() {
        return "未命名快捷方式".to_string();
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
    let expanded = expand_env_vars(raw_path);
    let path = Path::new(&expanded);
    path.file_stem()
        .or_else(|| path.file_name())
        .map(|s| s.to_string_lossy().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "未命名快捷方式".to_string())
}

fn folder_config_id(f: &FolderConfig) -> String {
    let expanded_path = f.path.as_deref().map(expand_env_vars);
    let id_src = format!(
        "{}|{}|{}",
        f.name,
        f.kind,
        expanded_path.as_deref().unwrap_or("")
    );
    fnv1a64_hex(&id_src)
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
                "edgewave_cfg_test_{tag}_{}_{stamp}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).expect("创建临时配置测试目录失败");
            Self(dir)
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn default_toml_parses_cleanly() {
        let cfg: AppConfig = toml::from_str(DEFAULT_CONFIG_TOML).expect("默认配置必须可解析");
        assert_eq!(cfg.config_version, CURRENT_CONFIG_VERSION);
        assert!(!cfg.onboarding_completed);
        assert!(!cfg.diagnostic_logging);
        assert!(cfg.favorites.apps.is_empty());
        assert_eq!(cfg.edge.side, "left");
        assert_eq!(cfg.filters.source, "desktop");
        assert_eq!(cfg.source_preset(), Some(SourcePreset::Desktop));
        assert!(cfg.should_scan_desktop());
        assert!(!cfg.should_scan_uwp());
        assert!(cfg.appearance.normalize_icons);
        assert_eq!(cfg.appearance.glass_density, "crystal");
        assert_eq!(cfg.resolved_glass_density(), GlassDensity::Crystal);
        assert_eq!(cfg.appearance.glass_reflection, "soft");
        assert_eq!(cfg.resolved_glass_reflection(), GlassReflection::Soft);
        assert!(!cfg.appearance.follow_wallpaper_accent);
        assert_eq!(cfg.resolved_icon_style(), IconStyle::LiquidGlass);
        assert!((cfg.appearance.wave_max_offset_px - 6.0).abs() < 0.001);
        assert_eq!(cfg.folders.len(), 3);
        assert!(cfg.folders.iter().all(|f| f.name != "桌面"));
        assert!(!cfg.filters.exclude_keywords.is_empty());
    }

    #[test]
    fn partial_toml_fills_defaults() {
        let raw = r#"
[edge]
side = "right"
"#;
        let cfg: AppConfig = toml::from_str(raw).expect("缺省配置应自动补齐");
        assert_eq!(cfg.config_version, CURRENT_CONFIG_VERSION);
        assert!(cfg.onboarding_completed);
        assert!(cfg.favorites.apps.is_empty());
        assert!(!cfg.diagnostic_logging);
        assert_eq!(cfg.edge.side, "right");
        assert_eq!(cfg.edge.hover_delay_ms, 100);
        assert_eq!(cfg.filters.source, "desktop");
        assert_eq!(cfg.appearance.glass_density, "crystal");
        assert_eq!(cfg.resolved_glass_density(), GlassDensity::Crystal);
        assert_eq!(cfg.appearance.glass_reflection, "soft");
        assert_eq!(cfg.resolved_glass_reflection(), GlassReflection::Soft);
        assert!(!cfg.appearance.follow_wallpaper_accent);
        assert!((cfg.appearance.scrim_max_opacity - 0.56).abs() < 0.001);
        assert!(cfg.filters.include_uwp);
    }

    #[test]
    fn hotkey_defaults_closed_for_empty_partial_and_missing_field() {
        let empty: AppConfig = toml::from_str("").expect("空配置应可解析");
        assert!(!empty.is_hotkey_enabled());
        assert!(empty.effective_hotkey().is_none());

        let only_edge: AppConfig =
            toml::from_str("[edge]\nside = \"right\"\n").expect("只有 [edge] 的部分配置应可解析");
        assert!(!only_edge.is_hotkey_enabled());
        assert!(only_edge.effective_hotkey().is_none());

        let missing_field: AppConfig = toml::from_str(
            r#"
[edge]
side = "left"
hotkey = "Alt+Z"
"#,
        )
        .expect("缺 hotkey_enabled 的旧配置应可解析");
        assert_eq!(missing_field.edge.hotkey_enabled, None);
        assert!(!missing_field.is_hotkey_enabled());
        assert!(missing_field.effective_hotkey().is_none());

        let explicit_true: AppConfig =
            toml::from_str("[edge]\nhotkey = \"Alt+Z\"\nhotkey_enabled = true\n")
                .expect("显式启用配置应可解析");
        assert!(explicit_true.is_hotkey_enabled());
        assert!(explicit_true.effective_hotkey().is_some());

        let explicit_false: AppConfig =
            toml::from_str("[edge]\nhotkey = \"Alt+Z\"\nhotkey_enabled = false\n")
                .expect("显式关闭配置应可解析");
        assert!(!explicit_false.is_hotkey_enabled());
        assert!(explicit_false.effective_hotkey().is_none());
    }

    #[test]
    fn hotkey_tray_toggle_treats_none_as_off_and_requires_valid_spec() {
        let mut cfg: AppConfig =
            toml::from_str("[edge]\nhotkey = \"Alt+Z\"\n").expect("缺字段配置应可解析");
        assert!(!cfg.is_hotkey_enabled());

        assert!(cfg.toggle_hotkey_enabled());
        assert_eq!(cfg.edge.hotkey_enabled, Some(true));
        assert!(cfg.is_hotkey_enabled());
        assert!(!cfg.toggle_hotkey_enabled());
        assert_eq!(cfg.edge.hotkey_enabled, Some(false));
        assert!(!cfg.is_hotkey_enabled());

        let invalid_enabled: AppConfig =
            toml::from_str("[edge]\nhotkey = \"Invalid\"\nhotkey_enabled = true\n")
                .expect("非法键位仍应可解析");
        assert!(!invalid_enabled.is_hotkey_enabled());
        assert!(invalid_enabled.effective_hotkey().is_none());
    }

    #[test]
    fn glass_density_defaults_for_legacy_and_decouples_from_reflection() {
        let legacy = r#"
[appearance]
glass_reflection = "soft"
"#;
        let mut cfg: AppConfig = toml::from_str(legacy).expect("缺省密度字段的旧配置必须兼容");
        assert_eq!(cfg.resolved_glass_density(), GlassDensity::Crystal);
        assert_eq!(cfg.resolved_glass_reflection(), GlassReflection::Soft);

        for (raw, expected) in [
            ("minimal", GlassDensity::Minimal),
            ("BALANCED", GlassDensity::Balanced),
            ("crystal", GlassDensity::Crystal),
            ("invalid", GlassDensity::Minimal),
            ("minmal", GlassDensity::Minimal),
            ("", GlassDensity::Minimal),
        ] {
            cfg.appearance.glass_density = raw.to_string();
            assert_eq!(cfg.resolved_glass_density(), expected);
        }

        cfg.set_glass_density(GlassDensity::Minimal);
        assert_eq!(cfg.resolved_glass_reflection(), GlassReflection::Soft);
        cfg.set_glass_reflection(GlassReflection::Subtle);
        assert_eq!(cfg.resolved_glass_density(), GlassDensity::Minimal);

        let serialized = toml::to_string_pretty(&cfg).expect("序列化必须成功");
        let reparsed: AppConfig = toml::from_str(&serialized).expect("反序列化必须成功");
        assert_eq!(reparsed.appearance.glass_density, "minimal");
        assert_eq!(reparsed.resolved_glass_density(), GlassDensity::Minimal);
        assert_eq!(reparsed.appearance.glass_reflection, "subtle");
        assert_eq!(reparsed.resolved_glass_reflection(), GlassReflection::Subtle);

        cfg.set_glass_density(GlassDensity::Balanced);
        assert_eq!(cfg.resolved_glass_density(), GlassDensity::Balanced);
        assert_eq!(cfg.resolved_glass_reflection(), GlassReflection::Subtle);
    }

    #[test]
    fn invalid_glass_values_in_toml_fall_back_to_privacy_safe_defaults() {
        for raw_density in ["minmal", "", "   ", "Cristal"] {
            let raw = format!("[appearance]\nglass_density = \"{raw_density}\"\n");
            let cfg: AppConfig = toml::from_str(&raw).expect("非法密度值不应阻止配置解析");
            let density = cfg.resolved_glass_density();
            assert_eq!(density, GlassDensity::Minimal, "raw={raw_density:?}");
            assert!(!density.allows_backdrop_capture(), "raw={raw_density:?}");
        }

        let valid_case: AppConfig = toml::from_str("[appearance]\nglass_density = \"Minimal\"\n")
            .expect("大小写不同的合法档位应可解析");
        assert_eq!(valid_case.resolved_glass_density(), GlassDensity::Minimal);
        let valid_balanced: AppConfig =
            toml::from_str("[appearance]\nglass_density = \"BALANCED\"\n").unwrap();
        assert_eq!(valid_balanced.resolved_glass_density(), GlassDensity::Balanced);

        let bad_reflection: AppConfig =
            toml::from_str("[appearance]\nglass_reflection = \"shiny\"\n")
                .expect("非法反光值不应阻止配置解析");
        assert_eq!(bad_reflection.resolved_glass_reflection(), GlassReflection::Soft);
        assert_eq!(invalid_glass_config_warnings(&bad_reflection).len(), 1);

        let both_bad: AppConfig = toml::from_str(
            "[appearance]\nglass_density = \"minmal\"\nglass_reflection = \"shiny\"\n",
        )
        .expect("两项非法玻璃配置仍应可解析");
        let warns = invalid_glass_config_warnings(&both_bad);
        assert_eq!(warns.len(), 2, "每次加载每项最多生成一条告警");
        assert!(warns[0].contains("glass_density") && !warns[0].contains("minmal"));
        assert!(warns[1].contains("glass_reflection") && !warns[1].contains("shiny"));

        assert!(invalid_glass_config_warnings(&AppConfig::default()).is_empty());
    }

    #[test]
    fn unknown_config_keys_are_reported_by_name_only() {
        assert_eq!(
            find_unknown_config_keys(DEFAULT_CONFIG_TOML).expect("默认模板应可解析"),
            Vec::<String>::new()
        );

        let raw = r#"
[appearance]
theme = "dark"
glass_density = "crystal"
glass_densit = "minimal"

[favourite]
apps = []

[[folders]]
name = "文档"
path = 'C:\Users\Alice\Private'
max_item = 3
"#;
        let unknown = find_unknown_config_keys(raw).expect("原始 TOML 键名应可遍历");
        assert_eq!(
            unknown,
            vec![
                "favourite".to_string(),
                "appearance.glass_densit".to_string(),
                "folders[].max_item".to_string(),
            ]
        );
        assert!(unknown
            .iter()
            .all(|key| !key.contains("Alice") && !key.contains("Private") && !key.contains("minimal")));

        assert!(find_unknown_config_keys("[appearance\nbroken").is_none());
    }

    #[test]
    fn startup_unknown_key_warns_without_blocking_or_rewriting_config() {
        let dir = TempDirGuard::new("unknown_key");
        let path = dir.0.join("config.toml");
        let body = r#"
[appearance]
theme = "dark"
glass_densit = "minimal"
"#;
        fs::write(&path, body).unwrap();

        let cfg = load_or_create_at_with_stamp(&path, 1_700_000_000);
        // 不启用 deny_unknown_fields：其余设置照常生效，写错的键被忽略（密度仍为默认 crystal），
        // 由启动校验逐个写 WARN 提示用户；配置文件保持原样且不产生备份/临时文件。
        assert_eq!(cfg.appearance.theme, "dark");
        assert_eq!(cfg.resolved_glass_density(), GlassDensity::Crystal);
        assert_eq!(fs::read_to_string(&path).unwrap(), body);
        assert_eq!(
            find_unknown_config_keys(body).unwrap(),
            vec!["appearance.glass_densit".to_string()]
        );
        assert!(!dir.0.join("config.toml.bak").exists());
        assert!(!dir.0.join("config.toml.tmp").exists());
        assert!(!dir.0.join("config.toml.broken.1700000000").exists());
    }

    #[test]
    fn set_theme_normalizes_and_toggle_ignore_fullscreen_flips() {
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.appearance.theme, "auto");
        assert!(cfg.edge.ignore_fullscreen);

        for (raw, expected) in [
            ("LIGHT", "light"),
            ("  dark ", "dark"),
            ("auto", "auto"),
            ("unknown", "auto"),
            ("", "auto"),
        ] {
            cfg.set_theme(raw);
            assert_eq!(cfg.appearance.theme, expected, "raw={raw:?}");
        }

        assert!(!cfg.toggle_ignore_fullscreen());
        assert!(!cfg.edge.ignore_fullscreen);
        assert!(cfg.toggle_ignore_fullscreen());
        assert!(cfg.edge.ignore_fullscreen);
    }

    #[test]
    fn move_favorite_up_and_down_respect_bounds() {
        let mut cfg = AppConfig::default();
        assert!(cfg.favorites.apps.is_empty());
        cfg.favorites.apps = vec!["甲".to_string(), "乙".to_string(), "丙".to_string()];

        assert!(!cfg.move_favorite_up("甲"));
        assert!(!cfg.move_favorite_down("丙"));
        assert!(!cfg.move_favorite_up("不存在"));
        assert!(cfg.move_favorite_up("乙"));
        assert_eq!(cfg.favorites.apps, vec!["乙", "甲", "丙"]);
        assert!(cfg.move_favorite_down("乙"));
        assert_eq!(cfg.favorites.apps, vec!["甲", "乙", "丙"]);
        assert!(cfg.move_favorite_down("乙"));
        assert_eq!(cfg.favorites.apps, vec!["甲", "丙", "乙"]);
    }

    #[test]
    fn source_presets_and_legacy_values_are_compatible() {
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.source_preset(), Some(SourcePreset::Desktop));
        assert!(cfg.should_scan_desktop());
        assert!(!cfg.should_scan_start_menu());
        assert!(!cfg.should_scan_uwp());

        cfg.set_source_preset(SourcePreset::Apps);
        assert_eq!(cfg.source_preset(), Some(SourcePreset::Apps));
        assert!(cfg.should_scan_desktop());
        assert!(cfg.should_scan_start_menu());
        assert!(cfg.should_scan_uwp());

        cfg.filters.source = "all".to_string();
        assert_eq!(cfg.source_preset(), Some(SourcePreset::Apps));
        assert!(cfg.should_scan_desktop());
        assert!(cfg.should_scan_start_menu());
        assert!(cfg.should_scan_uwp());

        for legacy in ["desktop+uwp", "desktop_uwp", "start_menu", "both", "uwp"] {
            cfg.filters.source = legacy.to_string();
            cfg.filters.include_uwp = true;
            assert!(cfg.should_scan_uwp(), "legacy source={legacy}");
        }
        cfg.filters.source = "both".to_string();
        assert!(cfg.should_scan_desktop());
        assert!(cfg.should_scan_start_menu());
        cfg.filters.source = "start_menu".to_string();
        assert!(!cfg.should_scan_desktop());
        assert!(cfg.should_scan_start_menu());
    }

    #[test]
    fn hide_unhide_and_clear_hidden_apps_roundtrip() {
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.config_version, CURRENT_CONFIG_VERSION);
        assert!(!cfg.hide_app("   "));
        assert!(cfg.hide_app("微信"));
        assert!(!cfg.hide_app("微信"));
        assert!(cfg.hide_app("Steam"));
        assert!(!cfg.hide_app("steam"));
        assert!(cfg.is_hidden("STEAM"));
        assert_eq!(cfg.hidden_apps().len(), 2);

        let serialized = toml::to_string_pretty(&cfg).expect("序列化必须成功");
        let reparsed: AppConfig = toml::from_str(&serialized).expect("反序列化必须成功");
        assert_eq!(reparsed.config_version, CURRENT_CONFIG_VERSION);
        assert_eq!(reparsed.hidden_apps(), &["微信", "Steam"]);

        assert!(cfg.unhide_app("steam"));
        assert!(!cfg.is_hidden("Steam"));
        assert_eq!(cfg.hidden_apps(), &["微信"]);
        assert_eq!(cfg.clear_hidden_apps(), 1);
        assert!(cfg.hidden_apps().is_empty());
    }

    #[test]
    fn broken_config_is_backed_up_and_not_overwritten() {
        let dir = TempDirGuard::new("broken");
        let path = dir.0.join("config.toml");
        let broken_body = "[edge\nside = broken";
        fs::write(&path, broken_body).unwrap();

        let cfg = load_or_create_at_with_stamp(&path, 1_700_000_000);
        assert_eq!(cfg.config_version, CURRENT_CONFIG_VERSION);
        assert_eq!(fs::read_to_string(&path).unwrap(), broken_body);

        let bak1 = dir.0.join("config.toml.broken.1700000000");
        assert_eq!(fs::read_to_string(&bak1).unwrap(), broken_body);

        // 同时间戳二次恢复不应覆盖已存在的损坏备份
        let _ = load_or_create_at_with_stamp(&path, 1_700_000_000);
        let bak2 = dir.0.join("config.toml.broken.1700000000.1");
        assert_eq!(fs::read_to_string(&bak2).unwrap(), broken_body);
    }

    #[test]
    fn try_load_at_fails_without_modifying_broken_file() {
        let dir = TempDirGuard::new("reload");
        let path = dir.0.join("config.toml");
        let broken_body = "[edge\nside = \"left\"";
        fs::write(&path, broken_body).unwrap();

        assert!(try_load_at(&path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), broken_body);
        assert!(!dir.0.join("config.toml.bak").exists());
    }

    #[test]
    fn save_config_creates_bak_and_preserves_original_on_replace_failure() {
        let dir = TempDirGuard::new("save");
        let path = dir.0.join("config.toml");
        let mut original = AppConfig::default();
        original.edge.side = "left".to_string();
        save_config_at(&path, &original).unwrap();
        let original_text = fs::read_to_string(&path).unwrap();

        let mut next = original.clone();
        next.edge.side = "right".to_string();
        let res = save_config_with_replace(&path, &next, |_tmp, _dst| {
            Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "simulated lock",
            ))
        });
        assert!(res.is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), original_text);
        assert_eq!(
            fs::read_to_string(dir.0.join("config.toml.bak")).unwrap(),
            original_text
        );
        assert!(!dir.0.join("config.toml.tmp").exists());

        save_config_at(&path, &next).unwrap();
        let reloaded = try_load_at(&path).unwrap();
        assert_eq!(reloaded.edge.side, "right");
        assert_eq!(
            fs::read_to_string(dir.0.join("config.toml.bak")).unwrap(),
            original_text
        );
    }

    #[test]
    fn uwp_source_toggle_preserves_desktop_cleanliness() {
        let mut cfg = AppConfig::default();
        assert!(!cfg.should_scan_uwp());
        assert!(cfg.toggle_uwp_source());
        assert_eq!(cfg.filters.source, "desktop+uwp");
        assert!(cfg.should_scan_desktop());
        assert!(cfg.should_scan_uwp());
        assert!(!cfg.toggle_uwp_source());
        assert_eq!(cfg.filters.source, "desktop");
        assert!(!cfg.should_scan_uwp());
    }

    #[test]
    fn expand_env_vars_replaces_known_and_keeps_unknown() {
        let out = expand_env_vars_with(r"%USERPROFILE%\Desktop\%UNKNOWN%\a%b", |k| {
            if k.eq_ignore_ascii_case("USERPROFILE") {
                Some(r"C:\Users\Test".to_string())
            } else {
                None
            }
        });
        assert_eq!(out, r"C:\Users\Test\Desktop\%UNKNOWN%\a%b");
    }

    #[test]
    fn exclude_keyword_match_is_case_insensitive() {
        let cfg: AppConfig = toml::from_str(DEFAULT_CONFIG_TOML).unwrap();
        assert!(cfg.is_excluded("卸载 微信"));
        assert!(cfg.is_excluded("Foo UNINSTALL Tool"));
        assert!(!cfg.is_excluded("Visual Studio Code"));
    }

    #[test]
    fn custom_app_and_favorite_roundtrip_works() {
        let mut cfg = AppConfig::default();
        cfg.add_custom_app("笔记工具".to_string(), r"D:\Tools\note.exe".to_string(), true);
        assert_eq!(cfg.custom_apps.len(), 1);
        assert!(cfg.favorites.apps.iter().any(|f| f == "笔记工具"));
        assert!(!cfg.toggle_favorite("笔记工具"));
        assert!(cfg.toggle_favorite("笔记工具"));
        assert!(cfg.remove_custom_app(r"D:\Tools\note.exe", "笔记工具"));
        assert!(cfg.custom_apps.is_empty());
        assert!(!cfg.favorites.apps.iter().any(|f| f == "笔记工具"));
    }

    #[test]
    fn remove_custom_app_at_handles_favorites_duplicates_and_bounds() {
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.remove_custom_app_at(0), None);

        cfg.add_custom_app("甲工具".to_string(), r"D:\Tools\a.exe".to_string(), true);
        cfg.add_custom_app("同名工具".to_string(), r"D:\Tools\one.exe".to_string(), true);
        cfg.add_custom_app("同名工具".to_string(), r"D:\Tools\two.exe".to_string(), false);
        cfg.add_custom_app("   ".to_string(), r"C:\Users\Demo\App\only_stem.exe".to_string(), false);
        cfg.favorites.apps.push("only_stem".to_string());
        cfg.favorites.apps.push("未命名快捷方式".to_string());

        assert_eq!(cfg.remove_custom_app_at(99), None);

        // 移除唯一同名项：同步清理 favorites.apps。
        assert_eq!(cfg.remove_custom_app_at(0).as_deref(), Some("甲工具"));
        assert!(!cfg.favorites.apps.iter().any(|f| f == "甲工具"));

        // 同名不同路径：按索引移除第一条，不误删第二条，且保留 favorites.apps 中的同名项。
        assert_eq!(cfg.remove_custom_app_at(0).as_deref(), Some("同名工具"));
        assert_eq!(cfg.custom_apps.len(), 2);
        assert_eq!(cfg.custom_apps[0].path, r"D:\Tools\two.exe");
        assert!(cfg.favorites.apps.iter().any(|f| f == "同名工具"));

        // 移除最后一条同名项：此时同步清理 favorites.apps。
        assert_eq!(cfg.remove_custom_app_at(0).as_deref(), Some("同名工具"));
        assert!(!cfg.favorites.apps.iter().any(|f| f == "同名工具"));

        // 空名称项：仅返回文件名 stem（不返回完整路径），且不按空名误删 favorites.apps。
        assert_eq!(cfg.remove_custom_app_at(0).as_deref(), Some("only_stem"));
        assert!(cfg.custom_apps.is_empty());
        assert!(cfg.favorites.apps.iter().any(|f| f == "only_stem"));
        assert!(cfg.favorites.apps.iter().any(|f| f == "未命名快捷方式"));
        assert_eq!(
            custom_app_display_name(&CustomAppConfig {
                name: String::new(),
                path: String::new(),
            }),
            "未命名快捷方式"
        );
    }

    #[test]
    fn custom_folder_add_move_remove_roundtrip() {
        let mut cfg: AppConfig = toml::from_str(DEFAULT_CONFIG_TOML).unwrap();
        assert!(cfg.add_custom_folder("项目".to_string(), r"D:\Projects".to_string()));
        assert!(!cfg.add_custom_folder("项目重复".to_string(), r"d:\projects".to_string()));
        assert_eq!(cfg.folders.len(), 4);

        let proj_id = cfg
            .resolved_folders()
            .into_iter()
            .find(|f| f.name == "项目")
            .unwrap()
            .id;
        assert!(cfg.move_folder_by_id(&proj_id, -1));
        assert_eq!(cfg.folders[2].name, "项目");
        assert!(cfg.move_folder_by_id(&proj_id, 1));
        assert_eq!(cfg.folders[3].name, "项目");
        assert!(cfg.remove_folder_by_id(&proj_id));
        assert_eq!(cfg.folders.len(), 3);
    }
}
