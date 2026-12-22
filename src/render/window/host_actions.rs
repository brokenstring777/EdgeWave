use super::{WindowHost, TIMER_FOLDER_HOVER, TIMER_TOAST_DISMISS};
use crate::core::config::{self, AppConfig, SensitivityPreset, SourcePreset};
use crate::core::context_menu::{ContextMenuAction, ContextMenuTarget};
use crate::core::i18n;
use crate::core::logger;
use crate::core::model::{FolderSort, WorkerTask};
use crate::core::toast::{TOAST_HEIGHT_DIP, TOAST_HOLD_MS};
use crate::platform::{app_scanner, launcher, monitor, shell_menu};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

impl WindowHost {
    pub(super) fn launch_and_record(&mut self, target: &str, as_admin: bool) {
        if launcher::launch_path(target, as_admin).is_ok() {
            let now_ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            self.app.record_launch(target, now_ts);
            self.app.recent_launches.save();
        }
    }

    pub(super) fn persist_and_rescan(&mut self, cfg: AppConfig) {
        self.save_config_noted(&cfg, "config.toml");
        logger::set_diagnostic_enabled(cfg.diagnostic_logging);
        self.app.apply_config(cfg.clone());
        let target_pal = self.resolve_palette();
        self.transition_palette_to(target_pal, true);
        self.sync_global_hotkey();
        self.request_wallpaper_sample();
        self.watcher
            .set_pause_leave_timer(self.app.needs_interactive_top_bar());
        self.watcher
            .update_config_and_monitors(cfg.clone(), self.monitors.clone());
        self.worker.send(WorkerTask::ScanApps(Box::new(cfg)));
    }

    pub(super) fn pick_and_add_shortcut(&mut self, pin_to_favorites: bool) {
        self.watcher.set_pause_auto_hide(true);
        let picked = shell_menu::pick_shortcut_file(self.hwnd, self.app.ui_lang);
        self.watcher.set_pause_auto_hide(false);

        if let Some((name, path)) = picked {
            let mut cfg = self.app.config.clone();
            cfg.add_custom_app(name.clone(), path.clone(), pin_to_favorites);
            logger::info(&format!(
                "用户手动添加快捷方式: {} -> {} (置顶★={})",
                name,
                logger::redact_path(&path),
                pin_to_favorites
            ));
            self.persist_and_rescan(cfg);
            if !self.app.is_expanded {
                let primary = monitor::primary_index(&self.monitors);
                self.show_panel_on_monitor(primary, true);
            }
        }
    }

    pub(super) fn pick_and_add_folder(&mut self) {
        self.watcher.set_pause_auto_hide(true);
        let picked = shell_menu::pick_folder(self.hwnd, self.app.ui_lang);
        self.watcher.set_pause_auto_hide(false);

        if let Some((name, path)) = picked {
            let mut cfg = self.app.config.clone();
            if cfg.add_custom_folder(name.clone(), path.clone()) {
                logger::info(&format!(
                    "用户添加常用文件夹: {name} -> {}",
                    logger::redact_path(&path)
                ));
                self.persist_and_rescan(cfg);
            } else {
                logger::info(&format!(
                    "常用文件夹已存在，跳过重复添加: {}",
                    logger::redact_path(&path)
                ));
            }
            if !self.app.is_expanded {
                let primary = monitor::primary_index(&self.monitors);
                self.show_panel_on_monitor(primary, true);
            }
        }
    }

    pub(super) fn handle_right_click(&mut self, x: f32, y: f32) {
        if !self.app.is_expanded {
            return;
        }
        self.cancel_folder_hover_timer();
        if self.app.open_context_menu_at(x, y) {
            self.watcher.set_pause_leave_timer(true);
            self.dirty = true;
            self.request_frame();
        }
    }

