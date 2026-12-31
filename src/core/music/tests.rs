use super::*;

fn raw(app: &str, status: PlaybackStatus, current: bool) -> MusicSessionRaw {
    MusicSessionRaw {
        app_id: app.to_string(),
        aumid: app.to_string(),
        title: format!("{app} song"),
        artist: "Artist".to_string(),
        album: "Album".to_string(),
        status,
        position_ms: 10_000,
        duration_ms: 180_000,
        is_current: current,
        can_play_pause: true,
        can_next: true,
        can_previous: true,
        has_cover: true,
    }
}

#[test]
fn scoring_prefers_playing_then_paused_then_stopped_and_current_tie() {
    let cfg = MusicConfig::default();
    let raws = vec![
        raw("stopped.exe", PlaybackStatus::Stopped, true),
        raw("paused.exe", PlaybackStatus::Paused, false),
        raw("playing.exe", PlaybackStatus::Playing, false),
    ];
    assert_eq!(select_session(&raws, &cfg).unwrap().app_id, "playing.exe");

    let raws = vec![
        raw("stopped.exe", PlaybackStatus::Stopped, true),
        raw("paused.exe", PlaybackStatus::Paused, false),
    ];
    assert_eq!(select_session(&raws, &cfg).unwrap().app_id, "paused.exe");

    let raws = vec![
        raw("paused-a.exe", PlaybackStatus::Paused, false),
        raw("paused-b.exe", PlaybackStatus::Paused, true),
    ];
    assert_eq!(select_session(&raws, &cfg).unwrap().app_id, "paused-b.exe");
}

#[test]
fn ignored_apps_filters_process_aumid_and_exe_variants() {
    let cfg = MusicConfig {
        ignored_apps: vec![
            "C:\\Apps\\Spotify.exe".to_string(),
            "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic".to_string(),
        ],
        ..MusicConfig::default()
    };
    let raws = vec![
        raw(r"C:\Apps\SPOTIFY.EXE", PlaybackStatus::Playing, true),
        raw(
            "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic",
            PlaybackStatus::Paused,
            false,
        ),
        raw("musicbee.exe", PlaybackStatus::Stopped, false),
    ];
    assert_eq!(select_session(&raws, &cfg).unwrap().app_id, "musicbee.exe");
    assert!(cfg.is_ignored("", "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"));
    assert!(!cfg.is_ignored("musicbee.exe", "musicbee.exe"));
}

#[test]
fn hidden_pause_suppresses_only_after_exact_threshold_and_wakes_on_play_or_track_change() {
    let cfg = MusicConfig::default();
    let mut state = MusicStripState::new(cfg.clone());
    let paused = MusicSnapshot::from_raw(&raw("netmusic.exe", PlaybackStatus::Paused, true), 0);

    state.set_snapshot(Some(paused.clone()), 0, false);
    assert!(state.can_show());
    state.on_panel_shown(299_999);
    assert!(state.can_show());

    state.on_panel_shown(300_000);
    assert!(!state.can_show());
    state.set_expanded(true);
    assert!(!state.is_expanded());

    // 同一曲目暂停下的普通时间线刷新不得重置隐匿。
    state.set_snapshot(Some(paused.clone()), 310_000, false);
    state.on_panel_shown(310_000);
    assert!(!state.can_show());

    // 再次播放立刻唤醒。
    let mut playing = paused.clone();
    playing.status = PlaybackStatus::Playing;
    state.set_snapshot(Some(playing), 320_000, false);
    assert!(state.can_show());

    // ）切换曲目也立即唤醒，即便新曲处于暂停态。
    let mut other = paused;
    other.track_key = other.track_key.wrapping_add(1);
    other.title = "Next Track".to_string();
    state.set_snapshot(Some(other), 400_000, false);
    state.on_panel_shown(400_000);
    assert!(state.can_show());
}

#[test]
fn visible_pause_does_not_consume_hidden_timeout() {
    let cfg = MusicConfig::default();
    let mut state = MusicStripState::new(cfg);
    let paused = MusicSnapshot::from_raw(&raw("netmusic.exe", PlaybackStatus::Paused, true), 0);
    state.set_snapshot(Some(paused), 0, true);
    state.on_panel_shown(600_000);
    assert!(state.can_show());
    state.on_panel_hidden(600_000);
    assert!(state.can_show());
    state.on_panel_shown(600_000 + 299_999);
    assert!(state.can_show());
    state.on_panel_shown(600_000 + 300_000);
    assert!(!state.can_show());
}

#[test]
fn player_exit_clears_expansion_and_resets_pause_timer() {
    let cfg = MusicConfig::default();
    let mut state = MusicStripState::new(cfg);
    let paused = MusicSnapshot::from_raw(&raw("a.exe", PlaybackStatus::Paused, true), 0);
    state.set_snapshot(Some(paused), 0, true);
    state.set_expanded(true);
    assert!(state.is_expanded());
    state.set_snapshot(None, 10, false);
    assert!(!state.can_show());
    assert!(!state.is_expanded());
}

#[test]
fn no_duration_player_hides_progress_and_never_fabricates_clock() {
    let mut r = raw("cloudmusic.exe", PlaybackStatus::Playing, true);
    r.duration_ms = 0;
    r.position_ms = 99_000;
    let snap = MusicSnapshot::from_raw(&r, 1_000);
    assert_eq!(snap.progress_fraction(10_000), None);
    assert_eq!(snap.effective_position_ms(10_000), 0);

    r.duration_ms = 60_000;
    r.position_ms = 10_000;
    let snap = MusicSnapshot::from_raw(&r, 1_000);
    assert_eq!(snap.effective_position_ms(6_000), 15_000);
    assert!((snap.progress_fraction(6_000).unwrap() - 0.25).abs() < 0.001);
    let mut paused = snap;
    paused.status = PlaybackStatus::Paused;
    assert_eq!(paused.effective_position_ms(30_000), 10_000);
}

#[test]
fn music_config_deserializes_with_backward_compatible_defaults() {
    let cfg: MusicConfig = toml::from_str("").unwrap();
    assert_eq!(cfg, MusicConfig::default());
    assert!(cfg.enabled && cfg.spectrum_enabled && !cfg.show_in_ambient);
    assert_eq!(cfg.paused_hide_minutes, 5);
    assert!(cfg.ignored_apps.is_empty());

    let cfg: MusicConfig = toml::from_str(
        "enabled = false\nignored_apps = [\"foo.exe\"]\n",
    )
    .unwrap();
    assert!(!cfg.enabled);
    assert_eq!(cfg.paused_hide_minutes, 5);
    assert_eq!(cfg.ignored_apps, vec!["foo.exe".to_string()]);
}
