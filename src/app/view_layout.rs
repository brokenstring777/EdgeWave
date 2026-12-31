use super::{AppState, TopBarMode};
use crate::core::config::SourcePreset;
use crate::core::i18n;
use crate::core::layout::{
    rail_tab_rect, HitTarget, LayoutFrame, OnboardingLayout, PopoverInput, BASE_PANEL_WIDTH_DIP,
    POPOVER_PANEL_WIDTH_DIP,
};
use crate::core::model::{AppEntry, FolderKind, FolderSpec, RectF};
use crate::core::qyin_glass::{GlassMotion, MotionKind};
use crate::core::wave_physics::{RAIL_COUNT, RAIL_LABELS};

/// 目标匹配：任一为白名单 URI 时要求双方均为 URI 且规范化结果大小写敏感相等；
/// 否则按本地路径忽略 ASCII 大小写与首尾空白比较。
pub(in crate::app) fn launch_targets_match(a: &str, b: &str) -> bool {
    let uri_a = crate::core::custom_target::parse_allowed_uri(a);
    let uri_b = crate::core::custom_target::parse_allowed_uri(b);
    if uri_a.is_ok() || uri_b.is_ok() {
        return match (uri_a, uri_b) {
            (Ok((_, norm_a)), Ok((_, norm_b))) => norm_a == norm_b,
            _ => false,
        };
    }
    a.trim().eq_ignore_ascii_case(b.trim())
}

