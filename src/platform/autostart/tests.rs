use super::*;

#[test]
fn startup_approved_disabled_detection_matches_windows_spec() {
    assert!(!is_startup_approved_disabled(&[]));
    assert!(!is_startup_approved_disabled(&[0x02, 0x00, 0x00, 0x00]));
    assert!(!is_startup_approved_disabled(&[0x06, 0x00, 0x00, 0x00]));
    assert!(is_startup_approved_disabled(&[0x03, 0x00, 0x00, 0x00]));
    assert!(is_startup_approved_disabled(&[0x07, 0x00, 0x00, 0x00]));
}

#[test]
fn decide_sync_action_respects_user_disabled_flag() {
    assert_eq!(
        decide_sync_action(false, false, false, false, false, false),
        SyncDecision::None
    );
    assert_eq!(
        decide_sync_action(true, true, false, false, false, false),
        SyncDecision::None
    );
    assert_eq!(
        decide_sync_action(true, false, false, false, false, false),
        SyncDecision::UpdateRunPath
    );
    // 已被禁用时，即便路径变化也严禁自动修复/重新启用
    assert_eq!(
        decide_sync_action(true, false, true, false, false, false),
        SyncDecision::KeepDisabled
    );
    assert_eq!(
        decide_sync_action(true, true, true, true, false, false),
        SyncDecision::KeepDisabled
    );
    assert_eq!(
        decide_sync_action(false, false, false, true, false, true),
        SyncDecision::KeepDisabled
    );
    assert_eq!(
        decide_sync_action(false, false, false, true, false, false),
        SyncDecision::UpdateShortcutPath
    );
    assert_eq!(
        decide_sync_action(false, false, false, true, true, false),
        SyncDecision::None
    );
}

#[test]
fn portable_mode_guard_blocks_autostart_mutation() {
    assert!(check_portable_autostart_guard(false).is_ok());
    let err = check_portable_autostart_guard(true).expect_err("便携模式应拒绝修改开机自启");
    assert!(err.contains("portable.flag"));
}
