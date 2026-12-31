use super::{AppState, TopBarMode, SEARCH_MAX_CHARS};
use crate::core::config::AppConfig;
use crate::core::drag_reorder::DragSession;
use crate::core::i18n::UiLang;
use crate::core::layout::{HitTarget, LayoutFrame, PanelSide};
use crate::core::micro_ui::{ListScrollCueState, RailBubbleState};
use crate::core::model::{fnv1a64_hex, LauncherSnapshot, RectF};
use crate::core::popover_nav::PopoverNavStack;
use crate::core::power_mode::{self, SystemPowerSnapshot};
use crate::core::qyin_glass::{GlassMotion, GlassStyle, MotionKind};
use crate::core::recent_launches::RecentLaunches;
use crate::core::smooth_motion::{PopoverAnim, SmoothScroll};
use crate::core::text_edit::SingleLineEditor;
use crate::core::toast::{compute_toast_rect_with_gap, ToastState};
use crate::core::wave_physics::{EntranceAnim, WavePhysics, RAIL_COUNT, RAIL_LABELS};
use crate::core::window_switch::{normalize_exe_path_key, WindowCycleState};
use std::collections::{HashMap, HashSet};

impl AppState {
    pub fn new(config: AppConfig, width_dip: f32, height_dip: f32, system_lang: UiLang) -> Self {
        let side = PanelSide::from_config(&config.edge.side);
        let ui_lang = config.resolved_language_pref().resolve(system_lang);
        let wave = WavePhysics::new(
            config.appearance.wave_max_offset_px,
            config.appearance.wave_sigma_px,
            config.appearance.exit_lock_ms,
            side == PanelSide::Right,
        );
        // 运行态电源档位：初始快照未知（按插电处理），宿主初始化后立即同步真实快照。
        let power_snapshot = SystemPowerSnapshot::default();
        let power_tier =
            power_mode::resolve_power_tier(config.appearance.auto_power_saver, power_snapshot);
        let glass_style = GlassStyle {
            density: power_mode::effective_glass_density(
                config.resolved_glass_density(),
                power_tier,
            ),
            reflection: config.resolved_glass_reflection(),
            reduce_motion: power_mode::effective_reduce_motion(
                config.appearance.reduce_motion,
                false,
                power_tier,
            ),
            ..GlassStyle::default()
        };
        let mut rail_tab_motion = GlassMotion::new(MotionKind::Tabs);
        rail_tab_motion.snap_position(0.0, 1.0);
        let mut state = Self {
            config,
            system_lang,
            ui_lang,
            snapshot: LauncherSnapshot::default(),
            running_exe_keys: HashSet::new(),
            window_cycle: WindowCycleState::default(),
            home_apps: Vec::new(),
            all_apps_cache: Vec::new(),
            top_bar: TopBarMode::Hidden,
            search_entered_from_peek: false,
            search_editor: SingleLineEditor::new(SEARCH_MAX_CHARS),
            search_selected: 0,
            search_results: Vec::new(),
            search_folder_results: Vec::new(),
            search_highlights: HashMap::new(),
            recent_launches: RecentLaunches::default(),
            wave,
            entrance: EntranceAnim::new(),
            side,
            is_expanded: false,
            is_ambient: false,
            panel_pinned: false,
            ambient_time: String::new(),
            ambient_date: String::new(),
            active_slot: 0,
            hover: HitTarget::None,
            cursor_dip: None,
            scroll_offset: 0.0,
            scanning: true,
            width_dip,
            height_dip,
            work_inset_top_dip: 0.0,
            work_inset_bottom_dip: 0.0,
            open_folder_id: None,
            popover_nav: PopoverNavStack::new(),
            popover_request_id: 0,
            popover_pending_restore_scroll: None,
            popover_items: Vec::new(),
            popover_error: None,
            popover_loading: false,
            popover_scroll_offset: 0.0,
            popover_filter_active: false,
            popover_filter_editor: SingleLineEditor::new(SEARCH_MAX_CHARS),
            popover_filtered_indices: Vec::new(),
            popover_filter_highlights: HashMap::new(),
            pending_hover_folder: None,
            suppressed_hover_folder: None,
            context_menu: None,
            toast: None,
            toast_entered_hold: false,
            onboarding_active: false,
            onboarding_layout: None,
            onboarding_btn_hovered: false,
            shortcut_help_layout: None,
            layout: LayoutFrame::compute(
                width_dip, height_dip, side, 0, false, 0.0,
                &[], &[], 0.0, None, false, false,
            ),
            music: crate::core::music::MusicStripState::new(Default::default()), music_cover: None,
            glass_style,
            system_reduce_motion: false,
            power_snapshot,
            power_tier,
            rail_tab_motion,
            row_motions: HashMap::new(),
            popover_launch_btn_motion: GlassMotion::new(MotionKind::Button),
            popover_btn_motion: GlassMotion::new(MotionKind::Button),
            popover_row_motions: HashMap::new(),
            pressed_target: None,
            press_origin_dip: None,
            press_dragged_out: false,
            drag: DragSession::Idle,
            suppress_next_left_click: false,
            keyboard_focus: None,
            rail_bubble: RailBubbleState::new(),
            list_scroll_cue: ListScrollCueState::new(),
            rail_bubble_render_pending: false,
            list_scroll_cue_arm_requested: false,
            list_scroll_cue_cancel_requested: false,
            list_scroll: SmoothScroll::new(),
            popover_scroll: SmoothScroll::new(),
            popover_anim: PopoverAnim::new(),
            popover_geometry_sync_requested: false,
            motion_render_pending: false,
        };
        state.music.configure(state.config.music.clone()); state.rebuild_layout();
        state
    }

