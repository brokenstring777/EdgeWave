use super::{WindowHost, TIMER_FOLDER_HOVER, TIMER_LIST_SCROLL_CUE, TIMER_TOAST_DISMISS};
use crate::core::config::AppConfig;
use crate::core::context_menu::ContextMenuTarget;
use crate::core::i18n;
use crate::core::logger;
use crate::core::model::fnv1a64_hex;
use crate::core::window_switch::should_try_switch_to_running;
use crate::core::workspace_launch::WorkspaceStepOutcome;
use crate::platform::{launcher, window_switch};
use std::time::{SystemTime, UNIX_EPOCH};

mod panel_ops;

impl WindowHost {
    pub(super) fn sync_running_apps_snapshot(&mut self) {
        if !self.app.config.edge.switch_to_running {
            self.app.clear_running_exe_keys();
            self.app.window_cycle.clear();
        } else if self.app.is_expanded {
            let keys = window_switch::collect_running_exe_keys(&[self.hwnd]);
            self.app.set_running_exe_keys(keys);
        } else {
            self.app.clear_running_exe_keys();
        }
    }

    pub(super) fn launch_and_record_ex(
        &mut self,
        target: &str,
        as_admin: bool,
        force_new_instance: bool,
    ) {
        self.launch_app_and_record(target, None, as_admin, force_new_instance);
    }

    pub(super) fn launch_app_and_record(
        &mut self,
        target: &str,
        app_id: Option<&str>,
        as_admin: bool,
        force_new_instance: bool,
    ) {
        let _ =
            self.launch_app_and_record_outcome(target, app_id, as_admin, force_new_instance, false);
    }

    pub(super) fn launch_app_and_record_outcome(
        &mut self,
        target: &str,
        app_id: Option<&str>,
        as_admin: bool,
        force_new_instance: bool,
        allow_unconfirmed_switch: bool,
    ) -> WorkspaceStepOutcome {
        let trimmed = target.trim();
        let is_shell_uwp = trimmed.to_ascii_lowercase().starts_with("shell:");
        if !is_shell_uwp && !crate::core::custom_target::is_local_path_target(trimmed) {
            return match launcher::open_allowed_uri(trimmed) {
                Ok(()) => WorkspaceStepOutcome::Launched,
                Err(_) => {
                    logger::warn(&format!(
                        "拒绝或无法启动外部链接: {}",
                        crate::core::custom_target::redact_target_for_log(trimmed)
                    ));
                    WorkspaceStepOutcome::Failed
                }
            };
        }
        let is_uwp = target.trim().to_ascii_lowercase().starts_with("shell:");
        let is_dir = !is_uwp && std::path::Path::new(target).is_dir();
        let resolved_id = app_id
            .map(str::to_string)
            .unwrap_or_else(|| fnv1a64_hex(target));
        let custom_opts = self
            .app
            .snapshot
            .custom_launch_options
            .get(&resolved_id)
            .cloned();
        let custom_args = custom_opts.as_ref().and_then(|o| o.args.as_deref());
        let custom_working_dir = custom_opts.as_ref().and_then(|o| o.working_dir.as_deref());
        let effective_admin = as_admin || custom_opts.as_ref().is_some_and(|o| o.run_as_admin);
        let cached_exe = self
            .app
            .snapshot
            .switch_exe_keys
            .get(&resolved_id)
            .map(String::as_str);
        let active_fg = (self.activatable_mode && !self.prev_foreground_hwnd.0.is_null())
            .then_some(self.prev_foreground_hwnd);
        let switched = if should_try_switch_to_running(
            self.app.config.edge.switch_to_running,
            effective_admin,
            force_new_instance,
            is_uwp,
            is_dir,
            target,
            custom_args,
        ) {
            let res = window_switch::try_switch_to_running_window_ex(
                target,
                cached_exe,
                &[self.hwnd],
                active_fg,
                &mut self.app.window_cycle,
                allow_unconfirmed_switch,
            );
            matches!(res, window_switch::WindowSwitchOutcome::Switched)
                || (allow_unconfirmed_switch
                    && matches!(
                        res,
                        window_switch::WindowSwitchOutcome::FocusedUnconfirmedSamePrivilege
                    ))
        } else {
            false
        };

        let outcome = if switched {
            WorkspaceStepOutcome::Switched
        } else if launcher::launch_path_with_options(
            target,
            custom_args,
            custom_working_dir,
            effective_admin,
        )
        .is_ok()
        {
            WorkspaceStepOutcome::Launched
        } else {
            WorkspaceStepOutcome::Failed
        };

        if outcome == WorkspaceStepOutcome::Switched && self.app.panel_pinned && self.activatable_mode {
            self.exit_interactive_focus(false);
        }

        if outcome != WorkspaceStepOutcome::Failed {
            let now_ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            self.app.record_launch_with_args(target, custom_args, now_ts);
            self.app.recent_launches.save();
        }
        outcome
    }

