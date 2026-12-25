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
mod tests {
    use super::*;

    #[test]
    fn cold_start_uninitialized_never_arms_timer_or_deep_releases() {
        let mut state = GpuHibernationState::new();
        assert_eq!(state.tier(), GpuResidencyTier::Uninitialized);
        assert_eq!(state.on_hidden(1_000), None);
        assert_eq!(state.tier(), GpuResidencyTier::Uninitialized);
        assert_eq!(
            state.on_idle_timer(1_000 + DEEP_RELEASE_IDLE_MS),
            (HibernationAction::None, None)
        );
        assert_eq!(
            state.on_session_lock_or_suspend(false),
            HibernationAction::None
        );
        assert_eq!(state.tier(), GpuResidencyTier::Uninitialized);

        // on_visible 仅等待真实初始化，不提前置为 Active
        state.on_visible();
        assert_eq!(state.tier(), GpuResidencyTier::Uninitialized);
    }

    #[test]
    fn hide_transitions_through_light_trim_and_deep_release_and_cancels_on_show() {
        let mut state = GpuHibernationState::new();
        state.on_graphics_initialized();
        assert_eq!(state.tier(), GpuResidencyTier::Active);

        // 收起后武装 5 分钟定时器
        let t0 = 10_000;
        assert_eq!(state.on_hidden(t0), Some(LIGHT_TRIM_IDLE_MS));
        assert_eq!(state.tier(), GpuResidencyTier::ShallowHidden);

        // 提前触发（例如系统时钟抖动）：不误裁剪，续约剩余毫秒
        assert_eq!(
            state.on_idle_timer(t0 + LIGHT_TRIM_IDLE_MS - 50),
            (HibernationAction::None, Some(50))
        );
        assert_eq!(state.tier(), GpuResidencyTier::ShallowHidden);

        // 满 5 分钟：触发 LightTrim 并续约剩余 15 分钟
        let t_light = t0 + LIGHT_TRIM_IDLE_MS;
        let remain_15m = DEEP_RELEASE_IDLE_MS - LIGHT_TRIM_IDLE_MS;
        assert_eq!(
            state.on_idle_timer(t_light),
            (HibernationAction::LightTrim, Some(remain_15m))
        );
        assert_eq!(state.tier(), GpuResidencyTier::LightTrimmed);

        // 中途再次展开立即取消休眠回归 Active
        state.on_visible();
        assert_eq!(state.tier(), GpuResidencyTier::Active);
        assert_eq!(
            state.on_idle_timer(t0 + DEEP_RELEASE_IDLE_MS),
            (HibernationAction::None, None)
        );

        // 再次收起走完完整 5 分钟 -> 20 分钟深休眠停表
        let t1 = 500_000;
        assert_eq!(state.on_hidden(t1), Some(LIGHT_TRIM_IDLE_MS));
        assert_eq!(
            state.on_idle_timer(t1 + LIGHT_TRIM_IDLE_MS),
            (HibernationAction::LightTrim, Some(remain_15m))
        );
        assert_eq!(
            state.on_idle_timer(t1 + DEEP_RELEASE_IDLE_MS),
            (HibernationAction::DeepRelease, None)
        );
        assert_eq!(state.tier(), GpuResidencyTier::DeepReleased);

        // DeepReleased 状态下再次隐藏或到期均不产生多余动作或定时器
        assert_eq!(state.on_hidden(t1 + DEEP_RELEASE_IDLE_MS + 100), None);
        assert_eq!(
            state.on_idle_timer(t1 + DEEP_RELEASE_IDLE_MS + 1000),
            (HibernationAction::None, None)
        );

        // 重新展示并完成初始化后恢复 Active
        state.on_visible();
        assert_eq!(state.tier(), GpuResidencyTier::DeepReleased);
        state.on_graphics_initialized();
        assert_eq!(state.tier(), GpuResidencyTier::Active);
    }

