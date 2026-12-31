use super::*;
use crate::core::i18n::LanguagePref;
use crate::core::icon_normalize::IconStyle;
use crate::core::qyin_glass::{GlassDensity, GlassReflection};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};


struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(tag: &str) -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "edgewave_cfg_test_{tag}_{}_{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("创建临时配置测试目录失败");
        Self(dir)
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn default_toml_parses_cleanly() {
    let cfg: AppConfig = toml::from_str(DEFAULT_CONFIG_TOML).expect("默认配置必须可解析");
    assert_eq!(cfg.config_version, CURRENT_CONFIG_VERSION);
    assert!(!cfg.onboarding_completed);
    assert!(!cfg.diagnostic_logging);
    assert!(cfg.favorites.apps.is_empty());
    assert_eq!(cfg.edge.side, "left");
    assert_eq!(cfg.filters.source, "desktop");
    assert_eq!(cfg.source_preset(), Some(SourcePreset::Desktop));
    assert!(cfg.should_scan_desktop());
    assert!(!cfg.should_scan_uwp());
    assert!(cfg.appearance.normalize_icons);
    assert_eq!(cfg.appearance.language, "auto");
    assert_eq!(cfg.resolved_language_pref(), LanguagePref::Auto);
    assert_eq!(cfg.appearance.glass_density, "crystal");
    assert_eq!(cfg.resolved_glass_density(), GlassDensity::Crystal);
    assert_eq!(cfg.appearance.glass_reflection, "soft");
    assert_eq!(cfg.resolved_glass_reflection(), GlassReflection::Soft);
    assert!(!cfg.appearance.follow_wallpaper_accent);
    assert!(!cfg.appearance.live_backdrop_refresh);
    assert!(!cfg.appearance.rail_scrub_bubble);
    assert_eq!(cfg.resolved_icon_style(), IconStyle::LiquidGlass);
    assert!((cfg.appearance.wave_max_offset_px - 6.0).abs() < 0.001);
    assert_eq!(cfg.folders.len(), 3);
    assert!(cfg.folders.iter().all(|f| f.name != "桌面"));
    assert!(!cfg.filters.exclude_keywords.is_empty());
}

#[test]
fn partial_toml_fills_defaults() {
    let raw = r#"
[edge]
side = "right"
"#;
    let cfg: AppConfig = toml::from_str(raw).expect("缺省配置应自动补齐");
    assert_eq!(cfg.config_version, CURRENT_CONFIG_VERSION);
    assert!(cfg.onboarding_completed);
    assert!(cfg.favorites.apps.is_empty());
    assert!(!cfg.diagnostic_logging);
    assert_eq!(cfg.edge.side, "right");
    assert_eq!(cfg.edge.hover_delay_ms, 100);
    assert_eq!(cfg.filters.source, "desktop");
    assert_eq!(cfg.appearance.glass_density, "crystal");
    assert_eq!(cfg.resolved_glass_density(), GlassDensity::Crystal);
    assert_eq!(cfg.appearance.glass_reflection, "soft");
    assert_eq!(cfg.resolved_glass_reflection(), GlassReflection::Soft);
    assert!(!cfg.appearance.follow_wallpaper_accent);
    assert!(!cfg.appearance.live_backdrop_refresh);
    assert!(!cfg.appearance.rail_scrub_bubble);
    assert!((cfg.appearance.scrim_max_opacity - 0.56).abs() < 0.001);
    assert!(cfg.filters.include_uwp);
    let mut toggled = cfg;
    assert!(toggled.toggle_rail_scrub_bubble());
    assert!(toggled.appearance.rail_scrub_bubble);
    assert!(!toggled.toggle_rail_scrub_bubble());
    assert!(!toggled.appearance.rail_scrub_bubble);
}

#[test]
fn hotkey_defaults_closed_for_empty_partial_and_missing_field() {
    let empty: AppConfig = toml::from_str("").expect("空配置应可解析");
    assert!(!empty.is_hotkey_enabled());
    assert!(empty.effective_hotkey().is_none());

    let only_edge: AppConfig =
        toml::from_str("[edge]\nside = \"right\"\n").expect("只有 [edge] 的部分配置应可解析");
    assert!(!only_edge.is_hotkey_enabled());
    assert!(only_edge.effective_hotkey().is_none());

    let missing_field: AppConfig = toml::from_str(
        r#"
[edge]
side = "left"
hotkey = "Alt+Z"
"#,
    )
    .expect("缺 hotkey_enabled 的旧配置应可解析");
    assert_eq!(missing_field.edge.hotkey_enabled, None);
    assert!(!missing_field.is_hotkey_enabled());
    assert!(missing_field.effective_hotkey().is_none());

    let explicit_true: AppConfig =
        toml::from_str("[edge]\nhotkey = \"Alt+Z\"\nhotkey_enabled = true\n")
            .expect("显式启用配置应可解析");
    assert!(explicit_true.is_hotkey_enabled());
    assert!(explicit_true.effective_hotkey().is_some());

    let explicit_false: AppConfig =
        toml::from_str("[edge]\nhotkey = \"Alt+Z\"\nhotkey_enabled = false\n")
            .expect("显式关闭配置应可解析");
    assert!(!explicit_false.is_hotkey_enabled());
    assert!(explicit_false.effective_hotkey().is_none());
}

#[test]
fn hotkey_tray_toggle_treats_none_as_off_and_requires_valid_spec() {
    let mut cfg: AppConfig =
        toml::from_str("[edge]\nhotkey = \"Alt+Z\"\n").expect("缺字段配置应可解析");
    assert!(!cfg.is_hotkey_enabled());

    assert!(cfg.toggle_hotkey_enabled());
    assert_eq!(cfg.edge.hotkey_enabled, Some(true));
    assert!(cfg.is_hotkey_enabled());
    assert!(!cfg.toggle_hotkey_enabled());
    assert_eq!(cfg.edge.hotkey_enabled, Some(false));
    assert!(!cfg.is_hotkey_enabled());

    let invalid_enabled: AppConfig =
        toml::from_str("[edge]\nhotkey = \"Invalid\"\nhotkey_enabled = true\n")
            .expect("非法键位仍应可解析");
    assert!(!invalid_enabled.is_hotkey_enabled());
    assert!(invalid_enabled.effective_hotkey().is_none());
}

#[test]
fn glass_density_defaults_for_legacy_and_decouples_from_reflection() {
    let legacy = r#"
[appearance]
glass_reflection = "soft"
"#;
    let mut cfg: AppConfig = toml::from_str(legacy).expect("缺省密度字段的旧配置必须兼容");
    assert_eq!(cfg.resolved_glass_density(), GlassDensity::Crystal);
    assert_eq!(cfg.resolved_glass_reflection(), GlassReflection::Soft);

    for (raw, expected) in [
        ("minimal", GlassDensity::Minimal),
        ("BALANCED", GlassDensity::Balanced),
        ("crystal", GlassDensity::Crystal),
        ("invalid", GlassDensity::Minimal),
        ("minmal", GlassDensity::Minimal),
        ("", GlassDensity::Minimal),
    ] {
        cfg.appearance.glass_density = raw.to_string();
        assert_eq!(cfg.resolved_glass_density(), expected);
    }

    cfg.set_glass_density(GlassDensity::Minimal);
    assert_eq!(cfg.resolved_glass_reflection(), GlassReflection::Soft);
    cfg.set_glass_reflection(GlassReflection::Subtle);
    assert_eq!(cfg.resolved_glass_density(), GlassDensity::Minimal);

    let serialized = toml::to_string_pretty(&cfg).expect("序列化必须成功");
    let reparsed: AppConfig = toml::from_str(&serialized).expect("反序列化必须成功");
    assert_eq!(reparsed.appearance.glass_density, "minimal");
    assert_eq!(reparsed.resolved_glass_density(), GlassDensity::Minimal);
    assert_eq!(reparsed.appearance.glass_reflection, "subtle");
    assert_eq!(reparsed.resolved_glass_reflection(), GlassReflection::Subtle);

    cfg.set_glass_density(GlassDensity::Balanced);
    assert_eq!(cfg.resolved_glass_density(), GlassDensity::Balanced);
    assert_eq!(cfg.resolved_glass_reflection(), GlassReflection::Subtle);
}

#[test]
fn invalid_glass_values_in_toml_fall_back_to_privacy_safe_defaults() {
    for raw_density in ["minmal", "", "   ", "Cristal"] {
        let raw = format!("[appearance]\nglass_density = \"{raw_density}\"\n");
        let cfg: AppConfig = toml::from_str(&raw).expect("非法密度值不应阻止配置解析");
        let density = cfg.resolved_glass_density();
        assert_eq!(density, GlassDensity::Minimal, "raw={raw_density:?}");
        assert!(!density.allows_backdrop_capture(), "raw={raw_density:?}");
    }

    let valid_case: AppConfig = toml::from_str("[appearance]\nglass_density = \"Minimal\"\n")
        .expect("大小写不同的合法档位应可解析");
    assert_eq!(valid_case.resolved_glass_density(), GlassDensity::Minimal);
    let valid_balanced: AppConfig =
        toml::from_str("[appearance]\nglass_density = \"BALANCED\"\n").unwrap();
    assert_eq!(valid_balanced.resolved_glass_density(), GlassDensity::Balanced);

    let bad_reflection: AppConfig =
        toml::from_str("[appearance]\nglass_reflection = \"shiny\"\n")
            .expect("非法反光值不应阻止配置解析");
    assert_eq!(bad_reflection.resolved_glass_reflection(), GlassReflection::Soft);
    assert_eq!(invalid_glass_config_warnings(&bad_reflection).len(), 1);

    let both_bad: AppConfig = toml::from_str(
        "[appearance]\nglass_density = \"minmal\"\nglass_reflection = \"shiny\"\n",
    )
    .expect("两项非法玻璃配置仍应可解析");
    let warns = invalid_glass_config_warnings(&both_bad);
    assert_eq!(warns.len(), 2, "每次加载每项最多生成一条告警");
    assert!(warns[0].contains("glass_density") && !warns[0].contains("minmal"));
    assert!(warns[1].contains("glass_reflection") && !warns[1].contains("shiny"));

    assert!(invalid_glass_config_warnings(&AppConfig::default()).is_empty());
}

#[test]
fn language_defaults_to_auto_and_supports_roundtrip() {
    let cfg = AppConfig::default();
    assert_eq!(cfg.appearance.language, "auto");
    assert_eq!(cfg.resolved_language_pref(), LanguagePref::Auto);

    let partial: AppConfig =
        toml::from_str("[appearance]\ntheme = \"dark\"\n").expect("旧配置缺省 language 应兼容");
    assert_eq!(partial.appearance.language, "auto");
    assert_eq!(partial.resolved_language_pref(), LanguagePref::Auto);

    for (raw, expected) in [
        ("AUTO", LanguagePref::Auto),
        ("zh", LanguagePref::ZhCn),
        ("zh-cn", LanguagePref::ZhCn),
        ("zh_CN", LanguagePref::ZhCn),
        ("zh-Hans", LanguagePref::ZhCn),
        ("en", LanguagePref::EnUs),
        ("en-US", LanguagePref::EnUs),
        ("en_us", LanguagePref::EnUs),
        ("en-GB", LanguagePref::EnUs),
    ] {
        let parsed: AppConfig = toml::from_str(&format!(
            "[appearance]\nlanguage = \"{raw}\"\n"
        ))
        .expect("合法语言值应可解析");
        assert_eq!(parsed.resolved_language_pref(), expected, "raw={raw}");
    }

    for (pref, raw) in [
        (LanguagePref::Auto, "auto"),
        (LanguagePref::ZhCn, "zh-CN"),
        (LanguagePref::EnUs, "en-US"),
    ] {
        let mut cfg = AppConfig::default();
        cfg.set_language(pref);
        assert_eq!(cfg.appearance.language, raw);
        let serialized = toml::to_string_pretty(&cfg).expect("序列化必须成功");
        let reparsed: AppConfig = toml::from_str(&serialized).expect("反序列化必须成功");
        assert_eq!(reparsed.appearance.language, raw);
        assert_eq!(reparsed.resolved_language_pref(), pref);
    }
}

