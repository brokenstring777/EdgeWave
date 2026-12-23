//! 笔记本省电模式纯逻辑模型（零 `unsafe` / 零 `windows::`）。
//!
//! 本模块只描述「运行态」电源策略，绝不写回用户保存的配置：
//! - 用户保存的玻璃档位由 `AppConfig::resolved_glass_density()` 提供；
//! - 当前运行态的有效玻璃档位由本模块的 `effective_glass_density()` 计算；
//!
//! 两者的分离保证临时省电状态退出后能无损恢复用户原始配置。

#[cfg(test)]
mod tests;

use crate::core::qyin_glass::GlassDensity;

/// 电池供电时动态壁纸实时跟随（折射刷新）的最小节拍（毫秒）。
pub const BATTERY_LIVE_BACKDROP_MIN_MS: u64 = 1500;
/// 电池供电时动态壁纸取色轮询间隔（毫秒）。
pub const BATTERY_WALLPAPER_POLL_MS: u32 = 1500;
/// 插电（正常）状态下动态壁纸取色轮询间隔（毫秒）。
pub const AC_WALLPAPER_POLL_MS: u32 = 700;

/// Win32 `SYSTEM_POWER_STATUS` 的只读快照（纯逻辑表示，不含任何平台调用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SystemPowerSnapshot {
    /// 是否处于电池供电（`ACLineStatus == 0`）。
    pub on_battery: bool,
    /// 系统是否处于节能模式（`SystemStatusFlag & 1 != 0`）。
    pub battery_saver: bool,
}

impl SystemPowerSnapshot {
    /// 解析 Win32 `SYSTEM_POWER_STATUS` 的两个标志字节。
    ///
    /// - `ac_line_status`：`0` 表示电池供电；`1`（插电）与 `255`（未知 / 台式机）都按非电池处理。
    /// - `system_status_flag`：位 0 置位表示系统处于节能模式。
    pub fn from_win32_flags(ac_line_status: u8, system_status_flag: u8) -> Self {
        Self {
            on_battery: ac_line_status == 0,
            battery_saver: (system_status_flag & 1) != 0,
        }
    }
}

/// 运行态省电档位（与用户保存的玻璃档位完全解耦）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RuntimePowerTier {
    /// 完整表现：用户配置的玻璃档位、动效与刷新节拍原样生效。
    #[default]
    Full,
    /// 电池供电降级：保留折射但放慢动态刷新与取色轮询。
    BatteryEco,
    /// 系统节能模式：强制极简玻璃、关闭动效并暂停动态刷新。
    EnergySaver,
}

/// 按总开关与系统电源快照解析运行态省电档位。
///
/// 节能模式判定优先于电池判定，以兼容 Windows 11「插电但手动开启节能模式」。
pub fn resolve_power_tier(auto_power_saver: bool, snap: SystemPowerSnapshot) -> RuntimePowerTier {
    if !auto_power_saver {
        return RuntimePowerTier::Full;
    }
    if snap.battery_saver {
        return RuntimePowerTier::EnergySaver;
    }
    if snap.on_battery {
        return RuntimePowerTier::BatteryEco;
    }
    RuntimePowerTier::Full
}

/// 节能模式下强制使用的玻璃档位（`minimal` 永不触发折射抓屏与 D3DCompile）。
pub const ENERGY_SAVER_GLASS_DENSITY: GlassDensity = GlassDensity::Minimal;

/// 计算运行态有效玻璃档位；`EnergySaver` 强制降为 `Minimal`，其余保留用户配置。
pub fn effective_glass_density(configured: GlassDensity, tier: RuntimePowerTier) -> GlassDensity {
    match tier {
        RuntimePowerTier::EnergySaver => ENERGY_SAVER_GLASS_DENSITY,
        _ => configured,
    }
}

/// 计算运行态有效动效开关；`EnergySaver` 强制关闭动效，其余沿用用户覆盖或系统设置。
pub fn effective_reduce_motion(
    config_override: Option<bool>,
    system_reduced: bool,
    tier: RuntimePowerTier,
) -> bool {
    match tier {
        RuntimePowerTier::EnergySaver => true,
        _ => config_override.unwrap_or(system_reduced),
    }
}

/// 计算动态壁纸实时跟随的有效节拍；`None` 表示暂停该刷新。
///
/// - 未开启动态壁纸实时跟随时返回 `None`；
/// - `EnergySaver` 暂停动态刷新；
/// - `BatteryEco` 把节拍抬到至少 `BATTERY_LIVE_BACKDROP_MIN_MS`；
/// - `Full` 保留用户配置节拍。
pub fn effective_live_backdrop_interval_ms(
    enabled: bool,
    configured_ms: u64,
    tier: RuntimePowerTier,
) -> Option<u64> {
    if !enabled {
        return None;
    }
    match tier {
        RuntimePowerTier::EnergySaver => None,
        RuntimePowerTier::BatteryEco => Some(configured_ms.max(BATTERY_LIVE_BACKDROP_MIN_MS)),
        RuntimePowerTier::Full => Some(configured_ms),
    }
}

/// 计算动态壁纸取色轮询间隔；`None` 表示暂停轮询。
pub fn effective_wallpaper_poll_ms(tier: RuntimePowerTier) -> Option<u32> {
    match tier {
        RuntimePowerTier::EnergySaver => None,
        RuntimePowerTier::BatteryEco => Some(BATTERY_WALLPAPER_POLL_MS),
        RuntimePowerTier::Full => Some(AC_WALLPAPER_POLL_MS),
    }
}

/// 判断是否应当武装「首次进入节能模式」的轻 Toast。
///
/// 仅在由非 `EnergySaver` 首次进入 `EnergySaver`，且视觉 / 动态行为确实发生降级时返回 `true`：
/// - 原玻璃档位不是 `Minimal`（折射抓屏被关闭）；
/// - 或原动效未关闭（动效被强制关闭）；
/// - 或原本开启了动态壁纸实时跟随（该刷新被暂停）。
pub fn should_arm_energy_saver_toast(
    prev_tier: RuntimePowerTier,
    next_tier: RuntimePowerTier,
    configured_density: GlassDensity,
    base_reduce_motion: bool,
    live_backdrop_refresh: bool,
) -> bool {
    if prev_tier == RuntimePowerTier::EnergySaver {
        return false;
    }
    if next_tier != RuntimePowerTier::EnergySaver {
        return false;
    }
    configured_density != GlassDensity::Minimal || !base_reduce_motion || live_backdrop_refresh
}
