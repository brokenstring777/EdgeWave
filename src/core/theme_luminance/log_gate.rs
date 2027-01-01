//! 壁纸自适应主题日志节流决策（纯逻辑，零 `unsafe` / 零 `windows` 导入）。
//!
//! 动态壁纸 `200 ms` 极速档下实时折射窄条每帧都可能带来轻微的强调色变化，
//! 若每次都写 `INFO` 会造成日志刷屏与频繁的 1 MiB 轮转。此处把「是否记录」
//! 抽成可单测的纯逻辑决策：
//!
//! - **始终记 `INFO`**：首次采样、明暗模式切换、非实时窄条来源（壁纸切换 / 系统回退）。
//! - **实时折射窄条仅强调色变化**：受每屏 `10 s` 冷却窗口约束；冷却内降级为诊断级
//!   （默认不落盘，开启诊断日志后仍可追溯），冷却到期后才记一次 `INFO`。
//!
//! 本模块只影响**日志输出**，不影响调色板平滑过渡与视觉更新的任何行为。

use crate::core::model::MonitorKey;
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

/// 实时折射窄条来源的强调色变化日志冷却窗口（毫秒）。
pub const LIVE_THEME_LOG_COOLDOWN_MS: u64 = 10_000;

/// 主题日志级别决策结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeLogLevel {
    /// 常规信息级：始终记录。
    Info,
    /// 诊断级：仅在诊断开关打开时记录，默认不落盘。
    Diagnostic,
}

/// 当前 Unix 毫秒（单调性无关，仅用于冷却窗口比较）。
pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// 纯逻辑决策：给定前一次明暗状态、当前明暗状态、来源类型与上次 `INFO` 时刻，
/// 决定本次主题日志应以何种级别记录。
///
/// - `prev_is_light`：`None` 表示该屏首次采样（无历史明暗状态）。
/// - `is_live_accent_only`：`true` 表示本次变化仅来自实时折射窄条的强调色（而非明暗切换）。
pub fn decide_theme_log_level(
    prev_is_light: Option<bool>,
    is_light: bool,
    is_live_accent_only: bool,
    last_info_at_ms: Option<u64>,
    now_ms: u64,
) -> ThemeLogLevel {
    // 首次采样：始终记录。
    if prev_is_light.is_none() {
        return ThemeLogLevel::Info;
    }
    // 明暗模式切换：始终记录。
    if prev_is_light != Some(is_light) {
        return ThemeLogLevel::Info;
    }
    // 非实时窄条来源（壁纸切换 / 系统回退 / 黑帧保底）：始终记录。
    if !is_live_accent_only {
        return ThemeLogLevel::Info;
    }
    // 实时折射窄条仅强调色变化：受冷却窗口约束。
    match last_info_at_ms {
        None => ThemeLogLevel::Info,
        Some(last) if now_ms.saturating_sub(last) >= LIVE_THEME_LOG_COOLDOWN_MS => {
            ThemeLogLevel::Info
        }
        Some(_) => ThemeLogLevel::Diagnostic,
    }
}

/// 按显示器隔离的主题日志冷却状态。
#[derive(Debug, Default)]
pub struct ThemeLogGate {
    last_info_at_ms: HashMap<MonitorKey, u64>,
}

impl ThemeLogGate {
    /// 新建空的冷却状态容器。
    pub fn new() -> Self {
        Self::default()
    }

    /// 决策本次日志级别；判定为 `Info` 时同步记录该屏的上次 `INFO` 时刻。
    pub fn level_for(
        &mut self,
        key: MonitorKey,
        prev_is_light: Option<bool>,
        is_light: bool,
        is_live_accent_only: bool,
        now_ms: u64,
    ) -> ThemeLogLevel {
        let last_info_at_ms = self.last_info_at_ms.get(&key).copied();
        let level = decide_theme_log_level(
            prev_is_light,
            is_light,
            is_live_accent_only,
            last_info_at_ms,
            now_ms,
        );
        if level == ThemeLogLevel::Info {
            self.last_info_at_ms.insert(key, now_ms);
        }
        level
    }

    /// 清空全部冷却状态。
    pub fn clear(&mut self) {
        self.last_info_at_ms.clear();
    }

