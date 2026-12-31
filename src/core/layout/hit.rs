use super::{HitTarget, LayoutFrame, PanelSide, RAIL_WIDTH_DIP};

impl LayoutFrame {
    pub fn rail_slot_for_y(&self, y: f32) -> usize {
        let mut best_idx = 0;
        let mut best_dist = f32::MAX;
        for (i, &cy) in self.rail_slot_centers.iter().enumerate() {
            let d = (cy - y).abs();
            if d < best_dist {
                best_dist = d;
                best_idx = i;
            }
        }
        best_idx
    }

    pub fn is_in_rail_band(&self, x: f32, y: f32) -> bool {
        let pad = 6.0;
        let x_hit = match self.side {
            PanelSide::Left => x >= 0.0 && x <= RAIL_WIDTH_DIP + pad,
            PanelSide::Right => x >= self.rail_rect.x - pad && x <= self.width_dip,
        };
        x_hit && y >= self.rail_rect.y && y <= self.rail_rect.y + self.rail_rect.h
    }

    pub fn hit_test(&self, x: f32, y: f32) -> HitTarget {
        if let Some(amb) = &self.ambient {
            for row in &amb.rows {
                if row.rect.contains(x, y) {
                    return HitTarget::AppRow(row.id.clone());
                }
            }
            if amb.clock_rect.contains(x, y) || amb.date_rect.contains(x, y) {
                return HitTarget::AmbientClockArea;
            }
            return HitTarget::None;
        }

        if let Some(pop) = &self.popover {
            if let Some(btn) = pop.back_btn {
                if btn.contains(x, y) {
                    return HitTarget::PopoverBackButton;
                }
            }
            if let Some(btn) = pop.filter_btn {
                if btn.contains(x, y) {
                    return HitTarget::PopoverFilterButton;
                }
            }
            if let Some(btn) = pop.sort_toggle_btn {
                if btn.contains(x, y) {
                    return HitTarget::PopoverSortToggleButton;
                }
            }
            if let Some(btn) = pop.open_dir_btn {
                if btn.contains(x, y) {
                    return HitTarget::PopoverOpenDirButton;
                }
            }
            if let Some(btn) = pop.launch_group_btn {
                if btn.contains(x, y) {
                    return HitTarget::PopoverLaunchGroupButton;
                }
            }
            if let Some(btn) = pop.manage_group_btn {
                if btn.contains(x, y) {
                    return HitTarget::PopoverManageGroupButton;
                }
            }
            if let Some(clear) = pop.filter_clear_rect {
                if clear.contains(x, y) {
                    return HitTarget::PopoverFilterClear;
                }
            }
            if let Some(bar) = pop.filter_bar_rect {
                if bar.contains(x, y) {
                    return HitTarget::PopoverFilterField;
                }
            }
            if pop.list_clip_rect.contains(x, y) {
                for row in &pop.rows {
                    if row.rect.contains(x, y) {
                        return HitTarget::PopoverFileRow(row.index);
                    }
                }
            }
            if pop.panel_rect.contains(x, y) {
                return HitTarget::None;
            }
        }

        if let Some(hit) = self.hit_music_strip(x, y) {
            return hit;
        }

        if self.is_in_rail_band(x, y) {
            return HitTarget::RailSlot(self.rail_slot_for_y(y));
        }

        if let Some(bar) = self.top_bar_rect {
            if bar.contains(x, y) {
                if let Some(action) = self.top_bar_action_rect {
                    if action.contains(x, y) {
                        return HitTarget::TopBarAction;
                    }
                }
                return HitTarget::TopBarField;
            }
        }

        if let Some(btn) = self.search_icon_rect {
            if btn.contains(x, y) {
                return HitTarget::SearchButton;
            }
        }

        if let Some(pin) = self.pin_icon_rect {
            if pin.contains(x, y) {
                return HitTarget::PinButton;
            }
        }

        if self.list_clip_rect.contains(x, y) {
            if let Some(btn) = self.empty_switch_apps_btn {
                if btn.contains(x, y) {
                    return HitTarget::EmptySwitchAppsMode;
                }
            }
            for row in &self.rows {
                if row.rect.contains(x, y) {
                    return if row.is_folder {
                        HitTarget::FolderRow(row.id.clone())
                    } else {
                        HitTarget::AppRow(row.id.clone())
                    };
                }
            }
        }

        HitTarget::None
    }
}
