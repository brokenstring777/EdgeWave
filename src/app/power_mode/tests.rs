use crate::app::AppState;
use crate::core::config::AppConfig;
use crate::core::i18n::UiLang;
use crate::core::power_mode::{RuntimePowerTier, SystemPowerSnapshot};
use crate::core::qyin_glass::GlassDensity;

fn crystal_app(auto_power_saver: bool) -> AppState {
    let mut cfg = AppConfig::default();
    cfg.appearance.glass_density = "crystal".to_string();
    cfg.appearance.live_backdrop_refresh = true;
    cfg.appearance.live_backdrop_interval_ms = 500;
    cfg.appearance.auto_power_saver = auto_power_saver;
    AppState::new(cfg, 360.0, 900.0, UiLang::ZhCn)
}

#[test]
fn energy_saver_forces_minimal_without_touching_saved_config() {
    let mut app = crystal_app(true);
    assert_eq!(app.config.resolved_glass_density(), GlassDensity::Crystal);
    assert_eq!(app.effective_glass_density(), GlassDensity::Crystal);

    // 系统进入节能模式（插电但手动开启节能）
    assert!(app.set_power_snapshot(SystemPowerSnapshot::from_win32_flags(1, 1)));
    assert_eq!(app.power_tier, RuntimePowerTier::EnergySaver);
    assert_eq!(app.effective_glass_density(), GlassDensity::Minimal);
    // 用户保存的玻璃档位丝毫未变
    assert_eq!(app.config.resolved_glass_density(), GlassDensity::Crystal);
    assert_eq!(app.config.appearance.glass_density, "crystal");
    // 动效强制关闭，动态刷新与取色轮询暂停
    assert!(app.glass_style.reduce_motion);
    assert_eq!(app.effective_live_backdrop_interval_ms(), None);
    assert_eq!(app.effective_wallpaper_poll_ms(), None);
}

#[test]
fn leaving_energy_saver_restores_saved_density_and_motion() {
    let mut app = crystal_app(true);
    app.set_power_snapshot(SystemPowerSnapshot::from_win32_flags(1, 1));
    assert_eq!(app.effective_glass_density(), GlassDensity::Minimal);

    // 退出节能模式（回到插电且非节能）
    assert!(app.set_power_snapshot(SystemPowerSnapshot::from_win32_flags(1, 0)));
    assert_eq!(app.power_tier, RuntimePowerTier::Full);
    assert_eq!(app.effective_glass_density(), GlassDensity::Crystal);
    assert_eq!(app.config.resolved_glass_density(), GlassDensity::Crystal);
    assert!(!app.glass_style.reduce_motion);
    assert_eq!(app.effective_live_backdrop_interval_ms(), Some(500));
    assert_eq!(app.effective_wallpaper_poll_ms(), Some(700));
}

#[test]
fn master_switch_off_falls_back_to_full_and_restores_glass() {
    let mut app = crystal_app(true);
    app.set_power_snapshot(SystemPowerSnapshot::from_win32_flags(1, 1));
    assert_eq!(app.effective_glass_density(), GlassDensity::Minimal);

    // 关闭总开关：按运行态重新解析档位并恢复用户原始玻璃档位与动效
    let mut cfg = app.config.clone();
    cfg.appearance.auto_power_saver = false;
    app.apply_config(cfg);
    assert_eq!(app.power_tier, RuntimePowerTier::Full);
    assert_eq!(app.effective_glass_density(), GlassDensity::Crystal);
    assert_eq!(app.config.resolved_glass_density(), GlassDensity::Crystal);
    assert!(!app.glass_style.reduce_motion);
    assert_eq!(app.effective_live_backdrop_interval_ms(), Some(500));
}

#[test]
fn master_switch_off_never_downgrades_on_battery_or_saver() {
    let mut app = crystal_app(false);
    app.set_power_snapshot(SystemPowerSnapshot::from_win32_flags(0, 0));
    assert_eq!(app.power_tier, RuntimePowerTier::Full);
    assert_eq!(app.effective_glass_density(), GlassDensity::Crystal);
    app.set_power_snapshot(SystemPowerSnapshot::from_win32_flags(0, 1));
    assert_eq!(app.power_tier, RuntimePowerTier::Full);
    assert_eq!(app.effective_glass_density(), GlassDensity::Crystal);
    assert_eq!(app.effective_live_backdrop_interval_ms(), Some(500));
}