#[test]
fn invalid_language_falls_back_to_auto_without_rewriting_config() {
    let raw = "[appearance]\nlanguage = \"klingon-secret\"\n";
    let cfg: AppConfig = toml::from_str(raw).expect("非法语言值不应阻止配置解析");
    assert_eq!(cfg.resolved_language_pref(), LanguagePref::Auto);
    let warns = invalid_language_config_warnings(&cfg);
    assert_eq!(warns.len(), 1);
    assert!(warns[0].contains("language") && warns[0].contains("auto"));
    assert!(!warns[0].contains("klingon-secret"));
    assert!(invalid_language_config_warnings(&AppConfig::default()).is_empty());

    let dir = TempDirGuard::new("invalid_language");
    let path = dir.0.join("config.toml");
    let body = "[appearance]\nlanguage = \"klingon-secret\"\n";
    fs::write(&path, body).unwrap();
    let loaded = load_or_create_at_with_stamp(&path, 1_700_000_000);
    assert_eq!(loaded.resolved_language_pref(), LanguagePref::Auto);
    assert_eq!(fs::read_to_string(&path).unwrap(), body);
    assert!(!dir.0.join("config.toml.bak").exists());
    assert!(!dir.0.join("config.toml.tmp").exists());
}

#[test]
fn unknown_config_keys_are_reported_by_name_only() {
    assert_eq!(
        find_unknown_config_keys(DEFAULT_CONFIG_TOML).expect("默认模板应可解析"),
        Vec::<String>::new()
    );

    let raw = r#"
[appearance]
theme = "dark"
glass_density = "crystal"
glass_densit = "minimal"

[favourite]
apps = []

[[folders]]
name = "文档"
path = 'C:\Users\Alice\Private'
max_item = 3
"#;
    let unknown = find_unknown_config_keys(raw).expect("原始 TOML 键名应可遍历");
    assert_eq!(
        unknown,
        vec![
            "favourite".to_string(),
            "appearance.glass_densit".to_string(),
            "folders[].max_item".to_string(),
        ]
    );
    assert!(unknown
        .iter()
        .all(|key| !key.contains("Alice") && !key.contains("Private") && !key.contains("minimal")));

    assert!(find_unknown_config_keys("[appearance\nbroken").is_none());
}

#[test]
fn startup_unknown_key_warns_without_blocking_or_rewriting_config() {
    let dir = TempDirGuard::new("unknown_key");
    let path = dir.0.join("config.toml");
    let body = r#"
[appearance]
theme = "dark"
glass_densit = "minimal"
"#;
    fs::write(&path, body).unwrap();

    let cfg = load_or_create_at_with_stamp(&path, 1_700_000_000);
    // 不启用 deny_unknown_fields：其余设置照常生效，写错的键被忽略（密度仍为默认 crystal），
    // 由启动校验逐个写 WARN 提示用户；配置文件保持原样且不产生备份/临时文件。
    assert_eq!(cfg.appearance.theme, "dark");
    assert_eq!(cfg.resolved_glass_density(), GlassDensity::Crystal);
    assert_eq!(fs::read_to_string(&path).unwrap(), body);
    assert_eq!(
        find_unknown_config_keys(body).unwrap(),
        vec!["appearance.glass_densit".to_string()]
    );
    assert!(!dir.0.join("config.toml.bak").exists());
    assert!(!dir.0.join("config.toml.tmp").exists());
    assert!(!dir.0.join("config.toml.broken.1700000000").exists());
}

#[test]
fn set_theme_normalizes_and_toggle_ignore_fullscreen_flips() {
    let mut cfg = AppConfig::default();
    assert_eq!(cfg.appearance.theme, "auto");
    assert!(cfg.edge.ignore_fullscreen);

    for (raw, expected) in [
        ("LIGHT", "light"),
        ("  dark ", "dark"),
        ("auto", "auto"),
        ("unknown", "auto"),
        ("", "auto"),
    ] {
        cfg.set_theme(raw);
        assert_eq!(cfg.appearance.theme, expected, "raw={raw:?}");
    }

    assert!(!cfg.toggle_ignore_fullscreen());
    assert!(!cfg.edge.ignore_fullscreen);
    assert!(cfg.toggle_ignore_fullscreen());
    assert!(cfg.edge.ignore_fullscreen);
}

#[test]
fn move_favorite_up_and_down_respect_bounds() {
    let mut cfg = AppConfig::default();
    assert!(cfg.favorites.apps.is_empty());
    cfg.favorites.apps = vec!["甲".to_string(), "乙".to_string(), "丙".to_string()];

    assert!(!cfg.move_favorite_up("甲"));
    assert!(!cfg.move_favorite_down("丙"));
    assert!(!cfg.move_favorite_up("不存在"));
    assert!(cfg.move_favorite_up("乙"));
    assert_eq!(cfg.favorites.apps, vec!["乙", "甲", "丙"]);
    assert!(cfg.move_favorite_down("乙"));
    assert_eq!(cfg.favorites.apps, vec!["甲", "乙", "丙"]);
    assert!(cfg.move_favorite_down("乙"));
    assert_eq!(cfg.favorites.apps, vec!["甲", "丙", "乙"]);
}

#[test]
fn source_presets_and_legacy_values_are_compatible() {
    let mut cfg = AppConfig::default();
    assert_eq!(cfg.source_preset(), Some(SourcePreset::Desktop));
    assert!(cfg.should_scan_desktop());
    assert!(!cfg.should_scan_start_menu());
    assert!(!cfg.should_scan_uwp());

    cfg.set_source_preset(SourcePreset::Apps);
    assert_eq!(cfg.source_preset(), Some(SourcePreset::Apps));
    assert!(cfg.should_scan_desktop());
    assert!(cfg.should_scan_start_menu());
    assert!(cfg.should_scan_uwp());

    cfg.filters.source = "all".to_string();
    assert_eq!(cfg.source_preset(), Some(SourcePreset::Apps));
    assert!(cfg.should_scan_desktop());
    assert!(cfg.should_scan_start_menu());
    assert!(cfg.should_scan_uwp());

    for legacy in ["desktop+uwp", "desktop_uwp", "start_menu", "both", "uwp"] {
        cfg.filters.source = legacy.to_string();
        cfg.filters.include_uwp = true;
        assert!(cfg.should_scan_uwp(), "legacy source={legacy}");
    }
    cfg.filters.source = "both".to_string();
    assert!(cfg.should_scan_desktop());
    assert!(cfg.should_scan_start_menu());
    cfg.filters.source = "start_menu".to_string();
    assert!(!cfg.should_scan_desktop());
    assert!(cfg.should_scan_start_menu());
}

#[test]
fn hide_unhide_and_clear_hidden_apps_roundtrip() {
    let mut cfg = AppConfig::default();
    assert_eq!(cfg.config_version, CURRENT_CONFIG_VERSION);
    assert!(!cfg.hide_app("   "));
    assert!(cfg.hide_app("微信"));
    assert!(!cfg.hide_app("微信"));
    assert!(cfg.hide_app("Steam"));
    assert!(!cfg.hide_app("steam"));
    assert!(cfg.is_hidden("STEAM"));
    assert_eq!(cfg.hidden_apps().len(), 2);

    let serialized = toml::to_string_pretty(&cfg).expect("序列化必须成功");
    let reparsed: AppConfig = toml::from_str(&serialized).expect("反序列化必须成功");
    assert_eq!(reparsed.config_version, CURRENT_CONFIG_VERSION);
    assert_eq!(reparsed.hidden_apps(), &["微信", "Steam"]);

    assert!(cfg.unhide_app("steam"));
    assert!(!cfg.is_hidden("Steam"));
    assert_eq!(cfg.hidden_apps(), &["微信"]);
    assert_eq!(cfg.clear_hidden_apps(), 1);
    assert!(cfg.hidden_apps().is_empty());
}

#[test]
fn broken_config_is_backed_up_and_not_overwritten() {
    let dir = TempDirGuard::new("broken");
    let path = dir.0.join("config.toml");
    let broken_body = "[edge\nside = broken";
    fs::write(&path, broken_body).unwrap();

    let cfg = load_or_create_at_with_stamp(&path, 1_700_000_000);
    assert_eq!(cfg.config_version, CURRENT_CONFIG_VERSION);
    assert_eq!(fs::read_to_string(&path).unwrap(), broken_body);

    let bak1 = dir.0.join("config.toml.broken.1700000000");
    assert_eq!(fs::read_to_string(&bak1).unwrap(), broken_body);

    // 同时间戳二次恢复不应覆盖已存在的损坏备份
    let _ = load_or_create_at_with_stamp(&path, 1_700_000_000);
    let bak2 = dir.0.join("config.toml.broken.1700000000.1");
    assert_eq!(fs::read_to_string(&bak2).unwrap(), broken_body);
}

#[test]
fn try_load_at_fails_without_modifying_broken_file() {
    let dir = TempDirGuard::new("reload");
    let path = dir.0.join("config.toml");
    let broken_body = "[edge\nside = \"left\"";
    fs::write(&path, broken_body).unwrap();

    assert!(try_load_at(&path).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), broken_body);
    assert!(!dir.0.join("config.toml.bak").exists());
}

#[test]
fn save_config_creates_bak_and_preserves_original_on_replace_failure() {
    let dir = TempDirGuard::new("save");
    let path = dir.0.join("config.toml");
    let mut original = AppConfig::default();
    original.edge.side = "left".to_string();
    save_config_at(&path, &original).unwrap();
    let original_text = fs::read_to_string(&path).unwrap();

    let mut next = original.clone();
    next.edge.side = "right".to_string();
    let res = save_config_with_replace(&path, &next, |_tmp, _dst| {
        Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "simulated lock",
        ))
    });
    assert!(res.is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), original_text);
    assert_eq!(
        fs::read_to_string(dir.0.join("config.toml.bak")).unwrap(),
        original_text
    );
    assert!(!dir.0.join("config.toml.tmp").exists());

    save_config_at(&path, &next).unwrap();
    let reloaded = try_load_at(&path).unwrap();
    assert_eq!(reloaded.edge.side, "right");
    assert_eq!(
        fs::read_to_string(dir.0.join("config.toml.bak")).unwrap(),
        original_text
    );
}

#[test]
fn uwp_source_toggle_preserves_desktop_cleanliness() {
    let mut cfg = AppConfig::default();
    assert!(!cfg.should_scan_uwp());
    assert!(cfg.toggle_uwp_source());
    assert_eq!(cfg.filters.source, "desktop+uwp");
    assert!(cfg.should_scan_desktop());
    assert!(cfg.should_scan_uwp());
    assert!(!cfg.toggle_uwp_source());
    assert_eq!(cfg.filters.source, "desktop");
    assert!(!cfg.should_scan_uwp());
}

#[test]
fn expand_env_vars_replaces_known_and_keeps_unknown() {
    let out = expand_env_vars_with(r"%USERPROFILE%\Desktop\%UNKNOWN%\a%b", |k| {
        if k.eq_ignore_ascii_case("USERPROFILE") {
            Some(r"C:\Users\Test".to_string())
        } else {
            None
        }
    });
    assert_eq!(out, r"C:\Users\Test\Desktop\%UNKNOWN%\a%b");
}

#[test]
fn exclude_keyword_match_is_case_insensitive() {
    let cfg: AppConfig = toml::from_str(DEFAULT_CONFIG_TOML).unwrap();
    assert!(cfg.is_excluded("卸载 微信"));
    assert!(cfg.is_excluded("Foo UNINSTALL Tool"));
    assert!(!cfg.is_excluded("Visual Studio Code"));
}

