//! 空桌面时钟制式、欣赏态水平锚点解析与纯逻辑格式化（12/24 小时制、时段标记与双语日期）。

use crate::core::i18n::{self, UiLang};

/// 空桌面壁纸欣赏态的水平停靠位置，用于避让壁纸主体。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AmbientPosition {
    /// 同抽屉触发侧（默认，与既有行为 100% 一致）。
    #[default]
    Edge,
    /// 工作区水平居中（适合主体位于屏幕两侧的壁纸）。
    Center,
    /// 抽屉触发侧的对侧（适合主体位于触发侧的壁纸）。
    Opposite,
}

impl AmbientPosition {
    /// 识别已知位置值（trim + ASCII 小写）；空串按默认 `Edge` 有效，非法值返回 `None`。
    pub fn parse_known(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "edge" => Some(Self::Edge),
            "center" => Some(Self::Center),
            "opposite" => Some(Self::Opposite),
            _ => None,
        }
    }

    /// 非法值安全回落 `Edge`（同抽屉触发侧）。
    pub fn parse(raw: &str) -> Self {
        Self::parse_known(raw).unwrap_or(Self::Edge)
    }

    pub fn as_config_str(self) -> &'static str {
        match self {
            Self::Edge => "edge",
            Self::Center => "center",
            Self::Opposite => "opposite",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AmbientClockFormat {
    #[default]
    Auto,
    H24,
    H12,
}

impl AmbientClockFormat {
    pub fn parse_known(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "24h" => Some(Self::H24),
            "12h" => Some(Self::H12),
            _ => None,
        }
    }

    /// 非法值安全回退 `"auto"`（跟随系统）。
    pub fn parse(raw: &str) -> Self {
        Self::parse_known(raw).unwrap_or(Self::Auto)
    }

    pub fn as_config_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::H24 => "24h",
            Self::H12 => "12h",
        }
    }

    pub fn uses_12h(self, system_uses_12h: bool) -> bool {
        match self {
            Self::Auto => system_uses_12h,
            Self::H24 => false,
            Self::H12 => true,
        }
    }
}

impl crate::core::config::AppConfig {
    pub fn resolved_ambient_clock_format(&self) -> AmbientClockFormat {
        AmbientClockFormat::parse(&self.appearance.ambient_clock_format)
    }

    pub fn resolved_ambient_position(&self) -> AmbientPosition {
        AmbientPosition::parse(&self.appearance.ambient_position)
    }
}

/// 校验 `ambient_clock_format` 与 `ambient_position` 是否合法；告警只含键名与回退值，不含原始配置值。
pub fn invalid_ambient_clock_config_warnings(
    cfg: &crate::core::config::AppConfig,
) -> Vec<&'static str> {
    let mut out = Vec::new();
    if AmbientClockFormat::parse_known(&cfg.appearance.ambient_clock_format).is_none() {
        out.push("配置项 ambient_clock_format 的值无效，已回退跟随系统 (auto)");
    }
    if AmbientPosition::parse_known(&cfg.appearance.ambient_position).is_none() {
        out.push("配置项 ambient_position 的值无效，已回退同侧 (edge)");
    }
    out
}

/// 仅在配置加载/热重载边界记录一次无效时钟制式 WARN，不改写用户配置文件。
pub fn warn_invalid_ambient_clock_config(cfg: &crate::core::config::AppConfig) {
    for msg in invalid_ambient_clock_config_warnings(cfg) {
        crate::core::logger::warn(msg);
    }
}

fn format_12h_date(month: u32, day: u32, weekday: u16, lang: UiLang) -> String {
    const ZH_WEEKDAYS: [&str; 7] = ["日", "一", "二", "三", "四", "五", "六"];
    const EN_MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    const EN_WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let weekday_idx = (weekday as usize) % 7;
    match lang {
        UiLang::ZhCn => format!("{month}月{day}日 星期{}", ZH_WEEKDAYS[weekday_idx]),
        UiLang::EnUs => {
            let month_idx = (month.saturating_sub(1) as usize) % 12;
            format!("{}, {} {day}", EN_WEEKDAYS[weekday_idx], EN_MONTHS[month_idx])
        }
    }
}

/// 生成空桌面大时钟与日期两行文本：
/// - 24h：`HH:MM`，日期保持既有格式；
/// - 12h：大时钟不带 AM/PM 后缀（如 `12:05`、`9:30`），时段标记前置到日期行
///   （中文 `上午 · 12月24日 星期四`，英文 `AM · Thu, Dec 24`）。
#[allow(clippy::too_many_arguments)]
pub fn format_ambient_clock_date(
    hour: u32,
    minute: u32,
    month: u32,
    day: u32,
    weekday: u16,
    format: AmbientClockFormat,
    system_uses_12h: bool,
    lang: UiLang,
) -> (String, String) {
    let hour_norm = hour % 24;
    let minute_norm = minute % 60;
    if !format.uses_12h(system_uses_12h) {
        return (
            format!("{hour_norm:02}:{minute_norm:02}"),
            i18n::format_ambient_date(month as u16, day as u16, weekday, lang),
        );
    }
    let h12 = match hour_norm % 12 {
        0 => 12,
        other => other,
    };
    let (period_zh, period_en) = if hour_norm < 12 {
        ("上午", "AM")
    } else {
        ("下午", "PM")
    };
    let period = match lang {
        UiLang::ZhCn => period_zh,
        UiLang::EnUs => period_en,
    };
    let date = format_12h_date(month, day, weekday, lang);
    (format!("{h12}:{minute_norm:02}"), format!("{period} · {date}"))
}

#[cfg(test)]
mod tests;
