use crate::core::config::AppConfig;
use crate::core::context_menu::{ContextMenuAction, ContextMenuState, ContextMenuTarget};
use crate::core::folder_reader;
use crate::core::layout::{
    rail_tab_rect, HitTarget, LayoutFrame, OnboardingLayout, PanelSide, PopoverInput,
    BASE_PANEL_WIDTH_DIP, POPOVER_PANEL_WIDTH_DIP, ROW_HEIGHT_DIP,
};
use crate::core::model::{
    AppEntry, AppKind, FolderItem, FolderKind, FolderSpec, LauncherSnapshot, RectF, WorkerTask,
};
use crate::core::qyin_glass::{GlassMotion, GlassStyle, MotionKind};
use crate::core::search;
use crate::core::wave_physics::{EntranceAnim, WavePhysics, RAIL_COUNT, RAIL_LABELS};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TopBarMode {
    Hidden,
    Search,
    RecordingHotkey {
        status_msg: Option<String>,
        is_error: bool,
    },
}

#[derive(Debug)]
pub enum ClickOutcome {
    None,
    LaunchAndHide(String),
    OpenFolder(String),
    EnterSearch,
    DismissOnboarding,
    ContextMenuExecuted {
        target: ContextMenuTarget,
        action: ContextMenuAction,
    },
    ContextMenuDismissed,
    NeedFrame,
}

/// 主 UI 状态协调器：连接纯逻辑 `core/` 与 `render/`、`platform/`。
pub struct AppState {
    pub config: AppConfig,
    pub snapshot: LauncherSnapshot,
    home_apps: Vec<AppEntry>,
    all_apps_cache: Vec<AppEntry>,
    pub top_bar: TopBarMode,
    pub search_query: String,
    pub search_selected: usize,
    search_results: Vec<AppEntry>,
    pub wave: WavePhysics,
    pub entrance: EntranceAnim,
    pub side: PanelSide,
    pub is_expanded: bool,
    pub is_ambient: bool,
    pub ambient_time: String,
    pub ambient_date: String,
    pub active_slot: usize,
    pub hover: HitTarget,
    pub cursor_dip: Option<(f32, f32)>,
    pub scroll_offset: f32,
    pub scanning: bool,
    pub width_dip: f32,
    pub height_dip: f32,
    pub open_folder_id: Option<String>,
    pub popover_items: Vec<FolderItem>,
    pub popover_loading: bool,
    pub pending_hover_folder: Option<String>,
    pub context_menu: Option<ContextMenuState>,
    pub onboarding_active: bool,
    pub onboarding_layout: Option<OnboardingLayout>,
    pub onboarding_btn_hovered: bool,
    pub layout: LayoutFrame,
    pub glass_style: GlassStyle,
    pub system_reduce_motion: bool,
    pub rail_tab_motion: GlassMotion,
    pub row_motions: HashMap<String, GlassMotion>,
    pub popover_btn_motion: GlassMotion,
    pub popover_row_motions: HashMap<usize, GlassMotion>,
    pub pressed_target: Option<HitTarget>,
    press_origin_dip: Option<(f32, f32)>,
    press_dragged_out: bool,
    pub keyboard_focus: Option<HitTarget>,
}

impl AppState {
    pub fn new(config: AppConfig, width_dip: f32, height_dip: f32) -> Self {
        let side = PanelSide::from_config(&config.edge.side);
        let wave = WavePhysics::new(
            config.appearance.wave_max_offset_px,
            config.appearance.wave_sigma_px,
            config.appearance.exit_lock_ms,
            side == PanelSide::Right,
        );
        let glass_style = GlassStyle {
            density: config.resolved_glass_density(),
            reflection: config.resolved_glass_reflection(),
            reduce_motion: config.appearance.reduce_motion.unwrap_or(false),
            ..GlassStyle::default()
        };
        let mut rail_tab_motion = GlassMotion::new(MotionKind::Tabs);
        rail_tab_motion.snap_position(0.0, 1.0);
        let mut state = Self {
            config,
            snapshot: LauncherSnapshot::default(),
            home_apps: Vec::new(),
            all_apps_cache: Vec::new(),
            top_bar: TopBarMode::Hidden,
            search_query: String::new(),
            search_selected: 0,
            search_results: Vec::new(),
            wave,
            entrance: EntranceAnim::new(),
            side,
            is_expanded: false,
            is_ambient: false,
            ambient_time: String::new(),
            ambient_date: String::new(),
            active_slot: 0,
            hover: HitTarget::None,
            cursor_dip: None,
            scroll_offset: 0.0,
            scanning: true,
            width_dip,
            height_dip,
            open_folder_id: None,
            popover_items: Vec::new(),
            popover_loading: false,
            pending_hover_folder: None,
            context_menu: None,
            onboarding_active: false,
            onboarding_layout: None,
            onboarding_btn_hovered: false,
            layout: LayoutFrame::compute(
                width_dip,
                height_dip,
                side,
                0,
                false,
                0.0,
                &[],
                &[],
                0.0,
                None,
                false,
                false,
            ),
            glass_style,
            system_reduce_motion: false,
            rail_tab_motion,
            row_motions: HashMap::new(),
            popover_btn_motion: GlassMotion::new(MotionKind::Button),
            popover_row_motions: HashMap::new(),
            pressed_target: None,
            press_origin_dip: None,
            press_dragged_out: false,
            keyboard_focus: None,
        };
        state.rebuild_layout();
        state
    }

    pub fn is_visible(&self) -> bool {
        self.is_expanded || self.is_ambient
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

    pub fn home_header_label(&self) -> &'static str {
        if self.active_slot == 0 && !self.is_search_active() {
            if self.snapshot.favorites.is_empty() {
                "快速预览 · 右键固定到 ★ 常用"
            } else {
                "★ 常用"
            }
        } else {
            self.active_label()
        }
    }

