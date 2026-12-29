use super::*;
use std::path::Path;
use crate::core::config::{CustomAppConfig, FolderConfig, OverrideEntry};
use crate::core::i18n::UiLang;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static TEST_DIR_SEQ: AtomicUsize = AtomicUsize::new(0);

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "edgewave-e6-{prefix}-{}-{seq}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp test dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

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

fn rich_config() -> AppConfig {
    let mut cfg = AppConfig {
        onboarding_completed: true,
        diagnostic_logging: true,
        ..Default::default()
    };
    cfg.edge.side = "right".to_string();
    cfg.edge.primary_monitor_only = true;
    cfg.edge.vertical_range = [0.28, 0.72];
    cfg.edge.release_guard_ms = 600;
    cfg.edge.hover_delay_ms = 180;
    cfg.edge.fullscreen_blacklist = vec!["cs2.exe".to_string(), "vlc.exe".to_string()];
    cfg.edge.hotkey = "Ctrl+Shift+Z".to_string();
    cfg.edge.hotkey_enabled = Some(true);

    cfg.appearance.theme = "dark".to_string();
    cfg.appearance.language = "en-US".to_string();
    cfg.appearance.glass_density = "balanced".to_string();
    cfg.appearance.glass_reflection = "crystal".to_string();
    cfg.appearance.desktop_ambient = true;
    cfg.appearance.ambient_clock_format = "12h".to_string();
    cfg.appearance.ambient_clock_only = true;
    cfg.appearance.follow_wallpaper_accent = true;
    cfg.appearance.live_backdrop_refresh = true;
    cfg.appearance.live_backdrop_interval_ms = 1500;
    cfg.appearance.auto_power_saver = false;
    cfg.appearance.rail_scrub_bubble = true;

    cfg.favorites.apps = vec!["ToolA".to_string(), "Notepad".to_string()];
    cfg.custom_apps = vec![
        CustomAppConfig {
            name: "ToolA".to_string(),
            path: r"D:\Portable\ToolA.exe".to_string(),
            args: Some("--profile=work".to_string()),
            working_dir: Some(r"D:\Portable".to_string()),
            run_as_admin: true,
        },
        CustomAppConfig {
            name: "StoreApp".to_string(),
            path: r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".to_string(),
            ..Default::default()
        },
    ];
    cfg.folders = vec![
        FolderConfig {
            name: "Projects".to_string(),
            kind: "directory".to_string(),
            path: Some(r"D:\Work\Projects".to_string()),
            app_names: Vec::new(),
            max_items: 20,
            sort_by: "modified".to_string(),
        },
        FolderConfig {
            name: "Dev Group".to_string(),
            kind: "app_group".to_string(),
            path: None,
            app_names: vec!["ToolA".to_string(), "Code".to_string()],
            max_items: 15,
            sort_by: String::new(),
        },
    ];
    cfg.filters.hidden_apps = vec!["OldApp".to_string()];
    cfg.overrides.insert(
        "ToolA".to_string(),
        OverrideEntry {
            display_name: Some("Alpha Tool".to_string()),
            letter: Some("A".to_string()),
            aliases: vec!["ta".to_string(), "alpha".to_string()],
            custom_icon: Some(r"D:\Icons\toola.png".to_string()),
        },
    );
    cfg
}

