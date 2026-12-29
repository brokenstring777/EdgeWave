//! 隐藏态 GPU 显存分层休眠状态机与设备丢失自愈退避熔断器（M23，纯逻辑、零 `unsafe`）。
//!
//! - Tier 1（收起即刻）：SwapChain 缩容 1×1 + 释放抓屏底图，进入 `ShallowHidden`；
//! - Tier 2（隐藏空闲 5 分钟）：`LightTrim` 清理全部图标 GPU 位图并再次 `Trim`；
//! - Tier 3（隐藏空闲 20 分钟，或锁屏/系统挂起立即触发）：`DeepRelease` 卸载整条 GPU/DComp/DirectWrite/Scrim 管线；
//! - 冷启动未初始化（`Uninitialized`）不启动任何多余休眠定时器，守住 M6 零冷启动开销。

/// 隐藏空闲 5 分钟后执行 Tier 2 轻裁剪。
pub const LIGHT_TRIM_IDLE_MS: u64 = 5 * 60 * 1000;
/// 隐藏空闲 20 分钟后执行 Tier 3 深休眠整管线卸载。
pub const DEEP_RELEASE_IDLE_MS: u64 = 20 * 60 * 1000;

/// 设备丢失自愈统计窗口：10 秒。
pub const RECOVERY_WINDOW_MS: u64 = 10_000;
/// 统计窗口内允许连续自愈的最大次数。
pub const MAX_RECOVERIES_IN_WINDOW: usize = 3;
/// 触发熔断后的冷却退避时长：30 秒。
pub const RECOVERY_COOLDOWN_MS: u64 = 30_000;
/// 熔断期间限频日志最小间隔：5 秒。
pub const COOLDOWN_LOG_INTERVAL_MS: u64 = 5_000;

/// GPU 图形管线驻留层级。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuResidencyTier {
    /// 进程隐藏冷启动，尚未创建任何图形设备。
    Uninitialized,
    /// 面板或欣赏态可见，图形管线处于活跃态。
    Active,
    /// 已收起隐藏，SwapChain 缩至 1×1，等待 5 分钟轻裁剪。
    ShallowHidden,
    /// 已完成 5 分钟轻裁剪，等待 20 分钟深休眠卸载。
    LightTrimmed,
    /// 已执行深休眠卸载（或设备重置清理），待下次展示按需重建。
    DeepReleased,
}

/// 隐藏态休眠推进动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HibernationAction {
    None,
    LightTrim,
    DeepRelease,
}

/// 分层休眠纯状态机（不依赖系统时钟，统一由调用方传入单调递增毫秒值）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuHibernationState {
    tier: GpuResidencyTier,
    hidden_since_ms: Option<u64>,
}

impl Default for GpuHibernationState {
    fn default() -> Self {
        Self::new()
    }
}

impl GpuHibernationState {
    pub const fn new() -> Self {
        Self {
            tier: GpuResidencyTier::Uninitialized,
            hidden_since_ms: None,
        }
    }

    #[cfg(test)]
    pub const fn tier(&self) -> GpuResidencyTier {
        self.tier
    }

    /// 图形管线完成初始化（冷启动首次展示或深休眠后重建）后调用。
    pub fn on_graphics_initialized(&mut self) {
        self.tier = GpuResidencyTier::Active;
        self.hidden_since_ms = None;
    }

    /// 面板进入隐藏态时调用；仅当图形管线已创建时返回下一次应武装的空闲定时器间隔。
    /// `Uninitialized` / `DeepReleased` 返回 `None`，避免冷启动隐藏态空挂定时器。
    pub fn on_hidden(&mut self, now_ms: u64) -> Option<u64> {
        match self.tier {
            GpuResidencyTier::Active => {
                self.tier = GpuResidencyTier::ShallowHidden;
                self.hidden_since_ms = Some(now_ms);
                Some(LIGHT_TRIM_IDLE_MS)
            }
            GpuResidencyTier::ShallowHidden => {
                let since = *self.hidden_since_ms.get_or_insert(now_ms);
                let elapsed = now_ms.saturating_sub(since);
                Some(LIGHT_TRIM_IDLE_MS.saturating_sub(elapsed).max(1))
            }
            GpuResidencyTier::LightTrimmed => {
                let since = *self.hidden_since_ms.get_or_insert(now_ms);
                let elapsed = now_ms.saturating_sub(since);
                Some(DEEP_RELEASE_IDLE_MS.saturating_sub(elapsed).max(1))
            }
            GpuResidencyTier::Uninitialized | GpuResidencyTier::DeepReleased => {
                self.hidden_since_ms = None;
                None
            }
        }
    }

