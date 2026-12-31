//! 设置面板草稿、显式预览、取消与保存四态状态机（零 unsafe / 零 Windows 依赖）。
//!
//! 状态隔离铁律：
//! - 所有编辑动作只修改 `draft`，绝不直接修改 `baseline`；
//! - `previewed` 仅在用户显式点击「预览效果」时更新为当时 `draft` 的快照；
//! - 预览态下继续编辑视觉项仅标记 `is_preview_stale() == true`，绝不自动重刷主面板；
//! - 取消/关闭窗口丢弃 `draft`；若曾进入预览态，必产出 `RevertPreview(baseline)`。

use super::activate::activate_control;
pub use super::compare::{
    build_visual_preview_config, config_eq, merge_external_config_preserving_draft,
    needs_app_rescan, visual_config_diff,
};
pub(super) use super::compare::clamp_scroll_value;
use crate::core::config::{normalize_release_guard_ms, AppConfig};
use crate::core::i18n::UiLang;
use crate::core::updater::UpdateStatus;
use std::collections::BTreeSet;
mod ids;
pub use ids::{SettingsAction, SettingsEffect, SettingsHitId};

/// 松手短缓冲预设步进档位 (ms)。
pub const RELEASE_GUARD_STEPS: [u64; 5] = [0, 150, 350, 600, 1000];

/// 将松手短缓冲向下步进一档（0 为下界）。
pub fn step_release_guard_down(current_ms: u64) -> u64 {
    let cur = normalize_release_guard_ms(current_ms);
    RELEASE_GUARD_STEPS
        .iter()
        .rev()
        .copied()
        .find(|&step| step < cur)
        .unwrap_or(0)
}

/// 将松手短缓冲向上步进一档；若已 >= 1000 ms 则保持当前归一化值不向下覆盖。
pub fn step_release_guard_up(current_ms: u64) -> u64 {
    let cur = normalize_release_guard_ms(current_ms);
    RELEASE_GUARD_STEPS
        .iter()
        .copied()
        .find(|&step| step > cur)
        .unwrap_or(cur)
}

/// 是否仍可向下步进松手短缓冲。
pub fn can_step_release_guard_down(current_ms: u64) -> bool {
    normalize_release_guard_ms(current_ms) > 0
}

/// 是否仍可向上步进松手短缓冲（已达或超过 1000 ms 档位时禁用 `+`）。
pub fn can_step_release_guard_up(current_ms: u64) -> bool {
    let cur = normalize_release_guard_ms(current_ms);
    RELEASE_GUARD_STEPS.iter().any(|&step| step > cur)
}

/// 设置面板固定 3 页。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SettingsPage {
    #[default]
    TriggerQuiet,
    ContentShortcuts,
    AppearanceBackup,
}

impl SettingsPage {
    #[cfg(test)]
    pub const ALL: [Self; 3] = [
        Self::TriggerQuiet,
        Self::ContentShortcuts,
        Self::AppearanceBackup,
    ];

    #[cfg(test)]
    pub const fn index(self) -> usize {
        match self {
            Self::TriggerQuiet => 0,
            Self::ContentShortcuts => 1,
            Self::AppearanceBackup => 2,
        }
    }
}

/// 明暗主题选项（对应 `appearance.theme`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeChoice {
    Auto,
    Light,
    Dark,
}

impl ThemeChoice {
    pub fn from_config(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::Auto,
        }
    }

    pub const fn as_config_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

/// 底部固定栏状态提示语义。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FooterStatus {
    Synced,
    Dirty,
    Previewing,
    PreviewStale,
}

/// 不属于 `config.toml` 的宿主只读外部状态。
#[derive(Debug, Clone)]
pub struct SettingsExternalState {
    pub autostart_enabled: bool,
    pub portable_mode: bool,
    pub has_pre_import_backup: bool,
    pub hotkey_label: String,
    pub hotkey_conflict: bool,
    pub missing_path_count: usize,
    pub recent_launch_count: usize,
    /// 小写原始路径集合，用于在无磁盘 IO 的前提下标记失效自定义快捷方式。
    pub missing_custom_paths: BTreeSet<String>,
    /// 小写原始路径集合，用于在无磁盘 IO 的前提下标记缺失弹出目录。
    pub missing_folder_paths: BTreeSet<String>,
    pub system_lang: UiLang,
    /// 宿主更新流程的只读状态镜像（不进入 `config.toml` 草稿）。
    pub update_status: UpdateStatus,
}