fn assert_config_fields_eq(a: &AppConfig, b: &AppConfig) {
    assert_eq!(a.config_version, b.config_version);
    assert_eq!(a.onboarding_completed, b.onboarding_completed);
    assert_eq!(a.diagnostic_logging, b.diagnostic_logging);
    assert_eq!(a.edge.side, b.edge.side);
    assert_eq!(a.edge.primary_monitor_only, b.edge.primary_monitor_only);
    assert_eq!(a.edge.vertical_range, b.edge.vertical_range);
    assert_eq!(a.edge.release_guard_ms, b.edge.release_guard_ms);
    assert_eq!(a.edge.hover_delay_ms, b.edge.hover_delay_ms);
    assert_eq!(a.edge.fullscreen_blacklist, b.edge.fullscreen_blacklist);
    assert_eq!(a.edge.hotkey, b.edge.hotkey);
    assert_eq!(a.edge.hotkey_enabled, b.edge.hotkey_enabled);
    assert_eq!(a.appearance.theme, b.appearance.theme);
    assert_eq!(a.appearance.language, b.appearance.language);
    assert_eq!(a.appearance.glass_density, b.appearance.glass_density);
    assert_eq!(a.appearance.glass_reflection, b.appearance.glass_reflection);
    assert_eq!(a.appearance.desktop_ambient, b.appearance.desktop_ambient);
    assert_eq!(
        a.appearance.ambient_clock_format,
        b.appearance.ambient_clock_format
    );
    assert_eq!(
        a.appearance.ambient_clock_only,
        b.appearance.ambient_clock_only
    );
    assert_eq!(
        a.appearance.follow_wallpaper_accent,
        b.appearance.follow_wallpaper_accent
    );
    assert_eq!(
        a.appearance.live_backdrop_refresh,
        b.appearance.live_backdrop_refresh
    );
    assert_eq!(
        a.appearance.live_backdrop_interval_ms,
        b.appearance.live_backdrop_interval_ms
    );
    assert_eq!(a.appearance.auto_power_saver, b.appearance.auto_power_saver);
    assert_eq!(a.appearance.rail_scrub_bubble, b.appearance.rail_scrub_bubble);
    assert_eq!(a.favorites.apps, b.favorites.apps);
    assert_eq!(a.custom_apps.len(), b.custom_apps.len());
    for (ca, cb) in a.custom_apps.iter().zip(&b.custom_apps) {
        assert_eq!(ca.name, cb.name);
        assert_eq!(ca.path, cb.path);
        assert_eq!(ca.args, cb.args);
        assert_eq!(ca.working_dir, cb.working_dir);
        assert_eq!(ca.run_as_admin, cb.run_as_admin);
    }
    assert_eq!(a.folders.len(), b.folders.len());
    for (fa, fb) in a.folders.iter().zip(&b.folders) {
        assert_eq!(fa.name, fb.name);
        assert_eq!(fa.kind, fb.kind);
        assert_eq!(fa.path, fb.path);
        assert_eq!(fa.app_names, fb.app_names);
        assert_eq!(fa.max_items, fb.max_items);
        assert_eq!(fa.sort_by, fb.sort_by);
    }
    assert_eq!(a.filters.hidden_apps, b.filters.hidden_apps);
    assert_eq!(a.overrides.len(), b.overrides.len());
    for ((ka, va), (kb, vb)) in a.overrides.iter().zip(&b.overrides) {
        assert_eq!(ka, kb);
        assert_eq!(va.display_name, vb.display_name);
        assert_eq!(va.letter, vb.letter);
        assert_eq!(va.aliases, vb.aliases);
        assert_eq!(va.custom_icon, vb.custom_icon);
    }
}

#[test]
fn backup_roundtrip_preserves_e1_to_e5_fields_and_excludes_recent_launches() {
    let original = rich_config();
    let raw = serialize_backup(&original, "1.2.1", 1_766_500_000).expect("serialize backup");
    assert!(
        !raw.contains("recent_launches"),
        "backup must never export recent_launches"
    );
    let parsed = parse_backup(&raw).expect("parse backup");
    assert_eq!(parsed.backup_format_version, CURRENT_BACKUP_FORMAT_VERSION);
    assert_eq!(parsed.exported_app_version, "1.2.1");
    assert_eq!(parsed.exported_at_unix, 1_766_500_000);
    assert_config_fields_eq(&parsed.config, &original);
}

