//! 宿主层省电协调：把运行态电源档位落到抓屏资格、动态刷新节拍与首次展开轻 Toast。
//!
//! 刻意独立成小模块，避免向已达 500 行软上限的 `backdrop_refresh.rs` 塞入新代码。
//! 本模块只做「运行态」切换，绝不写回用户保存的玻璃档位。

use super::WindowHost;
use crate::core::i18n;
use crate::core::power_mode::{self, RuntimePowerTier, SystemPowerSnapshot};
use crate::platform::power;

impl WindowHost {
    /// 读取当前系统电源状态并立即应用（`WM_POWERBROADCAST` 即时响应路径）。
    pub(super) fn refresh_power_status(&mut self) {
        let snap = power::query_system_power();
        self.apply_power_snapshot(snap);
    }

    /// 应用新的电源快照并按档位切换运行态策略。
    pub(super) fn apply_power_snapshot(&mut self, snap: SystemPowerSnapshot) {
        let prev_tier = self.app.power_tier;
        self.app.set_power_snapshot(snap);
        let next_tier = self.app.power_tier;
        self.apply_power_tier_transition(prev_tier, next_tier);
    }

    /// 运行态省电档位切换的全部副作用。
    ///
    /// - 进入 `EnergySaver`：释放折射背景、停掉动态刷新与取色轮询，并在确有视觉降级时武装首次展开轻 Toast；
    /// - 退出 `EnergySaver`：清零待弹提示，恢复用户原始玻璃档位与动效，必要时重新抓屏；
    /// - `BatteryEco` 与 `Full` 之间切换：只调整节拍，不误弹节能提示。
    pub(super) fn apply_power_tier_transition(
        &mut self,
        prev_tier: RuntimePowerTier,
        next_tier: RuntimePowerTier,
    ) {
        self.sync_watcher_effective_backdrop();
        self.sync_audio_loopback();
        if next_tier == RuntimePowerTier::EnergySaver {
            if let Some(glass) = &mut self.glass {
                glass.clear_backdrop();
            }
            self.snap_palette_transition_to_target();
            // 节能态下有效间隔为 None，两个定时器都会被停掉。
            self.update_live_backdrop_timer();
            self.update_wallpaper_poll_timer();
            let armed = power_mode::should_arm_energy_saver_toast(
                prev_tier,
                next_tier,
                self.app.config.resolved_glass_density(),
                self.app
                    .config
                    .appearance
                    .reduce_motion
                    .unwrap_or(self.app.system_reduce_motion),
                self.app.config.appearance.live_backdrop_refresh,
            );
            if armed {
                self.pending_energy_saver_toast = true;
            }
            if self.app.is_visible() {
                self.flush_pending_energy_saver_toast();
                self.dirty = true;
                self.request_frame();
            }
            return;
        }

        if prev_tier == RuntimePowerTier::EnergySaver {
            // 退出节能模式（含托盘关闭总开关）：复位提示并恢复用户原始表现。
            self.pending_energy_saver_toast = false;
            if self.app.is_visible() && self.app.effective_glass_density().allows_backdrop_capture()
            {
                self.refresh_backdrop_if_visible();
            }
        }
        self.update_live_backdrop_timer();
        self.update_wallpaper_poll_timer();
        if self.app.is_visible() {
            self.dirty = true;
            self.request_frame();
        }
    }

    /// 同步边缘监视器的运行态抓屏资格：节能态下跳过折射用壁纸监视与场景指纹轮询。
    pub(super) fn sync_watcher_effective_backdrop(&self) {
        let allows = self.app.effective_glass_density().allows_backdrop_capture();
        self.watcher.set_effective_allows_backdrop(allows);
    }

    /// 若已武装「进入节能模式」轻 Toast 且面板正在展开，则弹一次并清零；
    /// 面板未展开时保留标记，留待下次展开时弹一次。
    pub(super) fn flush_pending_energy_saver_toast(&mut self) {
        if !self.pending_energy_saver_toast {
            return;
        }
        if !self.app.is_expanded {
            return;
        }
        self.pending_energy_saver_toast = false;
        let message = i18n::texts(self.app.ui_lang).toast_energy_saver;
        self.show_toast(message);
    }
}
