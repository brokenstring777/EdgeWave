use super::WindowHost;
use crate::core::config;
use crate::core::layout::PanelSide;
use crate::core::logger;
use crate::core::model::{AppEvent, FolderKind};
use std::collections::HashSet;

impl WindowHost {
    pub(super) fn drain_events(&mut self) {
        while let Ok(ev) = self.event_rx.try_recv() {
            match ev {
                AppEvent::EdgeHoverTriggered { monitor_index, .. } => {
                    if self.watcher.is_paused()
                        || self.watcher.is_pause_auto_hide()
                        || self.app.context_menu.is_some()
                    {
                        continue;
                    }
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
                    if !self.app.panel_pinned
                        && !self.watcher.is_pause_auto_hide()
                        && self.app.context_menu.is_none()
                        && !self.app.needs_interactive_top_bar()
                    {
                        self.begin_hide_panel(0, false, true);
                    }
                }
                AppEvent::OutsideClickTriggered => {
                    if !self.app.panel_pinned {
                        self.begin_hide_panel(0, false, false);
                    }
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
                    let prev_ambient_pos = self.app.config.resolved_ambient_position();
                    let prev_width_dip = self.app.desired_panel_width_dip();
                    // 运行态有效抓屏资格（含省电降级），而非用户保存的玻璃档位。
                    let prev_allows_capture =
                        self.app.effective_glass_density().allows_backdrop_capture();
                    let prev_power_tier = self.app.power_tier;
                    let new_side = PanelSide::from_config(&new_cfg.edge.side);
                    let side_changed = prev_side != new_side;
                    let ambient_pos_changed =
                        prev_ambient_pos != new_cfg.resolved_ambient_position();
                    let has_backdrop = self.glass.as_ref().is_some_and(|g| g.has_backdrop());
                    let ambient_on = new_cfg.appearance.desktop_ambient;
                    let prev_music_spec =
                        self.app.config.music.enabled && self.app.config.music.spectrum_enabled;
                    let new_music_spec = new_cfg.music.enabled && new_cfg.music.spectrum_enabled;
                    self.app.apply_config(new_cfg.clone());
                    self.reset_audio_loopback_degraded_if_reenabled(prev_music_spec, new_music_spec);
                    self.sync_music_service();
                    if !self.app.needs_interactive_top_bar() && self.activatable_mode {
                        self.exit_interactive_focus(false);
                    }
                    self.sync_running_apps_snapshot();
                    let new_allows_capture =
                        self.app.effective_glass_density().allows_backdrop_capture();
                    let ambient_moved = self.app.is_ambient && ambient_on && ambient_pos_changed;
                    let should_clear_backdrop =
                        !new_allows_capture || side_changed || ambient_moved;
                    if side_changed {
                        self.reset_wallpaper_theme_transient();
                    }
                    let need_refresh_backdrop = new_allows_capture
                        && (side_changed || ambient_moved || !prev_allows_capture || !has_backdrop);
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
                    self.watcher.set_pause_leave_timer(
                        self.app.needs_interactive_top_bar() || self.app.context_menu.is_some(),
                    );
                    self.watcher
                        .update_config_and_monitors(new_cfg.clone(), self.monitors.clone());
                    self.update_live_backdrop_timer();
                    self.enqueue_scan_apps(new_cfg);
                    if !ambient_on && self.app.is_ambient {
                        self.hide_ambient();
                    }
                    if self.app.is_visible() {
                        let width_changed =
                            (self.app.desired_panel_width_dip() - prev_width_dip).abs() > 1.0;
                        if side_changed || width_changed || ambient_moved {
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
                        self.enqueue_scan_apps(cfg);
                    }
                    if self.app.open_folder_id.is_some() {
                        self.reload_current_popover();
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
                        if !self.app.is_expanded
                            && self.app.config.appearance.desktop_ambient
                            && !self.watcher.is_paused()
                            && !self.watcher.is_pause_auto_hide()
                        {
                            self.show_ambient_on_primary();
                        }
                    } else if self.app.is_ambient {
                        self.hide_ambient();
                    }
                }
                AppEvent::BackdropSceneChanged => {
                    self.on_backdrop_scene_changed();
                }
                AppEvent::LiveBackdropReady {
                    request_id,
                    monitor_key,
                    strip_x,
                    strip_y,
                    strip_w_px,
                    strip_h_px,
                    dpi_round,
                    anchor_right,
                    bgra,
                    thumb_64x36,
                } => {
                    self.on_live_backdrop_ready(
                        request_id,
                        monitor_key,
                        strip_x,
                        strip_y,
                        strip_w_px,
                        strip_h_px,
                        dpi_round,
                        anchor_right,
                        bgra,
                        thumb_64x36,
                    );
                }
                AppEvent::LiveBackdropFinished { request_id } => {
                    self.on_live_backdrop_finished(request_id);
                }
                AppEvent::PowerStatusChanged(snap) => {
                    self.apply_power_snapshot(snap);
                }
                AppEvent::SettingsEffects(effects) => {
                    self.handle_settings_effects(effects);
                }
                AppEvent::SnapshotReady {
                    generation,
                    snapshot: mut snap,
                } => {
                    if generation != self.scan_generation {
                        logger::info(&format!(
                            "忽略过期应用扫描结果 (generation={generation}, current={})",
                            self.scan_generation
                        ));
                        continue;
                    }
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
                    for item in &self.app.popover_items {
                        if let Some(ref p) = item.icon_path {
                            keep.insert(p.clone());
                        }
                    }
                    let _ = self.bitmaps.retain_keys(&keep);
                    for path in self.pending_bitmap_invalidations.drain() {
                        self.bitmaps.invalidate_path(&path);
                    }
                    self.bitmaps.invalidate_failed_entries();
                    self.upload_or_defer_predecoded(predecoded, true);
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
                    request_id,
                    items,
                    predecoded_icons,
                    read_error,
                } => {
                    if self
                        .app
                        .on_folder_items_ready(&folder_id, request_id, items, read_error)
                    {
                        self.upload_or_defer_predecoded(predecoded_icons, false);
                        if self.app.is_expanded {
                            self.dirty = true;
                            self.request_frame();
                        }
                    }
                }
                AppEvent::WallpaperThemeReady {
                    request_id,
                    samples,
                    fallback_is_light,
                    fallback_accent,
                    is_dynamic,
                } => {
                    if request_id != self.wallpaper_sample_req_id {
                        continue;
                    }
                    self.apply_wallpaper_batch(
                        samples,
                        fallback_is_light,
                        fallback_accent,
                        is_dynamic,
                    );
                }
                AppEvent::MusicUpdated(snapshot) => {
                    let prev_key = self.app.music.snapshot.as_ref().map(|s| s.track_key);
                    self.app.apply_music_snapshot(snapshot);
                    let next_key = self.app.music.snapshot.as_ref().map(|s| s.track_key);
                    if !self.app.music.can_show() || next_key != prev_key {
                        self.bitmaps.invalidate_music_cover();
                    }
                    self.sync_audio_loopback();
                    if self.app.is_visible() {
                        self.sync_interactive_region();
                        self.dirty = true;
                        self.request_frame();
                    }
                }
                AppEvent::MusicCoverReady {
                    track_key,
                    width,
                    height,
                    bgra,
                } => {
                    self.bitmaps.invalidate_music_cover();
                    self.app.apply_music_cover(track_key, width, height, bgra);
                    if self.app.is_visible() {
                        self.dirty = true;
                        self.request_frame();
                    }
                }
                AppEvent::UpdateStatusChanged(status) => {
                    self.on_update_status_changed(status);
                }
            }
        }
    }
}