    pub(super) fn execute_context_menu_action(
        &mut self,
        target: ContextMenuTarget,
        action: ContextMenuAction,
    ) {
        self.watcher
            .set_pause_leave_timer(self.app.needs_interactive_top_bar());
        let cooldown = self.app.config.edge.cooldown_after_launch_ms;

        match action {
            ContextMenuAction::Open => {
                if let Some(path) = target.file_path() {
                    self.launch_and_record(path, false);
                    self.hide_panel(cooldown);
                }
            }
            ContextMenuAction::RunAsAdmin => {
                if let Some(path) = target.file_path() {
                    self.launch_and_record(path, true);
                    self.hide_panel(cooldown);
                }
            }
            ContextMenuAction::OpenFolder => {
                if let Some(path) = target.file_path() {
                    let _ = launcher::open_folder(path);
                    self.hide_panel(cooldown);
                }
            }
            ContextMenuAction::RevealInExplorer => {
                if let Some(path) = target.file_path() {
                    let _ = launcher::reveal_in_explorer(path);
                    self.hide_panel(cooldown);
                }
            }
            ContextMenuAction::CopyPath => {
                if let Some(path) = target.file_path() {
                    if let Err(err) = launcher::copy_to_clipboard(self.hwnd, path) {
                        logger::warn(&err);
                    } else {
                        logger::info(&format!(
                            "已复制路径到剪贴板: {}",
                            logger::redact_path(path)
                        ));
                        self.show_toast(i18n::texts(self.app.ui_lang).toast_path_copied);
                    }
                }
                self.dirty = true;
                self.request_frame();
            }
            ContextMenuAction::ToggleFavorite => match target {
                ContextMenuTarget::App { name, .. } => {
                    let mut cfg = self.app.config.clone();
                    let pinned = cfg.toggle_favorite(&name);
                    logger::info(&format!("切换 ★ 常用: {name} -> {pinned}"));
                    self.persist_and_rescan(cfg);
                    let t = i18n::texts(self.app.ui_lang);
                    self.show_toast(if pinned {
                        t.toast_pinned_favorite
                    } else {
                        t.toast_unpinned_favorite
                    });
                }
                ContextMenuTarget::PopoverFile {
                    name,
                    path,
                    is_favorite,
                    ..
                } => {
                    let mut cfg = self.app.config.clone();
                    if is_favorite {
                        cfg.toggle_favorite(&name);
                    } else {
                        cfg.add_custom_app(name, path, true);
                    }
                    self.persist_and_rescan(cfg);
                    let t = i18n::texts(self.app.ui_lang);
                    self.show_toast(if is_favorite {
                        t.toast_unpinned_favorite
                    } else {
                        t.toast_pinned_favorite
                    });
                }
                _ => {}
            },
            ContextMenuAction::MoveFavoriteUp => {
                if let ContextMenuTarget::App { name, .. } = target {
                    let mut cfg = self.app.config.clone();
                    if cfg.move_favorite_up(&name) {
                        logger::info(&format!("上移 ★ 常用顺序: {name}"));
                        self.persist_and_rescan(cfg);
                    }
                }
            }
            ContextMenuAction::MoveFavoriteDown => {
                if let ContextMenuTarget::App { name, .. } = target {
                    let mut cfg = self.app.config.clone();
                    if cfg.move_favorite_down(&name) {
                        logger::info(&format!("下移 ★ 常用顺序: {name}"));
                        self.persist_and_rescan(cfg);
                    }
                }
            }
            ContextMenuAction::PinSubfolder => {
                if let ContextMenuTarget::PopoverFile { name, path, .. } = target {
                    let mut cfg = self.app.config.clone();
                    if cfg.add_custom_folder(name.clone(), path.clone()) {
                        logger::info(&format!(
                            "已将子目录固定为常用文件夹: {name} -> {}",
                            logger::redact_path(&path)
                        ));
                        self.persist_and_rescan(cfg);
                        self.show_toast(i18n::texts(self.app.ui_lang).toast_folder_pinned);
                    } else {
                        self.dirty = true;
                        self.request_frame();
                    }
                }
            }
            ContextMenuAction::AddFolder => self.pick_and_add_folder(),
            ContextMenuAction::RenameFolder => {
                if let ContextMenuTarget::Folder { id, name, .. } = target {
                    self.app.enter_folder_rename(id, name);
                    self.enter_interactive_focus();
                    self.dirty = false;
                    self.render();
                    self.request_frame();
                }
            }
            ContextMenuAction::ToggleFolderSort => {
                if let ContextMenuTarget::Folder { id, .. } = target {
                    let was_open = self.app.open_folder_id.as_deref() == Some(id.as_str());
                    let mut cfg = self.app.config.clone();
                    if let Some(next_sort) = cfg.toggle_folder_sort_by_id(&id) {
                        logger::info(&format!("切换常用文件夹排序 (id={id}) -> {next_sort:?}"));
                        self.persist_and_rescan(cfg);
                        if was_open {
                            if let Some(spec) =
                                self.app.snapshot.folders.iter_mut().find(|f| f.id == id)
                            {
                                spec.sort_by = next_sort;
                            }
                            self.open_folder_popover(&id);
                        }
                        let t = i18n::texts(self.app.ui_lang);
                        self.show_toast(match next_sort {
                            FolderSort::Name => t.toast_sorted_by_name,
                            FolderSort::Modified => t.toast_sorted_by_modified,
                        });
                    }
                }
            }
            ContextMenuAction::RemoveFolder => {
                if let ContextMenuTarget::Folder { id, .. } = target {
                    let mut cfg = self.app.config.clone();
                    if cfg.remove_folder_by_id(&id) {
                        logger::info(&format!("已从 ★ 移除常用文件夹 (id={id})"));
                        self.persist_and_rescan(cfg);
                        self.show_toast(i18n::texts(self.app.ui_lang).toast_folder_removed);
                    }
                }
            }
            ContextMenuAction::MoveFolderUp => {
                if let ContextMenuTarget::Folder { id, .. } = target {
                    let mut cfg = self.app.config.clone();
                    if cfg.move_folder_by_id(&id, -1) {
                        self.persist_and_rescan(cfg);
                    }
                }
            }
            ContextMenuAction::MoveFolderDown => {
                if let ContextMenuTarget::Folder { id, .. } = target {
                    let mut cfg = self.app.config.clone();
                    if cfg.move_folder_by_id(&id, 1) {
                        self.persist_and_rescan(cfg);
                    }
                }
            }
            ContextMenuAction::HideApp => {
                if let ContextMenuTarget::App { name, .. } = target {
                    let mut cfg = self.app.config.clone();
                    if cfg.hide_app(&name) {
                        logger::info(&format!("已从 EdgeWave 隐藏应用: {name}"));
                        self.persist_and_rescan(cfg);
                        self.show_toast(i18n::texts(self.app.ui_lang).toast_app_hidden);
                    }
                }
            }
            ContextMenuAction::RemoveCustom => {
                if let ContextMenuTarget::App { name, target, .. } = target {
                    let mut cfg = self.app.config.clone();
                    if cfg.remove_custom_app(&target, &name) {
                        logger::info(&format!("移除自定义快捷方式: {name}"));
                        self.persist_and_rescan(cfg);
                        self.show_toast(i18n::texts(self.app.ui_lang).toast_custom_removed);
                    }
                }
            }
            ContextMenuAction::Properties => {
                if let Some(path) = target.file_path() {
                    self.watcher.set_pause_auto_hide(true);
                    let _ = launcher::open_properties(self.hwnd, path);
                    self.watcher.set_pause_auto_hide(false);
                    self.hide_panel(cooldown);
                }
            }
            ContextMenuAction::MoveToRecycleBin => {
                if let Some(path) = target.file_path() {
                    let path_owned = path.to_string();
                    self.watcher.set_pause_auto_hide(true);
                    let deleted = launcher::move_to_recycle_bin(self.hwnd, &path_owned);
                    self.watcher.set_pause_auto_hide(false);
                    if deleted {
                        if let Some(fid) = self.app.open_folder_id.clone() {
                            self.open_folder_popover(&fid);
                        }
                        let cfg = self.app.config.clone();
                        self.worker.send(WorkerTask::ScanApps(Box::new(cfg)));
                    } else {
                        self.dirty = true;
                        self.request_frame();
                    }
                }
            }
            ContextMenuAction::MoreSystemOptions => {
                self.render();
                if let Some(path) = target.file_path() {
                    self.watcher.set_pause_auto_hide(true);
                    let invoked = shell_menu::show_native_shell_menu(self.hwnd, path);
                    self.watcher.set_pause_auto_hide(false);
                    if invoked {
                        if let Some(fid) = self.app.open_folder_id.clone() {
                            self.open_folder_popover(&fid);
                        }
                        let cfg = self.app.config.clone();
                        self.worker.send(WorkerTask::ScanApps(Box::new(cfg)));
                    }
                }
                self.dirty = true;
                self.request_frame();
            }
            ContextMenuAction::AddShortcutToFavorites => self.pick_and_add_shortcut(true),
            ContextMenuAction::AddShortcutToPanel => self.pick_and_add_shortcut(false),
            ContextMenuAction::Rescan => {
                let cfg = match config::try_load() {
                    Ok(loaded) => {
                        logger::set_diagnostic_enabled(loaded.diagnostic_logging);
                        loaded
                    }
                    Err(err) => {
                        logger::warn(&format!("刷新时读取配置失败，保留当前内存配置: {err}"));
                        self.app.config.clone()
                    }
                };
                self.worker.send(WorkerTask::ScanApps(Box::new(cfg)));
                self.request_wallpaper_sample();
                self.show_toast(i18n::texts(self.app.ui_lang).toast_refreshing);
                self.dirty = true;
                self.request_frame();
            }
            ContextMenuAction::OpenDesktopDir => {
                if let Some(dir) = app_scanner::user_desktop_dir() {
                    let _ = launcher::open_folder(&dir.to_string_lossy());
                    self.hide_panel(cooldown);
                }
            }
            ContextMenuAction::HidePanel => self.hide_panel(0),
        }
    }