impl Default for SettingsExternalState {
    fn default() -> Self {
        Self {
            autostart_enabled: false,
            portable_mode: false,
            has_pre_import_backup: false,
            hotkey_label: "Alt+Z".to_string(),
            hotkey_conflict: false,
            missing_path_count: 0,
            recent_launch_count: 0,
            missing_custom_paths: BTreeSet::new(),
            missing_folder_paths: BTreeSet::new(),
            system_lang: UiLang::ZhCn,
            update_status: UpdateStatus::Idle,
        }
    }
}

impl SettingsExternalState {
    /// 只读判断自定义快捷方式原始路径是否由宿主标记为失效。
    pub fn is_custom_path_missing(&self, raw_path: &str) -> bool {
        let key = raw_path.trim().to_ascii_lowercase();
        !key.is_empty() && self.missing_custom_paths.contains(&key)
    }

    /// 只读判断弹出目录原始路径是否由宿主标记为缺失。
    pub fn is_folder_path_missing(&self, raw_path: &str) -> bool {
        let key = raw_path.trim().to_ascii_lowercase();
        !key.is_empty() && self.missing_folder_paths.contains(&key)
    }
}


/// 纯逻辑设置面板会话状态机。
#[derive(Debug, Clone)]
pub struct SettingsSession {
    pub baseline: AppConfig,
    pub draft: AppConfig,
    previewed: Option<AppConfig>,
    pub active_page: SettingsPage,
    pub scroll_y: f32,
    pub hovered_id: Option<SettingsHitId>,
    pub focused_id: Option<SettingsHitId>,
    pub external: SettingsExternalState,
}

impl SettingsSession {
    /// 以当前已生效配置快照与外部只读状态创建设置会话。
    pub fn new(baseline: AppConfig, external: SettingsExternalState) -> Self {
        let draft = baseline.clone();
        Self {
            baseline,
            draft,
            previewed: None,
            active_page: SettingsPage::TriggerQuiet,
            scroll_y: 0.0,
            hovered_id: None,
            focused_id: None,
            external,
        }
    }

    /// 判断草稿与基线之间是否存在任意实际配置差异。
    pub fn is_dirty(&self) -> bool {
        !config_eq(&self.baseline, &self.draft)
    }

    /// 判断外观/玻璃/主题/时钟/气泡等主面板视觉配置是否相对基线变化。
    pub fn has_previewable_visual_diff(&self) -> bool {
        visual_config_diff(&self.baseline, &self.draft)
    }

    /// 当前是否处于已发出临时预览的状态。
    pub fn is_previewing(&self) -> bool {
        self.previewed.is_some()
    }

    /// 预览态下草稿视觉配置是否已偏离上次预览快照（需再次点击「预览效果」刷新）。
    pub fn is_preview_stale(&self) -> bool {
        self.previewed
            .as_ref()
            .is_some_and(|snapshot| visual_config_diff(snapshot, &self.draft))
    }

    /// 「预览效果」按钮是否应启用。
    pub fn can_preview(&self) -> bool {
        self.has_previewable_visual_diff() || self.is_preview_stale()
    }

    /// 当前底部栏提示状态。
    pub fn footer_status(&self) -> FooterStatus {
        if self.is_previewing() {
            if self.is_preview_stale() {
                FooterStatus::PreviewStale
            } else {
                FooterStatus::Previewing
            }
        } else if self.is_dirty() {
            FooterStatus::Dirty
        } else {
            FooterStatus::Synced
        }
    }

    /// 解析当前应展示的界面语言（遵循已保存基线，避免编辑草稿时窗口突然跳语言）。
    pub fn ui_lang(&self) -> UiLang {
        self.baseline
            .resolved_language_pref()
            .resolve(self.external.system_lang)
    }

    /// 宿主成功落盘并应用配置后调用，将当前草稿晋升为新基线并清空预览标记。
    pub fn mark_committed(&mut self) {
        self.baseline = self.draft.clone();
        self.previewed = None;
    }

