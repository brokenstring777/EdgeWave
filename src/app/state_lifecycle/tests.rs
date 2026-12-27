use super::*;
use crate::core::config::AppConfig;
use crate::core::window_switch::WindowCandidate;
use std::collections::HashSet;

#[test]
fn running_snapshot_queries_and_on_hide_preserve_window_cycle() {
    let mut cfg = AppConfig::default();
    cfg.edge.switch_to_running = false;
    let mut app = AppState::new(cfg, 400.0, 800.0, UiLang::ZhCn);

    let lnk_target = r"C:\Users\Demo\Desktop\Code.lnk";
    let exe_key = r"c:\apps\code\code.exe";
    let other_exe = r"D:\Tools\Term.EXE";
    let app_id = fnv1a64_hex(lnk_target);

    let mut snap = LauncherSnapshot::default();
    snap.switch_exe_keys.insert(app_id.clone(), exe_key.to_string());
    app.on_snapshot(snap);

    let mut keys = HashSet::new();
    keys.insert(exe_key.to_string());
    keys.insert(r"d:\tools\term.exe".to_string());
    app.set_running_exe_keys(keys);

    // 开关关闭时始终返回 false。
    assert!(!app.is_app_running(&app_id));
    assert!(!app.is_target_running(lnk_target));
    assert!(!app.is_target_running(other_exe));

    // 开关开启时按 switch_exe_keys 或规范化路径准确命中。
    app.config.edge.switch_to_running = true;
    assert!(app.is_app_running(&app_id));
    assert!(!app.is_app_running("missing-id"));
    assert!(app.is_target_running(lnk_target));
    assert!(app.is_target_running(other_exe));
    assert!(!app.is_target_running(r"C:\Apps\Other.exe"));

    // 写入多窗轮切状态，验证 on_hide 清空运行快照但保留轮切记忆。
    let (_, next_cycle) = app
        .window_cycle
        .plan_next_window(
            exe_key,
            &[
                WindowCandidate { hwnd_raw: 1, is_iconic: false },
                WindowCandidate { hwnd_raw: 2, is_iconic: false },
            ],
            None,
        )
        .expect("should plan first window");
    app.window_cycle = next_cycle.clone();

    app.on_hide();
    assert!(app.running_exe_keys.is_empty());
    assert!(!app.is_app_running(&app_id));
    assert!(!app.is_target_running(lnk_target));
    assert_eq!(app.window_cycle, next_cycle);
}

#[test]
fn onboarding_card_and_zero_icon_empty_state_are_mutually_exclusive() {
    let mut app = AppState::new(AppConfig::default(), 360.0, 800.0, UiLang::ZhCn);
    app.on_snapshot(LauncherSnapshot::default());
    app.show_onboarding();
    assert!(app.onboarding_active);
    assert!(app.onboarding_layout.is_some());
    assert!(app.layout.empty_state_rect.is_none());

    assert!(app.dismiss_onboarding());
    app.rebuild_layout();
    assert!(!app.onboarding_active);
    assert!(app.onboarding_layout.is_none());
    assert!(app.layout.empty_state_rect.is_some());
}
