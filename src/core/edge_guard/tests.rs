use super::*;
use std::time::{Duration, Instant};

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn release_guard_blocks_while_held_and_during_window_then_releases() {
    let t0 = Instant::now();
    let mut guard = HoverReleaseGuard::new();
    // 初始未按下：不阻断。
    assert!(!guard.is_blocked(false, t0, 350));
    // 按键按住期间：始终阻断。
    assert!(guard.is_blocked(true, t0 + ms(10), 350));
    assert!(guard.is_blocked(true, t0 + ms(15), 350));
    // 松手瞬间开启 350ms 保护窗口。
    let released = t0 + ms(20);
    assert!(guard.is_blocked(false, released, 350));
    assert!(guard.is_blocked(false, released + ms(349), 350));
    // 恰好到到期点即放行，之后保持放行。
    assert!(!guard.is_blocked(false, released + ms(350), 350));
    assert!(!guard.is_blocked(false, released + ms(1000), 350));
}

#[test]
fn zero_guard_disables_release_window_but_holding_still_blocks() {
    let t0 = Instant::now();
    let mut guard = HoverReleaseGuard::new();
    assert!(guard.is_blocked(true, t0, 0));
    assert!(guard.is_blocked(true, t0 + ms(1), 0));
    // release_guard_ms = 0：松手当帧即可恢复计时资格。
    assert!(!guard.is_blocked(false, t0 + ms(2), 0));
    assert!(!guard.is_blocked(false, t0 + ms(3), 0));
}

#[test]
fn oversized_release_guard_is_clamped_to_2000ms() {
    let t0 = Instant::now();
    let mut guard = HoverReleaseGuard::new();
    assert!(guard.is_blocked(true, t0, 10_000));
    let released = t0 + ms(1);
    assert!(guard.is_blocked(false, released, 10_000));
    assert!(guard.is_blocked(false, released + ms(1999), 10_000));
    assert!(!guard.is_blocked(false, released + ms(2000), 10_000));

    let mut max_guard = HoverReleaseGuard::new();
    assert!(max_guard.is_blocked(true, t0, u64::MAX));
    let released = t0 + ms(1);
    assert!(max_guard.is_blocked(false, released, u64::MAX));
    assert!(!max_guard.is_blocked(false, released + ms(2000), u64::MAX));
}

#[test]
fn second_press_during_guard_clears_old_window_and_restarts_on_next_release() {
    let t0 = Instant::now();
    let mut guard = HoverReleaseGuard::new();
    // 第一次按下 → t0+10ms 松手，保护至 t0+360ms。
    assert!(guard.is_blocked(true, t0, 350));
    assert!(guard.is_blocked(false, t0 + ms(10), 350));
    // 保护期内再次按下：立即阻断并清掉旧窗口。
    let pressed_again = t0 + ms(100);
    assert!(guard.is_blocked(true, pressed_again, 350));
    assert!(guard.is_blocked(true, pressed_again + ms(10), 350));
    // 第二次松手 @ t0+120ms：重新计窗 350ms 至 t0+470ms。
    assert!(guard.is_blocked(false, t0 + ms(120), 350));
    // 旧窗口（t0+360ms）早已过期，但新窗口仍阻断。
    assert!(guard.is_blocked(false, t0 + ms(400), 350));
    assert!(guard.is_blocked(false, t0 + ms(469), 350));
    assert!(!guard.is_blocked(false, t0 + ms(470), 350));
}

#[test]
fn hover_timer_starts_only_after_guard_expires_while_still_hovering() {
    let t0 = Instant::now();
    let mut guard = HoverReleaseGuard::new();
    let hover_delay = ms(100);
    let mut hover_start: Option<Instant> = None;
    let mut triggered_at = None;
    // t0 按下，t0+20ms 松手；之后每 10ms 轮询一次且光标持续悬停在触发区。
    for tick in 0..100u64 {
        let now = t0 + ms(tick * 10);
        let mouse_down = now < t0 + ms(20);
        let blocked = guard.is_blocked(mouse_down, now, 350);
        if blocked {
            hover_start = None;
            continue;
        }
        let started = *hover_start.get_or_insert(now);
        if now.duration_since(started) >= hover_delay {
            triggered_at = Some(now);
            break;
        }
    }
    // 松手 t0+20ms → 保护到 t0+370ms；首个未阻断帧 t0+370ms 才开始计时，
    // 持续悬停满 100ms 后于 t0+470ms 才允许触发。
    assert_eq!(triggered_at, Some(t0 + ms(470)));
}