    /// 面板切回可见态时调用；`ShallowHidden` / `LightTrimmed` 回归 `Active`，
    /// `Uninitialized` / `DeepReleased` 保持原态等待 `on_graphics_initialized()`。
    pub fn on_visible(&mut self) {
        match self.tier {
            GpuResidencyTier::ShallowHidden | GpuResidencyTier::LightTrimmed => {
                self.tier = GpuResidencyTier::Active;
                self.hidden_since_ms = None;
            }
            GpuResidencyTier::Active => {
                self.hidden_since_ms = None;
            }
            GpuResidencyTier::Uninitialized | GpuResidencyTier::DeepReleased => {
                self.hidden_since_ms = None;
            }
        }
    }

    /// 空闲休眠定时器到期时调用，返回 `(应执行的裁剪/卸载动作, 下一次应设定的定时器间隔)`。
    pub fn on_idle_timer(&mut self, now_ms: u64) -> (HibernationAction, Option<u64>) {
        match self.tier {
            GpuResidencyTier::Uninitialized
            | GpuResidencyTier::Active
            | GpuResidencyTier::DeepReleased => (HibernationAction::None, None),
            GpuResidencyTier::ShallowHidden => {
                let since = self.hidden_since_ms.unwrap_or(now_ms);
                let elapsed = now_ms.saturating_sub(since);
                if elapsed >= DEEP_RELEASE_IDLE_MS {
                    self.tier = GpuResidencyTier::DeepReleased;
                    self.hidden_since_ms = None;
                    (HibernationAction::DeepRelease, None)
                } else if elapsed >= LIGHT_TRIM_IDLE_MS {
                    self.tier = GpuResidencyTier::LightTrimmed;
                    self.hidden_since_ms = Some(since);
                    let remaining = DEEP_RELEASE_IDLE_MS.saturating_sub(elapsed).max(1);
                    (HibernationAction::LightTrim, Some(remaining))
                } else {
                    let remaining = LIGHT_TRIM_IDLE_MS - elapsed;
                    (HibernationAction::None, Some(remaining))
                }
            }
            GpuResidencyTier::LightTrimmed => {
                let since = self.hidden_since_ms.unwrap_or(now_ms);
                let elapsed = now_ms.saturating_sub(since);
                if elapsed >= DEEP_RELEASE_IDLE_MS {
                    self.tier = GpuResidencyTier::DeepReleased;
                    self.hidden_since_ms = None;
                    (HibernationAction::DeepRelease, None)
                } else {
                    let remaining = DEEP_RELEASE_IDLE_MS - elapsed;
                    (HibernationAction::None, Some(remaining))
                }
            }
        }
    }

    /// 锁屏或系统挂起事件：仅当面板已隐藏（`!is_visible`）且图形管线存在时，
    /// 直接跳过 20 分钟等待并返回 `HibernationAction::DeepRelease`；
    /// `Uninitialized` / `DeepReleased` 保持原态返回 `None`。
    pub fn on_session_lock_or_suspend(&mut self, is_visible: bool) -> HibernationAction {
        if is_visible {
            return HibernationAction::None;
        }
        match self.tier {
            GpuResidencyTier::Active
            | GpuResidencyTier::ShallowHidden
            | GpuResidencyTier::LightTrimmed => {
                self.tier = GpuResidencyTier::DeepReleased;
                self.hidden_since_ms = None;
                HibernationAction::DeepRelease
            }
            GpuResidencyTier::Uninitialized | GpuResidencyTier::DeepReleased => {
                self.hidden_since_ms = None;
                HibernationAction::None
            }
        }
    }