    /// 外部流程直接改写了磁盘与宿主生效配置（如备份导入/恢复、失效路径修复、新增快捷方式、
    /// 录键成功、别名编辑提交或 `config.toml` 热重载）时调用：对未冲突的未保存草稿执行三方合并，
    /// 外部已改动字段以最新 `live_cfg` 为准，并清空 `previewed`。
    pub fn sync_from_external_config(
        &mut self,
        live_cfg: AppConfig,
        external: SettingsExternalState,
    ) {
        self.draft = merge_external_config_preserving_draft(&self.baseline, &self.draft, &live_cfg);
        self.baseline = live_cfg;
        self.previewed = None;
        self.external = external;
    }

    /// 更新不属于 `config.toml` 的宿主只读状态（如开机自启、热键冲突、失效路径数），保留未保存草稿。
    pub fn update_external(&mut self, external: SettingsExternalState) {
        self.external = external;
    }

    /// 按键名排序导出已设搜索别名的 `(应用名, 逗号预览)` 列表。
    pub fn alias_entries(&self) -> Vec<(String, String)> {
        self.draft
            .overrides
            .iter()
            .filter(|(_, entry)| !entry.aliases.is_empty())
            .map(|(name, entry)| (name.clone(), entry.aliases.join(", ")))
            .collect()
    }

    /// 按键名排序导出已设自选图标的 `(应用名, 图标路径)` 列表。
    pub fn icon_override_entries(&self) -> Vec<(String, String)> {
        self.draft
            .overrides
            .iter()
            .filter_map(|(name, entry)| {
                let path = entry.custom_icon.as_deref()?.trim();
                (!path.is_empty()).then(|| (name.clone(), path.to_string()))
            })
            .collect()
    }

    /// 将当前滚动位置夹紧到 `[0.0, max_scroll]`。
    #[cfg(test)]
    pub fn clamp_scroll_to(&mut self, max_scroll: f32) {
        self.scroll_y = clamp_scroll_value(self.scroll_y, max_scroll);
    }

    /// 显式分发用户动作并返回需要宿主执行的副作用列表。
    #[must_use]
    pub fn dispatch(&mut self, action: SettingsAction) -> Vec<SettingsEffect> {
        match action {
            SettingsAction::SelectPage(page) => {
                if self.active_page != page {
                    self.active_page = page;
                    self.scroll_y = 0.0;
                    self.hovered_id = None;
                }
                Vec::new()
            }
            SettingsAction::ClickControl(id) => activate_control(self, &id),
            SettingsAction::SetHover(id) => {
                self.hovered_id = id;
                Vec::new()
            }
            SettingsAction::SetFocus(id) => {
                self.focused_id = id;
                Vec::new()
            }
            SettingsAction::SetScrollY {
                scroll_y,
                max_scroll,
            } => {
                self.scroll_y = clamp_scroll_value(scroll_y, max_scroll);
                Vec::new()
            }
            SettingsAction::ScrollBy {
                delta_y,
                max_scroll,
            } => {
                let next = if delta_y.is_finite() {
                    self.scroll_y + delta_y
                } else {
                    self.scroll_y
                };
                self.scroll_y = clamp_scroll_value(next, max_scroll);
                Vec::new()
            }
            #[cfg(test)]
            SettingsAction::ClickPreview => self.trigger_preview(),
            #[cfg(test)]
            SettingsAction::ClickCancel => self.cancel_and_close(),
            #[cfg(test)]
            SettingsAction::ClickApply => self.trigger_apply(),
            SettingsAction::RequestClose => self.cancel_and_close(),
        }
    }

    pub(super) fn trigger_preview(&mut self) -> Vec<SettingsEffect> {
        if !self.can_preview() {
            return Vec::new();
        }
        let snapshot = build_visual_preview_config(&self.baseline, &self.draft);
        self.previewed = Some(snapshot.clone());
        vec![SettingsEffect::PreviewConfig(Box::new(snapshot))]
    }

    pub(super) fn cancel_and_close(&mut self) -> Vec<SettingsEffect> {
        self.draft = self.baseline.clone();
        self.scroll_y = 0.0;
        let mut effects = Vec::new();
        if self.previewed.take().is_some() {
            effects.push(SettingsEffect::RevertPreview(Box::new(
                self.baseline.clone(),
            )));
        }
        effects.push(SettingsEffect::CloseWindow);
        effects
    }

    pub(super) fn trigger_apply(&mut self) -> Vec<SettingsEffect> {
        if !self.is_dirty() {
            return Vec::new();
        }
        vec![SettingsEffect::CommitConfig(Box::new(self.draft.clone()))]
    }
}
