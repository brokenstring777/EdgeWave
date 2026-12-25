//! 场景工作区「一键齐发」（Workspace Launch All）纯逻辑引擎。
//!
//! 负责将虚拟应用分组（`FolderKind::AppGroup`）按组内顺序解析为上限受控的启动计划、
//! 维护跨定时器周期的错峰执行队列状态机，并生成中英双语提示 Toast 文案。

use crate::core::i18n::UiLang;
use crate::core::model::{FolderKind, FolderSpec, LauncherSnapshot};
use std::collections::{HashSet, VecDeque};

/// 单次工作区齐发允许拉起的最大应用数量（避免误点大分组瞬间压垮系统）。
pub const MAX_WORKSPACE_LAUNCH_ITEMS: usize = 12;
/// 错峰启动间隔（毫秒），兼顾前台响应与系统进程创建缓冲。
pub const WORKSPACE_LAUNCH_STAGGER_MS: u32 = 120;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceLaunchItem {
    pub app_id: String,
    pub name: String,
    pub target: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceLaunchPlan {
    pub group_name: String,
    pub items: Vec<WorkspaceLaunchItem>,
    pub truncated_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceStepOutcome {
    Launched,
    Switched,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceLaunchSummary {
    pub group_name: String,
    pub total_planned: usize,
    pub launched_count: usize,
    pub switched_count: usize,
    pub failed_count: usize,
    pub truncated_count: usize,
}

/// 按虚拟分组 `app_names` 顺序解析可启动应用列表；真实目录返回空计划。
pub fn build_workspace_launch_plan(
    group: &FolderSpec,
    snapshot: &LauncherSnapshot,
) -> WorkspaceLaunchPlan {
    if group.kind != FolderKind::AppGroup {
        return WorkspaceLaunchPlan {
            group_name: group.name.clone(),
            items: Vec::new(),
            truncated_count: 0,
        };
    }

    let all_apps = snapshot.all_apps_flat();
    let mut seen_ids = HashSet::new();
    let mut matched = Vec::new();

    for raw_name in &group.app_names {
        let needle = raw_name.trim();
        if needle.is_empty() {
            continue;
        }
        if let Some(app) = all_apps.iter().find(|app| {
            !app.target.trim().is_empty() && app.name.trim().eq_ignore_ascii_case(needle)
        }) {
            if seen_ids.insert(app.id.clone()) {
                matched.push(WorkspaceLaunchItem {
                    app_id: app.id.clone(),
                    name: app.name.clone(),
                    target: app.target.clone(),
                });
            }
        }
    }

    let truncated_count = matched.len().saturating_sub(MAX_WORKSPACE_LAUNCH_ITEMS);
    matched.truncate(MAX_WORKSPACE_LAUNCH_ITEMS);

    WorkspaceLaunchPlan {
        group_name: group.name.clone(),
        items: matched,
        truncated_count,
    }
}

/// 工作区错峰齐发队列状态机（新启动会覆盖旧未完成批次）。
#[derive(Debug, Default)]
pub struct WorkspaceLaunchQueue {
    group_name: String,
    pending: VecDeque<WorkspaceLaunchItem>,
    force_new_instance: bool,
    total_planned: usize,
    launched_count: usize,
    switched_count: usize,
    failed_count: usize,
    truncated_count: usize,
}

impl WorkspaceLaunchQueue {
    /// 启动新一轮齐发计划；覆盖旧未完成队列，若 `plan.items` 为空则清空并返回 `false`。
    pub fn start(&mut self, plan: WorkspaceLaunchPlan, force_new_instance: bool) -> bool {
        self.clear();
        if plan.items.is_empty() {
            return false;
        }
        self.group_name = plan.group_name;
        self.total_planned = plan.items.len();
        self.truncated_count = plan.truncated_count;
        self.pending = VecDeque::from(plan.items);
        self.force_new_instance = force_new_instance;
        true
    }

    pub fn pop_next(&mut self) -> Option<WorkspaceLaunchItem> {
        self.pending.pop_front()
    }

    pub fn force_new_instance(&self) -> bool {
        self.force_new_instance
    }

    pub fn record_step(&mut self, outcome: WorkspaceStepOutcome) {
        match outcome {
            WorkspaceStepOutcome::Launched => self.launched_count += 1,
            WorkspaceStepOutcome::Switched => self.switched_count += 1,
            WorkspaceStepOutcome::Failed => self.failed_count += 1,
        }
    }

    pub fn is_active(&self) -> bool {
        !self.pending.is_empty()
    }

    pub fn finish_summary(&self) -> WorkspaceLaunchSummary {
        WorkspaceLaunchSummary {
            group_name: self.group_name.clone(),
            total_planned: self.total_planned,
            launched_count: self.launched_count,
            switched_count: self.switched_count,
            failed_count: self.failed_count,
            truncated_count: self.truncated_count,
        }
    }

    pub fn clear(&mut self) {
        self.group_name.clear();
        self.pending.clear();
        self.force_new_instance = false;
        self.total_planned = 0;
        self.launched_count = 0;
        self.switched_count = 0;
        self.failed_count = 0;
        self.truncated_count = 0;
    }
}

pub fn format_workspace_empty_toast(group_name: &str, lang: UiLang) -> String {
    match lang {
        UiLang::ZhCn => format!("分组「{group_name}」暂无可启动应用"),
        UiLang::EnUs => format!("No launchable apps in \"{group_name}\""),
    }
}

pub fn format_workspace_start_toast(
    group_name: &str,
    count: usize,
    truncated: usize,
    lang: UiLang,
) -> String {
    match lang {
        UiLang::ZhCn => {
            if truncated > 0 {
                format!(
                    "正在齐发「{group_name}」（前 {count} 项，超出上限已省略 {truncated} 项）…"
                )
            } else {
                format!("正在齐发「{group_name}」（{count} 项）…")
            }
        }
        UiLang::EnUs => {
            let unit = if count == 1 { "app" } else { "apps" };
            if truncated > 0 {
                format!("Launching \"{group_name}\" (first {count} {unit}, {truncated} omitted)...")
            } else {
                format!("Launching \"{group_name}\" ({count} {unit})...")
            }
        }
    }
}

pub fn format_workspace_done_toast(summary: &WorkspaceLaunchSummary, lang: UiLang) -> String {
    let name = &summary.group_name;
    if summary.launched_count == 0 && summary.switched_count == 0 && summary.failed_count > 0 {
        return match lang {
            UiLang::ZhCn => format!("工作区「{name}」启动失败（{} 项失败）", summary.failed_count),
            UiLang::EnUs => format!("Workspace \"{name}\" failed ({} failed)", summary.failed_count),
        };
    }

    match lang {
        UiLang::ZhCn => {
            let mut parts = Vec::new();
            if summary.launched_count > 0 {
                parts.push(format!("启动 {} 项", summary.launched_count));
            }
            if summary.switched_count > 0 {
                parts.push(format!("切回 {} 项", summary.switched_count));
            }
            if summary.failed_count > 0 {
                parts.push(format!("失败 {} 项", summary.failed_count));
            }
            if parts.is_empty() {
                format!("工作区「{name}」已就绪")
            } else {
                format!("工作区「{name}」已就绪：{}", parts.join("，"))
            }
        }
        UiLang::EnUs => {
            let mut parts = Vec::new();
            if summary.launched_count > 0 {
                parts.push(format!("{} launched", summary.launched_count));
            }
            if summary.switched_count > 0 {
                parts.push(format!("{} switched", summary.switched_count));
            }
            if summary.failed_count > 0 {
                parts.push(format!("{} failed", summary.failed_count));
            }
            if parts.is_empty() {
                format!("Workspace \"{name}\" ready")
            } else {
                format!("Workspace \"{name}\" ready: {}", parts.join(", "))
            }
        }
    }
}

#[cfg(test)]
mod tests;