    pub fn is_visible(&self) -> bool {
        self.is_expanded || self.is_ambient
    }

    /// 返回当前首页可见应用的图标缓存路径集合（隐藏态用于保留首页图标、裁剪其余 GPU 位图）。
    pub fn home_icon_paths(&self) -> std::collections::HashSet<String> {
        self.home_apps
            .iter()
            .filter_map(|a| a.icon_path.clone())
            .collect()
    }

    /// 按显示名与目标路径在完整扫描缓存中定位应用，返回当前图标缓存 PNG 路径。
    pub fn app_icon_path_for(&self, name: &str, target: &str) -> Option<String> {
        self.all_apps_cache
            .iter()
            .find(|a| {
                a.name.eq_ignore_ascii_case(name) && a.target.eq_ignore_ascii_case(target)
            })
            .or_else(|| {
                self.all_apps_cache
                    .iter()
                    .find(|a| a.target.eq_ignore_ascii_case(target))
            })
            .or_else(|| {
                self.all_apps_cache
                    .iter()
                    .find(|a| a.name.eq_ignore_ascii_case(name))
            })
            .and_then(|a| a.icon_path.clone())
    }

    pub fn record_launch_with_args(&mut self, target: &str, args: Option<&str>, now_ts: u64) {
        self.recent_launches
            .record_launch_with_args(target, args, now_ts);
    }

    pub fn show_onboarding(&mut self) {
        self.onboarding_active = true;
        self.onboarding_btn_hovered = false;
        self.rebuild_layout();
    }

    pub fn dismiss_onboarding(&mut self) -> bool {
        if !self.onboarding_active {
            return false;
        }
        self.onboarding_active = false;
        self.onboarding_btn_hovered = false;
        self.onboarding_layout = None;
        true
    }

    pub fn sync_glass_style(&mut self) {
        // 运行态有效玻璃档位：用户保存档位经省电档位解析，绝不回写 config.toml。
        self.glass_style.density = power_mode::effective_glass_density(
            self.config.resolved_glass_density(),
            self.power_tier,
        );
        self.glass_style.reflection = self.config.resolved_glass_reflection();
        self.glass_style.reduce_motion = power_mode::effective_reduce_motion(
            self.config.appearance.reduce_motion,
            self.system_reduce_motion,
            self.power_tier,
        );
    }

    pub fn set_system_reduce_motion(&mut self, reduced: bool) {
        self.system_reduce_motion = reduced;
        self.sync_glass_style();
    }

    pub fn apply_config(&mut self, config: AppConfig) {
        self.ui_lang = config.resolved_language_pref().resolve(self.system_lang);
        self.side = PanelSide::from_config(&config.edge.side);
        self.wave.set_params(
            config.appearance.wave_max_offset_px,
            config.appearance.wave_sigma_px,
            config.appearance.exit_lock_ms,
            self.side == PanelSide::Right,
        );
        if !config.appearance.rail_scrub_bubble {
            self.rail_bubble.reset();
        }
        self.config = config;
        // 配置热重载后按最新总开关重新解析运行态省电档位（临时省电状态永不写回配置）。
        self.power_tier = power_mode::resolve_power_tier(
            self.config.appearance.auto_power_saver,
            self.power_snapshot,
        );
        self.sync_glass_style(); self.music.configure(self.config.music.clone());
        self.clear_drag_state();
        self.close_context_menu();
        self.close_folder();
        let _ = self.dismiss_indexed_top_bar_editors();
        self.rebuild_layout();
    }