#[test]
fn temporary_pause_starts_30_minutes_and_expires_exactly_at_deadline() {
    let t0 = Instant::now();
    let state = PauseState::Active.start_temporary(t0);
    let until = t0 + TEMP_PAUSE_DURATION;
    assert_eq!(TEMP_PAUSE_DURATION, Duration::from_secs(1800));
    assert_eq!(state, PauseState::Temporary { until });
    assert!(state.is_paused_at(t0));
    assert!(state.is_paused_at(until - ms(1)));
    assert!(!state.is_paused_at(until));
    assert!(!state.is_paused_at(until + ms(1)));

    assert_eq!(state.expire_if_due(until - ms(1)), (state, false));
    assert_eq!(state.expire_if_due(until), (PauseState::Active, true));
    let (expired_state, expired) = state.expire_if_due(until + ms(5));
    assert_eq!(expired_state, PauseState::Active);
    assert!(expired);
    assert_eq!(
        expired_state.expire_if_due(until + ms(10)),
        (PauseState::Active, false)
    );
}

#[test]
fn remaining_minutes_round_up_and_never_drop_below_one() {
    let t0 = Instant::now();
    let state = PauseState::Active.start_temporary(t0);
    let until = t0 + TEMP_PAUSE_DURATION;
    assert_eq!(state.temp_remaining_minutes(t0), Some(30));
    assert_eq!(state.temp_remaining_minutes(t0 + ms(1)), Some(30));
    assert_eq!(state.temp_remaining_minutes(t0 + ms(60_000)), Some(29));
    assert_eq!(state.temp_remaining_minutes(t0 + ms(60_001)), Some(29));
    assert_eq!(state.temp_remaining_minutes(t0 + ms(29 * 60_000)), Some(1));
    assert_eq!(state.temp_remaining_minutes(t0 + ms(29 * 60_000 + 1)), Some(1));
    assert_eq!(state.temp_remaining_minutes(until - Duration::from_micros(1)), Some(1));
    assert_eq!(state.temp_remaining_minutes(until), None);
    assert_eq!(state.temp_remaining_minutes(until + ms(1)), None);
    assert_eq!(PauseState::Active.temp_remaining_minutes(t0), None);
    assert_eq!(PauseState::Manual.temp_remaining_minutes(t0), None);
}

#[test]
fn manual_and_temporary_overrides_never_leave_a_stuck_state() {
    let t0 = Instant::now();
    let until = t0 + TEMP_PAUSE_DURATION;

    // 手动长期暂停 → 开启 30 分钟临时暂停：覆盖手动，到期后回到完全未暂停。
    let manual = PauseState::Active.set_manual(true);
    assert_eq!(manual, PauseState::Manual);
    assert!(manual.is_paused_at(t0 + ms(9999)));
    let temp = manual.start_temporary(t0);
    assert_eq!(temp, PauseState::Temporary { until });
    assert!(temp.is_paused_at(t0));
    assert_eq!(temp.temp_remaining_minutes(t0), Some(30));
    assert_eq!(temp.expire_if_due(until), (PauseState::Active, true));

    // 临时暂停期间勾选手动长期暂停：清除倒计时，到期也不再自动恢复。
    let manual_again = temp.set_manual(true);
    assert_eq!(manual_again, PauseState::Manual);
    assert_eq!(manual_again.temp_remaining_minutes(until - ms(1)), None);
    assert_eq!(
        manual_again.expire_if_due(until + ms(1)),
        (PauseState::Manual, false)
    );
    assert!(manual_again.is_paused_at(until + ms(9999)));

    // 取消手动长期暂停 → 完全未暂停。
    assert_eq!(manual_again.set_manual(false), PauseState::Active);
    assert!(!manual_again.set_manual(false).is_paused_at(until));

    // 临时暂停期间关闭暂停/提前取消：回到完全未暂停。
    assert_eq!(temp.set_manual(false), PauseState::Active);
    assert_eq!(temp.cancel_temporary(), PauseState::Active);
    assert!(!temp.cancel_temporary().is_paused_at(t0));

    // “取消临时暂停”不得误清除手动长期暂停或破坏未暂停态。
    assert_eq!(PauseState::Manual.cancel_temporary(), PauseState::Manual);
    assert_eq!(PauseState::Active.cancel_temporary(), PauseState::Active);
}

