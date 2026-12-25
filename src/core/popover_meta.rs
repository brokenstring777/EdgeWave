//! 真实目录弹出层底部详情微条元信息格式化（纯逻辑：零 `unsafe`、零 `windows::`、零外部时间依赖）。

use crate::core::i18n::UiLang;

const KB: u64 = 1024;
const MB: u64 = 1024 * 1024;
const GB: u64 = 1024 * 1024 * 1024;
const SECS_PER_DAY: i64 = 86_400;

/// 格式化文件大小为简洁人类可读字符串（B / KB / MB / GB）。
pub fn format_file_size(bytes: u64) -> String {
    if bytes < KB {
        format!("{bytes} B")
    } else if bytes < MB {
        format!("{:.1} KB", bytes as f64 / KB as f64)
    } else if bytes < GB {
        format!("{:.1} MB", bytes as f64 / MB as f64)
    } else {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    }
}

/// 格式化文件/目录修改时间为双语相对时间或公历 `YYYY-MM-DD`。
pub fn format_modified_time(modified_ts: i64, now_ts: i64, lang: UiLang) -> Option<String> {
    if modified_ts <= 0 {
        return None;
    }
    if modified_ts > now_ts.saturating_add(60) {
        return Some(format_unix_date(modified_ts));
    }
    let diff = now_ts.saturating_sub(modified_ts);
    if diff < 60 {
        Some(
            match lang {
                UiLang::ZhCn => "刚刚",
                UiLang::EnUs => "Just now",
            }
            .to_string(),
        )
    } else if diff < 3600 {
        let m = diff / 60;
        Some(match lang {
            UiLang::ZhCn => format!("{m} 分钟前"),
            UiLang::EnUs => format!("{m}m ago"),
        })
    } else if diff < SECS_PER_DAY {
        let h = diff / 3600;
        Some(match lang {
            UiLang::ZhCn => format!("{h} 小时前"),
            UiLang::EnUs => format!("{h}h ago"),
        })
    } else if diff < 30 * SECS_PER_DAY {
        let d = diff / SECS_PER_DAY;
        Some(match lang {
            UiLang::ZhCn => format!("{d} 天前"),
            UiLang::EnUs => format!("{d}d ago"),
        })
    } else {
        Some(format_unix_date(modified_ts))
    }
}

/// 组合真实目录弹出层底部微条详情文案（目录类型/文件大小 + 可选修改时间）。
pub fn format_popover_item_meta(
    is_dir: bool,
    file_size: u64,
    modified_ts: i64,
    now_ts: i64,
    lang: UiLang,
) -> Option<String> {
    let time = format_modified_time(modified_ts, now_ts, lang);
    if is_dir {
        let label = match lang {
            UiLang::ZhCn => "文件夹",
            UiLang::EnUs => "Folder",
        };
        Some(match time {
            Some(t) => format!("{label} · {t}"),
            None => label.to_string(),
        })
    } else {
        let size = format_file_size(file_size);
        Some(match time {
            Some(t) => format!("{size} · {t}"),
            None => size,
        })
    }
}