#[test]
fn battery_eco_keeps_glass_but_slows_dynamic_refresh() {
    let mut app = crystal_app(true);
    assert!(app.set_power_snapshot(SystemPowerSnapshot::from_win32_flags(0, 0)));
    assert_eq!(app.power_tier, RuntimePowerTier::BatteryEco);
    // 电池降级保留折射抓屏档位
    assert_eq!(app.effective_glass_density(), GlassDensity::Crystal);
    assert_eq!(app.config.resolved_glass_density(), GlassDensity::Crystal);
    // 动态刷新节拍抬到 1500ms，取色轮询同样放慢
    assert_eq!(app.effective_live_backdrop_interval_ms(), Some(1500));
    assert_eq!(app.effective_wallpaper_poll_ms(), Some(1500));
}

#[test]
fn identical_snapshot_does_not_change_tier() {
    let mut app = crystal_app(true);
    let saver = SystemPowerSnapshot::from_win32_flags(1, 1);
    assert!(app.set_power_snapshot(saver));
    // 同周期内重复上报不重复改变档位，也不会重复打扰
    assert!(!app.set_power_snapshot(saver));
    assert_eq!(app.power_tier, RuntimePowerTier::EnergySaver);
}

#[test]
fn energy_saver_locks_effective_density_while_saved_config_switches_to_crystal() {
    let mut cfg = AppConfig::default();
    cfg.appearance.glass_density = "minimal".to_string();
    let mut app = AppState::new(cfg, 360.0, 900.0, UiLang::ZhCn);

    // 进入节能模式：运行态锁定 Minimal（不抓屏）
    app.set_power_snapshot(SystemPowerSnapshot::from_win32_flags(1, 1));
    assert_eq!(app.power_tier, RuntimePowerTier::EnergySaver);
    assert_eq!(app.effective_glass_density(), GlassDensity::Minimal);

    // 节能态下把用户保存档位从 Minimal 改为 Crystal
    let mut next = app.config.clone();
    next.appearance.glass_density = "crystal".to_string();
    app.apply_config(next);
    // 配置值正确保存为 Crystal，但运行态仍锁定 Minimal（节能优先，不抓屏）
    assert_eq!(app.config.resolved_glass_density(), GlassDensity::Crystal);
    assert_eq!(app.effective_glass_density(), GlassDensity::Minimal);

    // 一旦退出节能模式，运行态立即切换为用户保存的 Crystal
    app.set_power_snapshot(SystemPowerSnapshot::from_win32_flags(1, 0));
    assert_eq!(app.power_tier, RuntimePowerTier::Full);
    assert_eq!(app.effective_glass_density(), GlassDensity::Crystal);
    assert_eq!(app.config.resolved_glass_density(), GlassDensity::Crystal);
}

#[test]
fn energy_saver_snaps_all_three_jelly_springs_with_zero_animation_frames() {
    use crate::core::model::{FolderKind, FolderSort, FolderSpec, LauncherSnapshot};
    use crate::core::music::{MusicSessionRaw, MusicSnapshot, PlaybackStatus};

    let mut app = crystal_app(true);
    app.on_snapshot(LauncherSnapshot {
        folders: vec![FolderSpec {
            id: "dir1".to_string(),
            name: "Docs".to_string(),
            kind: FolderKind::Directory,
            path: Some(r"C:\Docs".to_string()),
            app_names: Vec::new(),
            max_items: 10,
            sort_by: FolderSort::Name,
        }],
        ..Default::default()
    });
    app.on_show();
    let raw = MusicSessionRaw {
        app_id: "cloudmusic".to_string(),
        aumid: "cloudmusic".to_string(),
        title: "Track".to_string(),
        artist: "Artist".to_string(),
        album: "Album".to_string(),
        status: PlaybackStatus::Playing,
        position_ms: 1_000,
        duration_ms: 60_000,
        is_current: true,
        can_play_pause: true,
        can_next: true,
        can_previous: true,
        has_cover: false,
    };
    app.apply_music_snapshot(Some(MusicSnapshot::from_raw(&raw, 0)));
    let rest = app.layout.music_strip_rect.expect("music rest rect");
    assert!(app.update_music_hover(rest.x + 4.0, rest.y + 4.0));
    let _ = app.open_folder("dir1");
    let _ = app.tick(0.02);

    assert!(!app.entrance.is_settled());
    assert!(app.popover_anim.is_animating());
    assert!(app.music.expand_progress() < 0.99);

    assert!(app.set_power_snapshot(SystemPowerSnapshot::from_win32_flags(1, 1)));
    assert!(app.entrance.is_settled());
    assert_eq!(app.entrance.row_motion(8, 1.0), (1.0, 0.0));
    assert!(!app.popover_anim.is_animating());
    assert_eq!(app.popover_anim.scale(), 1.0);
    assert_eq!(app.music.expand_progress(), 1.0);
    assert!(!app.tick(0.016));
}
