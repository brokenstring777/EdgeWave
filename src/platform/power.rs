//! 系统电源状态只读查询（kernel32 `GetSystemPowerStatus`）。
//!
//! 零新依赖、零新线程、零钩子：直接调用 Win32 标准只读 API，
//! 不修改 `Cargo.toml` / `Cargo.lock`，也不触碰 `windows` crate 的 feature 集合。

use crate::core::power_mode::SystemPowerSnapshot;

/// Win32 `SYSTEM_POWER_STATUS` 的原始内存布局（4 字节标志 + 2 个 DWORD）。
///
/// 字段顺序与 Win32 SDK 完全一致，禁止调整顺序或插入对齐填充。
#[repr(C)]
#[derive(Default)]
struct SystemPowerStatusRaw {
    /// `ACLineStatus`：`0` 电池供电 / `1` 插电 / `255` 未知。
    ac_line_status: u8,
    /// `BatteryFlag`：电池与充电状态。
    battery_flag: u8,
    /// `BatteryLifePercent`：剩余电量百分比。
    battery_life_percent: u8,
    /// `SystemStatusFlag`：位 0 置位表示系统处于节能模式。
    system_status_flag: u8,
    /// `BatteryLifeTime`：剩余续航秒数。
    battery_life_time: u32,
    /// `BatteryFullLifeTime`：满续航秒数。
    battery_full_life_time: u32,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetSystemPowerStatus(status: *mut SystemPowerStatusRaw) -> i32;
}

/// 查询当前系统电源状态。
///
/// 查询失败（理论上仅在极端系统状态下发生）时安全回退为「插电且非节能模式」，
/// 即不做任何降级，避免因一次失败误伤桌面表现。
pub fn query_system_power() -> SystemPowerSnapshot {
    let mut raw = SystemPowerStatusRaw::default();
    // SAFETY: `raw` 是本函数栈上的合法 `SYSTEM_POWER_STATUS` 布局结构体，
    // 传入非空指针后 kernel32 只写入该结构体内存，不涉及任何其它指针。
    let ok = unsafe { GetSystemPowerStatus(&mut raw) };
    if ok == 0 {
        return SystemPowerSnapshot {
            on_battery: false,
            battery_saver: false,
        };
    }
    SystemPowerSnapshot::from_win32_flags(raw.ac_line_status, raw.system_status_flag)
}
