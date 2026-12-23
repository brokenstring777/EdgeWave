//! 防误触护栏纯逻辑：鼠标拖放松手短缓冲与 30 分钟临时暂停状态机。
//! 不依赖 Win32/GUI，时间点由调用方注入，便于单测锁死所有状态转换边界。

use crate::core::config::normalize_release_guard_ms;
use std::time::{Duration, Instant};

/// 30 分钟临时暂停时长（纯运行态，绝不写入 config.toml）。
pub const TEMP_PAUSE_DURATION: Duration = Duration::from_secs(30 * 60);

/// 鼠标拖放松手短缓冲状态机（由现有 30Hz 轮询循环逐帧驱动）。
#[derive(Debug, Clone, Copy, Default)]
pub struct HoverReleaseGuard {
    prev_down: bool,
    guard_until: Option<Instant>,
}

impl HoverReleaseGuard {
    pub fn new() -> Self {
        Self::default()
    }

    /// 观察本帧鼠标按键状态；返回 `true` 表示本帧必须阻断边缘悬停计时与触发。
    ///
    /// - 按键按住期间始终阻断；
    /// - 从按下转为松开时按 `release_guard_ms` 开启保护窗口（0 关闭，非零值上限 2000ms）；
    /// - 保护窗口内阻断，到期（`now >= guard_until`）后的第一个未按住帧起恢复计时资格；
    /// - 保护窗口内再次按下会清掉旧窗口，下次松手重新计窗。
    pub fn is_blocked(&mut self, mouse_down: bool, now: Instant, release_guard_ms: u64) -> bool {
        let was_down = self.prev_down;
        self.prev_down = mouse_down;
        if mouse_down {
            self.guard_until = None;
            return true;
        }
        if was_down {
            let ms = normalize_release_guard_ms(release_guard_ms);
            self.guard_until = (ms > 0).then(|| now + Duration::from_millis(ms));
        }
        match self.guard_until {
            Some(until) if now < until => true,
            Some(_) => {
                self.guard_until = None;
                false
            }
            None => false,
        }
    }
}

/// 边缘唤醒暂停状态：未暂停 / 手动长期暂停 / 临时暂停 30 分钟（记录到期时间点），三者互斥。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PauseState {
    #[default]
    Active,
    Manual,
    Temporary { until: Instant },
}

impl PauseState {
    /// 由 `WatcherShared` 的 `(手动暂停 bool, 临时暂停到期点)` 还原互斥状态；手动优先。
    pub fn from_parts(manual: bool, temp_until: Option<Instant>) -> Self {
        if manual {
            Self::Manual
        } else if let Some(until) = temp_until {
            Self::Temporary { until }
        } else {
            Self::Active
        }
    }

    /// 当前时刻是否处于暂停态（边缘悬停与桌面欣赏态都按暂停处理）。
    pub fn is_paused_at(self, now: Instant) -> bool {
        match self {
            Self::Active => false,
            Self::Manual => true,
            Self::Temporary { until } => now < until,
        }
    }

    /// 在未暂停或手动长期暂停下开启 30 分钟临时暂停：覆盖手动暂停并从 `now` 起重新计时。
    pub fn start_temporary(self, now: Instant) -> Self {
        Self::Temporary {
            until: now + TEMP_PAUSE_DURATION,
        }
    }

    /// 提前取消临时暂停 → 完全未暂停；手动长期暂停与未暂停保持不变。
    pub fn cancel_temporary(self) -> Self {
        match self {
            Self::Temporary { .. } => Self::Active,
            other => other,
        }
    }

    /// 勾选/取消「暂停边缘唤醒」：开启即切手动长期暂停并清除临时倒计时；
    /// 关闭即回到完全未暂停（同时清掉可能残留的临时倒计时），避免两种暂停互相卡住。
    pub fn set_manual(self, enabled: bool) -> Self {
        if enabled {
            Self::Manual
        } else {
            Self::Active
        }
    }

    /// 轮询循环检查自然到期：`Temporary` 在 `now >= until` 时自动回到 `Active`，
    /// 返回 `(新状态, 本次是否发生到期)`。
    pub fn expire_if_due(self, now: Instant) -> (Self, bool) {
        match self {
            Self::Temporary { until } if now >= until => (Self::Active, true),
            other => (other, false),
        }
    }

    /// 临时暂停剩余分钟数：向上取整且至少 1 分钟；非临时暂停或已到期返回 `None`。
    pub fn temp_remaining_minutes(self, now: Instant) -> Option<u64> {
        let Self::Temporary { until } = self else {
            return None;
        };
        let remaining = until.checked_duration_since(now)?;
        if remaining.is_zero() {
            return None;
        }
        let minute_ms: u128 = 60_000;
        let mins = remaining.as_millis().div_ceil(minute_ms).max(1) as u64;
        Some(mins)
    }
}

/// 托盘「暂停 30 分钟 / 取消 30 分钟暂停」菜单项在菜单打开瞬间确定的点击意图。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TempPauseClickIntent {
    Start,
    Cancel,
}

impl TempPauseClickIntent {
    /// 由菜单打开瞬间的剩余分钟数确定意图：显示「取消…」（`Some`）即 `Cancel`，否则 `Start`。
    pub fn from_menu_remaining(remaining_minutes: Option<u64>) -> Self {
        if remaining_minutes.is_some() {
            Self::Cancel
        } else {
            Self::Start
        }
    }
}

impl PauseState {
    /// 按菜单打开时已确定的意图执行点击，与点击瞬间的当前状态无关：
    /// `Cancel` 永远只走 `cancel_temporary()`（已自然到期或已清零时保持 `Active`，幂等且绝不重启）；
    /// `Start` 才从 `now` 重新开启 30 分钟并覆盖手动暂停。
    pub fn apply_temp_pause_click(self, intent: TempPauseClickIntent, now: Instant) -> Self {
        match intent {
            TempPauseClickIntent::Cancel => self.cancel_temporary(),
            TempPauseClickIntent::Start => self.start_temporary(now),
        }
    }
}

#[cfg(test)]
mod tests;