    pub fn rail_tab_rect(&self) -> RectF {
        let active_offset = self.wave.offsets[self.active_slot.min(RAIL_COUNT - 1)];
        rail_tab_rect(
            self.layout.rail_rect,
            self.rail_tab_center_y(),
            self.layout.rail_slot_height,
            active_offset,
        )
    }

    pub fn desired_panel_width_dip(&self) -> f32 {
        if self.is_expanded && self.open_folder_id.is_some() {
            POPOVER_PANEL_WIDTH_DIP
        } else {
            BASE_PANEL_WIDTH_DIP
        }
    }

    pub fn open_folder_spec(&self) -> Option<&FolderSpec> {
        let id = self.open_folder_id.as_deref()?;
        self.snapshot.folders.iter().find(|f| f.id == id)
    }

    pub fn find_app(&self, id: &str) -> Option<&AppEntry> {
        self.visible_apps().iter().find(|a| a.id == id)
    }

    pub fn sync_glass_style(&mut self) {
        self.glass_style.density = self.config.resolved_glass_density();
        self.glass_style.reflection = self.config.resolved_glass_reflection();
        self.glass_style.reduce_motion = self
            .config
            .appearance
            .reduce_motion
            .unwrap_or(self.system_reduce_motion);
    }

    pub fn set_system_reduce_motion(&mut self, reduced: bool) {
        self.system_reduce_motion = reduced;
        self.sync_glass_style();
    }

    pub fn apply_config(&mut self, config: AppConfig) {
        self.side = PanelSide::from_config(&config.edge.side);
        self.wave.set_params(
            config.appearance.wave_max_offset_px,
            config.appearance.wave_sigma_px,
            config.appearance.exit_lock_ms,
            self.side == PanelSide::Right,
        );
        self.config = config;
        self.sync_glass_style();
        self.close_context_menu();
        self.close_folder();
        self.rebuild_layout();
    }

