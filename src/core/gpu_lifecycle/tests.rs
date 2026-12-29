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
