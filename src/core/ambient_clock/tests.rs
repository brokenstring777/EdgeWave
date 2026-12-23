use super::*;

#[test]
fn ambient_clock_format_parses_known_values_and_falls_back_to_auto() {
    assert_eq!(AmbientClockFormat::parse_known("auto"), Some(AmbientClockFormat::Auto));
    assert_eq!(AmbientClockFormat::parse_known(" 24H "), Some(AmbientClockFormat::H24));
    assert_eq!(AmbientClockFormat::parse_known("12h"), Some(AmbientClockFormat::H12));
    assert_eq!(AmbientClockFormat::parse_known("13h"), None);
    assert_eq!(AmbientClockFormat::parse_known(""), None);
    assert_eq!(AmbientClockFormat::parse("bogus"), AmbientClockFormat::Auto);
    assert_eq!(AmbientClockFormat::parse("24h").as_config_str(), "24h");
    assert_eq!(AmbientClockFormat::parse("12h").as_config_str(), "12h");
    assert_eq!(AmbientClockFormat::parse("nope").as_config_str(), "auto");
    assert!(AmbientClockFormat::Auto.uses_12h(true));
    assert!(!AmbientClockFormat::Auto.uses_12h(false));
    assert!(!AmbientClockFormat::H24.uses_12h(true));
    assert!(AmbientClockFormat::H12.uses_12h(false));
}

#[test]
fn clock_formats_cover_midnight_morning_noon_afternoon_and_night() {
    let zh = UiLang::ZhCn;
    let en = UiLang::EnUs;
    let cases: [(u32, u32, &str, &str, &str, &str); 5] = [
        (0, 0, "00:00", "12:00", "上午", "AM"),
        (9, 5, "09:05", "9:05", "上午", "AM"),
        (12, 0, "12:00", "12:00", "下午", "PM"),
        (13, 45, "13:45", "1:45", "下午", "PM"),
        (23, 59, "23:59", "11:59", "下午", "PM"),
    ];
    for (hour, minute, expect24, expect12, zh_period, en_period) in cases {
        let (t24, d24) = format_ambient_clock_date(
            hour, minute, 12, 24, 4, AmbientClockFormat::H24, true, zh,
        );
        assert_eq!(t24, expect24);
        assert_eq!(d24, "12月24日  星期四");
        let (t24en, d24en) = format_ambient_clock_date(
            hour, minute, 12, 24, 4, AmbientClockFormat::H24, false, en,
        );
        assert_eq!(t24en, expect24);
        assert_eq!(d24en, "Dec 24  Thu");

        let (t12, d12) = format_ambient_clock_date(
            hour, minute, 12, 24, 4, AmbientClockFormat::H12, false, zh,
        );
        assert_eq!(t12, expect12);
        assert_eq!(d12, format!("{zh_period} · 12月24日 星期四"));
        let (t12en, d12en) = format_ambient_clock_date(
            hour, minute, 12, 24, 4, AmbientClockFormat::H12, false, en,
        );
        assert_eq!(t12en, expect12);
        assert_eq!(d12en, format!("{en_period} · Thu, Dec 24"));
        // 大时钟本身绝不拼 AM/PM 长后缀，避免 50px 字号截断。
        assert!(!t12.contains("AM") && !t12.contains("PM"));
    }
}

#[test]
fn auto_format_follows_system_12h_preference() {
    let zh = UiLang::ZhCn;
    let (t_sys12, d_sys12) = format_ambient_clock_date(
        21, 30, 12, 24, 4, AmbientClockFormat::Auto, true, zh,
    );
    assert_eq!(t_sys12, "9:30");
    assert_eq!(d_sys12, "下午 · 12月24日 星期四");
    let (t_sys24, d_sys24) = format_ambient_clock_date(
        21, 30, 12, 24, 4, AmbientClockFormat::Auto, false, zh,
    );
    assert_eq!(t_sys24, "21:30");
    assert_eq!(d_sys24, "12月24日  星期四");
}