#[test]
fn pause_state_from_parts_prefers_manual_and_maps_active() {
    let t0 = Instant::now();
    let until = t0 + TEMP_PAUSE_DURATION;
    assert_eq!(PauseState::from_parts(false, None), PauseState::Active);
    assert_eq!(PauseState::from_parts(true, None), PauseState::Manual);
    assert_eq!(
        PauseState::from_parts(false, Some(until)),
        PauseState::Temporary { until }
    );
    assert_eq!(
        PauseState::from_parts(true, Some(until)),
        PauseState::Manual
    );
}

#[test]
fn temporary_pause_started_again_restarts_full_30_minute_window() {
    let t0 = Instant::now();
    let first = PauseState::Active.start_temporary(t0);
    let later = t0 + ms(10 * 60_000);
    let second = first.start_temporary(later);
    assert_eq!(second.temp_remaining_minutes(later), Some(30));
    // 原定到期点（t0+30min）之后仍处于新的 30 分钟窗口内。
    assert!(second.is_paused_at(t0 + ms(30 * 60_000 + 1)));
    assert_eq!(
        second,
        PauseState::Temporary {
            until: later + TEMP_PAUSE_DURATION
        }
    );
}

#[test]
fn cancel_intent_captured_at_menu_open_never_restarts_after_natural_expiry() {
    let t0 = Instant::now();
    let until = t0 + TEMP_PAUSE_DURATION;
    let at_menu_open = PauseState::Active.start_temporary(t0);
    let remaining_at_open = at_menu_open.temp_remaining_minutes(t0);
    assert_eq!(remaining_at_open, Some(30));
    assert_eq!(
        TempPauseClickIntent::from_menu_remaining(remaining_at_open),
        TempPauseClickIntent::Cancel
    );

    // 菜单在最后 1 分钟打开：文案为「取消 30 分钟暂停（剩余 1 分钟）」，意图仍是 Cancel。
    let remaining_last_minute = at_menu_open.temp_remaining_minutes(until - ms(1));
    assert_eq!(remaining_last_minute, Some(1));
    let intent = TempPauseClickIntent::from_menu_remaining(remaining_last_minute);
    assert_eq!(intent, TempPauseClickIntent::Cancel);

    // 点击时恰好已自然到期：无论 watcher 是否已清零（残留旧 Temporary 或已回到 Active），
    // Cancel 意图都只调用 cancel_temporary()，结果保持完全未暂停，绝不重新开启 30 分钟。
    let click_time = until + ms(33);
    assert!(!at_menu_open.is_paused_at(click_time));
    let (after_watcher_expiry, expired) = at_menu_open.expire_if_due(click_time);
    assert!(expired);
    assert_eq!(after_watcher_expiry, PauseState::Active);
    for current in [at_menu_open, after_watcher_expiry] {
        let next = current.apply_temp_pause_click(intent, click_time);
        assert_eq!(next, PauseState::Active);
        assert!(!next.is_paused_at(click_time));
        assert_eq!(next.temp_remaining_minutes(click_time), None);
        assert_eq!(
            next.apply_temp_pause_click(TempPauseClickIntent::Cancel, click_time + ms(1000)),
            PauseState::Active
        );
    }

    // 对照：只有菜单打开时看到「暂停 30 分钟」（Start 意图）才会新开 30 分钟。
    let start_intent = TempPauseClickIntent::from_menu_remaining(None);
    assert_eq!(start_intent, TempPauseClickIntent::Start);
    let started = PauseState::Active.apply_temp_pause_click(start_intent, click_time);
    assert_eq!(
        started,
        PauseState::Temporary {
            until: click_time + TEMP_PAUSE_DURATION
        }
    );
    assert_eq!(started.temp_remaining_minutes(click_time), Some(30));
    // Start 意图也覆盖手动长期暂停。
    assert_eq!(
        PauseState::Manual.apply_temp_pause_click(start_intent, click_time),
        started
    );
}