    pub(super) fn commit_folder_rename(&mut self) {
        let Some((fid, new_name)) = self.app.take_rename_submission() else {
            return;
        };
        let mut cfg = self.app.config.clone();
        if let Some(new_id) = cfg.rename_folder_by_id(&fid, &new_name) {
            logger::info(&format!(
                "重命名常用文件夹 (id={fid} -> {new_id}): {new_name}"
            ));
            // 轻量原位保存：不调用会关闭弹出层/全量重扫的 persist_and_rescan。
            self.save_config_noted(&cfg, "文件夹重命名");
            self.app.config = cfg.clone();
            self.watcher
                .update_config_and_monitors(cfg, self.monitors.clone());
            if let Some(spec) = self.app.snapshot.folders.iter_mut().find(|f| f.id == fid) {
                spec.id = new_id.clone();
                spec.name = new_name;
            }
            if self.app.open_folder_id.as_deref() == Some(fid.as_str()) {
                self.app.open_folder_id = Some(new_id);
            }
            self.app.rebuild_layout();
            self.show_toast(i18n::texts(self.app.ui_lang).toast_folder_renamed);
        }
        self.exit_interactive_focus(true);
        self.dirty = true;
        self.request_frame();
    }

    pub(super) fn switch_to_apps_mode(&mut self) {
        let mut cfg = self.app.config.clone();
        cfg.set_source_preset(SourcePreset::Apps);
        logger::info("切换应用来源预设: apps (应用模式)");
        self.persist_and_rescan(cfg);
        self.show_toast(i18n::texts(self.app.ui_lang).toast_switched_apps_mode);
    }