    #[test]
    fn session_lock_or_suspend_immediately_deep_releases_when_hidden() {
        let mut state = GpuHibernationState::new();
        state.on_graphics_initialized();

        // 面板仍可见时状态机不抢跑深休眠（由宿主先收起再传入 is_visible = false）
        assert_eq!(
            state.on_session_lock_or_suspend(true),
            HibernationAction::None
        );
        assert_eq!(state.tier(), GpuResidencyTier::Active);

        // 收起后即使仅经过 1 秒，锁屏/挂起也立即跳过 20 分钟返回 DeepRelease
        assert_eq!(state.on_hidden(1_000), Some(LIGHT_TRIM_IDLE_MS));
        assert_eq!(
            state.on_session_lock_or_suspend(false),
            HibernationAction::DeepRelease
        );
        assert_eq!(state.tier(), GpuResidencyTier::DeepReleased);

        // 已深休眠时重复锁屏不重复触发
        assert_eq!(
            state.on_session_lock_or_suspend(false),
            HibernationAction::None
        );
    }

    #[test]
    fn device_recovery_guard_trips_cooldown_after_three_attempts_and_resets_on_success() {
        let mut guard = DeviceRecoveryGuard::new();

        // 10 秒内前 3 次放行
        assert_eq!(guard.begin_attempt(1_000), RecoveryDecision::Proceed);
        assert_eq!(guard.begin_attempt(3_000), RecoveryDecision::Proceed);
        assert_eq!(guard.begin_attempt(6_000), RecoveryDecision::Proceed);
        assert!(!guard.is_in_cooldown(6_500));

        // 第 4 次落在 10 秒窗口内：进入 30 秒冷却熔断
        assert_eq!(guard.begin_attempt(7_000), RecoveryDecision::CooldownActive);
        assert!(guard.is_in_cooldown(7_000));
        assert_eq!(guard.cooldown_remaining_ms(7_000), RECOVERY_COOLDOWN_MS);
        assert!(guard.should_log_cooldown(7_000));
        assert!(!guard.should_log_cooldown(9_000));
        assert!(guard.should_log_cooldown(7_000 + COOLDOWN_LOG_INTERVAL_MS));

        // 冷却未满前持续拦截
        assert_eq!(
            guard.begin_attempt(7_000 + RECOVERY_COOLDOWN_MS - 1),
            RecoveryDecision::CooldownActive
        );

        // 满 30 秒后解除冷却并恢复放行
        let after_cd = 7_000 + RECOVERY_COOLDOWN_MS;
        assert!(!guard.is_in_cooldown(after_cd));
        assert_eq!(guard.begin_attempt(after_cd), RecoveryDecision::Proceed);
        assert_eq!(
            guard.begin_attempt(after_cd + 1_000),
            RecoveryDecision::Proceed
        );

        // 渲染 Present 成功后清零计数，随后可再次拥有完整 3 次额度
        guard.on_render_succeeded();
        assert_eq!(
            guard.begin_attempt(after_cd + 1_500),
            RecoveryDecision::Proceed
        );
        assert_eq!(
            guard.begin_attempt(after_cd + 2_000),
            RecoveryDecision::Proceed
        );
        assert_eq!(
            guard.begin_attempt(after_cd + 2_500),
            RecoveryDecision::Proceed
        );
        assert_eq!(
            guard.begin_attempt(after_cd + 3_000),
            RecoveryDecision::CooldownActive
        );
    }

    #[test]
    fn device_recovery_guard_sliding_window_expires_old_attempts() {
        let mut guard = DeviceRecoveryGuard::new();
        assert_eq!(guard.begin_attempt(1_000), RecoveryDecision::Proceed);
        assert_eq!(guard.begin_attempt(4_000), RecoveryDecision::Proceed);
        assert_eq!(guard.begin_attempt(7_000), RecoveryDecision::Proceed);

        // t=11_000 时 t=1_000 已超出 10 秒滑窗，本次作为新第 3 次应放行
        assert_eq!(guard.begin_attempt(11_000), RecoveryDecision::Proceed);
        // t=12_000 时仍有 4_000/7_000/11_000 共 3 次在窗口内，触发熔断
        assert_eq!(guard.begin_attempt(12_000), RecoveryDecision::CooldownActive);
    }

    #[test]
    fn late_idle_timer_past_20_min_jumps_directly_to_deep_release() {
        let mut state = GpuHibernationState::new();
        state.on_graphics_initialized();
        assert_eq!(state.on_hidden(5_000), Some(LIGHT_TRIM_IDLE_MS));
        assert_eq!(
            state.on_idle_timer(5_000 + DEEP_RELEASE_IDLE_MS + 1_000),
            (HibernationAction::DeepRelease, None)
        );
        assert_eq!(state.tier(), GpuResidencyTier::DeepReleased);
    }
}