    pub fn on_resize(&mut self, width_dip: f32, height_dip: f32) {
        self.width_dip = width_dip;
        self.height_dip = height_dip;
        self.rebuild_layout();
    }

    pub fn set_work_insets_dip(&mut self, top_dip: f32, bottom_dip: f32) {
        let top = top_dip.max(0.0);
        let bot = bottom_dip.max(0.0);
        if (self.work_inset_top_dip - top).abs() > 0.5
            || (self.work_inset_bottom_dip - bot).abs() > 0.5
        {
            self.work_inset_top_dip = top;
            self.work_inset_bottom_dip = bot;
            self.rebuild_layout();
        }
    }

    pub fn on_snapshot(&mut self, snap: LauncherSnapshot) {
        self.home_apps = if !snap.favorites.is_empty() {
            snap.favorites.clone()
        } else {
            snap.preview_apps(6)
        };
        self.all_apps_cache = snap.all_apps_flat();
        self.snapshot = snap;
        self.scanning = false;
        self.hover = HitTarget::None;
        self.clear_drag_state();

        if self.is_search_active() {
            self.refresh_search_results();
        } else if let Some(gid) = self.active_group_picker_id().map(str::to_string) {
            if self.snapshot.folders.iter().any(|f| f.id == gid) {
                self.refresh_group_picker_results();
            } else {
                let _ = self.exit_group_picker();
            }
        }

        let mut non_empty = [false; RAIL_COUNT];
        non_empty[0] = true;
        for (idx, label) in RAIL_LABELS.iter().enumerate().skip(1) {
            if let Some(list) = self.snapshot.groups.get(*label) {
                non_empty[idx] = !list.is_empty();
            }
        }
        self.wave.set_non_empty_slots(non_empty);
        if self.active_slot > 0 && !non_empty[self.active_slot.min(RAIL_COUNT - 1)] {
            self.active_slot = 0;
        }
        if let Some(fid) = self.open_folder_id.clone() {
            if !self.snapshot.folders.iter().any(|f| f.id == fid) {
                self.close_folder();
            }
        }
        self.entrance.restart_list();
        self.rebuild_layout();
    }

    pub fn set_running_exe_keys(&mut self, keys: HashSet<String>) {
        self.running_exe_keys = keys;
    }

    pub fn clear_running_exe_keys(&mut self) {
        self.running_exe_keys.clear();
    }

    pub fn is_app_running(&self, app_id: &str) -> bool {
        if !self.config.edge.switch_to_running {
            return false;
        }
        self.snapshot
            .switch_exe_keys
            .get(app_id)
            .is_some_and(|key| self.running_exe_keys.contains(key))
    }

    pub fn is_target_running(&self, target: &str) -> bool {
        if !self.config.edge.switch_to_running {
            return false;
        }
        let id = fnv1a64_hex(target);
        if let Some(key) = self.snapshot.switch_exe_keys.get(&id) {
            return self.running_exe_keys.contains(key);
        }
        normalize_exe_path_key(target).is_some_and(|key| self.running_exe_keys.contains(&key))
    }

    fn reset_panel_transient_state(&mut self) {
        self.panel_pinned = false;
        self.active_slot = 0;
        self.reset_smooth_motion();
        self.hover = HitTarget::None;
        self.cursor_dip = None;
        self.context_menu = None;
        self.shortcut_help_layout = None;
        self.toast = None;
        self.toast_entered_hold = false;
        self.top_bar = TopBarMode::Hidden;
        self.search_entered_from_peek = false;
        self.search_editor.clear();
        self.search_selected = 0;
        self.clear_search_buffers();
        self.suppressed_hover_folder = None;
        self.pressed_target = None;
        self.press_origin_dip = None;
        self.press_dragged_out = false;
        self.drag.clear();
        self.suppress_next_left_click = false;
        self.keyboard_focus = None;
    }

    pub fn on_show(&mut self) {
        self.is_expanded = true;
        self.is_ambient = false;
        self.reset_panel_transient_state();
        self.reset_micro_ui_on_show();
        self.rail_tab_motion.snap_position(0.0, 1.0);
        self.close_folder();
        self.wave.reset_immediate();
        self.entrance.restart_panel();
        if self.glass_style.reduce_motion {
            self.entrance.step_with_reduced(0.0, true);
        }
        self.on_music_panel_shown();
    }

