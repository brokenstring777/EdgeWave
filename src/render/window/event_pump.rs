use super::WindowHost;
use crate::core::config;
use crate::core::layout::PanelSide;
use crate::core::logger;
use crate::core::model::{AppEvent, FolderKind, WorkerTask};
use crate::core::theme_luminance::DynamicPollHealth;
use std::collections::HashSet;

impl WindowHost {
    pub(super) fn drain_events(&mut self) {
        while let Ok(ev) = self.event_rx.try_recv() {
            match ev {
                AppEvent::EdgeHoverTriggered { monitor_index, .. } => {
                    if self.app.is_expanded
                        && self.pending_hide.is_some()
                        && monitor_index == self.active_monitor
                    {
                        self.cancel_pending_hide();
                    } else if !self.app.is_expanded || self.pending_hide.is_some() {
                        if let Some(pending) = self.pending_hide.take() {
                            self.finish_hide_panel_now(pending.cooldown_ms, pending.restore_focus);
                        }
                        let mon = self
                            .monitors
                            .get(monitor_index)
                            .copied()
                            .unwrap_or_else(|| self.current_monitor());
                        let wait_for_entry =
                            super::needs_wait_for_entry_on_edge(mon, self.app.side);
                        self.show_panel_on_monitor(monitor_index, wait_for_entry);
                    }
                }
                AppEvent::AutoHideTriggered => {
                    self.begin_hide_panel(0, false, true);
                }
                AppEvent::OutsideClickTriggered => {
                    self.begin_hide_panel(0, false, false);
                }
                AppEvent::DragCancelRequested => {
                    let _ = self.cancel_active_drag_and_unlock();
                }
                AppEvent::ConfigFileChanged => {
                    logger::info("检测到 config.toml 变化，执行热重载");
                    let new_cfg = match config::try_load() {
                        Ok(cfg) => cfg,
                        Err(err) => {
                            logger::error(&format!(
                                "热重载 config.toml 失败，保留当前内存中的有效配置继续运行: {err}"
                            ));
                            continue;
                        }
                    };
                    logger::set_diagnostic_enabled(new_cfg.diagnostic_logging);
                    let prev_side = self.app.side;
                    let prev_width_dip = self.app.desired_panel_width_dip();
                    // 运行态有效抓屏资格（含省电降级），而非用户保存的玻璃档位。
                    let prev_allows_capture =
                        self.app.effective_glass_density().allows_backdrop_capture();
                    let prev_power_tier = self.app.power_tier;
                    let new_side = PanelSide::from_config(&new_cfg.edge.side);
                    let side_changed = prev_side != new_side;
                    let has_backdrop = self.glass.as_ref().is_some_and(|g| g.has_backdrop());
                    let ambient_on = new_cfg.appearance.desktop_ambient;
                    self.app.apply_config(new_cfg.clone());
                    self.sync_running_apps_snapshot();
                    let new_allows_capture =
                        self.app.effective_glass_density().allows_backdrop_capture();
                    let should_clear_backdrop = !new_allows_capture || side_changed;
                    if side_changed {
                        self.theme_stabilizer.reset_transient();
                        self.dynamic_poll_health = DynamicPollHealth::Normal;
                        self.last_live_theme_sample = None;
                    }
                    let need_refresh_backdrop =
                        new_allows_capture && (side_changed || !prev_allows_capture || !has_backdrop);
                    let next_power_tier = self.app.power_tier;
                    if next_power_tier != prev_power_tier {
                        self.apply_power_tier_transition(prev_power_tier, next_power_tier);
                    }
                    self.sync_watcher_effective_backdrop();
                    self.sync_drag_auto_hide_lock();
                    self.tray.update_tooltip(self.app.ui_lang);
                    if self.app.is_ambient {
                        let (t_str, d_str) = self.current_ambient_clock_text();
                        self.app.update_ambient_clock(t_str, d_str);
                    }
                    if should_clear_backdrop {
                        if let Some(glass) = &mut self.glass {
                            glass.clear_backdrop();
                        }
                    }
                    let target_pal = self.resolve_palette();
                    self.transition_palette_to(target_pal, true);
                    self.sync_global_hotkey();
                    self.sync_settings_from_live_config();
                    self.request_wallpaper_sample();
                    self.watcher.set_pause_leave_timer(false);
                    self.watcher
                        .update_config_and_monitors(new_cfg.clone(), self.monitors.clone());
                    self.update_live_backdrop_timer();
                    self.worker.send(WorkerTask::ScanApps(Box::new(new_cfg)));
                    if !ambient_on && self.app.is_ambient {
                        self.hide_ambient();
                    }
                    if self.app.is_visible() {
                        let width_changed =
                            (self.app.desired_panel_width_dip() - prev_width_dip).abs() > 1.0;
                        if side_changed || width_changed {
                            self.sync_panel_geometry(false, None);
                        }
                        if need_refresh_backdrop {
                            self.refresh_backdrop_if_visible();
                        } else {
                            self.dirty = true;
                            self.request_frame();
                        }
                    }
                }
                AppEvent::DesktopChanged => {
                    logger::info("检测到桌面目录变化，后台自动同步图标");
                    if self.app.config.should_scan_desktop() {
                        let cfg = self.app.config.clone();
                        self.worker.send(WorkerTask::ScanApps(Box::new(cfg)));
                    }
                    if let Some(fid) = self.app.open_folder_id.clone() {
                        self.open_folder_popover(&fid);
                    }
                }
                AppEvent::WallpaperChanged => {
                    logger::info("检测到壁纸文件更新（幻灯片/换图），防抖后重新采样主题色与明暗");
                    self.schedule_wallpaper_change_sample();
                    self.schedule_wallpaper_backdrop_refresh();
                }
                AppEvent::DesktopAmbientChanged(exposed) => {
                    self.desktop_exposed = exposed;
                    if exposed {
                        if !self.app.is_expanded && self.app.config.appearance.desktop_ambient {
                            self.show_ambient_on_primary();
                        }
                    } else if self.app.is_ambient {
                        self.hide_ambient();
                    }
                }
                AppEvent::BackdropSceneChanged => {
                    if self.app.is_expanded
                        && self.app.context_menu.is_none()
                        && self.ensure_glass_ready()
                    {
                        let _ = self.refresh_backdrop_if_visible_ex(true, true, false);
                    }
                }
                AppEvent::PowerStatusChanged(snap) => {
                    self.apply_power_snapshot(snap);
                }
                AppEvent::SettingsEffects(effects) => {
                    self.handle_settings_effects(effects);
                }
                AppEvent::SnapshotReady(mut snap) => {
                    let predecoded = std::mem::take(&mut snap.predecoded_icons);
                    let mut keep: HashSet<String> = snap
                        .favorites
                        .iter()
                        .filter_map(|a| a.icon_path.clone())
                        .collect();
                    for list in snap.groups.values() {
                        for app in list {
                            if let Some(ref p) = app.icon_path {
                                keep.insert(p.clone());
                            }
                        }
                    }
                    let _ = self.bitmaps.retain_keys(&keep);
                    for path in self.pending_bitmap_invalidations.drain() {
                        self.bitmaps.invalidate_path(&path);
                    }
                    self.bitmaps.invalidate_failed_entries();
                    self.bitmaps.upload_predecoded(self.device.context(), &predecoded);
                    self.app.on_snapshot(snap);
                    if self.app.is_expanded {
                        self.sync_running_apps_snapshot();
                        if let Some(fid) = self
                            .app
                            .open_folder_spec()
                            .filter(|f| f.kind == FolderKind::AppGroup)
                            .map(|f| f.id.clone())
                        {
                            self.open_folder_popover(&fid);
                        }
                    }
                    self.sync_drag_auto_hide_lock();
                    if self.app.is_visible() {
                        self.sync_panel_geometry(false, None);
                        self.dirty = true;
                        self.request_frame();
                    }
                }
                AppEvent::FolderItemsReady {
                    folder_id,
                    items,
                    predecoded_icons,
                } => {
                    self.bitmaps
                        .upload_predecoded(self.device.context(), &predecoded_icons);
                    if self.app.on_folder_items_ready(&folder_id, items) && self.app.is_expanded {
                        self.dirty = true;
                        self.request_frame();
                    }
                }
                AppEvent::WallpaperThemeReady {
                    metrics,
                    fallback_is_light,
                    fallback_accent,
                    is_dynamic,
                    source,
                } => {
                    self.apply_wallpaper_observation(
                        metrics,
                        fallback_is_light,
                        fallback_accent,
                        is_dynamic,
                        &source,
                        true,
                    );
                }
            }
        }
    }
}
