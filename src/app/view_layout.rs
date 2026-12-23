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
        if self.is_ambient && !self.is_expanded {
            self.sync_list_scroll_cue_after_layout();
            // 纯时钟档：不传任何应用行，compute_ambient 自动隐藏分割线与 ★ 常用并把时钟+日期居中。
            let app_ids: Vec<String> = if self.config.appearance.ambient_clock_only {
                Vec::new()
            } else {
                self.home_apps.iter().map(|a| a.id.clone()).collect()
            };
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
            has_manage_group: spec.kind == FolderKind::AppGroup,
            scroll_offset: self.popover_scroll_offset,
        });

        let top_bar_active = self.top_bar != TopBarMode::Hidden;
        let pin_list_to_top = self.is_search_active() || self.is_editing_app_group();
        let rail_list_gap_dip = self.effective_rail_list_gap_dip();

        self.layout = LayoutFrame::compute_with_gap(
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
        );
        self.layout
            .clamp_vertical_safe_insets(self.work_inset_top_dip, self.work_inset_bottom_dip);
        self.popover_scroll_offset = self
            .layout
            .popover
            .as_ref()
            .map_or(0.0, |p| p.scroll_offset);
        if !self.scanning
            && !self.is_search_active()
            && !self.is_editing_app_group()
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
        self.sync_list_scroll_cue_after_layout();
    }
}