#[test]
fn custom_app_and_favorite_roundtrip_works() {
    let mut cfg = AppConfig::default();
    cfg.add_custom_app("笔记工具".to_string(), r"D:\Tools\note.exe".to_string(), true);
    assert_eq!(cfg.custom_apps.len(), 1);
    assert!(cfg.favorites.apps.iter().any(|f| f == "笔记工具"));
    assert!(!cfg.toggle_favorite("笔记工具"));
    assert!(cfg.toggle_favorite("笔记工具"));
    assert!(cfg.remove_custom_app(r"D:\Tools\note.exe", "笔记工具"));
    assert!(cfg.custom_apps.is_empty());
    assert!(!cfg.favorites.apps.iter().any(|f| f == "笔记工具"));
}

#[test]
fn remove_custom_app_at_handles_favorites_duplicates_and_bounds() {
    let mut cfg = AppConfig::default();
    assert_eq!(cfg.remove_custom_app_at(0), None);

    cfg.add_custom_app("甲工具".to_string(), r"D:\Tools\a.exe".to_string(), true);
    cfg.add_custom_app("同名工具".to_string(), r"D:\Tools\one.exe".to_string(), true);
    cfg.add_custom_app("同名工具".to_string(), r"D:\Tools\two.exe".to_string(), false);
    cfg.add_custom_app("   ".to_string(), r"C:\Users\Demo\App\only_stem.exe".to_string(), false);
    cfg.favorites.apps.push("only_stem".to_string());
    cfg.favorites.apps.push("未命名快捷方式".to_string());

    assert_eq!(cfg.remove_custom_app_at(99), None);

    // 移除唯一同名项：同步清理 favorites.apps。
    assert_eq!(cfg.remove_custom_app_at(0).as_deref(), Some("甲工具"));
    assert!(!cfg.favorites.apps.iter().any(|f| f == "甲工具"));

    // 同名不同路径：按索引移除第一条，不误删第二条，且保留 favorites.apps 中的同名项。
    assert_eq!(cfg.remove_custom_app_at(0).as_deref(), Some("同名工具"));
    assert_eq!(cfg.custom_apps.len(), 2);
    assert_eq!(cfg.custom_apps[0].path, r"D:\Tools\two.exe");
    assert!(cfg.favorites.apps.iter().any(|f| f == "同名工具"));

    // 移除最后一条同名项：此时同步清理 favorites.apps。
    assert_eq!(cfg.remove_custom_app_at(0).as_deref(), Some("同名工具"));
    assert!(!cfg.favorites.apps.iter().any(|f| f == "同名工具"));

    // 空名称项：返回文件名 stem 并同步清理 favorites.apps 中的自动命名项，不误删无关条目。
    assert_eq!(cfg.remove_custom_app_at(0).as_deref(), Some("only_stem"));
    assert!(cfg.custom_apps.is_empty());
    assert!(!cfg.favorites.apps.iter().any(|f| f == "only_stem"));
    assert!(cfg.favorites.apps.iter().any(|f| f == "未命名快捷方式"));
    assert_eq!(
        custom_app_display_name(&CustomAppConfig {
            name: String::new(),
            path: String::new(),
            ..Default::default()
        }),
        "未命名快捷方式"
    );
}

