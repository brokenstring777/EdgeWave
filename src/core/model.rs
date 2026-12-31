use crate::core::config::AppConfig;
use crate::core::icon_normalize::IconStyle;
use crate::core::music::MusicSnapshot;
use crate::core::power_mode::SystemPowerSnapshot;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AppKind {
    Shortcut,
    Exe,
    File,
    Uwp,
    Uri,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub kind: AppKind,
    pub target: String,
    pub letter: String,
    pub pinyin_full: String,
    pub pinyin_initials: String,
    /// 自定义搜索别名（来自 overrides，兼容原名与 display_name 键，已规范化去重）。
    pub aliases: Vec<String>,
    pub icon_path: Option<String>,
    pub is_favorite: bool,
    pub is_custom: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderKind {
    Directory,
    AppGroup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FolderSort {
    #[default]
    Modified,
    Name,
}

impl FolderSort {
    pub fn parse(s: &str) -> Self {
        if s.trim().eq_ignore_ascii_case("name") {
            Self::Name
        } else {
            Self::Modified
        }
    }

    pub fn as_config_str(self) -> &'static str {
        match self {
            Self::Modified => "modified",
            Self::Name => "name",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Modified => Self::Name,
            Self::Name => Self::Modified,
        }
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct FolderSpec {
    pub id: String,
    pub name: String,
    pub kind: FolderKind,
    pub path: Option<String>,
    pub app_names: Vec<String>,
    pub max_items: usize,
    pub sort_by: FolderSort,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct FolderItem {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub file_size: u64,
    pub modified_ts: i64,
    pub icon_path: Option<String>,
}

/// 后台线程预解码的 Premultiplied BGRA 图标像素，上传 GPU 时零磁盘 IO、零 PNG 解码。
#[derive(Debug, Clone)]
pub struct DecodedIcon {
    pub width: u32,
    pub height: u32,
    pub premul_bgra: Vec<u8>,
}

/// 自定义快捷方式 2.0 附加启动选项（独立存于快照映射，避免侵入 `AppEntry` 构造器）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustomLaunchOptions {
    pub args: Option<String>,
    pub working_dir: Option<String>,
    pub run_as_admin: bool,
}

impl CustomLaunchOptions {
    pub fn has_custom_behavior(&self) -> bool {
        self.args.is_some() || self.working_dir.is_some() || self.run_as_admin
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct LauncherSnapshot {
    pub favorites: Vec<AppEntry>,
    pub folders: Vec<FolderSpec>,
    pub groups: BTreeMap<String, Vec<AppEntry>>,
    pub predecoded_icons: HashMap<String, DecodedIcon>,
    /// 可切窗应用键缓存（键为 `AppEntry.id`，值为经 `normalize_exe_path_key` 规范化的 `.exe` 路径）。
    pub switch_exe_keys: HashMap<String, String>,
    /// 自定义快捷方式扩展启动参数、工作目录与默认提权缓存（键为 `AppEntry.id`）。
    pub custom_launch_options: HashMap<String, CustomLaunchOptions>,
    pub total_apps: usize,
    pub uwp_count: usize,
    pub icon_cache_hits: usize,
    pub icon_extracted: usize,
    pub icon_failed: usize,
}

impl LauncherSnapshot {
    pub fn preview_apps(&self, limit: usize) -> Vec<AppEntry> {
        let mut out = Vec::with_capacity(limit);
        let mut seen = std::collections::HashSet::new();

        for app in &self.favorites {
            if out.len() >= limit {
                return out;
            }
            if seen.insert(app.id.clone()) {
                out.push(app.clone());
            }
        }

        for letter in ALL_LETTERS {
            if let Some(entries) = self.groups.get(*letter) {
                for app in entries {
                    if out.len() >= limit {
                        return out;
                    }
                    if seen.insert(app.id.clone()) {
                        out.push(app.clone());
                    }
                }
            }
        }
        out
    }

    /// 返回去重后的完整应用列表（★ 常用优先，其次按 A-Z/# 顺序），供拼音搜索使用。
    pub fn all_apps_flat(&self) -> Vec<AppEntry> {
        let mut out = Vec::with_capacity(self.total_apps);
        let mut seen = std::collections::HashSet::new();

        for app in &self.favorites {
            if seen.insert(app.id.clone()) {
                out.push(app.clone());
            }
        }
        for letter in ALL_LETTERS {
            if let Some(entries) = self.groups.get(*letter) {
                for app in entries {
                    if seen.insert(app.id.clone()) {
                        out.push(app.clone());
                    }
                }
            }
        }
        out
    }
}

/// 稳定显示器键：优先由规范化 GDI 设备名的非零 FNV-1a 64 位哈希构成（分辨率微变时不漂移），
/// 无设备名时（例如纯逻辑单测）回退物理像素矩形。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MonitorKey {
    DeviceHash(u64),
    Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    },
}

impl MonitorKey {
    pub const fn from_device_hash_or_rect(
        device_hash: u64,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    ) -> Self {
        if device_hash != 0 {
            Self::DeviceHash(device_hash)
        } else {
            Self::Rect {
                left,
                top,
                right,
                bottom,
            }
        }
    }
}

/// 后台按屏壁纸采样的纯逻辑屏幕目标描述（脱离 Win32 结构，便于跨线程传输与全量单测）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorSampleTarget {
    pub key: MonitorKey,
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub is_primary: bool,
}

/// 单块显示器的壁纸采样结果。
#[derive(Debug, Clone)]
pub struct MonitorWallpaperSample {
    pub key: MonitorKey,
    pub metrics: Option<crate::core::theme_luminance::EdgeThemeMetrics>,
    pub source: String,
}

#[allow(dead_code)]
#[derive(Debug)]
pub enum AppEvent {
    EdgeHoverTriggered { monitor_index: usize, cursor_y_px: i32 },
    AutoHideTriggered,
    OutsideClickTriggered,
    DragCancelRequested,
    ConfigFileChanged,
    DesktopChanged,
    WallpaperChanged,
    DesktopAmbientChanged(bool),
    BackdropSceneChanged,
    LiveBackdropReady {
        request_id: u64,
        monitor_key: MonitorKey,
        strip_x: i32,
        strip_y: i32,
        strip_w_px: u32,
        strip_h_px: u32,
        dpi_round: u32,
        anchor_right: bool,
        bgra: Vec<u8>,
        thumb_64x36: Option<Vec<u8>>,
    },
    LiveBackdropFinished {
        request_id: u64,
    },
    SnapshotReady {
        generation: u64,
        snapshot: LauncherSnapshot,
    },
    FolderItemsReady {
        folder_id: String,
        request_id: u64,
        items: Vec<FolderItem>,
        predecoded_icons: HashMap<String, DecodedIcon>,
        read_error: Option<crate::core::folder_reader::FolderReadError>,
    },
    WallpaperThemeReady {
        request_id: u64,
        samples: Vec<MonitorWallpaperSample>,
        fallback_is_light: bool,
        fallback_accent: Option<[u8; 3]>,
        is_dynamic: bool,
    },
    /// 系统电源状态变化（插电 / 电池 / 节能模式），仅运行态生效，绝不写回配置。
    PowerStatusChanged(SystemPowerSnapshot),
    /// 设置面板异步回传的状态机副作用（由主窗口消息循环安全串行消费）。
    SettingsEffects(Vec<crate::core::settings_ui::SettingsEffect>),
    /// SMTC 会话快照更新（`None` 表示无活跃会话）。
    MusicUpdated(Option<MusicSnapshot>),
    /// 后台预解码完成的 64×64 Premultiplied BGRA 封面。
    MusicCoverReady {
        track_key: u64,
        width: u32,
        height: u32,
        bgra: Vec<u8>,
    },
    /// 更新流程状态变更（由 `ew-updater` 后台线程经事件通道回传主 UI 线程）。
    UpdateStatusChanged(crate::core::updater::UpdateStatus),
}

#[derive(Debug)]
pub enum WorkerTask {
    ScanApps {
        generation: u64,
        config: Box<AppConfig>,
    },
    ReadFolder {
        folder_id: String,
        request_id: u64,
        path: String,
        max_items: usize,
        sort_by: FolderSort,
        icon_style: IconStyle,
    },
    SampleWallpaper {
        request_id: u64,
        is_right: bool,
        monitors: Vec<MonitorSampleTarget>,
    },
    CaptureLiveBackdrop {
        request_id: u64,
        monitor_key: MonitorKey,
        strip_x: i32,
        strip_y: i32,
        strip_w_px: u32,
        strip_h_px: u32,
        dpi_round: u32,
        anchor_right: bool,
        want_thumb: bool,
    },
    Shutdown,
}

pub const ALL_LETTERS: &[&str] = &[
    "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S",
    "T", "U", "V", "W", "X", "Y", "Z", "#",
];

pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

pub fn fnv1a64_hex(input: &str) -> String {
    format!("{:016x}", fnv1a64(input.as_bytes()))
}

/// 对 GDI 显示器设备名截断首个 NUL 并去除首尾空白、转 ASCII 大写后计算非零 FNV-1a 64 位哈希；空串返回 `0`。
pub fn hash_monitor_device_name(raw: &str) -> u64 {
    let trimmed = raw.split('\0').next().unwrap_or("").trim();
    if trimmed.is_empty() {
        return 0;
    }
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in trimmed.bytes() {
        hash ^= u64::from(byte.to_ascii_uppercase());
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    if hash == 0 {
        1
    } else {
        hash
    }
}

/// 生成应用条目的确定性 ID：无自定义启动参数时严格保持 `fnv1a64_hex(target)` 兼容；
/// 携带非空自定义参数时结合参数区分同 EXE 多 Profile。
pub fn app_entry_id(target: &str, custom_args: Option<&str>) -> String {
    match custom_args.map(str::trim).filter(|s| !s.is_empty()) {
        Some(trimmed) => fnv1a64_hex(&format!("{target}|args:{trimmed}")),
        None => fnv1a64_hex(target),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv1a_is_deterministic_16_hex() {
        let a = fnv1a64_hex("C:\\Apps\\WeChat.lnk");
        let b = fnv1a64_hex("C:\\Apps\\WeChat.lnk");
        let c = fnv1a64_hex("C:\\Apps\\Edge.lnk");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.len(), 16);
    }

    #[test]
    fn app_entry_id_keeps_legacy_hash_without_args_and_separates_profiles() {
        let exe = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
        let legacy = fnv1a64_hex(exe);
        assert_eq!(app_entry_id(exe, None), legacy);
        assert_eq!(app_entry_id(exe, Some("   ")), legacy);

        let work = app_entry_id(exe, Some("--profile-directory=Work"));
        let work_padded = app_entry_id(exe, Some("  --profile-directory=Work  "));
        let personal = app_entry_id(exe, Some("--profile-directory=Personal"));
        assert_eq!(work, work_padded);
        assert_ne!(work, legacy);
        assert_ne!(personal, legacy);
        assert_ne!(work, personal);
    }
}