#[test]
fn parse_backup_rejects_missing_zero_future_and_unrelated_toml() {
    let plain_toml = "title = \"cargo\"\nversion = \"1.0\"\n";
    assert!(matches!(
        parse_backup_detailed(plain_toml),
        Err(BackupParseError::MissingFormatVersion)
    ));

    let raw_live_cfg = toml::to_string_pretty(&AppConfig::default()).expect("live cfg");
    assert!(matches!(
        parse_backup_detailed(&raw_live_cfg),
        Err(BackupParseError::MissingFormatVersion)
    ));

    let zero_ver = "backup_format_version = 0\n[config]\n";
    assert!(matches!(
        parse_backup_detailed(zero_ver),
        Err(BackupParseError::UnsupportedFormatVersion { found: 0, max: 1 })
    ));

    let future_ver = "backup_format_version = 2\n[config]\n";
    assert!(matches!(
        parse_backup_detailed(future_ver),
        Err(BackupParseError::UnsupportedFormatVersion { found: 2, max: 1 })
    ));

    let bad_type = "backup_format_version = \"1\"\n[config]\n";
    assert!(matches!(
        parse_backup_detailed(bad_type),
        Err(BackupParseError::InvalidFormatVersionType)
    ));

    let neg_ver = "backup_format_version = -1\n[config]\n";
    assert!(matches!(
        parse_backup_detailed(neg_ver),
        Err(BackupParseError::InvalidFormatVersionType)
    ));

    let missing_cfg = "backup_format_version = 1\nexported_app_version = \"1.2.1\"\n";
    assert!(matches!(
        parse_backup_detailed(missing_cfg),
        Err(BackupParseError::MissingConfigSection)
    ));

    let future_cfg_ver = "backup_format_version = 1\n[config]\nconfig_version = 2\n";
    assert!(matches!(
        parse_backup_detailed(future_cfg_ver),
        Err(BackupParseError::UnsupportedConfigVersion { found: 2, max: 1 })
    ));

    let with_unknown = "\
backup_format_version = 1
extra_envelope_key = \"x\"
[config]
mystery_flag = true
recent_launches = [\"secret\"]
[config.edge]
unknown_edge = 123
";
    let (env, unknown) = parse_backup_detailed(with_unknown).expect("unknown keys tolerated");
    assert_eq!(env.backup_format_version, 1);
    assert!(unknown.iter().any(|k| k == "extra_envelope_key"));
    assert!(unknown.iter().any(|k| k == "config.mystery_flag"));
    assert!(unknown.iter().any(|k| k == "config.recent_launches"));
    assert!(unknown.iter().any(|k| k == "config.edge.unknown_edge"));
    assert!(
        unknown.iter().all(|k| !k.contains("secret")),
        "unknown key report must contain keys only"
    );
}

#[test]
fn transaction_export_reset_import_and_restore_roundtrip_on_disk() {
    let dir = TempDirGuard::new("roundtrip");
    let live_path = dir.path().join("config.toml");
    let backup_dir = dir.path().join("backups");
    let export_path = dir.path().join("exported.toml");

    let rich = rich_config();
    let exported = serialize_backup(&rich, "1.2.1", 100).expect("serialize");
    write_backup_file_atomic(&export_path, &exported).expect("atomic export");
    assert!(!dir.path().join("exported.toml.tmp").exists());

    let default_cfg = AppConfig::default();
    let default_raw = toml::to_string_pretty(&default_cfg).expect("serialize default");
    fs::write(&live_path, &default_raw).expect("write default live");

    let read_back = fs::read_to_string(&export_path).expect("read exported");
    let parsed = parse_backup(&read_back).expect("parse exported");
    let receipt =
        import_config_transactional(&live_path, &backup_dir, &parsed.config, 200)
            .expect("transactional import");

    let pre_bak = receipt.pre_import_backup.expect("pre-import backup created");
    assert!(pre_bak.is_file());
    assert!(fs::metadata(&pre_bak).expect("meta").len() > 0);
    assert_eq!(
        latest_pre_import_backup(&backup_dir).as_deref(),
        Some(pre_bak.as_path())
    );

    let live_after_import: AppConfig =
        toml::from_str(&fs::read_to_string(&live_path).expect("read live")).expect("parse live");
    assert_config_fields_eq(&live_after_import, &rich);

    let restored =
        restore_from_pre_import_backup(&live_path, &pre_bak).expect("restore pre-import");
    assert_config_fields_eq(&restored, &default_cfg);
    let live_after_restore: AppConfig =
        toml::from_str(&fs::read_to_string(&live_path).expect("read restored")).expect("parse");
    assert_config_fields_eq(&live_after_restore, &default_cfg);
}

#[test]
fn transaction_aborts_if_pre_import_backup_fails_and_rolls_back_on_write_or_verify_failure() {
    let dir = TempDirGuard::new("rollback");
    let live_path = dir.path().join("config.toml");
    let original = rich_config();
    let original_raw = toml::to_string_pretty(&original).expect("serialize original");
    fs::write(&live_path, &original_raw).expect("write original live");

    // 1. 留底目录指向普通文件 -> 创建留底失败，必须中止导入且不损原文件。
    let blocking_file = dir.path().join("not-a-dir");
    fs::write(&blocking_file, b"block").expect("write blocker");
    let incoming = AppConfig::default();
    let err = import_config_transactional(&live_path, &blocking_file, &incoming, 10)
        .expect_err("must abort when backup creation fails");
    assert!(!err.is_empty());
    assert_eq!(fs::read_to_string(&live_path).expect("live intact"), original_raw);

    // 2. 替换阶段失败 -> 必须回滚并保留原配置。
    let backup_dir = dir.path().join("backups");
    let err = import_config_transactional_with(
        &live_path,
        &backup_dir,
        &incoming,
        11,
        |_tmp, _dst| Err(io::Error::new(io::ErrorKind::PermissionDenied, "simulated fail")),
        toml::to_string_pretty,
    )
    .expect_err("must fail on replace error");
    assert!(err.contains("回滚"));
    assert_eq!(fs::read_to_string(&live_path).expect("live intact"), original_raw);
    assert!(!dir.path().join("config.toml.tmp").exists());

    // 3. 写入成功但写后复读发现损坏 TOML -> 必须自动从 pre-import 留底原子回滚。
    let err = import_config_transactional_with(
        &live_path,
        &backup_dir,
        &incoming,
        12,
        |tmp, dst| fs::rename(tmp, dst),
        |_cfg| Ok("{{{ broken toml".to_string()),
    )
    .expect_err("must roll back on corrupt post-write verification");
    assert!(err.contains("回滚"));
    let live_after_rb = fs::read_to_string(&live_path).expect("read live after rollback");
    assert_eq!(live_after_rb, original_raw);

    // 4. 恢复损坏的留底备份 -> 拒绝且不损原文件。
    let bad_bak = backup_dir.join("config.pre-import.99.toml");
    fs::write(&bad_bak, "not valid [[[").expect("write bad backup");
    assert!(restore_from_pre_import_backup(&live_path, &bad_bak).is_err());
    assert_eq!(fs::read_to_string(&live_path).expect("live still intact"), original_raw);

    // 5. latest_pre_import_backup 忽略空文件与无关文件，并按 (stamp, seq) 选中最新。
    let empty_bak = backup_dir.join("config.pre-import.9999.toml");
    fs::write(&empty_bak, "").expect("write empty backup");
    let seq1 = backup_dir.join("config.pre-import.500.toml");
    let seq2 = backup_dir.join("config.pre-import.500.1.toml");
    fs::write(&seq1, &original_raw).expect("seq1");
    fs::write(&seq2, &original_raw).expect("seq2");
    fs::write(backup_dir.join("other.toml"), &original_raw).expect("other");
    assert_eq!(latest_pre_import_backup(&backup_dir).as_deref(), Some(seq2.as_path()));
}

#[test]
fn missing_paths_expand_env_exempt_uwp_and_groups_and_relocate_safely() {
    let env_key = if std::env::var_os("USERPROFILE").is_some() {
        "USERPROFILE"
    } else if std::env::var_os("SystemRoot").is_some() {
        "SystemRoot"
    } else {
        "PATH"
    };
    let env_val = std::env::var(env_key).expect("standard env var present");
    let existing_exe = format!("%{env_key}%\\existing.exe");
    let missing_exe = format!("%{env_key}%\\missing.exe");
    let existing_exe_expanded = format!("{env_val}\\existing.exe");
    let missing_exe_expanded = format!("{env_val}\\missing.exe");
    let missing_dir = format!("%{env_key}%\\gone-dir");
    let missing_icon = format!("%{env_key}%\\gone.png");

    let mut cfg = AppConfig::default();
    cfg.favorites.apps = vec!["MissingTool".to_string()];
    cfg.custom_apps = vec![
        CustomAppConfig {
            name: "ExistingTool".to_string(),
            path: existing_exe,
            ..Default::default()
        },
        CustomAppConfig {
            name: "MissingTool".to_string(),
            path: missing_exe,
            ..Default::default()
        },
        CustomAppConfig {
            name: "UwpCalc".to_string(),
            path: r"SHELL:APPSFOLDER\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".to_string(),
            ..Default::default()
        },
    ];
    cfg.folders = vec![
        FolderConfig {
            name: "VirtualGroup".to_string(),
            kind: "app_group".to_string(),
            path: Some(r"Z:\Never\Checked".to_string()),
            app_names: vec!["MissingTool".to_string()],
            max_items: 15,
            sort_by: String::new(),
        },
        FolderConfig {
            name: "MissingFolder".to_string(),
            kind: "directory".to_string(),
            path: Some(missing_dir),
            app_names: Vec::new(),
            max_items: 22,
            sort_by: "modified".to_string(),
        },
    ];
    cfg.overrides.insert(
        "MissingTool".to_string(),
        OverrideEntry {
            display_name: Some("MT Display".to_string()),
            letter: Some("M".to_string()),
            aliases: vec!["mt".to_string()],
            custom_icon: Some(missing_icon),
        },
    );

    let missing = find_missing_paths_with(
        &cfg,
        |p| p == Path::new(&existing_exe_expanded),
        |_p| false,
    );
    // 必须保留原配置零删除，且跳过 UWP、虚拟分组与已存在的环境变量展开路径。
    assert_eq!(cfg.custom_apps.len(), 3);
    assert_eq!(cfg.folders.len(), 2);
    assert_eq!(missing.len(), 3);
    assert!(matches!(&missing[0].kind, MissingPathKind::CustomApp { index: 1, name } if name == "MissingTool"));
    assert_eq!(missing[0].expanded_path, missing_exe_expanded);
    assert!(matches!(&missing[1].kind, MissingPathKind::DirectoryFolder { index: 1, name } if name == "MissingFolder"));
    assert!(matches!(&missing[2].kind, MissingPathKind::CustomIcon { app_name } if app_name == "MissingTool"));

    // 重定位自定义应用：仅改路径，保留名称、收藏、别名与顺序。
    assert!(apply_relocated_path(&mut cfg, &missing[0], r"E:\New\MissingTool.exe"));
    assert_eq!(cfg.custom_apps[1].name, "MissingTool");
    assert_eq!(cfg.custom_apps[1].path, r"E:\New\MissingTool.exe");
    assert_eq!(cfg.favorites.apps, vec!["MissingTool"]);
    assert_eq!(cfg.overrides["MissingTool"].aliases, vec!["mt"]);

    // 重定位真实文件夹：仅改路径，保留名称、排序、上限与顺序。
    assert!(apply_relocated_path(&mut cfg, &missing[1], r"E:\Work\Docs"));
    assert_eq!(cfg.folders[1].name, "MissingFolder");
    assert_eq!(cfg.folders[1].path.as_deref(), Some(r"E:\Work\Docs"));
    assert_eq!(cfg.folders[1].sort_by, "modified");
    assert_eq!(cfg.folders[1].max_items, 22);

    // 重定位自选图标：拒绝非法扩展名，接受 .png/.ico/.exe。
    assert!(!apply_relocated_path(&mut cfg, &missing[2], r"E:\Icons\bad.txt"));
    assert!(cfg.overrides["MissingTool"]
        .custom_icon
        .as_deref()
        .is_some_and(|s| s.ends_with("gone.png")));
    assert!(apply_relocated_path(&mut cfg, &missing[2], r"E:\Icons\new.ico"));
    assert_eq!(
        cfg.overrides["MissingTool"].custom_icon.as_deref(),
        Some(r"E:\Icons\new.ico")
    );
    assert_eq!(cfg.overrides["MissingTool"].display_name.as_deref(), Some("MT Display"));
    assert_eq!(cfg.overrides["MissingTool"].aliases, vec!["mt"]);

    // 虚拟分组即使强行构造 MissingPathItem 也拒绝改写 path。
    let fake_group_item = MissingPathItem {
        kind: MissingPathKind::DirectoryFolder {
            index: 0,
            name: "VirtualGroup".to_string(),
        },
        raw_path: String::new(),
        expanded_path: String::new(),
    };
    assert!(!apply_relocated_path(&mut cfg, &fake_group_item, r"E:\ShouldFail"));
}

#[test]
fn preview_and_english_backup_messages_have_no_non_whitelist_cjk() {
    let current = AppConfig::default();
    let incoming = rich_config();
    let env = ConfigBackupEnvelope {
        backup_format_version: CURRENT_BACKUP_FORMAT_VERSION,
        exported_app_version: "1.2.1".to_string(),
        exported_at_unix: 100,
        config: incoming,
    };
    let mut missing = Vec::new();
    for i in 0..14 {
        missing.push(MissingPathItem {
            kind: MissingPathKind::CustomApp {
                index: i,
                name: format!("App{i}"),
            },
            raw_path: format!(r"Z:\Missing\app{i}.exe"),
            expanded_path: format!(r"Z:\Missing\app{i}.exe"),
        });
    }
    let preview = BackupImportPreview::build(
        &current,
        &env,
        vec!["config.future_opt".to_string()],
        missing.clone(),
    );
    assert_eq!(preview.favorites, CountDiff { old: 0, new: 2 });
    assert_eq!(preview.custom_apps, CountDiff { old: 0, new: 2 });
    assert_eq!(preview.directory_folders, CountDiff { old: 0, new: 1 });
    assert_eq!(preview.app_groups, CountDiff { old: 0, new: 1 });
    assert_eq!(preview.alias_entries, CountDiff { old: 0, new: 1 });
    assert_eq!(preview.custom_icons, CountDiff { old: 0, new: 1 });
    assert_eq!(preview.hidden_apps, CountDiff { old: 0, new: 1 });
    assert_eq!(preview.fullscreen_blacklist, CountDiff { old: 0, new: 2 });
    assert_eq!(preview.side_change, Some(("left".to_string(), "right".to_string())));
    assert_eq!(
        preview.glass_density_change,
        Some(("crystal".to_string(), "balanced".to_string()))
    );
    assert_eq!(preview.theme_change, Some(("auto".to_string(), "dark".to_string())));
    assert_eq!(
        preview.trigger_zone_change,
        Some(("16%-84%".to_string(), "28%-72%".to_string()))
    );
    assert_eq!(preview.auto_power_saver_change, Some((true, false)));

    assert_eq!(
        default_export_filename(2026, 12, 24),
        "EdgeWave-backup-20261224.toml"
    );

    let report_zh = format_missing_paths_report(UiLang::ZhCn, &missing, true);
    assert!(report_zh.contains("未删除任何条目"));
    assert!(report_zh.contains("另有 2 项未展开"));
    let report_en = format_missing_paths_report(UiLang::EnUs, &missing, true);
    assert!(report_en.contains("no entries were deleted"));
    assert!(report_en.contains("and 2 more"));

    let en_messages = [
        backup_dialog_title(UiLang::EnUs).to_string(),
        export_dialog_title(UiLang::EnUs).to_string(),
        import_dialog_title(UiLang::EnUs).to_string(),
        export_filter_label(UiLang::EnUs).to_string(),
        import_filter_label(UiLang::EnUs).to_string(),
        relocate_app_filter_label(UiLang::EnUs).to_string(),
        relocate_all_files_filter_label(UiLang::EnUs).to_string(),
        relocate_icon_filter_label(UiLang::EnUs).to_string(),
        relocate_app_dialog_title(UiLang::EnUs, "Tool"),
        relocate_folder_dialog_title(UiLang::EnUs, "Docs"),
        relocate_icon_dialog_title(UiLang::EnUs, "Tool"),
        format_export_success(UiLang::EnUs, "backup.toml"),
        format_export_failed(UiLang::EnUs, "denied"),
        format_read_backup_failed(UiLang::EnUs, "missing"),
        format_parse_error(UiLang::EnUs, &BackupParseError::NotTable),
        format_parse_error(UiLang::EnUs, &BackupParseError::MissingFormatVersion),
        format_parse_error(UiLang::EnUs, &BackupParseError::InvalidFormatVersionType),
        format_parse_error(
            UiLang::EnUs,
            &BackupParseError::UnsupportedFormatVersion { found: 2, max: 1 },
        ),
        format_parse_error(UiLang::EnUs, &BackupParseError::MissingConfigSection),
        format_parse_error(UiLang::EnUs, &BackupParseError::InvalidConfigVersionType),
        format_parse_error(
            UiLang::EnUs,
            &BackupParseError::UnsupportedConfigVersion { found: 2, max: 1 },
        ),
        format_parse_error(UiLang::EnUs, &BackupParseError::InvalidToml("bad".into())),
        format_parse_error(UiLang::EnUs, &BackupParseError::InvalidConfig("bad".into())),
        format_import_preview(UiLang::EnUs, &preview),
        format_import_failed(UiLang::EnUs, "io error"),
        format_import_success_no_missing(UiLang::EnUs),
        report_en,
        format_all_paths_valid(UiLang::EnUs),
        format_restore_confirm(UiLang::EnUs, "config.pre-import.1.toml"),
        format_restore_missing(UiLang::EnUs),
        format_restore_failed(UiLang::EnUs, "corrupt"),
        format_restore_success(UiLang::EnUs),
        format_relocate_result(UiLang::EnUs, 2, 1),
        format_relocate_save_failed(UiLang::EnUs, "denied"),
    ];
    for text in en_messages {
        assert!(!text.trim().is_empty());
        assert!(
            !contains_cjk_or_fullwidth(&text),
            "unexpected CJK/fullwidth in EnUs backup message: {text:?}"
        );
    }
}

#[test]
fn import_preview_lists_missing_path_details_and_truncates() {
    let current = AppConfig::default();
    let incoming = rich_config();
    let env = ConfigBackupEnvelope {
        backup_format_version: CURRENT_BACKUP_FORMAT_VERSION,
        exported_app_version: "1.2.1".to_string(),
        exported_at_unix: 100,
        config: incoming,
    };
    let mut missing = Vec::new();
    missing.push(MissingPathItem {
        kind: MissingPathKind::CustomIcon {
            app_name: "IconApp".to_string(),
        },
        raw_path: r"Z:\Missing\icon.png".to_string(),
        expanded_path: r"Z:\Missing\icon.png".to_string(),
    });
    for i in 0..7 {
        missing.push(MissingPathItem {
            kind: MissingPathKind::CustomApp {
                index: i,
                name: format!("App{i}"),
            },
            raw_path: format!(r"Z:\Missing\app{i}.exe"),
            expanded_path: format!(r"Z:\Missing\app{i}.exe"),
        });
    }
    let preview = BackupImportPreview::build(&current, &env, Vec::new(), missing);

    let zh = format_import_preview(UiLang::ZhCn, &preview);
    assert!(zh.contains("[图标] IconApp: Z:\\Missing\\icon.png"), "{zh}");
    assert!(zh.contains("[应用] App0: Z:\\Missing\\app0.exe"), "{zh}");
    assert!(zh.contains("[应用] App3: Z:\\Missing\\app3.exe"), "{zh}");
    assert!(zh.contains("另有 3 项未展开"), "{zh}");
    assert!(!zh.contains("App4"), "{zh}");

    let en = format_import_preview(UiLang::EnUs, &preview);
    assert!(en.contains("[Icon] IconApp: Z:\\Missing\\icon.png"), "{en}");
    assert!(en.contains("[App] App0: Z:\\Missing\\app0.exe"), "{en}");
    assert!(en.contains("[App] App3: Z:\\Missing\\app3.exe"), "{en}");
    assert!(en.contains("... and 3 more"), "{en}");
    assert!(!en.contains("App4"), "{en}");
    assert!(!contains_cjk_or_fullwidth(&en), "{en}");
}

#[test]
fn missing_path_check_skips_allowed_uri_custom_apps() {
    let mut cfg = AppConfig::default();
    for (name, path) in [
        ("Docs", "https://example.com/secret?token=1"),
        ("Sound", "ms-settings:sound"),
        ("Danger", "javascript:alert(1)"),
        ("Gone", r"Z:\Missing\app.exe"),
    ] {
        cfg.custom_apps.push(crate::core::config::CustomAppConfig {
            name: name.to_string(),
            path: path.to_string(),
            args: None,
            working_dir: None,
            run_as_admin: false,
        });
    }
    let missing = find_missing_paths_with(&cfg, |_| false, |_| false);
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].raw_path, r"Z:\Missing\app.exe");
}