    /// 当前仍在冷却窗口内的屏幕数（供单测与诊断使用）。
    #[cfg(test)]
    pub fn tracked_count(&self) -> usize {
        self.last_info_at_ms.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: MonitorKey = MonitorKey::DeviceHash(0x1234_5678_9abc_def0);

    /// 首次采样始终记 `INFO`。
    #[test]
    fn first_sample_is_info() {
        let level = decide_theme_log_level(None, true, true, None, 1_000);
        assert_eq!(level, ThemeLogLevel::Info);
    }

    /// 明暗模式切换始终记 `INFO`（即便处于冷却窗口内）。
    #[test]
    fn light_dark_switch_is_info() {
        let level = decide_theme_log_level(Some(false), true, true, Some(1_000), 1_100);
        assert_eq!(level, ThemeLogLevel::Info);
    }

    /// 非实时窄条来源始终记 `INFO`。
    #[test]
    fn non_live_source_is_info() {
        let level = decide_theme_log_level(Some(true), true, false, Some(1_000), 1_100);
        assert_eq!(level, ThemeLogLevel::Info);
    }

    /// 实时窄条仅强调色变化：冷却窗口内降级为诊断级。
    #[test]
    fn live_accent_within_cooldown_is_diagnostic() {
        let level = decide_theme_log_level(Some(true), true, true, Some(1_000), 1_100);
        assert_eq!(level, ThemeLogLevel::Diagnostic);
    }

    /// 实时窄条仅强调色变化：冷却窗口到期后恢复为 `INFO`。
    #[test]
    fn live_accent_after_cooldown_is_info() {
        let level = decide_theme_log_level(
            Some(true),
            true,
            true,
            Some(1_000),
            1_000 + LIVE_THEME_LOG_COOLDOWN_MS,
        );
        assert_eq!(level, ThemeLogLevel::Info);
    }

    /// 冷却窗口边界前一毫秒仍为诊断级。
    #[test]
    fn cooldown_boundary_is_exclusive() {
        let level = decide_theme_log_level(
            Some(true),
            true,
            true,
            Some(1_000),
            1_000 + LIVE_THEME_LOG_COOLDOWN_MS - 1,
        );
        assert_eq!(level, ThemeLogLevel::Diagnostic);
    }

    /// 门控容器：冷却内记诊断级，到期后记一次 `INFO` 并刷新冷却起点。
    #[test]
    fn gate_refreshes_cooldown_after_info() {
        let mut gate = ThemeLogGate::new();
        assert_eq!(
            gate.level_for(KEY, None, true, true, 1_000),
            ThemeLogLevel::Info
        );
        assert_eq!(
            gate.level_for(KEY, Some(true), true, true, 1_500),
            ThemeLogLevel::Diagnostic
        );
        assert_eq!(
            gate.level_for(KEY, Some(true), true, true, 1_000 + LIVE_THEME_LOG_COOLDOWN_MS),
            ThemeLogLevel::Info
        );
        // 新的 `INFO` 之后冷却窗口重新开始计时。
        assert_eq!(
            gate.level_for(
                KEY,
                Some(true),
                true,
                true,
                1_000 + LIVE_THEME_LOG_COOLDOWN_MS + 1
            ),
            ThemeLogLevel::Diagnostic
        );
    }

    /// 冷却状态按屏隔离：另一块屏不受影响。
    #[test]
    fn gate_isolates_per_monitor() {
        let other: MonitorKey = MonitorKey::DeviceHash(0xdead_beef_0000_0001);
        let mut gate = ThemeLogGate::new();
        assert_eq!(
            gate.level_for(KEY, None, true, true, 1_000),
            ThemeLogLevel::Info
        );
        assert_eq!(
            gate.level_for(other, Some(true), true, true, 1_100),
            ThemeLogLevel::Info,
            "另一块屏尚无 INFO 记录，应立即记一次 INFO 而非沿用本屏冷却"
        );
    }

    /// 清空操作生效。
    #[test]
    fn clear_resets_cooldown() {
        let mut gate = ThemeLogGate::new();
        gate.level_for(KEY, None, true, true, 1_000);
        assert_eq!(gate.tracked_count(), 1);
        gate.clear();
        assert_eq!(gate.tracked_count(), 0);
    }
}