#[test]
fn custom_folder_add_move_remove_roundtrip() {
    let mut cfg: AppConfig = toml::from_str(DEFAULT_CONFIG_TOML).unwrap();
    assert!(cfg.add_custom_folder("项目".to_string(), r"D:\Projects".to_string()));
    assert!(!cfg.add_custom_folder("项目重复".to_string(), r"d:\projects".to_string()));
    assert!(!cfg.add_custom_folder("项目尾斜杠".to_string(), r"D:\Projects\".to_string()));
    assert!(!cfg.add_custom_folder("项目正斜杠".to_string(), "D:/Projects/".to_string()));
    assert!(cfg.add_custom_folder("D盘".to_string(), "D://".to_string()));
    assert_eq!(cfg.folders.last().unwrap().path.as_deref(), Some(r"D:\"));
    assert!(!cfg.add_custom_folder("D盘重复".to_string(), r"d:\".to_string()));
    let _ = cfg.folders.pop();
    assert_eq!(cfg.folders.len(), 4);

    let proj_id = cfg
        .resolved_folders()
        .into_iter()
        .find(|f| f.name == "项目")
        .unwrap()
        .id;
    assert!(cfg.move_folder_by_id(&proj_id, -1));
    assert_eq!(cfg.folders[2].name, "项目");
    assert!(cfg.move_folder_by_id(&proj_id, 1));
    assert_eq!(cfg.folders[3].name, "项目");
    assert!(cfg.remove_folder_by_id(&proj_id));
    assert_eq!(cfg.folders.len(), 3);
}

#[test]
fn folder_rename_and_sort_toggle_roundtrip() {
    use crate::core::model::FolderSort;

    let mut cfg: AppConfig = toml::from_str(DEFAULT_CONFIG_TOML).unwrap();
    let dl_id = cfg
        .resolved_folders()
        .into_iter()
        .find(|f| f.name == "下载")
        .unwrap()
        .id;

    // 空白名称拒绝重命名
    assert_eq!(cfg.rename_folder_by_id(&dl_id, "   "), None);
    assert_eq!(cfg.rename_folder_by_id("nonexistent", "测试"), None);

    // 重命名成功并返回新的 folder_config_id
    let renamed_id = cfg
        .rename_folder_by_id(&dl_id, "  临时下载  ")
        .expect("应返回重命名后的新 ID");
    assert_ne!(renamed_id, dl_id);
    assert_eq!(cfg.folders[0].name, "临时下载");

    // 排序切换：默认 Modified -> Name -> Modified
    assert_eq!(cfg.toggle_folder_sort_by_id(&renamed_id), Some(FolderSort::Name));
    assert_eq!(cfg.folders[0].sort_by, "name");
    assert_eq!(cfg.toggle_folder_sort_by_id("nonexistent"), None);

    // TOML 序列化往返保持名称与排序
    let serialized = toml::to_string_pretty(&cfg).expect("序列化必须成功");
    let reparsed: AppConfig = toml::from_str(&serialized).expect("反序列化必须成功");
    let resolved = reparsed.resolved_folders();
    assert_eq!(resolved[0].name, "临时下载");
    assert_eq!(resolved[0].id, renamed_id);
    assert_eq!(resolved[0].sort_by, FolderSort::Name);

    assert_eq!(
        cfg.toggle_folder_sort_by_id(&renamed_id),
        Some(FolderSort::Modified)
    );
    assert_eq!(cfg.folders[0].sort_by, "modified");
}

#[test]
fn live_backdrop_mode_defaults_off_preserves_interval_and_roundtrips() {
    let mut cfg = AppConfig::default();
    assert!(!cfg.appearance.live_backdrop_refresh);
    assert_eq!(cfg.resolved_live_backdrop_interval_ms(), 850);
    assert!(!cfg.set_live_backdrop_mode(None));

    // 开启并切到流畅档 (500ms)
    assert!(cfg.set_live_backdrop_mode(Some(LiveBackdropIntervalPreset::Fast)));
    assert!(cfg.appearance.live_backdrop_refresh);
    assert_eq!(cfg.resolved_live_backdrop_interval_ms(), 500);
    assert!(!cfg.set_live_backdrop_mode(Some(LiveBackdropIntervalPreset::Fast)));

    let serialized = toml::to_string_pretty(&cfg).expect("序列化必须成功");
    let reparsed: AppConfig = toml::from_str(&serialized).expect("反序列化必须成功");
    assert!(reparsed.appearance.live_backdrop_refresh);
    assert_eq!(reparsed.resolved_live_backdrop_interval_ms(), 500);

    // 关闭时保留原间隔 (500ms)
    let mut off = reparsed;
    assert!(off.set_live_backdrop_mode(None));
    assert!(!off.appearance.live_backdrop_refresh);
    assert_eq!(off.resolved_live_backdrop_interval_ms(), 500);
    let serialized_off = toml::to_string_pretty(&off).expect("序列化必须成功");
    let reparsed_off: AppConfig = toml::from_str(&serialized_off).expect("反序列化必须成功");
    assert!(!reparsed_off.appearance.live_backdrop_refresh);
    assert_eq!(reparsed_off.resolved_live_backdrop_interval_ms(), 500);
}

#[test]
fn live_backdrop_interval_defaults_clamps_and_roundtrips() {
    let from_default: AppConfig = toml::from_str(DEFAULT_CONFIG_TOML).expect("默认配置可解析");
    assert!(!from_default.appearance.live_backdrop_refresh);
    assert_eq!(from_default.resolved_live_backdrop_interval_ms(), 850);
    assert_eq!(
        from_default.live_backdrop_interval_preset(),
        Some(LiveBackdropIntervalPreset::Standard)
    );

    let legacy: AppConfig = toml::from_str("[appearance]\ntheme = \"dark\"\n").expect("旧配置兼容");
    assert_eq!(legacy.resolved_live_backdrop_interval_ms(), 850);

    let mut cfg = AppConfig::default();
    cfg.appearance.live_backdrop_interval_ms = 0;
    assert_eq!(cfg.resolved_live_backdrop_interval_ms(), 850);
    cfg.appearance.live_backdrop_interval_ms = 50;
    assert_eq!(
        cfg.resolved_live_backdrop_interval_ms(),
        super::ops::MIN_LIVE_BACKDROP_INTERVAL_MS
    );
    assert_eq!(super::ops::MIN_LIVE_BACKDROP_INTERVAL_MS, 150);
    cfg.appearance.live_backdrop_interval_ms = 150;
    assert_eq!(cfg.resolved_live_backdrop_interval_ms(), 150);
    assert_eq!(cfg.live_backdrop_interval_preset(), None);
    cfg.appearance.live_backdrop_interval_ms = 99999;
    assert_eq!(
        cfg.resolved_live_backdrop_interval_ms(),
        super::ops::MAX_LIVE_BACKDROP_INTERVAL_MS
    );

    assert!(cfg.set_live_backdrop_mode(Some(LiveBackdropIntervalPreset::Ultra)));
    assert!(cfg.appearance.live_backdrop_refresh);
    assert_eq!(cfg.resolved_live_backdrop_interval_ms(), 200);
    assert_eq!(
        cfg.live_backdrop_interval_preset(),
        Some(LiveBackdropIntervalPreset::Ultra)
    );
    assert_eq!(
        crate::core::power_mode::effective_live_backdrop_interval_ms(
            true,
            cfg.resolved_live_backdrop_interval_ms(),
            crate::core::power_mode::RuntimePowerTier::BatteryEco,
        ),
        Some(1500)
    );
    assert_eq!(
        crate::core::power_mode::effective_live_backdrop_interval_ms(
            true,
            cfg.resolved_live_backdrop_interval_ms(),
            crate::core::power_mode::RuntimePowerTier::EnergySaver,
        ),
        None
    );
    let ser_ultra = toml::to_string_pretty(&cfg).expect("序列化成功");
    let reparsed_ultra: AppConfig = toml::from_str(&ser_ultra).expect("反序列化成功");
    assert!(reparsed_ultra.appearance.live_backdrop_refresh);
    assert_eq!(reparsed_ultra.resolved_live_backdrop_interval_ms(), 200);
    assert_eq!(
        reparsed_ultra.live_backdrop_interval_preset(),
        Some(LiveBackdropIntervalPreset::Ultra)
    );

    assert!(cfg.set_live_backdrop_mode(None));
    cfg.set_live_backdrop_interval_ms(LiveBackdropIntervalPreset::Eco.interval_ms());
    assert!(!cfg.appearance.live_backdrop_refresh);
    assert_eq!(
        cfg.live_backdrop_interval_preset(),
        Some(LiveBackdropIntervalPreset::Eco)
    );
    let ser = toml::to_string_pretty(&cfg).expect("序列化成功");
    let reparsed: AppConfig = toml::from_str(&ser).expect("反序列化成功");
    assert_eq!(reparsed.resolved_live_backdrop_interval_ms(), 1500);
    assert!(!reparsed.appearance.live_backdrop_refresh);
}

#[test]
fn primary_monitor_only_defaults_false_and_roundtrips() {
    let from_default_toml: AppConfig = toml::from_str(DEFAULT_CONFIG_TOML).expect("默认配置可解析");
    assert!(!from_default_toml.edge.primary_monitor_only);

    let legacy: AppConfig = toml::from_str("[edge]\nside = \"right\"\n").expect("旧配置兼容");
    assert!(!legacy.edge.primary_monitor_only);

    let mut cfg = AppConfig::default();
    assert!(!cfg.edge.primary_monitor_only);
    cfg.set_primary_monitor_only(true);
    assert!(cfg.edge.primary_monitor_only);

    let serialized = toml::to_string_pretty(&cfg).expect("序列化必须成功");
    let reparsed: AppConfig = toml::from_str(&serialized).expect("反序列化必须成功");
    assert!(reparsed.edge.primary_monitor_only);
}

#[test]
fn sensitivity_preset_maps_exact_delays_and_custom_returns_none() {
    assert_eq!(SensitivityPreset::Fast.hover_delay_ms(), 60);
    assert_eq!(SensitivityPreset::Standard.hover_delay_ms(), 100);
    assert_eq!(SensitivityPreset::Guarded.hover_delay_ms(), 180);
    assert_eq!(
        SensitivityPreset::from_hover_delay_ms(60),
        Some(SensitivityPreset::Fast)
    );
    assert_eq!(
        SensitivityPreset::from_hover_delay_ms(100),
        Some(SensitivityPreset::Standard)
    );
    assert_eq!(
        SensitivityPreset::from_hover_delay_ms(180),
        Some(SensitivityPreset::Guarded)
    );
    assert_eq!(SensitivityPreset::from_hover_delay_ms(120), None);

    let mut cfg = AppConfig::default();
    assert_eq!(cfg.sensitivity_preset(), Some(SensitivityPreset::Standard));
    cfg.set_sensitivity_preset(SensitivityPreset::Fast);
    assert_eq!(cfg.edge.hover_delay_ms, 60);
    assert_eq!(cfg.sensitivity_preset(), Some(SensitivityPreset::Fast));
    cfg.set_sensitivity_preset(SensitivityPreset::Guarded);
    assert_eq!(cfg.edge.hover_delay_ms, 180);
    assert_eq!(cfg.sensitivity_preset(), Some(SensitivityPreset::Guarded));
    cfg.edge.hover_delay_ms = 120;
    assert_eq!(cfg.sensitivity_preset(), None);
}

#[test]
fn fullscreen_blacklist_add_dedup_remove_and_clear() {
    let mut cfg = AppConfig::default();
    assert!(!cfg.add_fullscreen_blacklist("   "));
    assert!(!cfg.is_in_fullscreen_blacklist("  "));
    assert!(cfg.add_fullscreen_blacklist("  Code.exe  "));
    assert!(!cfg.add_fullscreen_blacklist("code.exe"));
    assert!(cfg.add_fullscreen_blacklist("vlc.exe"));
    assert_eq!(cfg.edge.fullscreen_blacklist, vec!["Code.exe", "vlc.exe"]);
    assert!(cfg.is_in_fullscreen_blacklist(" CODE.EXE "));

    assert!(!cfg.remove_fullscreen_blacklist("   "));
    assert!(!cfg.remove_fullscreen_blacklist("missing.exe"));
    assert!(cfg.remove_fullscreen_blacklist(" CODE.exe "));
    assert!(!cfg.is_in_fullscreen_blacklist("code.exe"));
    assert_eq!(cfg.edge.fullscreen_blacklist, vec!["vlc.exe"]);

    assert!(cfg.add_fullscreen_blacklist("mpv.exe"));
    assert_eq!(cfg.remove_fullscreen_blacklist_at(5), None);
    assert_eq!(
        cfg.remove_fullscreen_blacklist_at(0).as_deref(),
        Some("vlc.exe")
    );
    assert_eq!(cfg.clear_fullscreen_blacklist(), 1);
    assert!(cfg.edge.fullscreen_blacklist.is_empty());
    assert_eq!(cfg.clear_fullscreen_blacklist(), 0);
}

#[test]
fn default_config_localizes_folders_for_english_without_touching_existing_file() {
    let en_toml = default_config_toml_for_lang(UiLang::EnUs);
    let en_cfg: AppConfig = toml::from_str(&en_toml).expect("英文默认配置必须可解析");
    let en_names: Vec<&str> = en_cfg.folders.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(en_names, vec!["Downloads", "Documents", "Pictures"]);

    let zh_toml = default_config_toml_for_lang(UiLang::ZhCn);
    assert_eq!(zh_toml, DEFAULT_CONFIG_TOML);

    let dir = TempDirGuard::new("en_default_folders");
    let cfg_path = dir.0.join("config.toml");

    // 首次创建（英文系统）：写入英文默认文件夹名
    let created = load_or_create_at_with_stamp_for_lang(&cfg_path, 1, UiLang::EnUs);
    let created_names: Vec<&str> = created.folders.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(created_names, vec!["Downloads", "Documents", "Pictures"]);

    // 已有自定义配置文件：即便换用不同系统语言也绝不改写
    let custom = r#"
[[folders]]
name = "我的工具"
kind = "directory"
path = "%USERPROFILE%\\Tools"
max_items = 10
"#;
    fs::write(&cfg_path, custom).expect("写入自定义配置失败");
    let loaded = load_or_create_at_with_stamp_for_lang(&cfg_path, 2, UiLang::EnUs);
    let loaded_names: Vec<&str> = loaded.folders.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(loaded_names, vec!["我的工具"]);
    assert_eq!(fs::read_to_string(&cfg_path).expect("读取配置失败"), custom);
}

#[test]
fn app_group_lifecycle_and_quick_sort_top_bottom_work_cleanly() {
    let mut cfg = AppConfig::default();
    cfg.favorites.apps = vec!["Alpha".into(), "Beta".into(), "Gamma".into()];

    // 收藏置顶 / 置底
    assert!(!cfg.move_favorite_to_top("Alpha"));
    assert!(cfg.move_favorite_to_top("Gamma"));
    assert_eq!(cfg.favorites.apps, vec!["Gamma", "Alpha", "Beta"]);
    assert!(!cfg.move_favorite_to_bottom("Beta"));
    assert!(cfg.move_favorite_to_bottom("Gamma"));
    assert_eq!(cfg.favorites.apps, vec!["Alpha", "Beta", "Gamma"]);

    // 新建 app_group（防重名、可带初始应用）
    let gid = cfg
        .add_app_group("办公套件".to_string(), Some("Alpha"))
        .expect("新建分组应成功");
    assert!(cfg.add_app_group("办公套件".to_string(), None).is_none());
    assert!(cfg.add_app_group("   ".to_string(), None).is_none());

    // 加入与移出成员
    assert_eq!(cfg.toggle_app_in_group_by_id(&gid, "Beta"), Some(true));
    assert_eq!(cfg.toggle_app_in_group_by_id(&gid, "alpha"), Some(false));
    assert!(cfg.remove_app_from_group_by_id(&gid, "BETA"));
    assert!(!cfg.remove_app_from_group_by_id(&gid, "Beta"));

    // 文件夹置顶 / 置底与重名防冲突
    assert!(cfg.add_custom_folder("文档".to_string(), r"C:\Docs".to_string()));
    assert!(cfg.add_custom_folder("图片".to_string(), r"C:\Pics".to_string()));
    let gid2 = cfg
        .add_app_group("媒体".to_string(), None)
        .expect("第二个分组应成功");
    assert!(cfg.rename_folder_by_id(&gid2, "办公套件").is_none());

    // 当前顺序: [办公套件(gid), 文档, 图片, 媒体(gid2)]
    assert_eq!(cfg.resolved_folders().last().unwrap().id, gid2);
    assert!(cfg.move_folder_to_top_by_id(&gid2));
    assert_eq!(cfg.resolved_folders()[0].id, gid2);
    assert!(!cfg.move_folder_to_top_by_id(&gid2));
    assert!(cfg.move_folder_to_bottom_by_id(&gid2));
    assert_eq!(cfg.resolved_folders().last().unwrap().id, gid2);
    assert!(!cfg.move_folder_to_bottom_by_id(&gid2));
}

#[test]
fn trigger_zone_preset_maps_both_presets_and_custom_returns_none() {
    assert_eq!(TriggerZonePreset::Standard.vertical_range(), [0.16, 0.84]);
    assert_eq!(TriggerZonePreset::CenterGuarded.vertical_range(), [0.28, 0.72]);
    assert_eq!(
        TriggerZonePreset::from_vertical_range([0.16, 0.84]),
        Some(TriggerZonePreset::Standard)
    );
    assert_eq!(
        TriggerZonePreset::from_vertical_range([0.28, 0.72]),
        Some(TriggerZonePreset::CenterGuarded)
    );
    assert_eq!(TriggerZonePreset::from_vertical_range([0.20, 0.80]), None);
    assert_eq!(TriggerZonePreset::from_vertical_range([0.16, 0.72]), None);

    let from_default: AppConfig = toml::from_str(DEFAULT_CONFIG_TOML).expect("默认配置可解析");
    assert_eq!(from_default.edge.vertical_range, [0.16, 0.84]);
    assert_eq!(
        from_default.trigger_zone_preset(),
        Some(TriggerZonePreset::Standard)
    );

    let mut cfg = AppConfig::default();
    assert_eq!(cfg.trigger_zone_preset(), Some(TriggerZonePreset::Standard));
    cfg.set_trigger_zone_preset(TriggerZonePreset::CenterGuarded);
    assert_eq!(cfg.edge.vertical_range, [0.28, 0.72]);
    assert_eq!(
        cfg.trigger_zone_preset(),
        Some(TriggerZonePreset::CenterGuarded)
    );
    let center_serialized = toml::to_string_pretty(&cfg).expect("序列化成功");
    let center_reparsed: AppConfig =
        toml::from_str(&center_serialized).expect("反序列化成功");
    assert_eq!(
        center_reparsed.trigger_zone_preset(),
        Some(TriggerZonePreset::CenterGuarded)
    );
    cfg.set_trigger_zone_preset(TriggerZonePreset::Standard);
    assert_eq!(cfg.edge.vertical_range, [0.16, 0.84]);

    // 用户自定义区间：映射返回 None，读取预设不改写自定义值，序列化往返仍保留。
    cfg.edge.vertical_range = [0.20, 0.80];
    assert_eq!(cfg.trigger_zone_preset(), None);
    assert_eq!(cfg.edge.vertical_range, [0.20, 0.80]);
    let serialized = toml::to_string_pretty(&cfg).expect("序列化成功");
    let reparsed: AppConfig = toml::from_str(&serialized).expect("反序列化成功");
    assert_eq!(reparsed.trigger_zone_preset(), None);
    assert_eq!(reparsed.edge.vertical_range, [0.20, 0.80]);
}

#[test]
fn release_guard_defaults_to_350_for_legacy_config_and_clamps() {
    assert_eq!(
        EdgeConfig::default().release_guard_ms,
        DEFAULT_RELEASE_GUARD_MS
    );
    assert_eq!(DEFAULT_RELEASE_GUARD_MS, 350);
    assert_eq!(MAX_RELEASE_GUARD_MS, 2000);

    let from_default: AppConfig = toml::from_str(DEFAULT_CONFIG_TOML).expect("默认配置可解析");
    assert_eq!(from_default.edge.release_guard_ms, 350);
    assert_eq!(from_default.resolved_release_guard_ms(), 350);

    let legacy: AppConfig = toml::from_str(
        r#"
[edge]
side = "right"
"#,
    )
    .expect("老配置缺省 release_guard_ms 应可解析");
    assert_eq!(legacy.edge.side, "right");
    assert_eq!(legacy.edge.release_guard_ms, 350);
    assert_eq!(legacy.resolved_release_guard_ms(), 350);

    let disabled: AppConfig = toml::from_str(
        r#"
[edge]
release_guard_ms = 0
"#,
    )
    .expect("0 应可解析");
    assert_eq!(disabled.resolved_release_guard_ms(), 0);

    let oversized: AppConfig = toml::from_str(
        r#"
[edge]
release_guard_ms = 99999
"#,
    )
    .expect("超大值应可解析");
    assert_eq!(oversized.edge.release_guard_ms, 99999);
    assert_eq!(oversized.resolved_release_guard_ms(), MAX_RELEASE_GUARD_MS);
    assert_eq!(normalize_release_guard_ms(0), 0);
    assert_eq!(normalize_release_guard_ms(1), 1);
    assert_eq!(normalize_release_guard_ms(350), 350);
    assert_eq!(normalize_release_guard_ms(2000), 2000);
    assert_eq!(normalize_release_guard_ms(2001), 2000);
    assert_eq!(normalize_release_guard_ms(u64::MAX), 2000);

    // 新键已加入 schema 白名单：序列化往返不丢值，也不应被报为未知键。
    let mut cfg = AppConfig::default();
    cfg.edge.release_guard_ms = 500;
    let serialized = toml::to_string_pretty(&cfg).expect("序列化成功");
    let reparsed: AppConfig = toml::from_str(&serialized).expect("反序列化成功");
    assert_eq!(reparsed.edge.release_guard_ms, 500);
    let unknown = find_unknown_config_keys(&serialized).expect("应可解析为表");
    assert!(unknown.iter().all(|k| k != "edge.release_guard_ms"));
}

#[test]
fn alias_input_parses_mixed_delimiters_dedups_and_limits() {
    assert!(parse_alias_input("").is_empty());
    assert!(parse_alias_input("  ,，；;  ").is_empty());
    assert_eq!(
        parse_alias_input("wx, wechat，chat; 聊天；WX\nWeChat\t lt"),
        vec!["wx", "wechat", "chat", "聊天", "lt"]
    );
    // 单条超长截断到 24 字符。
    let long = "a".repeat(30);
    assert_eq!(parse_alias_input(&long), vec!["a".repeat(24)]);
    assert_eq!(
        format_alias_input(&[
            "wx".to_string(),
            "wechat".to_string(),
            " WX ".to_string(),
            "  ".to_string(),
            "聊天".to_string(),
        ]),
        "wx, wechat, 聊天"
    );
    // 最多保留前 12 条。
    let many: String = (1..=20).map(|i| format!("a{i} ")).collect();
    let parsed = parse_alias_input(&many);
    assert_eq!(parsed.len(), 12);
    assert_eq!(parsed.first().map(String::as_str), Some("a1"));
    assert_eq!(parsed.last().map(String::as_str), Some("a12"));
    assert_eq!(format_alias_input(&parsed), parsed.join(", "));
}

#[test]
fn override_aliases_roundtrip_clear_and_whitelist() {
    let mut cfg = AppConfig::default();
    assert!(cfg.overrides.is_empty());
    cfg.set_app_aliases(
        "微信",
        &[
            "wx".to_string(),
            "WeChat".to_string(),
            "WX".to_string(),
            " ".to_string(),
        ],
    );
    assert_eq!(cfg.app_aliases("微信"), vec!["wx", "WeChat"]);
    assert_eq!(cfg.overrides["微信"].aliases, vec!["wx", "WeChat"]);

    // TOML 读写往返保留 aliases；空白名单校验不把 aliases 当未知键。
    let serialized = toml::to_string_pretty(&cfg).expect("序列化成功");
    let reparsed: AppConfig = toml::from_str(&serialized).expect("反序列化成功");
    assert_eq!(reparsed.app_aliases("微信"), vec!["wx", "WeChat"]);
    let unknown = find_unknown_config_keys(&serialized).expect("应可解析为表");
    assert!(unknown.is_empty(), "unexpected unknown keys: {unknown:?}");
    let raw = r#"
[overrides."微信"]
aliases = ["wx"]
bad_key = 1
"#;
    assert_eq!(
        find_unknown_config_keys(raw).expect("原始 TOML 可解析"),
        vec!["overrides[].bad_key"]
    );

    // 仅别名的新条目：清空后整条移除。
    cfg.clear_app_aliases("微信");
    assert!(cfg.overrides.is_empty());

    // display_name / letter 非空时清空别名保留条目；按展示名读写命中同一原名键。
    cfg.overrides.insert(
        "WeChat".to_string(),
        OverrideEntry {
            display_name: Some("微信".to_string()),
            letter: Some("W".to_string()),
            aliases: vec!["wx".to_string()],
            custom_icon: None,
        },
    );
    assert_eq!(cfg.app_aliases("微信"), vec!["wx"]);
    cfg.set_app_aliases("微信", &["wx".to_string(), "wechat".to_string()]);
    assert_eq!(cfg.overrides.len(), 1);
    assert_eq!(cfg.overrides["WeChat"].aliases, vec!["wx", "wechat"]);
    cfg.clear_app_aliases("微信");
    assert_eq!(cfg.overrides.len(), 1);
    let entry = &cfg.overrides["WeChat"];
    assert!(entry.aliases.is_empty());
    assert_eq!(entry.display_name.as_deref(), Some("微信"));
    assert_eq!(entry.letter.as_deref(), Some("W"));

    // 扫描时原名与展示名两个键的别名都能合并并大小写无关去重。
    let mut merged = AppConfig::default();
    merged.set_app_aliases("WeChat", &["wx".to_string()]);
    merged.set_app_aliases("微信", &["WX".to_string(), "chat".to_string()]);
    assert_eq!(
        merged.aliases_for_app_names("WeChat", "微信"),
        vec!["wx", "chat"]
    );
}

#[test]
fn custom_icon_validation_read_write_clear_and_whitelist() {
    assert_eq!(validate_custom_icon_path(r"C:\Icons\logo.PNG"), Some(r"C:\Icons\logo.PNG".to_string()));
    assert_eq!(validate_custom_icon_path("  C:/a/b.ico "), Some("C:/a/b.ico".to_string()));
    assert!(validate_custom_icon_path(r"C:\Tools\App.EXE").is_some());
    assert!(validate_custom_icon_path(r"C:\Icons\a.svg").is_none());
    assert!(validate_custom_icon_path(r"C:\Icons\a.png.txt").is_none());
    assert!(validate_custom_icon_path("   ").is_none());
    let expanded = expand_custom_icon_path(r"%SystemRoot%\Icons\demo.png");
    if let Ok(root) = std::env::var("SystemRoot") {
        assert_eq!(expanded, format!(r"{root}\Icons\demo.png"));
        assert!(validate_custom_icon_path(r"%SystemRoot%\Icons\demo.png").is_some());
    }
    assert_eq!(expand_custom_icon_path(r"%EDGEWAVE_MISSING_VAR_XYZ%\x.png"), r"%EDGEWAVE_MISSING_VAR_XYZ%\x.png");

    let mut cfg = AppConfig::default();
    assert!(!cfg.set_app_custom_icon("微信", r"C:\Icons\bad.gif"));
    assert!(cfg.overrides.is_empty());
    assert!(cfg.set_app_custom_icon("微信", r"C:\Icons\wechat.png"));
    assert_eq!(cfg.app_custom_icon("微信").as_deref(), Some(r"C:\Icons\wechat.png"));
    assert_eq!(
        cfg.custom_icon_for_app_names("WeChat", "微信").as_deref(),
        Some(r"C:\Icons\wechat.png")
    );
    // 与别名共存：清除图标后保留别名；全部清除才移除条目。
    cfg.set_app_aliases("微信", &["wx".to_string()]);
    cfg.clear_app_custom_icon("微信");
    assert!(cfg.app_custom_icon("微信").is_none());
    assert_eq!(cfg.overrides.len(), 1);
    assert_eq!(cfg.app_aliases("微信"), vec!["wx"]);
    cfg.clear_app_aliases("微信");
    assert!(cfg.overrides.is_empty());

    // display_name 键命中同一原名键；清空后若条目为空则移除。
    cfg.set_app_custom_icon("WeChat", r"C:\Icons\wx.ICO");
    cfg.overrides.get_mut("WeChat").unwrap().display_name = Some("微信".to_string());
    assert_eq!(cfg.app_custom_icon("微信").as_deref(), Some(r"C:\Icons\wx.ICO"));
    cfg.clear_app_custom_icon("微信");
    assert_eq!(cfg.overrides.len(), 1);
    assert!(cfg.overrides["WeChat"].custom_icon.is_none());

    // 序列化往返与 OVERRIDE_KEYS 白名单。
    let mut roundtrip = AppConfig::default();
    assert!(roundtrip.set_app_custom_icon("WeChat", r"C:\Icons\wx.png"));
    let serialized = toml::to_string_pretty(&roundtrip).expect("serialize");
    assert!(!serialized.contains("custom_icon = \"\""));
    let reparsed: AppConfig = toml::from_str(&serialized).expect("deserialize");
    assert_eq!(reparsed.app_custom_icon("WeChat").as_deref(), Some(r"C:\Icons\wx.png"));
    let unknown = find_unknown_config_keys(&serialized).expect("parse table");
    assert!(unknown.is_empty(), "unexpected unknown keys: {unknown:?}");
    let bad = "[overrides.\"WeChat\"]\ncustom_icon = \"a.png\"\nunknown_key = 1\n";
    assert_eq!(find_unknown_config_keys(bad).expect("parse"), vec!["overrides[].unknown_key"]);
    // 仅含别名时 custom_icon 不序列化；仅含 custom_icon 时 aliases 不序列化。
    let mut only_alias = AppConfig::default();
    only_alias.set_app_aliases("X", &["x".to_string()]);
    let s = toml::to_string_pretty(&only_alias).expect("serialize");
    assert!(!s.contains("custom_icon"));
    assert!(!toml::to_string_pretty(&roundtrip).expect("serialize").contains("aliases ="));
}

#[test]
fn ambient_clock_config_defaults_fallback_warning_and_whitelist() {
    let cfg = AppConfig::default();
    assert_eq!(cfg.appearance.ambient_clock_format, "auto");
    assert!(!cfg.appearance.ambient_clock_only);
    assert_eq!(cfg.resolved_ambient_clock_format(), crate::core::ambient_clock::AmbientClockFormat::Auto);
    assert!(invalid_ambient_clock_config_warnings(&cfg).is_empty());

    let mut bad = AppConfig::default();
    bad.appearance.ambient_clock_format = "secret-invalid-value".to_string();
    let warnings = invalid_ambient_clock_config_warnings(&bad);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("ambient_clock_format"));
    assert!(!warnings[0].contains("secret-invalid-value"));
    assert_eq!(bad.resolved_ambient_clock_format(), crate::core::ambient_clock::AmbientClockFormat::Auto);

    for (raw, expect) in [
        ("auto", crate::core::ambient_clock::AmbientClockFormat::Auto),
        ("24h", crate::core::ambient_clock::AmbientClockFormat::H24),
        ("12h", crate::core::ambient_clock::AmbientClockFormat::H12),
    ] {
        let mut c = AppConfig::default();
        c.appearance.ambient_clock_format = raw.to_string();
        assert_eq!(c.resolved_ambient_clock_format(), expect);
        assert!(invalid_ambient_clock_config_warnings(&c).is_empty());
    }

    // 默认模板含清晰字段与注释，且解析后白名单校验无未知键。
    let defaults = default_config_toml_for_lang(UiLang::ZhCn);
    assert!(defaults.contains("ambient_clock_format = \"auto\""));
    assert!(defaults.contains("ambient_clock_only = false"));
    let parsed: AppConfig = toml::from_str(&defaults).expect("defaults parse");
    assert_eq!(parsed.resolved_ambient_clock_format(), crate::core::ambient_clock::AmbientClockFormat::Auto);
    assert!(!parsed.appearance.ambient_clock_only);
    assert!(find_unknown_config_keys(&defaults).expect("defaults table").is_empty());

    // 显式配置解析与 APPEARANCE_KEYS 白名单。
    let raw = "[appearance]\nambient_clock_format = \"12h\"\nambient_clock_only = true\n";
    let parsed: AppConfig = toml::from_str(raw).expect("parse appearance");
    assert_eq!(parsed.appearance.ambient_clock_format, "12h");
    assert!(parsed.appearance.ambient_clock_only);
    assert!(find_unknown_config_keys(raw).expect("parse table").is_empty());
    // 老配置缺省两字段时无感兼容。
    let old = "[appearance]\ntheme = \"dark\"\n";
    let old_cfg: AppConfig = toml::from_str(old).expect("old config");
    assert_eq!(old_cfg.appearance.ambient_clock_format, "auto");
    assert!(!old_cfg.appearance.ambient_clock_only);
    // 非布尔类型仍由 serde 正常报错，不被白名单吞掉。
    assert!(toml::from_str::<AppConfig>("[appearance]\nambient_clock_only = \"yes\"\n").is_err());
}

#[test]
fn anchor_reorder_favorites_preserves_hidden_and_handles_bounds() {
    let mut cfg = AppConfig::default();
    cfg.favorites.apps = vec![
        "Hidden1".into(),
        "Alpha".into(),
        "Hidden2".into(),
        "Beta".into(),
        "Hidden3".into(),
        "Gamma".into(),
    ];
    // 大小写无关将 Alpha 移到 Gamma 之前
    assert!(cfg.reorder_favorite_relative("alpha", Some("GAMMA")));
    assert_eq!(
        cfg.favorites.apps,
        vec!["Hidden1", "Hidden2", "Beta", "Hidden3", "Alpha", "Gamma"]
    );
    // 移到末尾
    assert!(cfg.reorder_favorite_relative("Beta", None));
    assert_eq!(
        cfg.favorites.apps,
        vec!["Hidden1", "Hidden2", "Hidden3", "Alpha", "Gamma", "Beta"]
    );
    // 移到最顶
    assert!(cfg.reorder_favorite_relative("Beta", Some("Hidden1")));
    assert_eq!(
        cfg.favorites.apps,
        vec!["Beta", "Hidden1", "Hidden2", "Hidden3", "Alpha", "Gamma"]
    );
    // 无效移动：已在最顶、未知锚点、自我锚点
    assert!(!cfg.reorder_favorite_relative("Beta", Some("Hidden1")));
    assert!(!cfg.reorder_favorite_relative("Beta", Some("NotFound")));
    assert!(!cfg.reorder_favorite_relative("Beta", Some("beta")));
    assert!(!cfg.reorder_favorite_relative("NotFound", None));
}

#[test]
fn anchor_reorder_folders_and_app_groups_reject_directory_members() {
    let mut cfg = AppConfig::default();
    assert!(cfg.add_custom_folder("Docs".into(), r"C:\Docs".into()));
    let g1 = cfg.add_app_group("Dev".into(), Some("Code")).expect("g1");
    assert_eq!(cfg.toggle_app_in_group_by_id(&g1, "HiddenTool"), Some(true));
    assert_eq!(cfg.toggle_app_in_group_by_id(&g1, "Terminal"), Some(true));
    assert_eq!(cfg.toggle_app_in_group_by_id(&g1, "Git"), Some(true));
    let g2 = cfg.add_app_group("Media".into(), Some("Music")).expect("g2");

    let resolved = cfg.resolved_folders();
    let dir_id = resolved[0].id.clone();

    // 文件夹区重排：把 g2 移到最顶
    assert!(cfg.reorder_folder_by_id(&g2, Some(&dir_id)));
    let ids: Vec<String> = cfg.resolved_folders().into_iter().map(|f| f.id).collect();
    assert_eq!(ids, vec![g2.clone(), dir_id.clone(), g1.clone()]);
    // 把 g2 移回末尾
    assert!(cfg.reorder_folder_by_id(&g2, None));
    let ids2: Vec<String> = cfg.resolved_folders().into_iter().map(|f| f.id).collect();
    assert_eq!(ids2, vec![dir_id.clone(), g1.clone(), g2]);

    // 虚拟分组内锚点重排：保留 HiddenTool 不错位
    assert!(cfg.reorder_app_group_member_relative(&g1, "Code", Some("Git")));
    let group_apps = &cfg.resolved_folders()[1].app_names;
    assert_eq!(group_apps, &vec!["HiddenTool", "Terminal", "Code", "Git"]);
    // 移到末尾
    assert!(cfg.reorder_app_group_member_relative(&g1, "Terminal", None));
    assert_eq!(
        &cfg.resolved_folders()[1].app_names,
        &vec!["HiddenTool", "Code", "Git", "Terminal"]
    );
    // 键盘后备相邻步进
    assert!(cfg.move_app_group_member_step(&g1, "Code", -1));
    assert_eq!(
        &cfg.resolved_folders()[1].app_names,
        &vec!["Code", "HiddenTool", "Git", "Terminal"]
    );
    assert!(!cfg.move_app_group_member_step(&g1, "Code", -1));

    // 真实磁盘目录永远拒绝成员重排与步进
    assert!(!cfg.reorder_app_group_member_relative(&dir_id, "a", Some("b")));
    assert!(!cfg.reorder_app_group_member_relative(&dir_id, "a", None));
    assert!(!cfg.move_app_group_member_step(&dir_id, "a", 1));
}

#[test]
fn anchor_auto_power_saver_defaults_true_and_survives_serde_roundtrip() {
    // 老配置缺省该字段时自动开启（对插电台式机零影响）
    let old = "[appearance]\ntheme = \"dark\"\n";
    let old_cfg: AppConfig = toml::from_str(old).expect("old config");
    assert!(old_cfg.appearance.auto_power_saver);
    assert!(AppConfig::default().appearance.auto_power_saver);

    // 默认模板含该字段与注释，且 APPEARANCE_KEYS 白名单校验无未知键
    let defaults = default_config_toml_for_lang(UiLang::ZhCn);
    assert!(defaults.contains("auto_power_saver = true"));
    assert!(find_unknown_config_keys(&defaults)
        .expect("defaults table")
        .is_empty());

    // 显式解析
    let raw = "[appearance]\nauto_power_saver = false\n";
    let parsed: AppConfig = toml::from_str(raw).expect("parse appearance");
    assert!(!parsed.appearance.auto_power_saver);
    assert!(find_unknown_config_keys(raw).expect("parse table").is_empty());

    // 非法类型仍由 serde 正常报错
    assert!(toml::from_str::<AppConfig>("[appearance]\nauto_power_saver = \"yes\"\n").is_err());

    // 序列化往返
    let mut cfg = AppConfig::default();
    cfg.appearance.auto_power_saver = false;
    let dumped = toml::to_string(&cfg).expect("serialize config");
    let reparsed: AppConfig = toml::from_str(&dumped).expect("reparse config");
    assert!(!reparsed.appearance.auto_power_saver);
    cfg.appearance.auto_power_saver = true;
    let dumped = toml::to_string(&cfg).expect("serialize config");
    let reparsed: AppConfig = toml::from_str(&dumped).expect("reparse config");
    assert!(reparsed.appearance.auto_power_saver);
}

#[test]
fn anchor_auto_power_saver_toggle_only_flips_that_flag() {
    let mut cfg = AppConfig::default();
    assert!(cfg.appearance.auto_power_saver);
    cfg.appearance.auto_power_saver = false;
    assert!(!cfg.appearance.auto_power_saver);
    // 其它外观设置不受影响
    assert_eq!(cfg.resolved_glass_density(), GlassDensity::Crystal);
    assert_eq!(cfg.resolved_live_backdrop_interval_ms(), 850);
    cfg.appearance.auto_power_saver = true;
    assert!(cfg.appearance.auto_power_saver);
}

#[test]
fn switch_to_running_defaults_false_round_trips_and_whitelisted() {
    let old = "[edge]\nside = \"left\"\n";
    let old_cfg: AppConfig = toml::from_str(old).expect("old edge config");
    assert!(!old_cfg.edge.switch_to_running);
    assert!(!AppConfig::default().edge.switch_to_running);

    let defaults = default_config_toml_for_lang(UiLang::ZhCn);
    assert!(defaults.contains("switch_to_running = false"));
    assert!(find_unknown_config_keys(&defaults)
        .expect("defaults table")
        .is_empty());

    let raw = "[edge]\nswitch_to_running = true\n";
    let parsed: AppConfig = toml::from_str(raw).expect("parse edge");
    assert!(parsed.edge.switch_to_running);
    assert!(find_unknown_config_keys(raw).expect("parse table").is_empty());

    let mut cfg = AppConfig::default();
    cfg.edge.switch_to_running = true;
    let dumped = toml::to_string(&cfg).expect("serialize config");
    let reparsed: AppConfig = toml::from_str(&dumped).expect("reparse config");
    assert!(reparsed.edge.switch_to_running);
}

#[test]
fn custom_app_v2_backward_compat_roundtrip_validation_and_admin_toggle() {
    // 1. 旧配置不含新字段可正常反序列化，且序列化省略默认空字段与 false。
    let legacy = r#"
[[custom_apps]]
name = "Notepad"
path = "C:\\Windows\\notepad.exe"
"#;
    let parsed_legacy: AppConfig = toml::from_str(legacy).expect("legacy custom_apps parse");
    assert_eq!(parsed_legacy.custom_apps.len(), 1);
    assert_eq!(parsed_legacy.custom_apps[0].args, None);
    assert_eq!(parsed_legacy.custom_apps[0].working_dir, None);
    assert!(!parsed_legacy.custom_apps[0].run_as_admin);
    assert!(parsed_legacy.custom_apps[0].supports_run_as_admin());

    let serialized_legacy = toml::to_string_pretty(&parsed_legacy).expect("serialize legacy");
    assert!(!serialized_legacy.contains("args ="));
    assert!(!serialized_legacy.contains("working_dir ="));
    assert!(!serialized_legacy.contains("run_as_admin ="));

    // 2. 含 args / working_dir / run_as_admin 往返序列化且未知键校验零告警。
    let rich = r#"
[[custom_apps]]
name = "Chrome Work"
path = "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"
args = " --profile-directory=Work "
working_dir = " D:\\Work "
run_as_admin = true
"#;
    assert!(find_unknown_config_keys(rich).expect("parse table").is_empty());
    let parsed_rich: AppConfig = toml::from_str(rich).expect("parse rich custom_apps");
    let entry = &parsed_rich.custom_apps[0];
    assert_eq!(entry.trimmed_args(), Some("--profile-directory=Work"));
    assert_eq!(entry.trimmed_working_dir(), Some(r"D:\Work"));
    assert!(entry.run_as_admin);

    let dumped = toml::to_string_pretty(&parsed_rich).expect("serialize rich");
    assert!(find_unknown_config_keys(&dumped).expect("dumped table").is_empty());
    let reparsed: AppConfig = toml::from_str(&dumped).expect("reparse rich");
    assert_eq!(reparsed.custom_apps[0].args, entry.args);
    assert_eq!(reparsed.custom_apps[0].working_dir, entry.working_dir);
    assert!(reparsed.custom_apps[0].run_as_admin);

    // 3. add_custom_app 不把无参新项误合并到已有的带参同 EXE 项，但对无参同路径仍去重。
    let mut cfg = parsed_rich;
    cfg.add_custom_app(
        "Chrome Default".to_string(),
        r"C:\Program Files\Google\Chrome\Application\chrome.exe".to_string(),
        false,
    );
    assert_eq!(cfg.custom_apps.len(), 2);
    cfg.add_custom_app(
        "Chrome Duplicate".to_string(),
        r"C:\Program Files\Google\Chrome\Application\chrome.exe".to_string(),
        false,
    );
    assert_eq!(cfg.custom_apps.len(), 2);

    // 4. toggle_custom_app_admin_at 边界：普通项可切换；越界、UWP 与 .url 一律拒绝。
    cfg.custom_apps.push(CustomAppConfig {
        name: "Store Calc".to_string(),
        path: r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".to_string(),
        ..Default::default()
    });
    cfg.custom_apps.push(CustomAppConfig {
        name: "Docs Link".to_string(),
        path: r"C:\Links\docs.url".to_string(),
        ..Default::default()
    });

    assert!(cfg.toggle_custom_app_admin_at(1));
    assert!(cfg.custom_apps[1].run_as_admin);
    assert!(cfg.toggle_custom_app_admin_at(1));
    assert!(!cfg.custom_apps[1].run_as_admin);

    assert!(!cfg.custom_apps[2].supports_run_as_admin());
    assert!(!cfg.toggle_custom_app_admin_at(2));
    assert!(!cfg.custom_apps[2].run_as_admin);

    assert!(!cfg.custom_apps[3].supports_run_as_admin());
    assert!(!cfg.toggle_custom_app_admin_at(3));
    assert!(!cfg.custom_apps[3].run_as_admin);

    assert!(!cfg.toggle_custom_app_admin_at(99));
}

#[test]
fn custom_app_find_index_and_edit_args_and_working_dir() {
    use crate::core::model::app_entry_id;

    let exe = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
    let mut cfg = AppConfig::default();
    cfg.custom_apps.push(CustomAppConfig {
        name: "Chrome Default".to_string(),
        path: exe.to_string(),
        ..Default::default()
    });
    cfg.custom_apps.push(CustomAppConfig {
        name: "Chrome Work".to_string(),
        path: exe.to_string(),
        args: Some("--profile-directory=Work".to_string()),
        working_dir: Some(r"D:\Work".to_string()),
        run_as_admin: false,
    });
    cfg.custom_apps.push(CustomAppConfig {
        name: "Chrome Personal".to_string(),
        path: exe.to_string(),
        args: Some("--profile-directory=Personal".to_string()),
        ..Default::default()
    });

    // 1. 同 EXE 多 Profile 按精确 app_entry_id 100% 精准定位
    let id_default = app_entry_id(exe, None);
    let id_work = app_entry_id(exe, Some("--profile-directory=Work"));
    let id_personal = app_entry_id(exe, Some("--profile-directory=Personal"));
    assert_eq!(
        cfg.find_custom_app_index_for_entry(&id_default, "Renamed", exe),
        Some(0)
    );
    assert_eq!(
        cfg.find_custom_app_index_for_entry(&id_work, "Renamed", exe),
        Some(1)
    );
    assert_eq!(
        cfg.find_custom_app_index_for_entry(&id_personal, "Renamed", exe),
        Some(2)
    );

    // 2. app_id 缺失或不匹配时回退按路径 + 显示名匹配
    assert_eq!(
        cfg.find_custom_app_index_for_entry("", "chrome work", exe),
        Some(1)
    );
    assert_eq!(
        cfg.find_custom_app_index_for_entry("unknown-id", "Chrome Personal", exe),
        Some(2)
    );
    assert_eq!(
        cfg.find_custom_app_index_for_entry("", "Missing", exe),
        None
    );

    // 3. set_custom_app_args_at：裁剪、幂等、清空与越界保护
    assert!(cfg.set_custom_app_args_at(0, "  --incognito  "));
    assert_eq!(cfg.custom_apps[0].args.as_deref(), Some("--incognito"));
    assert!(!cfg.set_custom_app_args_at(0, "--incognito"));
    assert!(cfg.set_custom_app_args_at(0, "   "));
    assert_eq!(cfg.custom_apps[0].args, None);
    assert!(!cfg.set_custom_app_args_at(0, ""));
    assert!(!cfg.set_custom_app_args_at(99, "--foo"));

    // 4. set_custom_app_working_dir_at：裁剪、幂等、清空与越界保护
    assert!(cfg.set_custom_app_working_dir_at(0, Some(r"  D:\Proj  ")));
    assert_eq!(cfg.custom_apps[0].working_dir.as_deref(), Some(r"D:\Proj"));
    assert!(!cfg.set_custom_app_working_dir_at(0, Some(r"D:\Proj")));
    assert!(cfg.set_custom_app_working_dir_at(0, Some("   ")));
    assert_eq!(cfg.custom_apps[0].working_dir, None);
    assert!(!cfg.set_custom_app_working_dir_at(0, None));
    assert!(cfg.set_custom_app_working_dir_at(1, None));
    assert_eq!(cfg.custom_apps[1].working_dir, None);
    assert!(!cfg.set_custom_app_working_dir_at(99, Some(r"C:\Temp")));
}

#[test]
fn list_density_defaults_roundtrip_and_invalid_fallback_warnings() {
    // 1. 默认模板、默认构造与缺省旧配置均回落 Cozy（100% 向后兼容）
    let from_default: AppConfig = toml::from_str(DEFAULT_CONFIG_TOML).expect("默认配置可解析");
    assert_eq!(from_default.appearance.list_density, "cozy");
    assert_eq!(from_default.resolved_list_density(), ListDensity::Cozy);
    assert!(invalid_list_density_config_warnings(&from_default).is_empty());

    let legacy: AppConfig =
        toml::from_str("[appearance]\ntheme = \"dark\"\n").expect("缺省 list_density 的旧配置应兼容");
    assert_eq!(legacy.appearance.list_density, "cozy");
    assert_eq!(legacy.resolved_list_density(), ListDensity::Cozy);
    assert!(invalid_list_density_config_warnings(&legacy).is_empty());

    // 2. 密度规格值与大小写/空白解析、校验与往返
    assert_eq!(ListDensity::Cozy.as_config_str(), "cozy");
    assert_eq!(ListDensity::Cozy.row_height_dip(), 42.0);
    assert_eq!(ListDensity::Cozy.icon_size_dip(), 26.0);
    assert_eq!(ListDensity::Cozy.popover_row_height_dip(), 36.0);
    assert_eq!(ListDensity::Cozy.popover_icon_size_dip(), 22.0);
    assert_eq!(ListDensity::Compact.as_config_str(), "compact");
    assert_eq!(ListDensity::Compact.row_height_dip(), 36.0);
    assert_eq!(ListDensity::Compact.icon_size_dip(), 22.0);
    assert_eq!(ListDensity::Compact.popover_row_height_dip(), 30.0);
    assert_eq!(ListDensity::Compact.popover_icon_size_dip(), 18.0);

    for (raw, expected) in [
        ("", ListDensity::Cozy),
        ("   ", ListDensity::Cozy),
        ("cozy", ListDensity::Cozy),
        ("  COZY ", ListDensity::Cozy),
        ("compact", ListDensity::Compact),
        ("  CoMpAcT ", ListDensity::Compact),
    ] {
        assert!(ListDensity::is_valid_config_str(raw), "raw={raw:?}");
        assert_eq!(ListDensity::parse(raw), expected, "raw={raw:?}");
        let parsed: AppConfig =
            toml::from_str(&format!("[appearance]\nlist_density = \"{raw}\"\n"))
                .expect("合法列表密度配置应可解析");
        assert_eq!(parsed.resolved_list_density(), expected, "raw={raw:?}");
        assert!(
            invalid_list_density_config_warnings(&parsed).is_empty(),
            "合法值不应告警: raw={raw:?}"
        );
    }

    let mut cfg = AppConfig::default();
    cfg.set_list_density(ListDensity::Compact);
    assert_eq!(cfg.appearance.list_density, "compact");
    let dumped = toml::to_string_pretty(&cfg).expect("序列化成功");
    let reparsed: AppConfig = toml::from_str(&dumped).expect("反序列化成功");
    assert_eq!(reparsed.appearance.list_density, "compact");
    assert_eq!(reparsed.resolved_list_density(), ListDensity::Compact);
    assert!(invalid_list_density_config_warnings(&reparsed).is_empty());

    // 3. 非法值触发脱敏中文告警并安全回落 Cozy，且启动加载不改写用户原文件
    let bad_body = "[appearance]\nlist_density = \"ultra-dense-secret\"\n";
    let bad: AppConfig = toml::from_str(bad_body).expect("非法列表密度不应阻止解析");
    assert!(!ListDensity::is_valid_config_str("ultra-dense-secret"));
    assert_eq!(bad.resolved_list_density(), ListDensity::Cozy);
    let warns = invalid_list_density_config_warnings(&bad);
    assert_eq!(warns.len(), 1);
    assert!(warns[0].contains("list_density") && warns[0].contains("cozy"));
    assert!(!warns[0].contains("ultra-dense-secret"));

    let dir = TempDirGuard::new("invalid_list_density");
    let path = dir.0.join("config.toml");
    fs::write(&path, bad_body).unwrap();
    let loaded = load_or_create_at_with_stamp(&path, 1_700_000_000);
    assert_eq!(loaded.resolved_list_density(), ListDensity::Cozy);
    assert_eq!(fs::read_to_string(&path).unwrap(), bad_body);
    assert!(!dir.0.join("config.toml.bak").exists());
}

#[test]
fn ambient_position_config_defaults_roundtrip_whitelist_and_redacted_warning() {
    let from_default: AppConfig = toml::from_str(DEFAULT_CONFIG_TOML).expect("默认模板应可解析");
    assert_eq!(from_default.appearance.ambient_position, "edge");
    assert_eq!(from_default.resolved_ambient_position(), AmbientPosition::Edge);
    assert!(invalid_ambient_clock_config_warnings(&from_default).is_empty());
    assert!(find_unknown_config_keys(DEFAULT_CONFIG_TOML).expect("table").is_empty());

    let legacy: AppConfig =
        toml::from_str("[appearance]\ntheme = \"dark\"\n").expect("缺省 ambient_position 应兼容");
    assert_eq!(legacy.appearance.ambient_position, "edge");
    assert_eq!(legacy.resolved_ambient_position(), AmbientPosition::Edge);
    assert!(invalid_ambient_clock_config_warnings(&legacy).is_empty());

    for (raw, expect) in [
        ("", AmbientPosition::Edge),
        ("edge", AmbientPosition::Edge),
        ("center", AmbientPosition::Center),
        ("  OPPOSITE ", AmbientPosition::Opposite),
    ] {
        let toml_str = format!("[appearance]\nambient_position = \"{raw}\"\n");
        let parsed: AppConfig = toml::from_str(&toml_str).expect("合法配置应可解析");
        assert_eq!(parsed.resolved_ambient_position(), expect);
        assert!(invalid_ambient_clock_config_warnings(&parsed).is_empty());
        assert!(find_unknown_config_keys(&toml_str).expect("table").is_empty());
    }

    let bad_body = "[appearance]\nambient_position = \"secret-corner-xyz\"\n";
    let bad: AppConfig = toml::from_str(bad_body).expect("非法值不应阻止解析");
    assert_eq!(bad.resolved_ambient_position(), AmbientPosition::Edge);
    let warns = invalid_ambient_clock_config_warnings(&bad);
    assert_eq!(warns.len(), 1);
    assert!(warns[0].contains("ambient_position") && warns[0].contains("edge"));
    assert!(!warns[0].contains("secret-corner-xyz"));

    let dir = TempDirGuard::new("invalid_ambient_position");
    let path = dir.0.join("config.toml");
    fs::write(&path, bad_body).unwrap();
    let loaded = load_or_create_at_with_stamp(&path, 1_700_000_001);
    assert_eq!(loaded.resolved_ambient_position(), AmbientPosition::Edge);
    assert_eq!(fs::read_to_string(&path).unwrap(), bad_body);
}

#[test]
fn uri_custom_app_roundtrip_clears_launch_fields_and_dedups_exact_uri() {
    let raw = r#"
[[custom_apps]]
name = "Docs"
path = "https://example.com/a?X=1"
args = "--dirty"
working_dir = "C:\\Temp"
run_as_admin = true

[[custom_apps]]
name = "Sound"
path = "ms-settings:sound"
run_as_admin = true
"#;
    let mut cfg: AppConfig = toml::from_str(raw).expect("URI 项须向后兼容反序列化");
    assert_eq!(cfg.custom_apps.len(), 2);
    assert_eq!(
        cfg.custom_apps[0].allowed_uri_scheme(),
        Some(crate::core::custom_target::AllowedUriScheme::Https)
    );
    assert_eq!(
        cfg.custom_apps[1].allowed_uri_scheme(),
        Some(crate::core::custom_target::AllowedUriScheme::MsSettings)
    );
    assert!(!cfg.custom_apps[0].supports_run_as_admin());
    assert!(!cfg.set_custom_app_args_at(0, "--new"));
    assert_eq!(cfg.custom_apps[0].args, None);
    assert!(!cfg.set_custom_app_working_dir_at(0, Some("C:\\Temp")));
    assert_eq!(cfg.custom_apps[0].working_dir, None);
    assert!(!cfg.toggle_custom_app_admin_at(1));
    assert!(!cfg.custom_apps[1].run_as_admin);

    cfg.add_custom_link("Docs B".to_string(), "https://example.com/b?X=1", false)
        .expect("不同路径应可共存");
    assert!(cfg
        .add_custom_link("Dup".to_string(), "HTTPS://EXAMPLE.COM/a?X=1", false)
        .is_err());
    assert!(cfg
        .add_custom_link("Dup".to_string(), "ms-settings:sound", false)
        .is_err());
    assert_eq!(cfg.custom_apps.len(), 3);
    cfg.add_custom_app("ViaLegacy".to_string(), "javascript:alert(1)".to_string(), false);
    assert_eq!(cfg.custom_apps[3].args, None);
    assert_eq!(cfg.custom_apps[3].working_dir, None);
    assert!(!cfg.custom_apps[3].run_as_admin);

    let serialized = toml::to_string(&cfg).expect("回写 TOML");
    let reparsed: AppConfig = toml::from_str(&serialized).expect("回写后可再次解析");
    assert_eq!(reparsed.custom_apps.len(), 4);
    assert_eq!(reparsed.custom_apps[0].path, "https://example.com/a?X=1");
    assert_eq!(reparsed.custom_apps[1].path, "ms-settings:sound");
}

#[test]
fn find_custom_app_index_for_uri_is_case_sensitive_on_path() {
    use crate::core::model::app_entry_id;

    let mut cfg = AppConfig::default();
    cfg.custom_apps.push(CustomAppConfig {
        name: "Wiki".to_string(),
        path: "HTTPS://EXAMPLE.COM/Docs/Alpha/".to_string(),
        ..Default::default()
    });
    let upper_id = app_entry_id("https://example.com/Docs/Alpha/", None);
    let lower_id = app_entry_id("https://example.com/docs/alpha/", None);
    assert_eq!(
        cfg.find_custom_app_index_for_entry(&upper_id, "Wiki", "https://example.com/Docs/Alpha/"),
        Some(0)
    );
    assert_eq!(
        cfg.find_custom_app_index_for_entry(&lower_id, "Wiki", "https://example.com/docs/alpha/"),
        None
    );
}

#[test]
fn toggle_favorite_matching_removes_override_original_key_instead_of_duplicating() {
    let mut cfg = AppConfig::default();
    cfg.favorites.apps.push("Notepad".to_string());
    cfg.overrides.insert(
        "Notepad".to_string(),
        OverrideEntry {
            display_name: Some("记事本".to_string()),
            ..Default::default()
        },
    );

    assert!(!cfg.toggle_favorite_matching("记事本"));
    assert!(cfg.favorites.apps.is_empty());
    assert!(cfg.toggle_favorite_matching("记事本"));
    assert_eq!(cfg.favorites.apps, vec!["记事本".to_string()]);
}

#[test]
fn is_favorite_matching_uses_override_display_name_like_toggle() {
    let mut cfg = AppConfig::default();
    cfg.favorites.apps.push("Notepad".to_string());
    cfg.overrides.insert(
        "Notepad".to_string(),
        OverrideEntry {
            display_name: Some("记事本".to_string()),
            ..Default::default()
        },
    );

    assert!(cfg.is_favorite_matching("记事本"));
    assert!(cfg.is_favorite_matching("notepad"));
    assert!(!cfg.is_favorite_matching("Other"));
    assert!(!cfg.toggle_favorite_matching("记事本"));
    assert!(!cfg.is_favorite_matching("记事本"));
    assert!(cfg.toggle_favorite_matching("记事本"));
    assert!(cfg.is_favorite_matching("记事本"));
}

#[test]
fn rename_app_references_migrates_favorites_folders_and_overrides_with_dedup() {
    let mut cfg = AppConfig::default();
    cfg.favorites.apps = vec!["OldLink".to_string(), "Keep".to_string()];
    cfg.folders.push(FolderConfig {
        name: "Work".to_string(),
        kind: "app_group".to_string(),
        path: None,
        app_names: vec!["OldLink".to_string(), "Other".to_string()],
        max_items: 15,
        sort_by: String::new(),
    });
    cfg.overrides.insert(
        "OldLink".to_string(),
        OverrideEntry {
            aliases: vec!["ol".to_string()],
            ..Default::default()
        },
    );

    cfg.rename_app_references("OldLink", "NewLink");
    assert_eq!(cfg.favorites.apps, vec!["NewLink", "Keep"]);
    assert_eq!(cfg.folders[0].app_names, vec!["NewLink", "Other"]);
    assert!(!cfg.overrides.contains_key("OldLink"));
    assert_eq!(cfg.overrides["NewLink"].aliases, vec!["ol"]);

    // 若目标名已存在于 favorites / folder / overrides，则去重并保留目标条目
    cfg.favorites.apps.push("DupOld".to_string());
    cfg.folders[0].app_names.push("DupOld".to_string());
    cfg.overrides.insert("DupOld".to_string(), OverrideEntry::default());
    cfg.rename_app_references("DupOld", "NewLink");
    assert_eq!(cfg.favorites.apps, vec!["NewLink", "Keep"]);
    assert_eq!(cfg.folders[0].app_names, vec!["NewLink", "Other"]);
    assert!(cfg.overrides.contains_key("DupOld"));
    assert_eq!(cfg.overrides["NewLink"].aliases, vec!["ol"]);
}

#[test]
fn add_custom_app_normalizes_slashes_quotes_and_env_vars_for_dedup() {
    let mut cfg = AppConfig::default();
    let userprofile = std::env::var("USERPROFILE").unwrap_or_else(|_| r"C:\Users\Demo".to_string());
    let path_a = format!(r#""{userprofile}/Desktop/tool.exe""#);
    let path_b = r"%USERPROFILE%\Desktop\TOOL.EXE".to_string();
    cfg.add_custom_app("Tool A".to_string(), path_a, false);
    cfg.add_custom_app("Tool B".to_string(), path_b, false);
    assert_eq!(cfg.custom_apps.len(), 1);
}

#[test]
fn supports_run_as_admin_allows_only_executables_scripts_and_shortcuts() {
    for allowed in [
        r"C:\Apps\tool.exe",
        r"C:\Apps\tool.LNK",
        r"C:\Scripts\run.bat",
        r"C:\Scripts\run.cmd",
        r"C:\Tools\old.com",
        r"C:\Windows\System32\services.msc",
        r"C:\Scripts\job.ps1",
        r#""C:\Program Files\App\app.exe""#,
    ] {
        let entry = CustomAppConfig { path: allowed.to_string(), ..Default::default() };
        assert!(entry.supports_run_as_admin(), "should allow: {allowed}");
    }
    for denied in [
        r"C:\Docs\plan.pdf",
        r"C:\Docs\note.txt",
        r"C:\Docs\report.docx",
        r"C:\Projects\MyFolder\",
        r"C:\Projects\NoExt",
        r"C:\Links\site.url",
        "https://example.com",
        r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
    ] {
        let entry = CustomAppConfig { path: denied.to_string(), ..Default::default() };
        assert!(!entry.supports_run_as_admin(), "should deny: {denied}");
    }
}

#[test]
fn expand_custom_icon_path_expands_env_after_unknown_var() {
    let userprofile = std::env::var("USERPROFILE").unwrap_or_else(|_| r"C:\Users\Demo".to_string());
    let out = expand_custom_icon_path(r"%EDGEWAVE_UNKNOWN_XYZ%\%USERPROFILE%\icon.png");
    assert_eq!(out, format!(r"%EDGEWAVE_UNKNOWN_XYZ%\{userprofile}\icon.png"));
    let adjacent = expand_custom_icon_path(r"%EDGEWAVE_UNKNOWN_XYZ%%USERPROFILE%\icon.png");
    assert_eq!(adjacent, format!(r"%EDGEWAVE_UNKNOWN_XYZ%{userprofile}\icon.png"));
}

#[test]
fn config_version_above_limit_is_rejected_by_try_load_and_backed_up_on_startup() {
    let dir = std::env::temp_dir().join(format!(
        "edgewave_cfg_ver_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    let future_toml = format!("config_version = {}\n", CURRENT_CONFIG_VERSION + 1);
    std::fs::write(&path, &future_toml).unwrap();

    let err = try_load_at(&path).expect_err("高于上限版本必须拒绝加载");
    assert!(err.contains("高于当前支持上限"), "{err}");

    let loaded = load_or_create_at_with_stamp_for_lang(&path, 12345, UiLang::ZhCn);
    assert_eq!(loaded.config_version, CURRENT_CONFIG_VERSION);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), future_toml);
    assert!(dir.join("config.toml.broken.12345").exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn updates_section_defaults_false_and_is_whitelisted_without_unknown_keys() {
    let legacy: AppConfig = toml::from_str("[edge]\nside = \"left\"\n").expect("旧版缺省配置应兼容");
    assert!(!legacy.updates.auto_check);
    let explicit: AppConfig =
        toml::from_str("[updates]\nauto_check = true\n").expect("updates 表应可解析");
    assert!(explicit.updates.auto_check);

    let defaults: AppConfig = toml::from_str(DEFAULT_CONFIG_TOML).expect("默认模板可解析");
    assert!(!defaults.updates.auto_check);
    assert_eq!(defaults.updates, UpdateConfig::default());
    let unknown = find_unknown_config_keys(DEFAULT_CONFIG_TOML).expect("默认模板键名可遍历");
    assert!(unknown.is_empty(), "默认模板不应有未知键: {unknown:?}");

    let unknown = find_unknown_config_keys("[updates]\nauto_check = true\nunknown_flag = true\n")
        .expect("原始 TOML 可遍历");
    assert_eq!(unknown, vec!["updates.unknown_flag".to_string()]);

    let mut cfg = AppConfig::default();
    cfg.updates.auto_check = true;
    let text = toml::to_string_pretty(&cfg).expect("序列化 config.toml");
    assert!(text.contains("[updates]"));
    let reparsed: AppConfig = toml::from_str(&text).expect("往返反序列化");
    assert!(reparsed.updates.auto_check);
    assert!(
        find_unknown_config_keys(&text)
            .expect("往返文本键名可遍历")
            .is_empty()
    );
}