    pub fn on_hide(&mut self) {
        self.is_expanded = false;
        self.is_ambient = false;
        self.reset_panel_transient_state();
        self.onboarding_btn_hovered = false;
        self.reset_micro_ui_on_hide();
        self.rail_tab_motion.snap_position(0.0, 1.0);
        self.row_motions.clear();
        self.popover_row_motions.clear();
        self.running_exe_keys.clear();
        self.close_folder();
        self.wave.reset_immediate();
        self.entrance.restart_panel();
        self.on_music_panel_hidden(); self.rebuild_layout();
    }

    pub fn enter_ambient(&mut self, time_str: String, date_str: String) {
        self.is_expanded = false;
        self.is_ambient = true;
        self.panel_pinned = false;
        self.ambient_time = time_str;
        self.ambient_date = date_str;
        self.active_slot = 0;
        self.reset_smooth_motion();
        self.hover = HitTarget::None;
        self.cursor_dip = None;
        self.context_menu = None;
        self.shortcut_help_layout = None;
        self.toast = None;
        self.toast_entered_hold = false;
        self.search_editor.clear_ime_preedit();
        self.search_highlights.clear();
        self.top_bar = TopBarMode::Hidden;
        self.clear_drag_state();
        self.reset_micro_ui_on_hide();
        self.close_folder();
        self.wave.reset_immediate();
        self.entrance.restart_panel();
        self.on_music_panel_hidden(); self.rebuild_layout();
    }

    pub fn update_ambient_clock(&mut self, time_str: String, date_str: String) -> bool {
        if self.ambient_time == time_str && self.ambient_date == date_str {
            return false;
        }
        self.ambient_time = time_str;
        self.ambient_date = date_str;
        true
    }

    /// 显示轻量非阻塞操作 Toast；返回 `true` 表示当前处于减少动态效果直达静止态（外部应立刻挂载消失定时器）。
    pub fn show_toast(&mut self, text: impl Into<String>, text_width_dip: f32) -> bool {
        let reduced = self.glass_style.reduce_motion;
        let state = ToastState::new(text, text_width_dip, reduced);
        let holding = state.is_holding();
        self.toast = Some(state);
        self.toast_entered_hold = false;
        holding
    }

    /// 触发当前 Toast 淡出；返回 `true` 表示需要动画帧淡出，`false` 表示已立即移除。
    pub fn begin_toast_fade_out(&mut self) -> bool {
        let reduced = self.glass_style.reduce_motion;
        if let Some(toast) = &mut self.toast {
            if toast.begin_fade_out(reduced) {
                return true;
            }
            self.toast = None;
            self.toast_entered_hold = false;
        }
        false
    }

    pub fn take_toast_entered_hold(&mut self) -> bool {
        std::mem::take(&mut self.toast_entered_hold)
    }

    pub fn toast_rect(&self) -> Option<RectF> {
        let toast = self.toast.as_ref()?;
        if !self.is_expanded || self.is_ambient {
            return None;
        }
        let slide = toast.slide_y_dip(self.glass_style.reduce_motion);
        Some(compute_toast_rect_with_gap(
            self.width_dip,
            self.height_dip,
            self.side,
            self.work_inset_top_dip,
            self.work_inset_bottom_dip,
            toast.text_width_dip,
            slide,
            self.effective_rail_list_gap_dip(),
        ))
    }

    pub fn tick(&mut self, dt_sec: f32) -> bool {
        let reduced = self.glass_style.reduce_motion;
        let wave_done = self.wave.step_with_reduced(dt_sec, reduced);
        self.entrance.step_with_reduced(dt_sec, reduced);

        let style = self.glass_style;
        let mut glass_moving = self.rail_tab_motion.tick(dt_sec, style);
        for m in self.row_motions.values_mut() {
            glass_moving |= m.tick(dt_sec, style);
        }
        glass_moving |= self.popover_launch_btn_motion.tick(dt_sec, style);
        glass_moving |= self.popover_btn_motion.tick(dt_sec, style);
        for m in self.popover_row_motions.values_mut() {
            glass_moving |= m.tick(dt_sec, style);
        }

        let mut toast_animating = false;
        if let Some(toast) = &mut self.toast {
            let out = toast.tick(dt_sec, reduced);
            toast_animating = out.animating;
            if out.entered_hold {
                self.toast_entered_hold = true;
            }
            if out.dismissed {
                self.toast = None;
                self.toast_entered_hold = false;
            }
        }

        let motion_animating = self.tick_smooth_motion(dt_sec);
        let micro_ui_animating = self.tick_micro_ui(dt_sec);

        glass_moving
            || toast_animating
            || micro_ui_animating
            || motion_animating
            || !(wave_done && self.entrance.is_settled())
    }
}

#[cfg(test)]
mod tests;