#[test]
fn empty_live_config_allows_transactional_import() {
    let dir = TempDirGuard::new("empty-live");
    let live = dir.path().join("config.toml");
    let backups = dir.path().join("backups");
    fs::write(&live, "").unwrap();

    let incoming = rich_config();
    let receipt = import_config_transactional(&live, &backups, &incoming, 777)
        .expect("0 字节 config.toml 必须允许事务性导入");
    assert_eq!(receipt.pre_import_backup, None);
    let reparsed: AppConfig = toml::from_str(&fs::read_to_string(&live).unwrap()).unwrap();
    assert_config_fields_eq(&reparsed, &incoming);
}

#[test]
fn find_missing_paths_accepts_existing_directory_custom_app_and_uses_folder_resolver() {
    let dir = TempDirGuard::new("dir-and-knownfolder");
    let custom_dir = dir.path().join("MyToolDir");
    let redirected_downloads = dir.path().join("OneDriveDownloads");
    fs::create_dir_all(&custom_dir).unwrap();
    fs::create_dir_all(&redirected_downloads).unwrap();

    let mut cfg = AppConfig::default();
    cfg.custom_apps.push(CustomAppConfig {
        name: "ToolDir".to_string(),
        path: custom_dir.to_string_lossy().into_owned(),
        ..Default::default()
    });
    cfg.folders.push(FolderConfig {
        name: "Downloads".to_string(),
        kind: "directory".to_string(),
        path: Some(r"%USERPROFILE%\Downloads".to_string()),
        max_items: 20,
        ..Default::default()
    });

    // find_missing_paths 使用 exists()，目录型自定义快捷方式不得被误报
    let real_missing = find_missing_paths(&cfg);
    assert!(
        !real_missing.iter().any(|m| matches!(m.kind, MissingPathKind::CustomApp { .. })),
        "目录型自定义项不应被误报失效: {real_missing:?}"
    );

    // 注入 KnownFolder 解析器后，重定向的 Downloads 目录正确判定为有效
    let resolved_missing = find_missing_paths_with_folder_resolver(
        &cfg,
        |p| p.exists(),
        |p| p.is_dir(),
        |raw| {
            raw.eq_ignore_ascii_case(r"%USERPROFILE%\Downloads")
                .then(|| redirected_downloads.clone())
        },
    );
    assert!(resolved_missing.is_empty(), "应零误报: {resolved_missing:?}");
}

#[test]
fn quoted_local_path_is_unquoted_for_display_name_and_missing_path_check() {
    let mut cfg = AppConfig::default();
    cfg.custom_apps.push(CustomAppConfig {
        name: String::new(),
        path: r#""C:\Tools\demo.exe""#.to_string(),
        ..Default::default()
    });

    assert_eq!(custom_app_display_name(&cfg.custom_apps[0]), "demo");

    let probed = std::cell::RefCell::new(Vec::new());
    let missing = find_missing_paths_with(
        &cfg,
        |p| {
            probed.borrow_mut().push(p.to_string_lossy().into_owned());
            true
        },
        |_| false,
    );
    let probed = probed.into_inner();
    assert_eq!(probed, vec![r"C:\Tools\demo.exe".to_string()]);
    assert!(probed.iter().all(|p| !p.contains('"')));
    assert!(missing.is_empty());
}