    pub(super) fn show_toast(&mut self, text: &str) {
        if !self.app.is_expanded || self.app.is_ambient {
            return;
        }
        let w = self
            .text
            .measure_text_width(text, &self.text.badge, TOAST_HEIGHT_DIP);
        self.cancel_toast_dismiss_timer();
        let entered_hold = self.app.show_toast(text, w);
        if entered_hold {
            self.arm_toast_dismiss_timer();
        }
        self.dirty = true;
        self.request_frame();
    }

    pub(super) fn arm_toast_dismiss_timer(&self) {
        // SAFETY: Toast 静止保持期一次性定时器，期间主渲染定时器停帧零空转。
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_TOAST_DISMISS, TOAST_HOLD_MS, None);
        }
    }

    pub(super) fn cancel_toast_dismiss_timer(&self) {
        // SAFETY: 取消挂起的 Toast 消失定时器。
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_TOAST_DISMISS);
        }
    }

    pub(super) fn open_folder_popover(&mut self, folder_id: &str) {
        self.cancel_folder_hover_timer();
        if let Some(task) = self.app.open_folder(folder_id) {
            self.worker.send(task);
        }
        self.sync_panel_geometry(false, None);
        self.dirty = true;
        self.request_frame();
    }

    pub(super) fn arm_folder_hover_timer(&self) {
        let delay = self.app.config.appearance.folder_hover_delay_ms.clamp(50, 1000) as u32;
        // SAFETY: 悬停文件夹延迟定时器。
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_FOLDER_HOVER, delay, None);
        }
    }

    pub(super) fn cancel_folder_hover_timer(&self) {
        // SAFETY: 取消悬停文件夹延迟定时器。
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_FOLDER_HOVER);
        }
    }

    pub(super) fn set_primary_monitor_only(&mut self, primary_only: bool) {
        if self.app.config.edge.primary_monitor_only != primary_only {
            let mut cfg = self.app.config.clone();
            cfg.set_primary_monitor_only(primary_only);
            self.apply_saved_config(cfg, "显示器触发策略");
            logger::info(&format!(
                "托盘切换触发显示器策略: primary_monitor_only={primary_only}"
            ));
        }
    }

    pub(super) fn set_sensitivity_preset(&mut self, preset: SensitivityPreset) {
        if self.app.config.sensitivity_preset() != Some(preset) {
            let mut cfg = self.app.config.clone();
            cfg.set_sensitivity_preset(preset);
            self.apply_saved_config(cfg, "触发灵敏度预设");
            logger::info(&format!(
                "托盘切换触发灵敏度: hover_delay_ms={}",
                preset.hover_delay_ms()
            ));
        }
    }

    pub(super) fn toggle_foreground_blacklist(&mut self, fg_exe: Option<&str>) {
        let Some(exe) = fg_exe.map(str::trim).filter(|s| !s.is_empty()) else {
            return;
        };
        let mut cfg = self.app.config.clone();
        if cfg.is_in_fullscreen_blacklist(exe) {
            if cfg.remove_fullscreen_blacklist(exe) {
                self.apply_saved_config(cfg, "免打扰名单");
                logger::info(&format!("托盘移除免打扰应用: {exe}"));
            }
        } else if cfg.add_fullscreen_blacklist(exe) {
            let auto_enabled = !cfg.edge.ignore_fullscreen;
            if auto_enabled {
                cfg.edge.ignore_fullscreen = true;
            }
            self.apply_saved_config(cfg, "免打扰名单");
            logger::info(&format!(
                "托盘添加免打扰应用: {exe} (auto_enable_quiet={auto_enabled})"
            ));
        }
    }

    pub(super) fn remove_blacklist_item(&mut self, idx: usize) {
        let mut cfg = self.app.config.clone();
        if let Some(exe) = cfg.remove_fullscreen_blacklist_at(idx) {
            self.apply_saved_config(cfg, "免打扰名单");
            logger::info(&format!("托盘移除免打扰应用: {exe}"));
        }
    }

    pub(super) fn clear_blacklist(&mut self) {
        let mut cfg = self.app.config.clone();
        let count = cfg.clear_fullscreen_blacklist();
        if count > 0 {
            self.apply_saved_config(cfg, "免打扰名单");
            logger::info(&format!("托盘清空免打扰名单: {count} 项"));
        }
    }
}
