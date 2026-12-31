use super::cover::{decide_cover_publish, CoverPublishDecision};
use super::{
    coalesce_wake_and_command, merge_wake_reason, normalize_aumid, normalize_process_name,
    InternalMsg, SmtcCommand, WakeReason,
};
use crate::core::music::MusicCommand;

#[test]
fn cover_hash_dedup_keeps_current_track_and_defers_new_track_stale_bytes_once() {
    assert_eq!(
        decide_cover_publish(false, Some(7), 7, false),
        CoverPublishDecision::KeepCurrent
    );
    assert_eq!(
        decide_cover_publish(false, Some(7), 8, false),
        CoverPublishDecision::Publish
    );
    assert_eq!(
        decide_cover_publish(true, Some(7), 8, false),
        CoverPublishDecision::Publish
    );
    assert_eq!(
        decide_cover_publish(true, Some(7), 7, false),
        CoverPublishDecision::RetryLater
    );
    // 350 ms 后复读仍是同一哈希，视为真实同图并放行。
    assert_eq!(
        decide_cover_publish(true, Some(7), 7, true),
        CoverPublishDecision::Publish
    );
    assert_eq!(
        decide_cover_publish(true, None, 7, false),
        CoverPublishDecision::Publish
    );
}

#[test]
fn process_and_aumid_normalization_handles_paths_shell_and_package_family() {
    assert_eq!(
        normalize_aumid("  SHELL:C:/Apps/NetEase/cloudmusic.exe "),
        "c:\\apps\\netease\\cloudmusic.exe"
    );
    assert_eq!(
        normalize_process_name(r"C:\Program Files\Spotify\Spotify.EXE"),
        "spotify"
    );
    assert_eq!(
        normalize_aumid("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"),
        "microsoft.zunemusic_8wekyb3d8bbwe!microsoft.zunemusic"
    );
    assert_eq!(
        normalize_process_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"),
        "microsoft.zunemusic"
    );
    assert_eq!(normalize_aumid("\"Spotify.exe\""), "spotify.exe");
}

#[test]
fn wake_reason_coalescing_respects_priority_and_preserves_first_command() {
    assert_eq!(
        merge_wake_reason(WakeReason::Timeline, WakeReason::Playback),
        WakeReason::Playback
    );
    assert_eq!(
        merge_wake_reason(WakeReason::Playback, WakeReason::Timeline),
        WakeReason::Playback
    );
    assert_eq!(
        merge_wake_reason(WakeReason::Playback, WakeReason::Media),
        WakeReason::Media
    );
    assert_eq!(
        merge_wake_reason(WakeReason::Media, WakeReason::Current),
        WakeReason::Current
    );
    assert_eq!(
        merge_wake_reason(WakeReason::Sessions, WakeReason::Media),
        WakeReason::Sessions
    );
    assert_eq!(
        merge_wake_reason(WakeReason::Current, WakeReason::Sessions),
        WakeReason::Current
    );

    let (merged, cmd) = coalesce_wake_and_command(
        WakeReason::Timeline,
        [
            InternalMsg::Wake(WakeReason::Playback),
            InternalMsg::Wake(WakeReason::Timeline),
        ],
    );
    assert_eq!(merged, WakeReason::Playback);
    assert!(cmd.is_none());

    // 遇到 Command 时立即结束合并并返回该命令，不吞掉命令也不提前跨过命令合并后续 Wake。
    let (merged, cmd) = coalesce_wake_and_command(
        WakeReason::Timeline,
        [
            InternalMsg::Wake(WakeReason::Media),
            InternalMsg::Command(SmtcCommand::SendCommand(MusicCommand::PlayPause)),
            InternalMsg::Wake(WakeReason::Sessions),
        ],
    );
    assert_eq!(merged, WakeReason::Media);
    assert_eq!(cmd, Some(SmtcCommand::SendCommand(MusicCommand::PlayPause)));
}