    pub fn on_resize(&mut self, width_dip: f32, height_dip: f32) {
        self.width_dip = width_dip;
        self.height_dip = height_dip;
        self.rebuild_layout();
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

        if self.is_search_active() {
            self.refresh_search_results();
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

    pub fn is_search_active(&self) -> bool {
        self.top_bar == TopBarMode::Search
    }

    pub fn is_recording_hotkey(&self) -> bool {
        matches!(self.top_bar, TopBarMode::RecordingHotkey { .. })
    }

    pub fn enter_search_mode(&mut self) {
        self.top_bar = TopBarMode::Search;
        self.search_query.clear();
        self.search_selected = 0;
        self.scroll_offset = 0.0;
        self.hover = HitTarget::None;
        self.context_menu = None;
        self.close_folder();
        self.refresh_search_results();
        self.entrance.restart_list();
        self.rebuild_layout();
    }

    pub fn enter_hotkey_recording(&mut self) {
        self.top_bar = TopBarMode::RecordingHotkey {
            status_msg: None,
            is_error: false,
        };
        self.search_query.clear();
        self.search_selected = 0;
        self.hover = HitTarget::None;
        self.context_menu = None;
        self.close_folder();
        self.rebuild_layout();
    }

    pub fn set_hotkey_record_status(&mut self, msg: String, is_error: bool) {
        if matches!(self.top_bar, TopBarMode::RecordingHotkey { .. }) {
            self.top_bar = TopBarMode::RecordingHotkey {
                status_msg: Some(msg),
                is_error,
            };
        }
    }

    fn refresh_search_results(&mut self) {
        self.search_results = search::filter_apps(&self.all_apps_cache, &self.search_query);
        if self.search_results.is_empty() || self.search_selected >= self.search_results.len() {
            self.search_selected = 0;
        }
    }

    pub fn on_search_char(&mut self, ch: char) -> bool {
        if !self.is_search_active() || ch.is_control() {
            return false;
        }
        if self.search_query.chars().count() >= 48 {
            return false;
        }
        self.search_query.push(ch);
        self.search_selected = 0;
        self.scroll_offset = 0.0;
        self.refresh_search_results();
        self.rebuild_layout();
        true
    }

    pub fn on_search_backspace(&mut self) -> bool {
        if !self.is_search_active() {
            return false;
        }
        if self.search_query.pop().is_none() {
            return false;
        }
        self.search_selected = 0;
        self.scroll_offset = 0.0;
        self.refresh_search_results();
        self.rebuild_layout();
        true
    }

    pub fn on_search_move_selection(&mut self, delta: isize) -> bool {
        if !self.is_search_active() || self.search_results.is_empty() {
            return false;
        }
        let len = self.search_results.len() as isize;
        let next = (self.search_selected as isize + delta).rem_euclid(len) as usize;
        if next == self.search_selected {
            return false;
        }
        self.search_selected = next;
        self.ensure_search_selection_visible();
        self.rebuild_layout();
        true
    }

    fn ensure_search_selection_visible(&mut self) {
        let safe_h = (self.layout.list_clip_rect.h - 8.0).max(ROW_HEIGHT_DIP);
        let item_top = self.search_selected as f32 * ROW_HEIGHT_DIP;
        let item_bot = item_top + ROW_HEIGHT_DIP;
        if item_top < self.scroll_offset {
            self.scroll_offset = item_top;
        } else if item_bot > self.scroll_offset + safe_h {
            self.scroll_offset = (item_bot - safe_h).max(0.0);
        }
    }

    pub fn selected_search_target(&self) -> Option<String> {
        if !self.is_search_active() {
            return None;
        }
        self.search_results
            .get(self.search_selected)
            .or_else(|| self.search_results.first())
            .map(|a| a.target.clone())
    }

    pub fn on_show(&mut self) {
        self.is_expanded = true;
        self.is_ambient = false;
        self.active_slot = 0;
        self.scroll_offset = 0.0;
        self.hover = HitTarget::None;
        self.cursor_dip = None;
        self.context_menu = None;
        self.top_bar = TopBarMode::Hidden;
        self.search_query.clear();
        self.search_selected = 0;
        self.search_results.clear();
        self.pressed_target = None;
        self.press_origin_dip = None;
        self.press_dragged_out = false;
        self.keyboard_focus = None;
        self.rail_tab_motion.snap_position(0.0, 1.0);
        self.close_folder();
        self.wave.reset_immediate();
        self.entrance.restart_panel();
        if self.glass_style.reduce_motion {
            self.entrance.step_with_reduced(0.0, true);
        }
        self.rebuild_layout();
    }

    pub fn on_hide(&mut self) {
        self.is_expanded = false;
        self.is_ambient = false;
        self.active_slot = 0;
        self.scroll_offset = 0.0;
        self.hover = HitTarget::None;
        self.cursor_dip = None;
        self.context_menu = None;
        self.onboarding_btn_hovered = false;
        self.top_bar = TopBarMode::Hidden;
        self.search_query.clear();
        self.search_selected = 0;
        self.search_results.clear();
        self.pressed_target = None;
        self.press_origin_dip = None;
        self.press_dragged_out = false;
        self.keyboard_focus = None;
        self.rail_tab_motion.snap_position(0.0, 1.0);
        self.row_motions.clear();
        self.popover_row_motions.clear();
        self.close_folder();
        self.wave.reset_immediate();
        self.rebuild_layout();
    }

    pub fn enter_ambient(&mut self, time_str: String, date_str: String) {
        self.is_expanded = false;
        self.is_ambient = true;
        self.ambient_time = time_str;
        self.ambient_date = date_str;
        self.active_slot = 0;
        self.scroll_offset = 0.0;
        self.hover = HitTarget::None;
        self.cursor_dip = None;
        self.context_menu = None;
        self.top_bar = TopBarMode::Hidden;
        self.close_folder();
        self.wave.reset_immediate();
        self.entrance.restart_panel();
        self.rebuild_layout();
    }

    pub fn update_ambient_clock(&mut self, time_str: String, date_str: String) -> bool {
        if self.ambient_time == time_str && self.ambient_date == date_str {
            return false;
        }
        self.ambient_time = time_str;
        self.ambient_date = date_str;
        true
    }

    /// 根据右键坐标自动识别目标并弹出自绘磨砂右键菜单。
    pub fn open_context_menu_at(&mut self, x: f32, y: f32) -> bool {
        self.pending_hover_folder = None;
        if self.wave.is_scrubbing {
            self.wave.on_leave_rail();
        }
        let target = match self.layout.hit_test(x, y) {
            HitTarget::AppRow(id) => {
                let Some(entry) = self.find_app(&id).cloned() else {
                    return false;
                };
                let fav_pos = self
                    .snapshot
                    .favorites
                    .iter()
                    .position(|f| f.id == entry.id || f.name.eq_ignore_ascii_case(&entry.name));
                let fav_len = self.snapshot.favorites.len();
                let (can_move_fav_up, can_move_fav_down) = match fav_pos {
                    Some(pos) => (pos > 0, pos + 1 < fav_len),
                    None => (false, false),
                };
                let can_run_as_admin = matches!(entry.kind, AppKind::Exe | AppKind::Shortcut)
                    && !entry.target.to_ascii_lowercase().ends_with(".url");
                ContextMenuTarget::App {
                    name: entry.name,
                    target: entry.target,
                    is_favorite: entry.is_favorite,
                    can_move_fav_up,
                    can_move_fav_down,
                    is_custom: entry.is_custom,
                    is_uwp: entry.kind == AppKind::Uwp,
                    can_run_as_admin,
                }
            }
            HitTarget::PopoverFileRow(idx) => {
                let Some(item) = self.popover_items.get(idx).cloned() else {
                    return false;
                };
                let is_favorite = self
                    .config
                    .favorites
                    .apps
                    .iter()
                    .any(|f| f.eq_ignore_ascii_case(&item.name));
                ContextMenuTarget::PopoverFile {
                    name: item.name,
                    path: item.path,
                    is_dir: item.is_dir,
                    is_favorite,
                }
            }
            HitTarget::FolderRow(id) => {
                let total = self.snapshot.folders.len();
                let Some((idx, spec)) = self
                    .snapshot
                    .folders
                    .iter()
                    .enumerate()
                    .find(|(_, f)| f.id == id)
                else {
                    return false;
                };
                ContextMenuTarget::Folder {
                    id: spec.id.clone(),
                    path: spec.path.clone(),
                    can_move_up: idx > 0,
                    can_move_down: idx + 1 < total,
                }
            }
            _ => ContextMenuTarget::Blank,
        };

        self.context_menu = Some(ContextMenuState::open(
            target,
            x,
            y,
            self.width_dip,
            self.height_dip,
        ));
        true
    }

    pub fn close_context_menu(&mut self) -> bool {
        self.context_menu.take().is_some()
    }

    pub fn open_folder(&mut self, folder_id: &str) -> Option<WorkerTask> {
        let spec = self.snapshot.folders.iter().find(|f| f.id == folder_id)?.clone();
        self.open_folder_id = Some(spec.id.clone());
        self.pending_hover_folder = None;

        match spec.kind {
            FolderKind::AppGroup => {
                self.popover_loading = false;
                self.popover_items = folder_reader::resolve_app_group_items(&spec, &self.snapshot);
                self.rebuild_layout();
                None
            }
            FolderKind::Directory => {
                self.popover_loading = true;
                self.popover_items.clear();
                self.rebuild_layout();
                spec.path.map(|path| WorkerTask::ReadFolder {
                    folder_id: spec.id,
                    path,
                    max_items: spec.max_items,
                    icon_style: self.config.resolved_icon_style(),
                })
            }
        }
    }

    pub fn close_folder(&mut self) -> bool {
        let was_open = self.open_folder_id.take().is_some();
        self.popover_items.clear();
        self.popover_loading = false;
        self.pending_hover_folder = None;
        if was_open {
            self.rebuild_layout();
        }
        was_open
    }

    pub fn on_folder_items_ready(&mut self, folder_id: &str, items: Vec<FolderItem>) -> bool {
        if self.open_folder_id.as_deref() != Some(folder_id) {
            return false;
        }
        self.popover_loading = false;
        self.popover_items = items;
        self.rebuild_layout();
        true
    }

    pub fn target_rect(&self, target: &HitTarget) -> Option<RectF> {
        if let Some(amb) = &self.layout.ambient {
            if let HitTarget::AppRow(id) = target {
                return amb.rows.iter().find(|r| &r.id == id).map(|r| r.rect);
            }
            return None;
        }
        match target {
            HitTarget::AppRow(id) => self
                .layout
                .rows
                .iter()
                .find(|r| !r.is_folder && &r.id == id)
                .map(|r| r.rect),
            HitTarget::FolderRow(id) => self
                .layout
                .rows
                .iter()
                .find(|r| r.is_folder && &r.id == id)
                .map(|r| r.rect),
            HitTarget::PopoverOpenDirButton => self.layout.popover.as_ref().and_then(|p| p.open_dir_btn),
            HitTarget::PopoverFileRow(idx) => self
                .layout
                .popover
                .as_ref()
                .and_then(|p| p.rows.iter().find(|r| r.index == *idx))
                .map(|r| r.rect),
            HitTarget::RailSlot(slot) => {
                let cy = self.layout.rail_slot_centers[(*slot).min(RAIL_COUNT - 1)];
                let h = self.layout.rail_slot_height.max(18.0);
                Some(RectF {
                    x: self.layout.rail_rect.x,
                    y: cy - h * 0.5,
                    w: self.layout.rail_rect.w,
                    h,
                })
            }
            HitTarget::SearchButton => self.layout.top_bar_rect,
            _ => None,
        }
    }

    pub fn rail_tab_center_y(&self) -> f32 {
        let pos = self.rail_tab_motion.position.x.clamp(0.0, (RAIL_COUNT - 1) as f64) as f32;
        let idx0 = (pos.floor() as usize).min(RAIL_COUNT - 1);
        let idx1 = (idx0 + 1).min(RAIL_COUNT - 1);
        let frac = (pos - idx0 as f32).clamp(0.0, 1.0);
        let y0 = self.layout.rail_slot_centers[idx0];
        let y1 = self.layout.rail_slot_centers[idx1];
        y0 + (y1 - y0) * frac
    }

    pub fn row_motion_ref(&self, id: &str) -> Option<&GlassMotion> {
        self.row_motions.get(id)
    }

    pub fn popover_row_motion_ref(&self, idx: usize) -> Option<&GlassMotion> {
        self.popover_row_motions.get(&idx)
    }

    fn motion_for_target_mut(&mut self, target: &HitTarget) -> Option<&mut GlassMotion> {
        match target {
            HitTarget::AppRow(id) | HitTarget::FolderRow(id) => Some(
                self.row_motions
                    .entry(id.clone())
                    .or_insert_with(|| GlassMotion::new(MotionKind::Button)),
            ),
            HitTarget::PopoverOpenDirButton => Some(&mut self.popover_btn_motion),
            HitTarget::PopoverFileRow(idx) => Some(
                self.popover_row_motions
                    .entry(*idx)
                    .or_insert_with(|| GlassMotion::new(MotionKind::Button)),
            ),
            HitTarget::RailSlot(_) => Some(&mut self.rail_tab_motion),
            _ => None,
        }
    }

    /// 鼠标按下：接入青音 2.0 按压与连续拖动物理（保留中途再接手的速度）。
    pub fn on_pointer_down(&mut self, x: f32, y: f32) -> bool {
        self.cursor_dip = Some((x, y));
        if self.context_menu.is_some() {
            return false;
        }
        if let Some(ob) = &self.onboarding_layout {
            if ob.card_rect.contains(x, y) {
                self.pressed_target = None;
                self.press_origin_dip = None;
                self.press_dragged_out = false;
                return false;
            }
        }
        let hit = self.layout.hit_test(x, y);
        if matches!(hit, HitTarget::None | HitTarget::SearchButton) {
            self.pressed_target = None;
            self.press_origin_dip = None;
            self.press_dragged_out = false;
            return false;
        }

        let reduced = self.glass_style.reduce_motion;
        self.keyboard_focus = None;
        self.pressed_target = Some(hit.clone());
        self.press_origin_dip = Some((x, y));
        self.press_dragged_out = false;

        if let HitTarget::RailSlot(slot) = hit {
            self.rail_tab_motion.begin(reduced);
            if self.wave.slot_has_items(slot) {
                self.rail_tab_motion
                    .set_position_target(slot as f64, 1.0, reduced);
            }
            return true;
        }

        let rect = self.target_rect(&hit);
        if let Some(m) = self.motion_for_target_mut(&hit) {
            m.begin(reduced);
            if let Some(r) = rect {
                let lx = ((x - (r.x + r.w * 0.5)) / (r.w * 0.5).max(1.0)).clamp(-1.0, 1.0);
                let ly = ((y - (r.y + r.h * 0.5)) / (r.h * 0.5).max(1.0)).clamp(-1.0, 1.0);
                m.hover_light(lx, ly, reduced);
            }
        }
        true
    }

    /// 捕获丢失、失焦或系统取消时安全回弹所有按压弹簧，绝不误发点击。
    pub fn on_pointer_cancel(&mut self) -> bool {
        let Some(target) = self.pressed_target.take() else {
            return false;
        };
        self.press_origin_dip = None;
        self.press_dragged_out = false;
        let style = self.glass_style;
        let active_slot = self.active_slot;
        if matches!(target, HitTarget::RailSlot(_)) {
            self.rail_tab_motion
                .set_position_target(active_slot as f64, 1.0, style.reduce_motion);
            self.rail_tab_motion.end(false, true, style);
            return true;
        }
        if let Some(m) = self.motion_for_target_mut(&target) {
            m.end(false, true, style);
        }
        true
    }

    /// 处理指针移动；返回 `(changed, should_arm_folder_timer)`。
    pub fn on_pointer_move(&mut self, x: f32, y: f32, now_ms: u64) -> (bool, bool) {
        let prev_cursor = self.cursor_dip;
        self.cursor_dip = Some((x, y));
        let cursor_moved = prev_cursor
            .map(|(px, py)| (x - px).hypot(y - py) >= 1.5)
            .unwrap_or(true);

        // 按住拖动中的青音 2.0 连续跟随与非线性微拖
        if let Some(pressed) = self.pressed_target.clone() {
            let style = self.glass_style;
            if matches!(pressed, HitTarget::RailSlot(_)) {
                let centers = self.layout.rail_slot_centers;
                let _ = self.wave.on_rail_pointer(x, y, now_ms, &centers);
                let slot = self.layout.rail_slot_for_y(y);
                let continuous = self.continuous_rail_slot_for_y(y);
                self.rail_tab_motion
                    .set_position_target(continuous, 1.0, style.reduce_motion);
                if self.wave.slot_has_items(slot) && slot != self.active_slot {
                    self.active_slot = slot;
                    self.scroll_offset = 0.0;
                    if slot != 0 {
                        self.close_folder();
                    }
                    self.entrance.restart_list();
                }
                self.hover = HitTarget::RailSlot(slot);
                self.rebuild_layout();
                return (true, false);
            }

            if let (Some(r), Some((ox, oy))) = (self.target_rect(&pressed), self.press_origin_dip) {
                let rx = f64::from(x - ox) / f64::from(r.w.max(32.0));
                let ry = f64::from(y - oy) / f64::from(r.h.max(24.0));
                let far_out = x < r.x - 32.0
                    || x > r.x + r.w + 32.0
                    || y < r.y - 26.0
                    || y > r.y + r.h + 26.0;
                self.press_dragged_out = far_out;
                if let Some(m) = self.motion_for_target_mut(&pressed) {
                    if far_out {
                        m.drag(0.0, 0.0, style);
                    } else {
                        m.drag(rx, ry, style);
                    }
                }
                return (true, false);
            }
        }

        if self.is_ambient && !self.is_expanded {
            let new_hover = self.layout.hit_test(x, y);
            let hover_changed = new_hover != self.hover;
            self.hover = new_hover.clone();
            self.update_hover_light(&new_hover, x, y);
            let reactive = cursor_moved && !matches!(self.hover, HitTarget::None);
            return (hover_changed || reactive, false);
        }

        if let Some(menu) = &mut self.context_menu {
            let hover_changed = menu.update_hover(x, y);
            let near_menu = cursor_moved && menu.contains(x, y);
            return (hover_changed || near_menu, false);
        }

        if let Some(ob) = &self.onboarding_layout {
            let over_btn = ob.button_rect.contains(x, y);
            let btn_changed = over_btn != self.onboarding_btn_hovered;
            self.onboarding_btn_hovered = over_btn;
            if ob.card_rect.contains(x, y) {
                if self.wave.is_scrubbing {
                    self.wave.on_leave_rail();
                    self.rebuild_layout();
                    return (true, false);
                }
                self.pending_hover_folder = None;
                return (btn_changed, false);
            }
            if btn_changed {
                return (true, false);
            }
        }

        let mut changed = false;
        let mut arm_folder_timer = false;

        if self.layout.is_in_rail_band(x, y) {
            let centers = self.layout.rail_slot_centers;
            let allow_switch = self.wave.on_rail_pointer(x, y, now_ms, &centers);
            let slot = self.layout.rail_slot_for_y(y);

            let mut need_layout = false;
            if allow_switch && slot != self.active_slot && self.wave.slot_has_items(slot) {
                self.active_slot = slot;
                self.rail_tab_motion.set_position_target(
                    slot as f64,
                    1.0,
                    self.glass_style.reduce_motion,
                );
                self.scroll_offset = 0.0;
                if slot != 0 {
                    self.close_folder();
                }
                self.entrance.restart_list();
                need_layout = true;
            }
            self.pending_hover_folder = None;
            if self.hover != HitTarget::RailSlot(slot) {
                self.hover = HitTarget::RailSlot(slot);
                need_layout = true;
            }
            if need_layout {
                self.rebuild_layout();
            }
            changed = true;
        } else {
            let mut need_layout = false;
            if self.wave.is_scrubbing {
                self.wave.on_leave_rail();
                changed = true;
                need_layout = true;
            }
            let new_hover = self.layout.hit_test(x, y);
            match &new_hover {
                HitTarget::FolderRow(fid) => {
                    if self.open_folder_id.as_deref() != Some(fid.as_str())
                        && self.pending_hover_folder.as_deref() != Some(fid.as_str())
                    {
                        self.pending_hover_folder = Some(fid.clone());
                        arm_folder_timer = true;
                    }
                }
                _ => {
                    self.pending_hover_folder = None;
                }
            }
            self.update_hover_light(&new_hover, x, y);
            if new_hover != self.hover {
                self.hover = new_hover;
                changed = true;
            } else if cursor_moved && self.has_reactive_glass_under(x, y) {
                changed = true;
            }
            if need_layout {
                self.rebuild_layout();
            }
        }

        (changed, arm_folder_timer)
    }

    fn continuous_rail_slot_for_y(&self, y: f32) -> f64 {
        let y0 = self.layout.rail_slot_centers[0];
        let y_last = self.layout.rail_slot_centers[RAIL_COUNT - 1];
        let span = (y_last - y0).max(1.0);
        (f64::from(y - y0) / f64::from(span) * ((RAIL_COUNT - 1) as f64))
            .clamp(0.0, (RAIL_COUNT - 1) as f64)
    }

    fn update_hover_light(&mut self, target: &HitTarget, x: f32, y: f32) {
        let reduced = self.glass_style.reduce_motion;
        if let Some(r) = self.target_rect(target) {
            let lx = ((x - (r.x + r.w * 0.5)) / (r.w * 0.5).max(1.0)).clamp(-1.0, 1.0);
            let ly = ((y - (r.y + r.h * 0.5)) / (r.h * 0.5).max(1.0)).clamp(-1.0, 1.0);
            if let Some(m) = self.motion_for_target_mut(target) {
                m.hover_light(lx, ly, reduced);
            }
        }
    }

    fn has_reactive_glass_under(&self, x: f32, y: f32) -> bool {
        if !matches!(self.hover, HitTarget::None | HitTarget::RailSlot(_)) {
            return true;
        }
        if let Some(pop) = &self.layout.popover {
            let r = pop.panel_rect;
            if x >= r.x - 40.0 && x <= r.x + r.w + 40.0 && y >= r.y - 40.0 && y <= r.y + r.h + 40.0 {
                return true;
            }
        }
        false
    }

    pub fn on_pointer_leave(&mut self) -> bool {
        let had_cursor = self.cursor_dip.take().is_some();
        if let Some(menu) = &mut self.context_menu {
            let hovered = menu.hovered_index.take().is_some();
            return hovered || had_cursor;
        }
        let mut changed = had_cursor;
        self.pending_hover_folder = None;
        if self.wave.is_scrubbing {
            self.wave.on_leave_rail();
            changed = true;
            self.rebuild_layout();
        }
        if self.hover != HitTarget::None {
            self.hover = HitTarget::None;
            changed = true;
        }
        changed
    }

    pub fn on_wheel(&mut self, delta_lines: f32) -> bool {
        if self.context_menu.is_some() || self.layout.max_scroll <= 0.0 {
            return false;
        }
        let next = (self.scroll_offset - delta_lines * 42.0).clamp(0.0, self.layout.max_scroll);
        if (next - self.scroll_offset).abs() > 0.5 {
            self.scroll_offset = next;
            self.rebuild_layout();
            return true;
        }
        false
    }

    pub fn on_left_click(&mut self, x: f32, y: f32) -> ClickOutcome {
        if let Some(menu) = self.context_menu.take() {
            self.pressed_target = None;
            self.press_origin_dip = None;
            self.press_dragged_out = false;
            if let Some(idx) = menu.hit_test_index(x, y) {
                let action = menu.items[idx].action;
                return ClickOutcome::ContextMenuExecuted {
                    target: menu.target,
                    action,
                };
            }
            if menu.contains(x, y) {
                self.context_menu = Some(menu);
                return ClickOutcome::None;
            }
            return ClickOutcome::ContextMenuDismissed;
        }

        if let Some(ob) = &self.onboarding_layout {
            if ob.button_rect.contains(x, y) {
                return ClickOutcome::DismissOnboarding;
            }
            if ob.card_rect.contains(x, y) {
                return ClickOutcome::None;
            }
        }

        let style = self.glass_style;
        let pressed = self.pressed_target.take();
        self.press_origin_dip = None;
        let dragged_out = self.press_dragged_out;
        self.press_dragged_out = false;

        let current_hit = self.layout.hit_test(x, y);

        // 连续字母轨松手：吸附到最近有效槽位并保留速度
        if matches!(pressed, Some(HitTarget::RailSlot(_))) {
            let slot = self.layout.rail_slot_for_y(y);
            let switched = self.wave.slot_has_items(slot)
                && (slot != self.active_slot || self.is_search_active());
            if switched {
                if self.is_search_active() {
                    self.top_bar = TopBarMode::Hidden;
                    self.search_query.clear();
                    self.search_results.clear();
                    self.search_selected = 0;
                }
                self.active_slot = slot;
                self.scroll_offset = 0.0;
                if slot != 0 {
                    self.close_folder();
                }
                self.entrance.restart_list();
            }
            let target_slot = self.active_slot;
            self.rail_tab_motion
                .set_position_target(target_slot as f64, 1.0, style.reduce_motion);
            self.rail_tab_motion.end(true, false, style);
            self.rebuild_layout();
            return ClickOutcome::NeedFrame;
        }

        // 若此前按住了按钮/行但拖出了有效区，取消点击并平滑回弹
        if let Some(ref p_target) = pressed {
            let same_target = !dragged_out && (&current_hit == p_target);
            if let Some(m) = self.motion_for_target_mut(p_target) {
                m.end(same_target, !same_target, style);
            }
            if !same_target {
                return ClickOutcome::NeedFrame;
            }
        }

        self.activate_target(current_hit)
    }

    fn activate_target(&mut self, target: HitTarget) -> ClickOutcome {
        let style = self.glass_style;
        match target {
            HitTarget::RailSlot(slot) => {
                if self.wave.slot_has_items(slot)
                    && (slot != self.active_slot || self.is_search_active())
                {
                    if self.is_search_active() {
                        self.top_bar = TopBarMode::Hidden;
                        self.search_query.clear();
                        self.search_results.clear();
                        self.search_selected = 0;
                    }
                    self.active_slot = slot;
                    self.rail_tab_motion.set_position_target(
                        slot as f64,
                        1.0,
                        style.reduce_motion,
                    );
                    self.scroll_offset = 0.0;
                    if slot != 0 {
                        self.close_folder();
                    }
                    self.entrance.restart_list();
                    self.rebuild_layout();
                    return ClickOutcome::NeedFrame;
                }
                ClickOutcome::None
            }
            HitTarget::AppRow(id) => {
                if let Some(app) = self.find_app(&id) {
                    ClickOutcome::LaunchAndHide(app.target.clone())
                } else {
                    ClickOutcome::None
                }
            }
            HitTarget::FolderRow(id) => {
                if self.open_folder_id.as_deref() == Some(id.as_str()) {
                    if let Some(path) = self.open_folder_spec().and_then(|f| f.path.clone()) {
                        return ClickOutcome::LaunchAndHide(path);
                    }
                    return ClickOutcome::None;
                }
                ClickOutcome::OpenFolder(id)
            }
            HitTarget::PopoverOpenDirButton => {
                if let Some(path) = self.open_folder_spec().and_then(|f| f.path.clone()) {
                    ClickOutcome::LaunchAndHide(path)
                } else {
                    ClickOutcome::None
                }
            }
            HitTarget::PopoverFileRow(idx) => {
                if let Some(item) = self.popover_items.get(idx) {
                    ClickOutcome::LaunchAndHide(item.path.clone())
                } else {
                    ClickOutcome::None
                }
            }
            HitTarget::SearchButton => ClickOutcome::EnterSearch,
            _ => ClickOutcome::None,
        }
    }

    /// 键盘方向键 / Home / End 移动当前焦点行（支持主列表、弹出文件夹与壁纸欣赏态）。
    pub fn on_keyboard_move_vertical(&mut self, delta: isize) -> bool {
        if self.is_search_active() {
            return self.on_search_move_selection(delta);
        }
        // 若焦点在字母轨，上下键直接在有效字母槽间连续切换
        if matches!(self.keyboard_focus, Some(HitTarget::RailSlot(_))) {
            return self.step_active_rail_slot(delta);
        }
        // 若焦点在弹出文件夹，先在打开按钮与文件行间切换
        if let Some(pop) = &self.layout.popover {
            let mut targets: Vec<HitTarget> = Vec::new();
            if pop.open_dir_btn.is_some() {
                targets.push(HitTarget::PopoverOpenDirButton);
            }
            for r in &pop.rows {
                targets.push(HitTarget::PopoverFileRow(r.index));
            }
            if !targets.is_empty()
                && matches!(
                    self.keyboard_focus,
                    Some(HitTarget::PopoverOpenDirButton | HitTarget::PopoverFileRow(_))
                )
            {
                let cur = self
                    .keyboard_focus
                    .as_ref()
                    .and_then(|f| targets.iter().position(|t| t == f))
                    .unwrap_or(0);
                let next = (cur as isize + delta).rem_euclid(targets.len() as isize) as usize;
                self.keyboard_focus = Some(targets[next].clone());
                return true;
            }
        }

        let rows = if let Some(amb) = &self.layout.ambient {
            &amb.rows
        } else {
            &self.layout.rows
        };
        if rows.is_empty() {
            return false;
        }
        let targets: Vec<HitTarget> = rows
            .iter()
            .map(|r| {
                if r.is_folder {
                    HitTarget::FolderRow(r.id.clone())
                } else {
                    HitTarget::AppRow(r.id.clone())
                }
            })
            .collect();
        let next_idx = match self
            .keyboard_focus
            .as_ref()
            .and_then(|f| targets.iter().position(|t| t == f))
        {
            Some(cur) => (cur as isize + delta).rem_euclid(targets.len() as isize) as usize,
            None => {
                if delta >= 0 {
                    0
                } else {
                    targets.len() - 1
                }
            }
        };
        self.keyboard_focus = Some(targets[next_idx].clone());
        self.ensure_list_row_visible(next_idx);
        self.rebuild_layout();
        true
    }

    pub fn on_keyboard_home_end(&mut self, to_end: bool) -> bool {
        if self.is_search_active() {
            if self.search_results.is_empty() {
                return false;
            }
            self.search_selected = if to_end {
                self.search_results.len() - 1
            } else {
                0
            };
            self.ensure_search_selection_visible();
            self.rebuild_layout();
            return true;
        }
        let rows = if let Some(amb) = &self.layout.ambient {
            &amb.rows
        } else {
            &self.layout.rows
        };
        if rows.is_empty() {
            return false;
        }
        let idx = if to_end { rows.len() - 1 } else { 0 };
        let r = &rows[idx];
        self.keyboard_focus = Some(if r.is_folder {
            HitTarget::FolderRow(r.id.clone())
        } else {
            HitTarget::AppRow(r.id.clone())
        });
        self.ensure_list_row_visible(idx);
        self.rebuild_layout();
        true
    }

    /// 键盘 Tab / Shift+Tab 在主要区域间切换焦点（字母切换轨 ↔ 主列表 ↔ 弹出文件夹）。
    pub fn on_keyboard_tab(&mut self, reverse: bool) -> bool {
        if self.is_ambient && !self.is_expanded {
            return self.on_keyboard_move_vertical(if reverse { -1 } else { 1 });
        }
        let mut zones: Vec<HitTarget> = vec![HitTarget::RailSlot(self.active_slot)];
        if let Some(first) = self.layout.rows.first() {
            zones.push(if first.is_folder {
                HitTarget::FolderRow(first.id.clone())
            } else {
                HitTarget::AppRow(first.id.clone())
            });
        }
        if let Some(pop) = &self.layout.popover {
            if pop.open_dir_btn.is_some() {
                zones.push(HitTarget::PopoverOpenDirButton);
            } else if let Some(r0) = pop.rows.first() {
                zones.push(HitTarget::PopoverFileRow(r0.index));
            }
        }
        if zones.is_empty() {
            return false;
        }
        let cur_zone = match &self.keyboard_focus {
            Some(HitTarget::RailSlot(_)) => Some(0),
            Some(HitTarget::AppRow(_) | HitTarget::FolderRow(_)) => Some(1),
            Some(HitTarget::PopoverOpenDirButton | HitTarget::PopoverFileRow(_)) => Some(2),
            _ => None,
        };
        let next_zone = match cur_zone {
            Some(i) => {
                let step = if reverse { -1 } else { 1 };
                (i as isize + step).rem_euclid(zones.len() as isize) as usize
            }
            None => 0,
        };
        self.keyboard_focus = Some(zones[next_zone.min(zones.len() - 1)].clone());
        true
    }

    /// 在非空字母轨槽位间前后切换并同步青音连续切换弹簧。
    pub fn step_active_rail_slot(&mut self, delta: isize) -> bool {
        let non_empty: Vec<usize> = (0..RAIL_COUNT)
            .filter(|&i| self.wave.slot_has_items(i))
            .collect();
        if non_empty.is_empty() {
            return false;
        }
        let cur_pos = non_empty
            .iter()
            .position(|&s| s == self.active_slot)
            .unwrap_or(0);
        let next_pos = (cur_pos as isize + delta).rem_euclid(non_empty.len() as isize) as usize;
        let next_slot = non_empty[next_pos];
        if next_slot == self.active_slot && matches!(self.keyboard_focus, Some(HitTarget::RailSlot(_))) {
            return false;
        }
        self.active_slot = next_slot;
        self.keyboard_focus = Some(HitTarget::RailSlot(next_slot));
        self.scroll_offset = 0.0;
        if next_slot != 0 {
            self.close_folder();
        }
        self.rail_tab_motion
            .set_position_target(next_slot as f64, 1.0, self.glass_style.reduce_motion);
        if !self.glass_style.reduce_motion {
            self.rail_tab_motion.begin(false);
            self.rail_tab_motion.end(true, false, self.glass_style);
        }
        self.entrance.restart_list();
        self.rebuild_layout();
        true
    }

    /// 回车 / 空格激活当前键盘焦点项并触发青音标准轻点脉冲。
    pub fn on_keyboard_activate(&mut self) -> ClickOutcome {
        if self.is_search_active() {
            if let Some(target) = self.selected_search_target() {
                return ClickOutcome::LaunchAndHide(target);
            }
            return ClickOutcome::None;
        }
        let Some(focus) = self.keyboard_focus.clone() else {
            return ClickOutcome::None;
        };
        let style = self.glass_style;
        if let Some(m) = self.motion_for_target_mut(&focus) {
            m.trigger_keyboard_tap(style);
        }
        self.activate_target(focus)
    }

    fn ensure_list_row_visible(&mut self, row_idx: usize) {
        if self.layout.max_scroll <= 0.0 {
            return;
        }
        let safe_h = (self.layout.list_clip_rect.h - 8.0).max(ROW_HEIGHT_DIP);
        let item_top = row_idx as f32 * ROW_HEIGHT_DIP;
        let item_bot = item_top + ROW_HEIGHT_DIP;
        if item_top < self.scroll_offset {
            self.scroll_offset = item_top;
        } else if item_bot > self.scroll_offset + safe_h {
            self.scroll_offset = (item_bot - safe_h).clamp(0.0, self.layout.max_scroll);
        }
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
        glass_moving |= self.popover_btn_motion.tick(dt_sec, style);
        for m in self.popover_row_motions.values_mut() {
            glass_moving |= m.tick(dt_sec, style);
        }
        glass_moving || !(wave_done && self.entrance.is_settled())
    }

    pub fn visible_apps(&self) -> &[AppEntry] {
        if self.is_search_active() {
            return &self.search_results;
        }
        if self.active_slot == 0 {
            return &self.home_apps;
        }
        let label = RAIL_LABELS[self.active_slot.min(RAIL_COUNT - 1)];
        self.snapshot
            .groups
            .get(label)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub fn visible_folders(&self) -> &[FolderSpec] {
        if self.is_search_active() {
            return &[];
        }
        if self.active_slot == 0 {
            &self.snapshot.folders
        } else {
            &[]
        }
    }

    pub fn active_label(&self) -> &'static str {
        RAIL_LABELS[self.active_slot.min(RAIL_COUNT - 1)]
    }

    pub fn rebuild_layout(&mut self) {
        if self.is_ambient && !self.is_expanded {
            let app_ids: Vec<String> = self.home_apps.iter().map(|a| a.id.clone()).collect();
            self.onboarding_layout = None;
            self.layout = LayoutFrame::compute_ambient(
                self.width_dip,
                self.height_dip,
                self.side,
                &app_ids,
            );
            return;
        }

        let app_ids: Vec<String> = self.visible_apps().iter().map(|a| a.id.clone()).collect();
        let folder_ids: Vec<String> = self
            .visible_folders()
            .iter()
            .map(|f| f.id.clone())
            .collect();
        let active_offset = self.wave.offsets[self.active_slot.min(RAIL_COUNT - 1)];

        let pop_info = self.open_folder_spec().map(|spec| PopoverInput {
            folder_id: &spec.id,
            item_count: self.popover_items.len(),
            has_open_dir: spec.kind == FolderKind::Directory && spec.path.is_some(),
        });

        let top_bar_active = self.top_bar != TopBarMode::Hidden;
        let pin_list_to_top = self.is_search_active();

        self.layout = LayoutFrame::compute(
            self.width_dip,
            self.height_dip,
            self.side,
            self.active_slot,
            self.wave.is_scrubbing,
            active_offset,
            &app_ids,
            &folder_ids,
            self.scroll_offset,
            pop_info,
            top_bar_active,
            pin_list_to_top,
        );
        self.onboarding_layout = self
            .onboarding_active
            .then(|| OnboardingLayout::compute(self.width_dip, self.height_dip, self.side));
    }
}
