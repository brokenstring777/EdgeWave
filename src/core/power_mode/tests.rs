use super::*;
use crate::core::qyin_glass::GlassDensity;

fn ac_snapshot() -> SystemPowerSnapshot {
    SystemPowerSnapshot::from_win32_flags(1, 0)
}

fn battery_snapshot() -> SystemPowerSnapshot {
    SystemPowerSnapshot::from_win32_flags(0, 0)
}

fn saver_snapshot() -> SystemPowerSnapshot {
    SystemPowerSnapshot::from_win32_flags(1, 1)
}

#[test]
fn win32_flags_parse_ac_battery_unknown_and_saver() {
    // 插电
    let ac = SystemPowerSnapshot::from_win32_flags(1, 0);
    assert!(!ac.on_battery);
    assert!(!ac.battery_saver);

    // 电池供电
    let batt = SystemPowerSnapshot::from_win32_flags(0, 0);
    assert!(batt.on_battery);
    assert!(!batt.battery_saver);

    // 未知 / 台式机（255）一律按非电池处理
    let unknown = SystemPowerSnapshot::from_win32_flags(255, 0);
    assert!(!unknown.on_battery);
    assert!(!unknown.battery_saver);

    // 其他非 0 非 255 的异常值同样按非电池处理
    for raw in [2_u8, 7, 128, 254] {
        let snap = SystemPowerSnapshot::from_win32_flags(raw, 0);
        assert!(!snap.on_battery, "ac_line_status={raw}");
    }

    // 节能模式位（SystemStatusFlag & 1）
    let saver = SystemPowerSnapshot::from_win32_flags(1, 1);
    assert!(saver.battery_saver);
    // 其他标志位不影响节能判定
    let other_flags = SystemPowerSnapshot::from_win32_flags(1, 0b1111_1110);
    assert!(!other_flags.battery_saver);
    // 插电但手动开启节能模式
    let plugged_saver = SystemPowerSnapshot::from_win32_flags(1, 1);
    assert!(!plugged_saver.on_battery);
    assert!(plugged_saver.battery_saver);
    // 电池 + 节能
    let both = SystemPowerSnapshot::from_win32_flags(0, 1);
    assert!(both.on_battery);
    assert!(both.battery_saver);
}

#[test]
fn resolve_power_tier_covers_three_tiers_and_master_switch() {
    // 插电 → Full
    assert_eq!(
        resolve_power_tier(true, ac_snapshot()),
        RuntimePowerTier::Full
    );
    // 电池 → BatteryEco
    assert_eq!(
        resolve_power_tier(true, battery_snapshot()),
        RuntimePowerTier::BatteryEco
    );
    // 系统节能模式 → EnergySaver（优先于电池判定）
    assert_eq!(
        resolve_power_tier(true, saver_snapshot()),
        RuntimePowerTier::EnergySaver
    );
    assert_eq!(
        resolve_power_tier(true, SystemPowerSnapshot::from_win32_flags(0, 1)),
        RuntimePowerTier::EnergySaver
    );
    // 总开关关闭 → 一律 Full
    assert_eq!(
        resolve_power_tier(false, battery_snapshot()),
        RuntimePowerTier::Full
    );
    assert_eq!(
        resolve_power_tier(false, saver_snapshot()),
        RuntimePowerTier::Full
    );
    assert_eq!(
        resolve_power_tier(false, SystemPowerSnapshot::from_win32_flags(0, 1)),
        RuntimePowerTier::Full
    );
}

#[test]
fn battery_eco_raises_live_backdrop_interval_to_floor() {
    for (configured, expected) in [
        (500_u64, 1500_u64),
        (850_u64, 1500_u64),
        (1500_u64, 1500_u64),
        (2000_u64, 2000_u64),
        (5000_u64, 5000_u64),
    ] {
        assert_eq!(
            effective_live_backdrop_interval_ms(true, configured, RuntimePowerTier::BatteryEco),
            Some(expected),
            "configured={configured}"
        );
        // Full 保持原值
        assert_eq!(
            effective_live_backdrop_interval_ms(true, configured, RuntimePowerTier::Full),
            Some(configured),
            "configured={configured}"
        );
    }
    // 未开启动态壁纸实时跟随时一律暂停
    assert_eq!(
        effective_live_backdrop_interval_ms(false, 850, RuntimePowerTier::Full),
        None
    );
    assert_eq!(
        effective_live_backdrop_interval_ms(false, 850, RuntimePowerTier::BatteryEco),
        None
    );
}

