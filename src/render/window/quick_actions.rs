//! 键盘快操宿主执行：解析键盘层给出的纯逻辑意图，映射到现有启动/资源管理器/剪贴板能力。

use super::WindowHost;
use crate::core::i18n;
use crate::core::layout::HitTarget;
use crate::core::logger;
use crate::core::quick_actions::{plan_quick_action, QuickAction, QuickEffect, QuickTarget};
use crate::platform::launcher;

enum OwnedQuickEffect {
    LaunchAsAdmin {
        path: String,
        app_id: Option<String>,
    },
    RevealInExplorer(String),
    OpenFolder(String),
    CopyPath(String),
}

impl WindowHost {
    pub(super) fn ime_composing(&self) -> bool {
        self.app
            .active_editor()
            .is_some_and(|editor| !editor.ime_preedit().is_empty())
    }

    pub(super) fn execute_quick_action(&mut self, action: QuickAction) {
        let app_id = self.quick_action_app_id();
        let effect = self
            .quick_action_target()
            .and_then(|target| plan_quick_action(action, target))
            .map(|effect| match effect {
                QuickEffect::LaunchAsAdmin(path) => OwnedQuickEffect::LaunchAsAdmin {
                    path: path.to_string(),
                    app_id: app_id.clone(),
                },
                QuickEffect::RevealInExplorer(path) => {
                    OwnedQuickEffect::RevealInExplorer(path.to_string())
                }
                QuickEffect::OpenFolder(path) => OwnedQuickEffect::OpenFolder(path.to_string()),
                QuickEffect::CopyPath(path) => OwnedQuickEffect::CopyPath(path.to_string()),
            });
        let Some(effect) = effect else {
            return;
        };
        let cooldown = self.app.config.edge.cooldown_after_launch_ms;
        match effect {
            OwnedQuickEffect::LaunchAsAdmin { path, app_id } => {
                self.launch_app_and_record(&path, app_id.as_deref(), true, false);
                self.hide_panel_if_unpinned(cooldown);
            }
            OwnedQuickEffect::RevealInExplorer(path) => {
                if let Err(err) = launcher::reveal_in_explorer(&path) {
                    logger::warn(&format!("键盘快操打开文件位置失败: {err}"));
                }
                self.hide_panel_if_unpinned(cooldown);
            }
            OwnedQuickEffect::OpenFolder(path) => {
                if let Err(err) = launcher::open_folder(&path) {
                    logger::warn(&format!("键盘快操打开文件夹失败: {err}"));
                }
                self.hide_panel_if_unpinned(cooldown);
            }
            OwnedQuickEffect::CopyPath(path) => {
                if let Err(err) = launcher::copy_to_clipboard(self.hwnd, &path) {
                    logger::warn(&err);
                } else {
                    logger::info(&format!(
                        "已复制路径到剪贴板: {}",
                        logger::redact_path(&path)
                    ));
                    self.show_toast(i18n::texts(self.app.ui_lang).toast_path_copied);
                }
                self.dirty = true;
                self.request_frame();
            }
        }
    }

    fn quick_action_app_id(&self) -> Option<String> {
        if self.app.is_search_active() {
            return self.app.selected_search_app().map(|app| app.id.clone());
        }
        if !self.app.is_expanded
            || !self.app.is_visible()
            || self.app.needs_interactive_top_bar()
        {
            return None;
        }
        match self.app.keyboard_focus.as_ref()? {
            HitTarget::AppRow(id) => self.app.find_app(id).map(|app| app.id.clone()),
            HitTarget::PopoverFileRow(idx) => {
                let is_app_group = self
                    .app
                    .open_folder_spec()
                    .is_some_and(|f| f.kind == crate::core::model::FolderKind::AppGroup);
                if !is_app_group {
                    return None;
                }
                let item = self.app.popover_items.get(*idx)?;
                self.app
                    .resolve_app_id_for_name_target(&item.name, &item.path)
            }
            _ => None,
        }
    }

    fn quick_action_target(&self) -> Option<QuickTarget<'_>> {
        if self.app.is_search_active() {
            if let Some(app) = self.app.selected_search_app() {
                return Some(QuickTarget::App {
                    kind: &app.kind,
                    target: &app.target,
                });
            }
            if let Some(folder) = self.app.selected_search_folder() {
                return Some(QuickTarget::Folder {
                    kind: &folder.kind,
                    path: folder.path.as_deref(),
                });
            }
            return None;
        }
        if !self.app.is_expanded
            || !self.app.is_visible()
            || self.app.needs_interactive_top_bar()
        {
            return None;
        }
        match self.app.keyboard_focus.as_ref()? {
            HitTarget::AppRow(id) => {
                let app = self.app.find_app(id)?;
                Some(QuickTarget::App {
                    kind: &app.kind,
                    target: &app.target,
                })
            }
            HitTarget::FolderRow(id) => {
                let folder = self.app.snapshot.folders.iter().find(|f| &f.id == id)?;
                Some(QuickTarget::Folder {
                    kind: &folder.kind,
                    path: folder.path.as_deref(),
                })
            }
            HitTarget::PopoverFileRow(idx) => {
                let item = self.app.popover_items.get(*idx)?;
                Some(QuickTarget::PopoverFile {
                    path: &item.path,
                    is_dir: item.is_dir,
                })
            }
            _ => None,
        }
    }
}