/// 纯整数 Howard Hinnant `civil_from_days` 算法，将 Unix 秒时间戳转为公历 `YYYY-MM-DD`。
fn format_unix_date(unix_secs: i64) -> String {
    let days = unix_secs.div_euclid(SECS_PER_DAY);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days.saturating_add(719_468);
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = y + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contains_cjk_or_fullwidth(s: &str) -> bool {
        s.chars().any(|c| {
            matches!(
                c,
                '\u{3000}'..='\u{303F}'
                    | '\u{3400}'..='\u{4DBF}'
                    | '\u{4E00}'..='\u{9FFF}'
                    | '\u{F900}'..='\u{FAFF}'
                    | '\u{FF00}'..='\u{FFEF}'
            )
        })
    }

    #[test]
    fn formats_file_size_across_all_units() {
        assert_eq!(format_file_size(0), "0 B");
        assert_eq!(format_file_size(512), "512 B");
        assert_eq!(format_file_size(1023), "1023 B");
        assert_eq!(format_file_size(1024), "1.0 KB");
        assert_eq!(format_file_size(1536), "1.5 KB");
        assert_eq!(format_file_size(MB - 1), "1024.0 KB");
        assert_eq!(format_file_size(MB), "1.0 MB");
        assert_eq!(format_file_size(5 * MB + 512 * KB), "5.5 MB");
        assert_eq!(format_file_size(GB), "1.00 GB");
        assert_eq!(format_file_size(2 * GB + 512 * MB), "2.50 GB");
    }

    #[test]
    fn formats_relative_time_boundaries_and_calendar_fallback() {
        let now: i64 = 1_776_000_000;
        assert_eq!(format_modified_time(0, now, UiLang::ZhCn), None);
        assert_eq!(format_modified_time(-42, now, UiLang::EnUs), None);

        // 0..59s 及 <=60s 轻微未来偏移均视为刚刚
        assert_eq!(
            format_modified_time(now, now, UiLang::ZhCn).as_deref(),
            Some("刚刚")
        );
        assert_eq!(
            format_modified_time(now - 59, now, UiLang::EnUs).as_deref(),
            Some("Just now")
        );
        assert_eq!(
            format_modified_time(now + 60, now, UiLang::EnUs).as_deref(),
            Some("Just now")
        );

        // 未来超过 60 秒直接回退公历日期
        let future_2026 = 20_454 * SECS_PER_DAY + 3600; // 2026-01-01
        assert_eq!(
            format_modified_time(future_2026, future_2026 - 61, UiLang::ZhCn).as_deref(),
            Some("2026-01-01")
        );

        // 分钟边界
        assert_eq!(
            format_modified_time(now - 60, now, UiLang::ZhCn).as_deref(),
            Some("1 分钟前")
        );
        assert_eq!(
            format_modified_time(now - 3599, now, UiLang::EnUs).as_deref(),
            Some("59m ago")
        );

        // 小时边界
        assert_eq!(
            format_modified_time(now - 3600, now, UiLang::ZhCn).as_deref(),
            Some("1 小时前")
        );
        assert_eq!(
            format_modified_time(now - (SECS_PER_DAY - 1), now, UiLang::EnUs).as_deref(),
            Some("23h ago")
        );

        // 天边界
        assert_eq!(
            format_modified_time(now - SECS_PER_DAY, now, UiLang::ZhCn).as_deref(),
            Some("1 天前")
        );
        assert_eq!(
            format_modified_time(now - (30 * SECS_PER_DAY - 1), now, UiLang::EnUs).as_deref(),
            Some("29d ago")
        );

        // >= 30 天回退公历 YYYY-MM-DD
        let ts_2026_03_01 = 20_513 * SECS_PER_DAY;
        assert_eq!(
            format_modified_time(ts_2026_03_01, ts_2026_03_01 + 30 * SECS_PER_DAY, UiLang::EnUs)
                .as_deref(),
            Some("2026-03-01")
        );
    }

    #[test]
    fn howard_hinnant_calendar_handles_epoch_leap_and_common_years() {
        // 1970-01-01 (day 0, 传 1 秒确保 modified_ts > 0)
        assert_eq!(format_unix_date(1), "1970-01-01");
        // 2000-02-28 / 2000-02-29（世纪闰年）/ 2000-03-01
        assert_eq!(format_unix_date(11_015 * SECS_PER_DAY), "2000-02-28");
        assert_eq!(format_unix_date(11_016 * SECS_PER_DAY), "2000-02-29");
        assert_eq!(format_unix_date(11_017 * SECS_PER_DAY), "2000-03-01");
        // 2024-02-29（普通闰年）
        assert_eq!(format_unix_date(19_782 * SECS_PER_DAY), "2024-02-29");
        // 2026-01-01 / 2026-02-28 / 2026-03-01（平年）
        assert_eq!(format_unix_date(20_454 * SECS_PER_DAY), "2026-01-01");
        assert_eq!(format_unix_date(20_512 * SECS_PER_DAY), "2026-02-28");
        assert_eq!(format_unix_date(20_513 * SECS_PER_DAY), "2026-03-01");
        // 2100-02-28 -> 2100-03-01（世纪平年非闰年）
        assert_eq!(format_unix_date(47_540 * SECS_PER_DAY), "2100-02-28");
        assert_eq!(format_unix_date(47_541 * SECS_PER_DAY), "2100-03-01");
    }

    #[test]
    fn formats_popover_meta_combinations_without_en_cjk_leak() {
        let now: i64 = 1_776_000_000;
        assert_eq!(
            format_popover_item_meta(true, 9999, now - 120, now, UiLang::ZhCn).as_deref(),
            Some("文件夹 · 2 分钟前")
        );
        assert_eq!(
            format_popover_item_meta(true, 9999, 0, now, UiLang::ZhCn).as_deref(),
            Some("文件夹")
        );
        assert_eq!(
            format_popover_item_meta(false, 2048, now - 7200, now, UiLang::ZhCn).as_deref(),
            Some("2.0 KB · 2 小时前")
        );
        assert_eq!(
            format_popover_item_meta(false, 512, 0, now, UiLang::ZhCn).as_deref(),
            Some("512 B")
        );

        let en_cases = [
            format_popover_item_meta(true, 0, now - 15, now, UiLang::EnUs).unwrap(),
            format_popover_item_meta(true, 0, now - 180, now, UiLang::EnUs).unwrap(),
            format_popover_item_meta(true, 0, 0, now, UiLang::EnUs).unwrap(),
            format_popover_item_meta(false, 2048, now - 7200, now, UiLang::EnUs).unwrap(),
            format_popover_item_meta(false, 3 * MB, now - 5 * SECS_PER_DAY, now, UiLang::EnUs)
                .unwrap(),
            format_popover_item_meta(false, 2 * GB, 20_513 * SECS_PER_DAY, now, UiLang::EnUs)
                .unwrap(),
            format_popover_item_meta(false, 0, 0, now, UiLang::EnUs).unwrap(),
        ];
        assert_eq!(en_cases[0], "Folder · Just now");
        assert_eq!(en_cases[2], "Folder");
        assert_eq!(en_cases[3], "2.0 KB · 2h ago");
        assert_eq!(en_cases[6], "0 B");
        for text in en_cases {
            assert!(
                !contains_cjk_or_fullwidth(&text),
                "unexpected CJK/fullwidth in EnUs popover meta: {text:?}"
            );
        }
    }
}