impl AppState {
    pub fn home_header_label(&self) -> &'static str {
        if self.active_slot == 0 && !self.is_search_active() {
            let t = i18n::texts(self.ui_lang);
            if self.snapshot.favorites.is_empty() {
                t.home_header_preview
            } else {
                t.home_header_favorites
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

    /// 在已扫描应用缓存中按名称与目标路径解析精确 `AppEntry.id`（用于虚拟分组项与右键菜单回退）。
    pub fn resolve_app_id_for_name_target(&self, name: &str, target: &str) -> Option<String> {
        let trimmed_name = name.trim();
        let trimmed_target = target.trim();
        self.all_apps_cache
            .iter()
            .find(|a| {
                a.name.trim().eq_ignore_ascii_case(trimmed_name)
                    && launch_targets_match(&a.target, trimmed_target)
            })
            .map(|a| a.id.clone())
    }

    /// 虚拟分组弹出层运行微点判定：优先按精确 `AppEntry.id` 查表，避免带参数或默认提权自定义项误亮微点。
    pub fn is_popover_app_running(&self, name: &str, target: &str) -> bool {
        if let Some(id) = self.resolve_app_id_for_name_target(name, target) {
            return self.is_app_running(&id);
        }
        self.is_target_running(target)
    }

    /// 激活弹出层行：目录弹出层子目录原位钻入，虚拟分组项携带精确 `app_id` 启动。
    pub(super) fn activate_popover_file_row(&self, idx: usize) -> super::ClickOutcome {
        if self.popover_anim.is_closing() {
            return super::ClickOutcome::None;
        }
        let is_dir_popover = self
            .open_folder_spec()
            .is_some_and(|f| f.kind == FolderKind::Directory);
        let Some(item) = self.popover_items.get(idx) else {
            return super::ClickOutcome::None;
        };
        if is_dir_popover && item.is_dir {
            return super::ClickOutcome::DrillIntoPopoverDir {
                name: item.name.clone(),
                path: item.path.clone(),
            };
        }
        if !is_dir_popover {
            if let Some(app_id) = self.resolve_app_id_for_name_target(&item.name, &item.path) {
                return super::ClickOutcome::LaunchApp {
                    app_id,
                    target: item.path.clone(),
                };
            }
        }
        super::ClickOutcome::LaunchAndHide(item.path.clone())
    }

    /// 当右键菜单动作未显式携带 `app_id` 时，按目标类型反查精确 `AppEntry.id`。
    pub fn resolve_context_target_app_id(
        &self,
        target: &crate::core::context_menu::ContextMenuTarget,
    ) -> Option<String> {
        use crate::core::context_menu::ContextMenuTarget;
        match target {
            ContextMenuTarget::App { name, target, .. } => {
                self.resolve_app_id_for_name_target(name, target)
            }
            ContextMenuTarget::PopoverFile {
                name,
                path,
                parent_app_group_id: Some(_),
                ..
            } => self.resolve_app_id_for_name_target(name, path),
            _ => None,
        }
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
            HitTarget::PopoverBackButton => self.layout.popover.as_ref().and_then(|p| p.back_btn),
            HitTarget::PopoverFilterButton => self.layout.popover.as_ref().and_then(|p| p.filter_btn),
            HitTarget::PopoverFilterField => {
                self.layout.popover.as_ref().and_then(|p| p.filter_bar_rect)
            }
            HitTarget::PopoverFilterClear => {
                self.layout.popover.as_ref().and_then(|p| p.filter_clear_rect)
            }
            HitTarget::PopoverSortToggleButton => {
                self.layout.popover.as_ref().and_then(|p| p.sort_toggle_btn)
            }
            HitTarget::PopoverOpenDirButton => self.layout.popover.as_ref().and_then(|p| p.open_dir_btn),
            HitTarget::PopoverLaunchGroupButton => {
                self.layout.popover.as_ref().and_then(|p| p.launch_group_btn)
            }
            HitTarget::PopoverManageGroupButton => {
                self.layout.popover.as_ref().and_then(|p| p.manage_group_btn)
            }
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
            HitTarget::SearchButton => self.layout.search_icon_rect,
            HitTarget::PinButton => self.layout.pin_icon_rect,
            HitTarget::MusicStrip => self.layout.music_strip_rect,
            HitTarget::MusicPrev => self.layout.music_strip.as_ref().map(|m| m.prev_btn),
            HitTarget::MusicPlayPause => self.layout.music_strip.as_ref().map(|m| m.play_pause_btn),
            HitTarget::MusicNext => self.layout.music_strip.as_ref().map(|m| m.next_btn),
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

    pub(super) fn motion_for_target_mut(&mut self, target: &HitTarget) -> Option<&mut GlassMotion> {
        match target {
            HitTarget::AppRow(id) | HitTarget::FolderRow(id) => Some(
                self.row_motions
                    .entry(id.clone())
                    .or_insert_with(|| GlassMotion::new(MotionKind::Button)),
            ),
            HitTarget::PopoverLaunchGroupButton | HitTarget::PopoverSortToggleButton => {
                Some(&mut self.popover_launch_btn_motion)
            }
            HitTarget::PopoverOpenDirButton | HitTarget::PopoverManageGroupButton => {
                Some(&mut self.popover_btn_motion)
            }
            HitTarget::PopoverFileRow(idx) => Some(
                self.popover_row_motions
                    .entry(*idx)
                    .or_insert_with(|| GlassMotion::new(MotionKind::Button)),
            ),
            HitTarget::RailSlot(_) => Some(&mut self.rail_tab_motion),
            _ => None,
        }
    }

    pub fn visible_apps(&self) -> &[AppEntry] {
        if self.is_search_active() || self.is_editing_app_group() {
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
        if self.is_editing_app_group() {
            return &[];
        }
        if self.is_search_active() {
            return &self.search_folder_results;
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
        let density = self.config.resolved_list_density();
        if self.is_ambient && !self.is_expanded {
            self.sync_list_scroll_cue_after_layout();
            // 纯时钟档：不传任何应用行，compute_ambient 自动隐藏分割线与 ★ 常用并把时钟+日期居中。
            let app_ids: Vec<String> = if self.config.appearance.ambient_clock_only {
                Vec::new()
            } else {
                self.home_apps.iter().map(|a| a.id.clone()).collect()
            };
            self.onboarding_layout = None;
            self.shortcut_help_layout = None;
            self.layout = LayoutFrame::compute_ambient_with_options(
                self.width_dip,
                self.height_dip,
                self.side,
                &app_ids,
                density,
                self.config.resolved_ambient_position(),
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

        let has_back_btn = self.can_popover_go_back();
        let has_filter_btn =
            !self.popover_loading && (!self.popover_items.is_empty() || self.popover_filter_active);
        let has_filter_bar = self.popover_filter_active;
        let row_indices = self
            .has_active_popover_filter_query()
            .then_some(self.popover_filtered_indices.as_slice());
        let pop_info = self.open_folder_spec().map(|spec| {
            let is_app_group = spec.kind == FolderKind::AppGroup;
            let is_dir_popover = spec.kind == FolderKind::Directory && spec.path.is_some();
            PopoverInput {
                folder_id: &spec.id,
                item_count: self.popover_items.len(),
                has_back_btn,
                has_open_dir: is_dir_popover,
                has_sort_toggle: is_dir_popover,
                has_footer: is_dir_popover
                    && !self.popover_loading
                    && !self.popover_items.is_empty(),
                has_manage_group: is_app_group,
                has_launch_group: is_app_group && !self.popover_items.is_empty(),
                has_filter_btn,
                has_filter_bar,
                row_indices,
                scroll_offset: self.popover_scroll_offset,
            }
        });

        let top_bar_active = self.top_bar != TopBarMode::Hidden;
        let pin_list_to_top = self.is_search_active() || self.is_editing_app_group();
        let rail_list_gap_dip = self.effective_rail_list_gap_dip();
        let show_music = self.music.can_mount(false, top_bar_active, pin_list_to_top);
        let music_expanded = self.music.is_expanded();
        let music_has_progress = self.music.has_progress();

        self.layout = LayoutFrame::compute_with_density(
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
            rail_list_gap_dip,
            density,
        );
        self.layout.apply_music_strip(show_music, music_expanded, music_has_progress);
        self.layout
            .clamp_vertical_safe_insets(self.work_inset_top_dip, self.work_inset_bottom_dip);
        self.popover_scroll_offset = self
            .layout
            .popover
            .as_ref()
            .map_or(0.0, |p| p.scroll_offset);
        self.scroll_offset = self.scroll_offset.clamp(0.0, self.layout.max_scroll);
        self.list_scroll.clamp_max(self.layout.max_scroll);
        if let Some(p) = &self.layout.popover {
            self.popover_scroll.clamp_max(p.max_scroll);
        } else {
            self.popover_scroll.snap_to(0.0, 0.0);
        }
        if !self.scanning
            && !self.is_search_active()
            && !self.is_editing_app_group()
            && !self.onboarding_active
            && self.visible_apps().is_empty()
        {
            let can_switch_apps = self.config.source_preset() == Some(SourcePreset::Desktop);
            self.layout.apply_empty_state(can_switch_apps);
        }
        self.onboarding_layout = self.onboarding_active.then(|| {
            OnboardingLayout::compute_with_gap(
                self.width_dip,
                self.height_dip,
                self.side,
                rail_list_gap_dip,
            )
        });
        self.sync_shortcut_help_layout();
        self.sync_list_scroll_cue_after_layout();
    }
}