    pub(super) fn set_panel_pinned(&mut self, pinned: bool, show_toast: bool) {
        self.app.panel_pinned = pinned;
        self.watcher.set_panel_pinned(pinned);
        logger::info(&format!("切换面板钉住状态: panel_pinned={pinned}"));
        if show_toast {
            let t = i18n::texts(self.app.ui_lang);
            self.show_toast(if pinned {
                t.toast_panel_pinned
            } else {
                t.toast_panel_unpinned
            });
        }
        self.dirty = true;
        self.request_frame();
    }

    pub(super) fn hide_panel_if_unpinned(&mut self, cooldown_ms: u64) {
        if self.app.panel_pinned {
            self.dirty = true;
            self.request_frame();
        } else {
            self.hide_panel(cooldown_ms);
        }
    }

    pub(super) fn launch_app_and_hide(
        &mut self,
        target: &str,
        app_id: Option<&str>,
        force_new_instance: bool,
        restore_focus: bool,
    ) {
        self.launch_app_and_record(target, app_id, false, force_new_instance);
        if self.app.panel_pinned {
            self.dirty = true;
            self.request_frame();
            return;
        }
        let cooldown = self.app.config.edge.cooldown_after_launch_ms;
        self.hide_panel_ex(cooldown, restore_focus);
    }

    pub(super) fn launch_context_target(
        &mut self,
        target: &ContextMenuTarget,
        app_id: Option<&str>,
        as_admin: bool,
        force_new_instance: bool,
        cooldown: u64,
    ) {
        let Some(path) = target.file_path() else {
            return;
        };
        let resolved_id = app_id
            .map(str::to_string)
            .or_else(|| self.app.resolve_context_target_app_id(target));
        self.launch_app_and_record(path, resolved_id.as_deref(), as_admin, force_new_instance);
        self.hide_panel_if_unpinned(cooldown);
    }

    pub(super) fn persist_and_rescan(&mut self, cfg: AppConfig) -> bool {
        if !self.save_config_noted(&cfg, "config.toml") {
            return false;
        }
        logger::set_diagnostic_enabled(cfg.diagnostic_logging);
        if self.settings_preview_baseline.take().is_some() {
            self.apply_runtime_config_in_memory(cfg.clone(), false, false);
            self.sync_global_hotkey();
            self.watcher
                .set_pause_leave_timer(self.app.needs_interactive_top_bar());
        } else {
            let prev_side = self.app.side;
            let prev_allows_capture = self.app.effective_glass_density().allows_backdrop_capture();
            self.app.apply_config(cfg.clone());
            self.sync_running_apps_snapshot();
            let next_allows_capture = self.app.effective_glass_density().allows_backdrop_capture();
            let target_pal = self.resolve_palette();
            self.transition_palette_to(target_pal, true);
            self.sync_global_hotkey();
            self.sync_watcher_effective_backdrop();
            self.request_wallpaper_sample();
            self.update_wallpaper_poll_timer();
            self.update_live_backdrop_timer();
            if (!next_allows_capture || self.app.side != prev_side) && self.glass.is_some() {
                if let Some(glass) = &mut self.glass {
                    glass.clear_backdrop();
                }
            }
            if self.app.is_visible()
                && (self.app.side != prev_side || prev_allows_capture != next_allows_capture)
            {
                self.sync_panel_geometry(false, None);
                if next_allows_capture {
                    self.refresh_backdrop_if_visible();
                } else {
                    self.dirty = true;
                    self.request_frame();
                }
            }
            self.watcher
                .set_pause_leave_timer(self.app.needs_interactive_top_bar());
            self.watcher
                .update_config_and_monitors(cfg.clone(), self.monitors.clone());
        }
        self.sync_settings_from_live_config();
        self.enqueue_scan_apps(cfg);
        true
    }
}