#[test]
fn energy_saver_forces_minimal_motion_off_and_pauses_refresh() {
    // 玻璃档位强制 Minimal
    for configured in [
        GlassDensity::Minimal,
        GlassDensity::Balanced,
        GlassDensity::Crystal,
    ] {
        assert_eq!(
            effective_glass_density(configured, RuntimePowerTier::EnergySaver),
            GlassDensity::Minimal
        );
        // 其余档位保留用户配置
        assert_eq!(
            effective_glass_density(configured, RuntimePowerTier::Full),
            configured
        );
        assert_eq!(
            effective_glass_density(configured, RuntimePowerTier::BatteryEco),
            configured
        );
    }

    // 动效强制关闭
    assert!(effective_reduce_motion(
        None,
        false,
        RuntimePowerTier::EnergySaver
    ));
    assert!(effective_reduce_motion(
        Some(false),
        false,
        RuntimePowerTier::EnergySaver
    ));
    assert!(effective_reduce_motion(
        Some(true),
        true,
        RuntimePowerTier::EnergySaver
    ));
    // 其余档位沿用「用户覆盖 > 系统设置」
    assert!(!effective_reduce_motion(
        None,
        false,
        RuntimePowerTier::Full
    ));
    assert!(effective_reduce_motion(None, true, RuntimePowerTier::Full));
    assert!(!effective_reduce_motion(
        Some(false),
        true,
        RuntimePowerTier::Full
    ));
    assert!(effective_reduce_motion(
        Some(true),
        false,
        RuntimePowerTier::Full
    ));
    assert!(!effective_reduce_motion(
        None,
        false,
        RuntimePowerTier::BatteryEco
    ));

    // 动态刷新暂停
    assert_eq!(
        effective_live_backdrop_interval_ms(true, 850, RuntimePowerTier::EnergySaver),
        None
    );
    // 动态取色轮询暂停
    assert_eq!(
        effective_wallpaper_poll_ms(RuntimePowerTier::EnergySaver),
        None
    );
    assert_eq!(
        effective_wallpaper_poll_ms(RuntimePowerTier::BatteryEco),
        Some(BATTERY_WALLPAPER_POLL_MS)
    );
    assert_eq!(
        effective_wallpaper_poll_ms(RuntimePowerTier::Full),
        Some(AC_WALLPAPER_POLL_MS)
    );
    assert_eq!(AC_WALLPAPER_POLL_MS, 700);
    assert_eq!(BATTERY_WALLPAPER_POLL_MS, 1500);
    assert_eq!(BATTERY_LIVE_BACKDROP_MIN_MS, 1500);
}

#[test]
fn energy_saver_toast_arms_only_on_real_visual_degradation() {
    // 首次进入节能模式且确实降级（默认 crystal 档）→ 武装
    assert!(should_arm_energy_saver_toast(
        RuntimePowerTier::Full,
        RuntimePowerTier::EnergySaver,
        GlassDensity::Crystal,
        false,
        false
    ));
    assert!(should_arm_energy_saver_toast(
        RuntimePowerTier::BatteryEco,
        RuntimePowerTier::EnergySaver,
        GlassDensity::Balanced,
        true,
        false
    ));
    // 原配置已是 minimal + 已开 reduce_motion + 未开动态刷新 → 视觉无降级，不打扰
    assert!(!should_arm_energy_saver_toast(
        RuntimePowerTier::Full,
        RuntimePowerTier::EnergySaver,
        GlassDensity::Minimal,
        true,
        false
    ));
    // 关闭动效本身也是降级
    assert!(should_arm_energy_saver_toast(
        RuntimePowerTier::Full,
        RuntimePowerTier::EnergySaver,
        GlassDensity::Minimal,
        false,
        false
    ));
    // 开启动态刷新但暂停也是降级
    assert!(should_arm_energy_saver_toast(
        RuntimePowerTier::Full,
        RuntimePowerTier::EnergySaver,
        GlassDensity::Minimal,
        true,
        true
    ));
    // 已在节能态 → 同周期内不重复打扰
    assert!(!should_arm_energy_saver_toast(
        RuntimePowerTier::EnergySaver,
        RuntimePowerTier::EnergySaver,
        GlassDensity::Crystal,
        false,
        false
    ));
    // 未进入节能态 → 不武装
    assert!(!should_arm_energy_saver_toast(
        RuntimePowerTier::Full,
        RuntimePowerTier::BatteryEco,
        GlassDensity::Crystal,
        false,
        false
    ));
    assert!(!should_arm_energy_saver_toast(
        RuntimePowerTier::EnergySaver,
        RuntimePowerTier::Full,
        GlassDensity::Crystal,
        false,
        false
    ));
}
