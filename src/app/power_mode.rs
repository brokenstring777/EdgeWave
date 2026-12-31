//! `AppState` 运行态省电接线。
//!
//! 严格区分两类玻璃档位：
//! - **用户保存的配置玻璃档位**：`self.config.resolved_glass_density()`，只由用户显式操作改写；
//! - **当前运行态有效玻璃档位**：`self.effective_glass_density()`，受临时省电状态影响，退出后自动还原。
//!
//! 本模块只改运行态，绝不把临时省电状态写回 `config.toml`。

#[cfg(test)]
mod tests;

use super::AppState;
use crate::core::power_mode::{self, SystemPowerSnapshot};
use crate::core::qyin_glass::GlassDensity;

impl AppState {
    /// 应用新的系统电源快照，返回运行态省电档位是否发生变化。
    pub fn set_power_snapshot(&mut self, snap: SystemPowerSnapshot) -> bool {
        self.power_snapshot = snap;
        let next_tier =
            power_mode::resolve_power_tier(self.config.appearance.auto_power_saver, snap);
        let changed = next_tier != self.power_tier;
        self.power_tier = next_tier;
        self.sync_glass_style();
        if self.glass_style.reduce_motion {
            self.entrance.step_with_reduced(0.0, true);
            if self.popover_anim.tick(0.0, true).finished_closing {
                self.close_folder();
                self.popover_geometry_sync_requested = true;
            }
            let _ = self.music.tick_expand(0.0, true);
        }
        changed
    }

    /// 当前运行态有效玻璃档位（省电态下的临时降级结果，非用户保存值）。
    pub fn effective_glass_density(&self) -> GlassDensity {
        self.glass_style.density
    }

    /// 当前运行态动态壁纸实时跟随节拍；`None` 表示暂停该刷新。
    pub fn effective_live_backdrop_interval_ms(&self) -> Option<u64> {
        power_mode::effective_live_backdrop_interval_ms(
            self.config.appearance.live_backdrop_refresh,
            self.config.resolved_live_backdrop_interval_ms(),
            self.power_tier,
        )
    }

    /// 当前运行态动态壁纸取色轮询间隔；`None` 表示暂停轮询。
    pub fn effective_wallpaper_poll_ms(&self) -> Option<u32> {
        power_mode::effective_wallpaper_poll_ms(self.power_tier)
    }
}