    /// 显式同步管线已卸载状态（如设备丢失主动清理）；保留 `Uninitialized` 语义不降格。
    pub fn on_deep_released(&mut self) {
        self.hidden_since_ms = None;
        if self.tier != GpuResidencyTier::Uninitialized {
            self.tier = GpuResidencyTier::DeepReleased;
        }
    }
}

/// 设备丢失自愈放行决策。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryDecision {
    Proceed,
    CooldownActive,
}

/// `DEVICE_REMOVED` / `DEVICE_RESET` 自愈退避熔断器：
/// 10 秒内最多允许 3 次自愈，第 4 次触发 30 秒冷却退避；正常 `Present()` 成功后清零计数。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DeviceRecoveryGuard {
    recent_attempts_ms: [Option<u64>; MAX_RECOVERIES_IN_WINDOW],
    cooldown_until_ms: Option<u64>,
    last_cooldown_log_ms: Option<u64>,
}

impl DeviceRecoveryGuard {
    pub const fn new() -> Self {
        Self {
            recent_attempts_ms: [None; MAX_RECOVERIES_IN_WINDOW],
            cooldown_until_ms: None,
            last_cooldown_log_ms: None,
        }
    }

    /// 当前时刻是否处于熔断冷却期。
    pub fn is_in_cooldown(&self, now_ms: u64) -> bool {
        self.cooldown_until_ms
            .is_some_and(|until| now_ms < until)
    }

    /// 返回剩余冷却毫秒数（未冷却或已到期返回 `0`）。
    pub fn cooldown_remaining_ms(&self, now_ms: u64) -> u64 {
        self.cooldown_until_ms
            .map_or(0, |until| until.saturating_sub(now_ms))
    }

    /// 熔断期内按 `COOLDOWN_LOG_INTERVAL_MS` 限频控制警告日志输出。
    pub fn should_log_cooldown(&mut self, now_ms: u64) -> bool {
        match self.last_cooldown_log_ms {
            Some(last) if now_ms.saturating_sub(last) < COOLDOWN_LOG_INTERVAL_MS => false,
            _ => {
                self.last_cooldown_log_ms = Some(now_ms);
                true
            }
        }
    }

    /// 申请开始一次设备自愈；超出窗口上限时进入 30 秒冷却并返回 `CooldownActive`。
    pub fn begin_attempt(&mut self, now_ms: u64) -> RecoveryDecision {
        if let Some(until) = self.cooldown_until_ms {
            if now_ms < until {
                return RecoveryDecision::CooldownActive;
            }
            self.cooldown_until_ms = None;
            self.last_cooldown_log_ms = None;
            self.recent_attempts_ms = [None; MAX_RECOVERIES_IN_WINDOW];
        }

        // 清理超出 10 秒滑窗的旧记录，并统计仍在窗口内的尝试次数。
        let mut active_count = 0usize;
        let mut free_slot = None;
        for (idx, slot) in self.recent_attempts_ms.iter_mut().enumerate() {
            match *slot {
                Some(ts) if now_ms.saturating_sub(ts) < RECOVERY_WINDOW_MS => {
                    active_count += 1;
                }
                _ => {
                    *slot = None;
                    if free_slot.is_none() {
                        free_slot = Some(idx);
                    }
                }
            }
        }

        if active_count >= MAX_RECOVERIES_IN_WINDOW {
            self.cooldown_until_ms = Some(now_ms.saturating_add(RECOVERY_COOLDOWN_MS));
            self.recent_attempts_ms = [None; MAX_RECOVERIES_IN_WINDOW];
            return RecoveryDecision::CooldownActive;
        }

        if let Some(idx) = free_slot {
            self.recent_attempts_ms[idx] = Some(now_ms);
        }
        RecoveryDecision::Proceed
    }

    /// 渲染并 `Present()` 成功后复位失败计数与冷却状态。
    pub fn on_render_succeeded(&mut self) {
        self.recent_attempts_ms = [None; MAX_RECOVERIES_IN_WINDOW];
        self.cooldown_until_ms = None;
        self.last_cooldown_log_ms = None;
    }
}

#[cfg(test)]
mod tests;
