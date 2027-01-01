use super::*;
use crate::core::ambient_clock::AmbientClockFormat;
use crate::core::config::{
    AppConfig, CustomAppConfig, LiveBackdropIntervalPreset, OverrideEntry, SensitivityPreset,
    SourcePreset, TriggerZonePreset,
};
use crate::core::i18n::{LanguagePref, UiLang};
use crate::core::icon_normalize::IconStyle;
use crate::core::model::RectF;
use crate::core::qyin_glass::{GlassDensity, GlassReflection};

fn sample_config() -> AppConfig {
    let mut cfg = AppConfig::default();
    cfg.edge.fullscreen_blacklist = vec!["cs2.exe".to_string(), "vlc.exe".to_string()];
    cfg.custom_apps = vec![
        CustomAppConfig {
            name: "Demo Tool".to_string(),
            path: "C:\\Tools\\demo.exe".to_string(),
            ..Default::default()
        },
        CustomAppConfig {
            name: "Broken App".to_string(),
            path: "D:\\Missing\\app.exe".to_string(),
            ..Default::default()
        },
    ];
    cfg.favorites.apps = vec!["Demo Tool".to_string()];
    cfg.overrides.insert(
        "WeChat".to_string(),
        OverrideEntry {
            aliases: vec!["wx".to_string(), "weixin".to_string()],
            custom_icon: Some("C:\\Icons\\wechat.png".to_string()),
            ..Default::default()
        },
    );
    cfg.overrides.insert(
        "Code".to_string(),
        OverrideEntry {
            aliases: vec!["vscode".to_string()],
            ..Default::default()
        },
    );
    cfg
}

fn sample_external() -> SettingsExternalState {
    let mut ext = SettingsExternalState {
        autostart_enabled: false,
        has_pre_import_backup: true,
        hotkey_label: "Ctrl+Alt+Space".to_string(),
        hotkey_conflict: true,
        missing_path_count: 1,
        ..Default::default()
    };
    ext.missing_custom_paths
        .insert("d:\\missing\\app.exe".to_string());
    ext
}

fn assert_rect_valid(r: RectF, label: &str) {
    assert!(
        r.x.is_finite() && r.y.is_finite() && r.w.is_finite() && r.h.is_finite(),
        "non-finite rect {label}: {r:?}"
    );
    assert!(r.w >= 0.0 && r.h >= 0.0, "negative size {label}: {r:?}");
}

fn collect_all_rects(frame: &SettingsLayoutFrame) -> Vec<(String, RectF)> {
    let mut out = vec![
        ("window".into(), frame.window_rect),
        ("sidebar".into(), frame.sidebar_rect),
        ("content_clip".into(), frame.content_clip_rect),
        ("page_title".into(), frame.page_title_rect),
        ("footer".into(), frame.footer_rect),
        ("footer_status".into(), frame.footer_status_rect),
    ];
    if let Some(r) = frame.scrollbar_track_rect {
        out.push(("scroll_track".into(), r));
    }
    if let Some(r) = frame.scrollbar_thumb_rect {
        out.push(("scroll_thumb".into(), r));
    }
    for (i, n) in frame.nav_items.iter().enumerate() {
        out.push((format!("nav_{i}"), n.rect));
    }
    for (i, b) in frame.footer_buttons.iter().enumerate() {
        out.push((format!("footer_btn_{i}"), b.rect));
    }
    for (si, sec) in frame.sections.iter().enumerate() {
        out.push((format!("sec_{si}_hdr"), sec.header_rect));
        out.push((format!("sec_{si}_card"), sec.card_rect));
        if let Some(a) = &sec.header_action {
            out.push((format!("sec_{si}_act"), a.rect));
        }
        for (ri, row) in sec.rows.iter().enumerate() {
            out.push((format!("sec_{si}_row_{ri}"), row.rect));
            match &row.kind {
                SettingsControlKind::ToggleSwitch { switch_rect, .. } => {
                    out.push((format!("s{si}r{ri}_sw"), *switch_rect));
                }
                SettingsControlKind::SegmentedChoice { options, .. } => {
                    for (oi, opt) in options.iter().enumerate() {
                        out.push((format!("s{si}r{ri}_seg_{oi}"), opt.rect));
                    }
                }
                SettingsControlKind::NumericStepper {
                    dec_rect,
                    value_rect,
                    inc_rect,
                    ..
                } => {
                    out.push((format!("s{si}r{ri}_dec"), *dec_rect));
                    out.push((format!("s{si}r{ri}_val"), *value_rect));
                    out.push((format!("s{si}r{ri}_inc"), *inc_rect));
                }
                SettingsControlKind::ActionButton { button_rect, .. } => {
                    out.push((format!("s{si}r{ri}_btn"), *button_rect));
                }
                SettingsControlKind::ActionGroup { buttons }
                | SettingsControlKind::ListEntryRow {
                    actions: buttons, ..
                } => {
                    for (bi, b) in buttons.iter().enumerate() {
                        out.push((format!("s{si}r{ri}_b_{bi}"), b.rect));
                    }
                }
                SettingsControlKind::EmptyHint { .. } => {}
            }
        }
    }
    out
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

#[test]
fn non_visual_draft_change_does_not_mutate_baseline_or_enable_preview() {
    let base = AppConfig::default();
    let mut session = SettingsSession::new(base.clone(), SettingsExternalState::default());
    assert!(!session.is_dirty());
    assert!(!session.can_preview());
    assert_eq!(session.footer_status(), FooterStatus::Synced);
    assert!(session.dispatch(SettingsAction::ClickPreview).is_empty());
    assert!(session.dispatch(SettingsAction::ClickApply).is_empty());

    let effects = session.dispatch(SettingsAction::ClickControl(SettingsHitId::SideRight));
    assert!(effects.is_empty());
    assert_eq!(session.baseline.edge.side, "left");
    assert_eq!(session.draft.edge.side, "right");
    assert!(session.is_dirty());
    assert!(!session.has_previewable_visual_diff());
    assert!(!session.can_preview());
    assert_eq!(session.footer_status(), FooterStatus::Dirty);
    assert!(session.dispatch(SettingsAction::ClickPreview).is_empty());
}

#[test]
fn visual_preview_stale_cancel_revert_and_commit_lifecycle() {
    let mut session = SettingsSession::new(AppConfig::default(), SettingsExternalState::default());

    let e = session.dispatch(SettingsAction::ClickControl(SettingsHitId::Theme(
        ThemeChoice::Dark,
    )));
    assert!(e.is_empty());
    assert!(session.has_previewable_visual_diff());
    assert!(session.can_preview());

    let e = session.dispatch(SettingsAction::ClickPreview);
    assert_eq!(e.len(), 1);
    match &e[0] {
        SettingsEffect::PreviewConfig(cfg) => assert_eq!(cfg.appearance.theme, "dark"),
        other => panic!("expected PreviewConfig, got {other:?}"),
    }
    assert!(session.is_previewing());
    assert!(!session.is_preview_stale());
    assert_eq!(session.footer_status(), FooterStatus::Previewing);
    assert_eq!(session.baseline.appearance.theme, "auto");

    // 预览态下继续改视觉项只标记过期，不自动重刷主面板
    let e = session.dispatch(SettingsAction::ClickControl(SettingsHitId::GlassDensity(
        GlassDensity::Minimal,
    )));
    assert!(e.is_empty());
    assert!(session.is_preview_stale());
    assert_eq!(session.footer_status(), FooterStatus::PreviewStale);

    // 再次点击预览刷新快照
    let e = session.dispatch(SettingsAction::ClickPreview);
    assert!(matches!(e.as_slice(), [SettingsEffect::PreviewConfig(cfg)] if cfg.appearance.glass_density == "minimal"));
    assert!(!session.is_preview_stale());

    // 将视觉项改回基线，仍在预览态且标记过期（允许再次预览或取消还原）
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::Theme(
        ThemeChoice::Auto,
    )));
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::GlassDensity(
        GlassDensity::Crystal,
    )));
    assert!(session.is_previewing());
    assert!(session.is_preview_stale());
    assert!(session.can_preview());

    // 取消必发出 RevertPreview(baseline) 并关闭窗口
    let cancel_effects = session.dispatch(SettingsAction::ClickCancel);
    assert_eq!(cancel_effects.len(), 2);
    assert!(matches!(&cancel_effects[0], SettingsEffect::RevertPreview(cfg) if cfg.appearance.theme == "auto"));
    assert!(matches!(&cancel_effects[1], SettingsEffect::CloseWindow));
    assert!(!session.is_previewing());
    assert!(!session.is_dirty());

    // 提交路径：未调 mark_committed 前 baseline 不变，调用后归零
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::Theme(
        ThemeChoice::Light,
    )));
    let _ = session.dispatch(SettingsAction::ClickPreview);
    let apply_effects = session.dispatch(SettingsAction::ClickApply);
    assert!(matches!(apply_effects.as_slice(), [SettingsEffect::CommitConfig(cfg)] if cfg.appearance.theme == "light"));
    assert_eq!(session.baseline.appearance.theme, "auto");
    session.mark_committed();
    assert_eq!(session.baseline.appearance.theme, "light");
    assert!(!session.is_dirty());
    assert!(!session.is_previewing());
    assert_eq!(session.footer_status(), FooterStatus::Synced);
}

#[test]
fn cancel_without_preview_only_closes_window_and_discards_draft() {
    let mut session = SettingsSession::new(AppConfig::default(), SettingsExternalState::default());
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::MonitorPrimary));
    let effects = session.dispatch(SettingsAction::RequestClose);
    assert!(matches!(effects.as_slice(), [SettingsEffect::CloseWindow]));
    assert!(!session.draft.edge.primary_monitor_only);
    assert!(!session.is_dirty());
}

#[test]
fn page1_controls_and_custom_trigger_zone_preservation() {
    let mut base = sample_config();
    base.edge.vertical_range = [0.10, 0.90];
    base.edge.release_guard_ms = 350;
    let mut session = SettingsSession::new(base, sample_external());

    // 自定义触发区初始只读保留，构建布局不覆写且不选中任何预设
    let frame = build_layout(760.0, 580.0, SettingsPage::TriggerQuiet, 0.0, &session, UiLang::ZhCn);
    assert_eq!(session.draft.edge.vertical_range, [0.10, 0.90]);
    let zone_row = frame.sections[0]
        .rows
        .iter()
        .find(|r| r.label == settings_texts(UiLang::ZhCn).p1_zone_title)
        .expect("trigger zone row");
    assert!(zone_row.note.as_deref().unwrap_or("").contains("10%–90%"));
    assert!(matches!(
        zone_row.kind,
        SettingsControlKind::SegmentedChoice {
            selected_index: None,
            ..
        }
    ));

    // 松手短缓冲步进与上下夹紧
    assert_eq!(step_release_guard_down(0), 0);
    assert_eq!(step_release_guard_up(0), 150);
    assert_eq!(step_release_guard_up(150), 350);
    assert_eq!(step_release_guard_up(350), 600);
    assert_eq!(step_release_guard_up(600), 1000);
    assert_eq!(step_release_guard_up(1000), 1000);
    assert_eq!(step_release_guard_down(500), 350);
    assert_eq!(step_release_guard_up(500), 600);
    assert_eq!(step_release_guard_up(1500), 1500);
    assert_eq!(step_release_guard_down(1500), 1000);

    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::SideRight));
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::MonitorPrimary));
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::Sensitivity(
        SensitivityPreset::Guarded,
    )));
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::TriggerZone(
        TriggerZonePreset::CenterGuarded,
    )));
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::ReleaseGuardInc));
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::HotkeyToggle));
    let _ = session.dispatch(SettingsAction::ClickControl(
        SettingsHitId::IgnoreFullscreenToggle,
    ));
    let rec = session.dispatch(SettingsAction::ClickControl(SettingsHitId::HotkeyRecord));
    assert!(matches!(rec.as_slice(), [SettingsEffect::RequestHotkeyRecorder]));
    let _ = session.dispatch(SettingsAction::ClickControl(
        SettingsHitId::BlacklistRemove(0),
    ));

    assert_eq!(session.draft.edge.side, "right");
    assert!(session.draft.edge.primary_monitor_only);
    assert_eq!(session.draft.edge.hover_delay_ms, 180);
    assert_eq!(session.draft.edge.vertical_range, [0.28, 0.72]);
    assert_eq!(session.draft.edge.release_guard_ms, 600);
    assert!(session.draft.is_hotkey_enabled());
    assert!(!session.draft.edge.ignore_fullscreen);
    assert_eq!(session.draft.edge.fullscreen_blacklist, vec!["vlc.exe"]);

    let _ = session.dispatch(SettingsAction::ClickControl(
        SettingsHitId::BlacklistClearAll,
    ));
    assert!(session.draft.edge.fullscreen_blacklist.is_empty());
}

#[test]
fn page2_and_page3_controls_mutate_draft_or_emit_host_effects() {
    let mut session = SettingsSession::new(sample_config(), sample_external());

    // Page 2
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::IncludeUwpToggle));
    assert_eq!(session.draft.filters.source, "desktop+uwp");
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::IncludeUwpToggle));
    assert_eq!(session.draft.filters.source, "desktop");
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::SourcePreset(
        SourcePreset::Apps,
    )));
    assert_eq!(session.draft.filters.source, "apps");
    assert!(session.draft.should_scan_uwp());

    let e_add = session.dispatch(SettingsAction::ClickControl(SettingsHitId::AddCustomShortcut));
    assert!(matches!(e_add.as_slice(), [SettingsEffect::RequestAddCustomShortcut]));
    let _ = session.dispatch(SettingsAction::ClickControl(
        SettingsHitId::CustomShortcutRemove(0),
    ));
    assert_eq!(session.draft.custom_apps.len(), 1);
    assert!(session.draft.favorites.apps.is_empty());

    let e_edit = session.dispatch(SettingsAction::ClickControl(SettingsHitId::AliasEdit(
        "WeChat".to_string(),
    )));
    assert!(matches!(e_edit.as_slice(), [SettingsEffect::RequestEditAliases(name)] if name == "WeChat"));
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::AliasClear(
        "Code".to_string(),
    )));
    assert!(!session.draft.overrides.contains_key("Code"));
    let _ = session.dispatch(SettingsAction::ClickControl(
        SettingsHitId::IconOverrideRestore("WeChat".to_string()),
    ));
    assert!(session.draft.app_custom_icon("WeChat").is_none());
    let e_check = session.dispatch(SettingsAction::ClickControl(SettingsHitId::CheckMissingPaths));
    assert!(matches!(e_check.as_slice(), [SettingsEffect::RequestCheckMissingPaths]));

    // Page 3
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::GlassDensity(
        GlassDensity::Balanced,
    )));
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::GlassReflection(
        GlassReflection::Crystal,
    )));
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::IconStyle(
        IconStyle::Original,
    )));
    let _ = session.dispatch(SettingsAction::ClickControl(
        SettingsHitId::RailScrubBubbleToggle,
    ));
    let _ = session.dispatch(SettingsAction::ClickControl(
        SettingsHitId::WallpaperAccentToggle,
    ));
    let _ = session.dispatch(SettingsAction::ClickControl(
        SettingsHitId::DesktopAmbientToggle,
    ));
    let _ = session.dispatch(SettingsAction::ClickControl(
        SettingsHitId::AmbientClockOnlyToggle,
    ));
    let _ = session.dispatch(SettingsAction::ClickControl(
        SettingsHitId::AmbientClockFormat(AmbientClockFormat::H12),
    ));
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::LiveBackdrop(
        Some(LiveBackdropIntervalPreset::Ultra),
    )));
    assert!(session.draft.appearance.live_backdrop_refresh);
    assert_eq!(session.draft.resolved_live_backdrop_interval_ms(), 200);
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::LiveBackdrop(
        Some(LiveBackdropIntervalPreset::Fast),
    )));
    let _ = session.dispatch(SettingsAction::ClickControl(
        SettingsHitId::AutoPowerSaverToggle,
    ));
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::Language(
        LanguagePref::EnUs,
    )));

    assert_eq!(session.draft.resolved_glass_density(), GlassDensity::Balanced);
    assert_eq!(session.draft.resolved_glass_reflection(), GlassReflection::Crystal);
    assert_eq!(session.draft.resolved_icon_style(), IconStyle::Original);
    assert!(session.draft.appearance.rail_scrub_bubble);
    assert!(session.draft.appearance.follow_wallpaper_accent);
    assert!(session.draft.appearance.desktop_ambient);
    assert!(session.draft.appearance.ambient_clock_only);
    assert_eq!(session.draft.resolved_ambient_clock_format(), AmbientClockFormat::H12);
    assert!(session.draft.appearance.live_backdrop_refresh);
    assert_eq!(session.draft.resolved_live_backdrop_interval_ms(), 500);
    assert!(!session.draft.appearance.auto_power_saver);
    assert_eq!(session.draft.resolved_language_pref(), LanguagePref::EnUs);

    // 开机自启为只读系统态，仅发请求不脏配置
    let base_before = session.draft.clone();
    let e_auto = session.dispatch(SettingsAction::ClickControl(SettingsHitId::AutostartToggle));
    assert!(matches!(e_auto.as_slice(), [SettingsEffect::RequestToggleAutostart(true)]));
    assert!(config_eq(&session.draft, &base_before));

    assert!(matches!(
        session.dispatch(SettingsAction::ClickControl(SettingsHitId::BackupExport)).as_slice(),
        [SettingsEffect::RequestExportBackup]
    ));
    assert!(matches!(
        session.dispatch(SettingsAction::ClickControl(SettingsHitId::BackupImport)).as_slice(),
        [SettingsEffect::RequestImportBackup]
    ));
    assert!(matches!(
        session.dispatch(SettingsAction::ClickControl(SettingsHitId::BackupRestore)).as_slice(),
        [SettingsEffect::RequestRestorePreImportBackup]
    ));
    session.external.has_pre_import_backup = false;
    assert!(session
        .dispatch(SettingsAction::ClickControl(SettingsHitId::BackupRestore))
        .is_empty());
}

#[test]
fn layout_geometry_has_no_negative_rects_or_region_overlaps() {
    let session = SettingsSession::new(sample_config(), sample_external());
    for (w, h) in [(640.0, 460.0), (760.0, 580.0)] {
        for lang in [UiLang::ZhCn, UiLang::EnUs] {
            for page in SettingsPage::ALL {
                let frame = build_layout(w, h, page, 0.0, &session, lang);
                for (name, rect) in collect_all_rects(&frame) {
                    assert_rect_valid(rect, &format!("{w}x{h} {lang:?} {page:?} {name}"));
                }
                assert!(rect_intersect(frame.sidebar_rect, frame.content_clip_rect).is_none());
                assert!(rect_intersect(frame.sidebar_rect, frame.footer_rect).is_none());
                assert!(rect_intersect(frame.content_clip_rect, frame.footer_rect).is_none());

                for pair in frame.nav_items.windows(2) {
                    assert!(rect_intersect(pair[0].rect, pair[1].rect).is_none(), "nav overlap at {w}x{h}");
                }
                for pair in frame.sections.windows(2) {
                    assert!(
                        rect_intersect(pair[0].card_rect, pair[1].header_rect).is_none(),
                        "section overlap at {w}x{h} {lang:?} {page:?}"
                    );
                }
                for sec in &frame.sections {
                    for pair in sec.rows.windows(2) {
                        assert!(
                            rect_intersect(pair[0].rect, pair[1].rect).is_none(),
                            "row overlap at {w}x{h} {lang:?} {page:?}"
                        );
                    }
                    for row in &sec.rows {
                        match &row.kind {
                            SettingsControlKind::SegmentedChoice { options, .. } => {
                                for pair in options.windows(2) {
                                    assert!(rect_intersect(pair[0].rect, pair[1].rect).is_none());
                                }
                            }
                            SettingsControlKind::NumericStepper { dec_rect, value_rect, inc_rect, .. } => {
                                assert!(rect_intersect(*dec_rect, *value_rect).is_none());
                                assert!(rect_intersect(*value_rect, *inc_rect).is_none());
                                assert!(rect_intersect(*dec_rect, *inc_rect).is_none());
                            }
                            SettingsControlKind::ActionGroup { buttons }
                            | SettingsControlKind::ListEntryRow { actions: buttons, .. } => {
                                for pair in buttons.windows(2) {
                                    assert!(rect_intersect(pair[0].rect, pair[1].rect).is_none());
                                }
                            }
                            SettingsControlKind::ToggleSwitch { .. }
                            | SettingsControlKind::ActionButton { .. }
                            | SettingsControlKind::EmptyHint { .. } => {}
                        }
                    }
                }
                for pair in frame.footer_buttons.windows(2) {
                    assert!(
                        rect_intersect(pair[0].rect, pair[1].rect).is_none(),
                        "footer buttons overlap at {w}x{h}"
                    );
                }
                assert!(
                    rect_intersect(frame.footer_status_rect, frame.footer_buttons[0].rect)
                        .is_none()
                );

                let bottom_frame = build_layout(w, h, page, 999_999.0, &session, lang);
                assert!((bottom_frame.scroll_y - bottom_frame.max_scroll).abs() < 1e-3);
                let neg_frame = build_layout(w, h, page, -120.0, &session, lang);
                assert_eq!(neg_frame.scroll_y, 0.0);
                let nan_frame = build_layout(w, h, page, f32::NAN, &session, lang);
                assert_eq!(nan_frame.scroll_y, 0.0);
            }
        }
    }
}

#[test]
fn hit_test_respects_scroll_clip_and_footer_priority() {
    let session = SettingsSession::new(sample_config(), sample_external());
    let top = build_layout(640.0, 460.0, SettingsPage::AppearanceBackup, 0.0, &session, UiLang::EnUs);
    assert!(top.max_scroll > 50.0);

    // 滚动到底部后，顶部 Theme 控件离开视口，不可命中
    let theme_id = SettingsHitId::Theme(ThemeChoice::Auto);
    let bottom = build_layout(
        640.0,
        460.0,
        SettingsPage::AppearanceBackup,
        top.max_scroll,
        &session,
        UiLang::EnUs,
    );
    let (offscreen_rect, true) = bottom.control_rect(&theme_id).expect("theme rect") else {
        panic!("theme must be in content");
    };
    assert!(offscreen_rect.y + offscreen_rect.h <= bottom.content_clip_rect.y);
    assert!(bottom
        .hit_test(offscreen_rect.x + 4.0, offscreen_rect.y + 4.0)
        .is_none());

    // 底部 Cancel 按钮始终优先命中，禁用 Apply 按钮阻断穿透返回 None
    let cancel = bottom
        .footer_buttons
        .iter()
        .find(|b| b.id == SettingsHitId::FooterCancel)
        .expect("cancel");
    let hit = bottom.hit_test(cancel.rect.x + 10.0, cancel.rect.y + 10.0);
    assert_eq!(
        hit.map(|h| (h.id, h.region)),
        Some((SettingsHitId::FooterCancel, HitRegion::Footer))
    );

    let apply = bottom
        .footer_buttons
        .iter()
        .find(|b| b.id == SettingsHitId::FooterApply)
        .expect("apply");
    assert!(!apply.enabled);
    assert!(bottom
        .hit_test(apply.rect.x + 10.0, apply.rect.y + 10.0)
        .is_none());

    // 键盘 Tab 环绕与滚动防遮挡
    let mut kb = SettingsSession::new(sample_config(), sample_external());
    let first = handle_key(&mut kb, &top, SettingsKey::Tab);
    assert!(first.is_empty());
    assert_eq!(kb.focused_id, top.focus_order.first().cloned());
    let _ = handle_key(&mut kb, &top, SettingsKey::ShiftTab);
    assert_eq!(kb.focused_id, top.focus_order.last().cloned());
}

#[test]
fn bilingual_texts_are_non_empty_and_english_is_cjk_clean() {
    for lang in [UiLang::ZhCn, UiLang::EnUs] {
        let table = settings_texts(lang);
        for (idx, s) in table.all().iter().enumerate() {
            assert!(!s.trim().is_empty(), "empty text lang={lang:?} idx={idx}");
        }
    }
    let en = settings_texts(UiLang::EnUs);
    let whitelist = [en.p3_lang_zh];
    assert_eq!(en.p3_lang_zh, "中文");
    for (idx, s) in en.all().iter().enumerate() {
        if whitelist.contains(s) {
            continue;
        }
        assert!(
            !contains_cjk_or_fullwidth(s),
            "unexpected CJK/fullwidth in EnUs idx={idx}: {s:?}"
        );
    }
    let formatted = [
        custom_trigger_zone_note([0.10, 0.90], UiLang::EnUs),
        custom_hover_delay_note(140, UiLang::EnUs),
        custom_live_interval_note(650, UiLang::EnUs),
        custom_source_note("desktop+uwp", UiLang::EnUs),
        hotkey_status_note("Alt+Z", true, UiLang::EnUs),
        missing_paths_badge(0, UiLang::EnUs),
        missing_paths_badge(1, UiLang::EnUs),
        missing_paths_badge(3, UiLang::EnUs),
        texts::recent_launches_badge(0, UiLang::EnUs),
        texts::recent_launches_badge(1, UiLang::EnUs),
        texts::recent_launches_badge(5, UiLang::EnUs),
        texts::custom_shortcut_subtitle(r"C:\Apps\chrome.exe", Some("--profile=Work"), Some(r"D:\Work"), UiLang::EnUs),
        format_ms_value(0, UiLang::EnUs),
        format_ms_value(350, UiLang::EnUs),
    ];
    for s in formatted {
        assert!(!s.trim().is_empty());
        assert!(!contains_cjk_or_fullwidth(&s), "unexpected CJK in {s:?}");
    }
}

#[test]
fn solid_theme_tokens_are_opaque_and_meet_wcag_contrast() {
    for theme in [SettingsTheme::light(), SettingsTheme::dark()] {
        for c in theme.all_colors() {
            assert_eq!(c.a, 1.0, "settings theme must stay pure opaque solid");
        }
        for bg in [
            theme.window_bg,
            theme.sidebar_bg,
            theme.card_bg,
            theme.footer_bg,
        ] {
            let primary_cr = theme.text_primary.contrast_ratio(bg);
            let secondary_cr = theme.text_secondary.contrast_ratio(bg);
            assert!(primary_cr >= 4.5, "primary contrast {primary_cr:.2} is_light={}", theme.is_light);
            assert!(secondary_cr >= 4.5, "secondary contrast {secondary_cr:.2} is_light={}", theme.is_light);
        }
        assert!(theme.text_on_accent.contrast_ratio(theme.accent) >= 4.5);
        assert!(theme.text_on_danger.contrast_ratio(theme.danger) >= 4.5);
        assert!(theme.focus_ring.contrast_ratio(theme.card_bg) >= 3.0);
    }
    assert_eq!(SettingsTheme::for_mode(true), SettingsTheme::light());
    assert_eq!(SettingsTheme::for_mode(false), SettingsTheme::dark());
    let arr = SettingsTheme::light().accent.to_array();
    assert_eq!(arr[3], 1.0);
}

#[test]
fn partial_clip_keyboard_activation_and_scroll_helpers() {
    let mut session = SettingsSession::new(sample_config(), sample_external());
    assert_eq!(SettingsPage::TriggerQuiet.index(), 0);
    assert_eq!(SettingsPage::ContentShortcuts.index(), 1);
    assert_eq!(SettingsPage::AppearanceBackup.index(), 2);
    assert_eq!(session.ui_lang(), UiLang::ZhCn);

    let mut next_ext = sample_external();
    next_ext.system_lang = UiLang::EnUs;
    session.update_external(next_ext);
    assert_eq!(session.ui_lang(), UiLang::EnUs);

    let top = build_layout(640.0, 460.0, SettingsPage::AppearanceBackup, 0.0, &session, UiLang::EnUs);
    let _ = session.dispatch(SettingsAction::ScrollBy {
        delta_y: 80.0,
        max_scroll: top.max_scroll,
    });
    assert_eq!(session.scroll_y, 80.0);
    let _ = session.dispatch(SettingsAction::SetScrollY {
        scroll_y: f32::INFINITY,
        max_scroll: top.max_scroll,
    });
    assert_eq!(session.scroll_y, 0.0);
    session.scroll_y = 9999.0;
    session.clamp_scroll_to(top.max_scroll);
    assert_eq!(session.scroll_y, top.max_scroll);

    // 精确制造一个被内容区上边缘半裁剪的可见控件，验证仅可命中视口内部分
    let theme_id = SettingsHitId::Theme(ThemeChoice::Auto);
    let (r0, true) = top.control_rect(&theme_id).expect("theme rect") else {
        panic!("expected content rect");
    };
    let half_scroll = r0.y + r0.h * 0.5;
    let partial = build_layout(640.0, 460.0, SettingsPage::AppearanceBackup, half_scroll, &session, UiLang::EnUs);
    let (clipped, true) = partial.control_rect(&theme_id).expect("partial theme rect") else {
        panic!("expected content rect");
    };
    assert!(clipped.y < partial.content_clip_rect.y);
    assert!(clipped.y + clipped.h > partial.content_clip_rect.y);
    assert!(partial.hit_test(clipped.x + 6.0, partial.content_clip_rect.y - 2.0).is_none());
    let hit = partial.hit_test(clipped.x + 6.0, partial.content_clip_rect.y + 4.0);
    assert_eq!(hit.as_ref().map(|h| &h.id), Some(&theme_id));
    if let Some(h) = hit {
        assert!(h.rect.y >= partial.content_clip_rect.y);
    }

    // 键盘移动焦点到底部备份导出按钮时应自动滚动避开底部固定栏，并支持 Enter 激活、Esc 撤销预览
    let mut kb = SettingsSession::new(sample_config(), sample_external());
    let export_id = SettingsHitId::BackupExport;
    let scrolled_y = top.scroll_to_keep_visible(&export_id, 0.0);
    assert!(scrolled_y > 0.0);
    let scrolled_frame = build_layout(640.0, 460.0, SettingsPage::AppearanceBackup, scrolled_y, &kb, UiLang::EnUs);
    let (exp_rect, true) = scrolled_frame.control_rect(&export_id).expect("export rect") else {
        panic!("expected content rect");
    };
    assert!(exp_rect.y + exp_rect.h <= scrolled_frame.content_clip_rect.y + scrolled_frame.content_clip_rect.h);

    let _ = kb.dispatch(SettingsAction::SetFocus(Some(export_id)));
    let exp_effects = handle_key(&mut kb, &scrolled_frame, SettingsKey::Enter);
    assert!(matches!(exp_effects.as_slice(), [SettingsEffect::RequestExportBackup]));

    let _ = kb.dispatch(SettingsAction::SetFocus(Some(SettingsHitId::Theme(ThemeChoice::Dark))));
    let _ = handle_key(&mut kb, &scrolled_frame, SettingsKey::Space);
    assert!(kb.can_preview());
    let _ = kb.dispatch(SettingsAction::ClickPreview);
    assert!(kb.is_previewing());
    let _ = handle_key(&mut kb, &scrolled_frame, SettingsKey::Down);
    let _ = handle_key(&mut kb, &scrolled_frame, SettingsKey::Up);
    let esc_effects = handle_key(&mut kb, &scrolled_frame, SettingsKey::Escape);
    assert_eq!(esc_effects.len(), 2);
    assert!(matches!(&esc_effects[0], SettingsEffect::RevertPreview(_)));
    assert!(matches!(&esc_effects[1], SettingsEffect::CloseWindow));
}

#[test]
fn needs_app_rescan_only_for_icon_source_and_override_changes() {
    let base = sample_config();
    assert!(!needs_app_rescan(&base, &base));

    // 纯外观、玻璃、触发区、松手缓冲、黑名单、空桌面时钟、省电、语言、热键、侧边变更不应触发重扫。
    let mut no_rescan = base.clone();
    no_rescan.appearance.theme = "light".to_string();
    no_rescan.appearance.glass_density = "minimal".to_string();
    no_rescan.appearance.glass_reflection = "subtle".to_string();
    no_rescan.appearance.rail_scrub_bubble = true;
    no_rescan.appearance.follow_wallpaper_accent = true;
    no_rescan.appearance.desktop_ambient = true;
    no_rescan.appearance.ambient_clock_only = true;
    no_rescan.appearance.ambient_clock_format = "12h".to_string();
    no_rescan.appearance.live_backdrop_refresh = true;
    no_rescan.appearance.live_backdrop_interval_ms = 500;
    no_rescan.appearance.auto_power_saver = false;
    no_rescan.appearance.language = "en-US".to_string();
    no_rescan.edge.side = "right".to_string();
    no_rescan.edge.primary_monitor_only = true;
    no_rescan.edge.vertical_range = [0.28, 0.72];
    no_rescan.edge.hover_delay_ms = 180;
    no_rescan.edge.release_guard_ms = 600;
    no_rescan.edge.ignore_fullscreen = false;
    no_rescan.edge.fullscreen_blacklist.push("mpv.exe".to_string());
    no_rescan.edge.hotkey = "Ctrl+Shift+Space".to_string();
    no_rescan.edge.hotkey_enabled = Some(true);
    assert!(!needs_app_rescan(&base, &no_rescan));

    // 图标风格/规范化、应用来源、UWP、排除词、隐藏名单、自定义快捷方式、收藏、文件夹与覆写（含别名/自选图标）均需重扫。
    let mut cases: Vec<(&str, AppConfig)> = Vec::new();
    let mut c = base.clone();
    c.appearance.icon_style = "squircle".to_string();
    cases.push(("icon_style", c));

    let mut c = base.clone();
    c.appearance.normalize_icons = false;
    cases.push(("normalize_icons", c));

    let mut c = base.clone();
    c.filters.source = "apps".to_string();
    cases.push(("filters.source", c));

    let mut c = base.clone();
    c.filters.include_uwp = false;
    cases.push(("filters.include_uwp", c));

    let mut c = base.clone();
    c.filters.exclude_keywords.push("Setup".to_string());
    cases.push(("filters.exclude_keywords", c));

    let mut c = base.clone();
    c.filters.hidden_apps.push("Notepad".to_string());
    cases.push(("filters.hidden_apps", c));

    let mut c = base.clone();
    c.custom_apps.push(CustomAppConfig {
        name: "Added".to_string(),
        path: "C:\\Tools\\added.exe".to_string(),
        ..Default::default()
    });
    cases.push(("custom_apps", c));

    let mut c = base.clone();
    c.favorites.apps.push("Code".to_string());
    cases.push(("favorites", c));

    let mut c = base.clone();
    c.folders.push(crate::core::config::FolderConfig {
        name: "Dev".to_string(),
        kind: "group".to_string(),
        ..Default::default()
    });
    cases.push(("folders", c));

    let mut c = base.clone();
    c.set_app_aliases("Code", &["editor".to_string()]);
    cases.push(("overrides.aliases", c));

    let mut c = base.clone();
    c.clear_app_custom_icon("WeChat");
    cases.push(("overrides.custom_icon", c));

    for (label, changed) in cases {
        assert!(
            needs_app_rescan(&base, &changed),
            "expected rescan for {label}"
        );
    }
}

#[test]
fn sync_from_external_config_resets_dirty_and_preview_while_update_external_keeps_draft() {
    let mut session = SettingsSession::new(sample_config(), sample_external());
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::Theme(
        ThemeChoice::Dark,
    )));
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::SideRight));
    assert!(session.is_dirty());
    assert!(session.can_preview());
    let _ = session.dispatch(SettingsAction::ClickPreview);
    assert!(session.is_previewing());

    // 切换开机自启只调 update_external，必须保留未保存草稿与预览状态。
    let mut autostart_ext = sample_external();
    autostart_ext.autostart_enabled = true;
    session.update_external(autostart_ext);
    assert!(session.external.autostart_enabled);
    assert!(session.is_dirty());
    assert!(session.is_previewing());
    assert_eq!(session.draft.edge.side, "right");
    assert_eq!(session.draft.appearance.theme, "dark");

    // 外部导入/修复成功后调 sync_from_external_config：baseline 更新、previewed 归零；
    // 外部已改动字段（含冲突的 theme）以外部为准，未冲突的草稿（edge.side = right）得以保留。
    let mut imported = sample_config();
    imported.appearance.theme = "light".to_string();
    imported.appearance.language = "en-US".to_string();
    imported.edge.hotkey = "Ctrl+K".to_string();
    let mut imported_ext = sample_external();
    imported_ext.hotkey_label = "Ctrl+K".to_string();
    imported_ext.hotkey_conflict = false;
    imported_ext.missing_path_count = 0;
    imported_ext.missing_custom_paths.clear();

    session.sync_from_external_config(imported.clone(), imported_ext);
    assert!(session.is_dirty());
    assert!(!session.is_previewing());
    assert!(!session.is_preview_stale());
    assert!(config_eq(&session.baseline, &imported));
    assert_eq!(session.draft.appearance.theme, "light");
    assert_eq!(session.draft.appearance.language, "en-US");
    assert_eq!(session.draft.edge.hotkey, "Ctrl+K");
    assert_eq!(session.draft.edge.side, "right");
    assert_eq!(session.external.hotkey_label, "Ctrl+K");
    assert!(!session.external.hotkey_conflict);
    assert_eq!(session.external.missing_path_count, 0);
    assert_eq!(session.ui_lang(), UiLang::EnUs);
    assert_eq!(session.footer_status(), FooterStatus::Dirty);
}

#[test]
fn external_sync_during_preview_converges_baseline_and_never_reverts_to_old_preview() {
    let original = sample_config();
    let mut session = SettingsSession::new(original.clone(), sample_external());
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::Theme(
        ThemeChoice::Light,
    )));
    let _ = session.dispatch(SettingsAction::ClickPreview);
    assert!(session.is_previewing());
    assert_eq!(session.baseline.appearance.theme, original.appearance.theme);
    assert_eq!(session.draft.appearance.theme, "light");

    // 预览期间发生外部旁路写盘（如托盘/右键/重排保存），基线收敛到新配置且清空 previewed；
    // 未冲突的草稿 theme=light 在新基线上保留。
    let mut saved_external = original.clone();
    saved_external.edge.side = "right".to_string();
    saved_external.favorites.apps.push("Code".to_string());
    session.sync_from_external_config(saved_external.clone(), sample_external());

    assert!(!session.is_previewing());
    assert!(session.is_dirty());
    assert!(config_eq(&session.baseline, &saved_external));
    assert_eq!(session.draft.edge.side, "right");
    assert_eq!(session.draft.favorites.apps, saved_external.favorites.apps);
    assert_eq!(session.draft.appearance.theme, "light");

    // 此后关闭窗口不得再发射携带旧预览或旧基线的 RevertPreview，只发 CloseWindow。
    let close_effects = session.dispatch(SettingsAction::RequestClose);
    assert!(matches!(close_effects.as_slice(), [SettingsEffect::CloseWindow]));

    // 若用户继续在新基线上修改视觉并再次预览，取消时应还原到最新 saved_external，而非旧 original/light。
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::Theme(
        ThemeChoice::Dark,
    )));
    let _ = session.dispatch(SettingsAction::ClickPreview);
    let cancel_effects = session.dispatch(SettingsAction::ClickCancel);
    assert_eq!(cancel_effects.len(), 2);
    match &cancel_effects[0] {
        SettingsEffect::RevertPreview(reverted) => {
            assert!(config_eq(reverted, &saved_external));
        }
        other => panic!("expected RevertPreview, got {other:?}"),
    }
    assert!(matches!(&cancel_effects[1], SettingsEffect::CloseWindow));
}

#[test]
fn switch_to_running_toggle_updates_draft_without_rescan_or_preview_and_lays_out_cleanly() {
    let mut session = SettingsSession::new(sample_config(), sample_external());
    assert!(!session.draft.edge.switch_to_running);

    let effects = session.dispatch(SettingsAction::ClickControl(
        SettingsHitId::SwitchToRunningToggle,
    ));
    assert!(effects.is_empty());
    assert!(session.draft.edge.switch_to_running);
    assert!(!session.baseline.edge.switch_to_running);
    assert!(session.is_dirty());
    assert!(!session.can_preview());
    assert!(!needs_app_rescan(&session.baseline, &session.draft));

    for (w, h) in [(640.0, 460.0), (760.0, 580.0)] {
        for lang in [UiLang::ZhCn, UiLang::EnUs] {
            let frame = build_layout(w, h, SettingsPage::ContentShortcuts, 0.0, &session, lang);
            let (rect, in_content) = frame
                .control_rect(&SettingsHitId::SwitchToRunningToggle)
                .expect("SwitchToRunningToggle rect");
            assert!(in_content);
            assert_rect_valid(rect, "SwitchToRunningToggle");
            // 验证与页面 2 首个分组卡片内各行顺序排列无纵向重叠。
            let rows = &frame.sections[0].rows;
            assert_eq!(rows.len(), 3);
            for pair in rows.windows(2) {
                assert!(
                    pair[0].rect.y + pair[0].rect.h <= pair[1].rect.y + 0.01,
                    "page 2 source/launch rows overlap at {w}x{h} {lang:?}"
                );
            }
        }
    }
    assert!(
        !settings_texts(UiLang::EnUs)
            .p2_switch_running_title
            .chars()
            .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
    );
    assert!(
        !settings_texts(UiLang::EnUs)
            .p2_switch_running_desc
            .chars()
            .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
    );
}

#[test]
fn hidden_apps_section_supports_empty_restore_all_cancel_and_rescan() {
    // 空列表展示空态说明且不提供全部恢复按钮
    let empty_session = SettingsSession::new(AppConfig::default(), sample_external());
    for lang in [UiLang::ZhCn, UiLang::EnUs] {
        let frame = build_layout(760.0, 580.0, SettingsPage::ContentShortcuts, 0.0, &empty_session, lang);
        let t = settings_texts(lang);
        let sec = frame
            .sections
            .iter()
            .find(|s| s.title == t.p2_sec_hidden)
            .expect("hidden section");
        assert!(sec.header_action.is_none());
        assert_eq!(sec.rows.len(), 1);
        assert!(matches!(
            sec.rows[0].kind,
            SettingsControlKind::EmptyHint { text } if text == t.p2_hidden_empty
        ));
    }

    // 非空列表逐项展示恢复按钮与头部全部恢复动作
    let mut cfg = sample_config();
    cfg.filters.hidden_apps = vec!["Notepad".to_string(), "Paint".to_string(), "Calc".to_string()];
    let mut session = SettingsSession::new(cfg.clone(), sample_external());
    let frame = build_layout(760.0, 580.0, SettingsPage::ContentShortcuts, 0.0, &session, UiLang::ZhCn);
    let t = settings_texts(UiLang::ZhCn);
    let sec = frame
        .sections
        .iter()
        .find(|s| s.title == t.p2_sec_hidden)
        .expect("hidden section");
    assert_eq!(
        sec.header_action.as_ref().map(|a| a.id.clone()),
        Some(SettingsHitId::HiddenAppRestoreAll)
    );
    assert_eq!(sec.rows.len(), 3);
    assert!(frame.focus_order.contains(&SettingsHitId::HiddenAppRestoreAll));
    assert!(frame.focus_order.contains(&SettingsHitId::HiddenAppRestore(0)));

    // 越界索引安全忽略
    assert!(session
        .dispatch(SettingsAction::ClickControl(SettingsHitId::HiddenAppRestore(99)))
        .is_empty());
    assert_eq!(session.draft.filters.hidden_apps.len(), 3);

    // 单项恢复仅修改 draft，触发 needs_app_rescan，取消无损还原
    assert!(session
        .dispatch(SettingsAction::ClickControl(SettingsHitId::HiddenAppRestore(1)))
        .is_empty());
    assert_eq!(session.draft.filters.hidden_apps, vec!["Notepad", "Calc"]);
    assert_eq!(session.baseline.filters.hidden_apps.len(), 3);
    assert!(session.is_dirty());
    assert!(needs_app_rescan(&session.baseline, &session.draft));

    let cancel = session.dispatch(SettingsAction::ClickCancel);
    assert!(matches!(cancel.as_slice(), [SettingsEffect::CloseWindow]));
    assert_eq!(session.draft.filters.hidden_apps, cfg.filters.hidden_apps);
    assert!(!session.is_dirty());

    // 键盘激活全部恢复清空 draft.filters.hidden_apps
    let _ = session.dispatch(SettingsAction::SetFocus(Some(SettingsHitId::HiddenAppRestoreAll)));
    assert!(handle_key(&mut session, &frame, SettingsKey::Space).is_empty());
    assert!(session.draft.filters.hidden_apps.is_empty());
    assert_eq!(session.baseline.filters.hidden_apps.len(), 3);
    assert!(needs_app_rescan(&session.baseline, &session.draft));
}

#[test]
fn folders_section_renders_directory_missing_and_group_rows_and_emits_add_folder() {
    use crate::core::config::FolderConfig;

    // 空列表仍保留「添加文件夹…」入口
    let empty_session = SettingsSession::new(AppConfig::default(), sample_external());
    let empty_frame = build_layout(
        760.0,
        580.0,
        SettingsPage::ContentShortcuts,
        0.0,
        &empty_session,
        UiLang::EnUs,
    );
    let t_en = settings_texts(UiLang::EnUs);
    let empty_sec = empty_frame
        .sections
        .iter()
        .find(|s| s.title == t_en.p2_sec_folders)
        .expect("folders section");
    assert_eq!(
        empty_sec.header_action.as_ref().map(|a| a.id.clone()),
        Some(SettingsHitId::AddFolder)
    );
    assert!(matches!(
        empty_sec.rows[0].kind,
        SettingsControlKind::EmptyHint { text } if text == t_en.p2_folders_empty
    ));
    assert!(!contains_cjk_or_fullwidth(&texts::app_group_member_count_note(1, UiLang::EnUs)));
    assert!(!contains_cjk_or_fullwidth(&texts::app_group_member_count_note(3, UiLang::EnUs)));

    // 混合目录型（含缺失标记）与虚拟应用分组
    let mut cfg = sample_config();
    cfg.folders = vec![
        FolderConfig {
            name: "Tools".to_string(),
            kind: "directory".to_string(),
            path: Some("C:\\Tools".to_string()),
            ..Default::default()
        },
        FolderConfig {
            name: "MissingDir".to_string(),
            kind: "directory".to_string(),
            path: Some("D:\\Gone\\Folder ".to_string()),
            ..Default::default()
        },
        FolderConfig {
            name: "Daily".to_string(),
            kind: "app_group".to_string(),
            app_names: vec!["Code".to_string(), "Terminal".to_string()],
            ..Default::default()
        },
    ];
    let mut ext = sample_external();
    ext.missing_folder_paths.insert("d:\\gone\\folder".to_string());
    let mut session = SettingsSession::new(cfg, ext);

    for lang in [UiLang::ZhCn, UiLang::EnUs] {
        let frame = build_layout(640.0, 460.0, SettingsPage::ContentShortcuts, 0.0, &session, lang);
        let t = settings_texts(lang);
        let sec = frame
            .sections
            .iter()
            .find(|s| s.title == t.p2_sec_folders)
            .expect("folders section");
        assert_eq!(sec.rows.len(), 3);
        match &sec.rows[0].kind {
            SettingsControlKind::ListEntryRow { title, subtitle, badge, badge_warning, .. } => {
                assert_eq!(title, "Tools");
                assert_eq!(subtitle, "C:\\Tools");
                assert!(badge.is_none());
                assert!(!badge_warning);
            }
            other => panic!("expected ListEntryRow, got {other:?}"),
        }
        match &sec.rows[1].kind {
            SettingsControlKind::ListEntryRow { title, badge, badge_warning, .. } => {
                assert_eq!(title, "MissingDir");
                assert_eq!(badge.as_deref(), Some(t.p2_folder_missing));
                assert!(*badge_warning);
            }
            other => panic!("expected ListEntryRow, got {other:?}"),
        }
        match &sec.rows[2].kind {
            SettingsControlKind::ListEntryRow { title, subtitle, badge, badge_warning, .. } => {
                assert_eq!(title, "Daily");
                assert_eq!(subtitle, &texts::app_group_member_count_note(2, lang));
                assert!(badge.is_none());
                assert!(!badge_warning);
            }
            other => panic!("expected ListEntryRow, got {other:?}"),
        }
        assert!(frame.focus_order.contains(&SettingsHitId::AddFolder));
        assert!(frame.focus_order.contains(&SettingsHitId::FolderRemove(2)));
        for pair in sec.rows.windows(2) {
            assert!(rect_intersect(pair[0].rect, pair[1].rect).is_none());
        }
    }

    // 键盘激活添加文件夹发出 RequestAddFolder
    let frame = build_layout(760.0, 580.0, SettingsPage::ContentShortcuts, 0.0, &session, UiLang::ZhCn);
    let _ = session.dispatch(SettingsAction::SetFocus(Some(SettingsHitId::AddFolder)));
    let add_effects = handle_key(&mut session, &frame, SettingsKey::Enter);
    assert!(matches!(add_effects.as_slice(), [SettingsEffect::RequestAddFolder]));

    // 越界移除安全忽略，正常移除仅改 draft 并触发 needs_app_rescan
    assert!(session
        .dispatch(SettingsAction::ClickControl(SettingsHitId::FolderRemove(99)))
        .is_empty());
    assert_eq!(session.draft.folders.len(), 3);
    assert!(session
        .dispatch(SettingsAction::ClickControl(SettingsHitId::FolderRemove(1)))
        .is_empty());
    assert_eq!(session.draft.folders.len(), 2);
    assert_eq!(session.baseline.folders.len(), 3);
    assert!(needs_app_rescan(&session.baseline, &session.draft));
}

#[test]
fn oklch_accent_sync_keeps_neutrals_and_enforces_wcag_aa_across_extreme_hues() {
    for is_light in [true, false] {
        let base = SettingsTheme::for_mode(is_light);
        assert_eq!(SettingsTheme::for_mode_with_accent(is_light, None), base);
        for gray in [[0, 0, 0], [128, 128, 128], [255, 255, 255], [100, 102, 101]] {
            assert_eq!(
                SettingsTheme::for_mode_with_accent(is_light, Some(gray)),
                base,
                "low-chroma {gray:?} must fall back (is_light={is_light})"
            );
        }

        let samples: [(&str, [u8; 3]); 8] = [
            ("#FFFF00", [0xFF, 0xFF, 0x00]),
            ("#00FFFF", [0x00, 0xFF, 0xFF]),
            ("#FF0000", [0xFF, 0x00, 0x00]),
            ("#00FF00", [0x00, 0xFF, 0x00]),
            ("#0000FF", [0x00, 0x00, 0xFF]),
            ("#220833", [0x22, 0x08, 0x33]),
            ("#FF6A00", [0xFF, 0x6A, 0x00]),
            ("#FF88CC", [0xFF, 0x88, 0xCC]),
        ];
        for (hex, rgb) in samples {
            let th = SettingsTheme::for_mode_with_accent(is_light, Some(rgb));
            for c in th.all_colors() {
                assert_eq!(c.a, 1.0, "{hex} is_light={is_light} must stay opaque");
                assert!(c.r.is_finite() && c.g.is_finite() && c.b.is_finite());
            }
            // 中性表面色与语义警示色绝对不变
            assert_eq!(th.window_bg, base.window_bg);
            assert_eq!(th.sidebar_bg, base.sidebar_bg);
            assert_eq!(th.sidebar_border, base.sidebar_border);
            assert_eq!(th.nav_hover, base.nav_hover);
            assert_eq!(th.card_bg, base.card_bg);
            assert_eq!(th.card_border, base.card_border);
            assert_eq!(th.divider, base.divider);
            assert_eq!(th.footer_bg, base.footer_bg);
            assert_eq!(th.footer_border, base.footer_border);
            assert_eq!(th.text_primary, base.text_primary);
            assert_eq!(th.text_secondary, base.text_secondary);
            assert_eq!(th.text_disabled, base.text_disabled);
            assert_eq!(th.text_on_danger, base.text_on_danger);
            assert_eq!(th.control_bg, base.control_bg);
            assert_eq!(th.control_hover, base.control_hover);
            assert_eq!(th.control_border, base.control_border);
            assert_eq!(th.control_disabled_bg, base.control_disabled_bg);
            assert_eq!(th.control_disabled_border, base.control_disabled_border);
            assert_eq!(th.toggle_off_track, base.toggle_off_track);
            assert_eq!(th.toggle_off_border, base.toggle_off_border);
            assert_eq!(th.toggle_off_knob, base.toggle_off_knob);
            assert_eq!(th.danger, base.danger);
            assert_eq!(th.danger_soft, base.danger_soft);
            assert_eq!(th.warning, base.warning);
            assert_eq!(th.warning_soft, base.warning_soft);
            assert_eq!(th.scroll_track, base.scroll_track);
            assert_eq!(th.scroll_thumb, base.scroll_thumb);

            // 派生联动关系与 WCAG 4.5:1 硬约束
            assert_ne!(th.accent_hover, th.accent, "{hex} hover must differ from accent");
            assert_eq!(th.nav_indicator, th.accent);
            assert_eq!(th.toggle_on_track, th.accent);
            assert_eq!(th.toggle_on_knob, th.text_on_accent);
            assert!(
                th.accent.contrast_ratio(th.text_on_accent) >= 4.5,
                "{hex} is_light={is_light} accent vs text_on_accent"
            );
            assert!(
                th.accent_hover.contrast_ratio(th.text_on_accent) >= 4.5,
                "{hex} is_light={is_light} accent_hover vs text_on_accent"
            );
            assert!(
                th.accent.contrast_ratio(th.card_bg) >= 4.5,
                "{hex} is_light={is_light} accent vs card_bg"
            );
            assert!(
                th.accent.contrast_ratio(th.sidebar_bg) >= 4.5,
                "{hex} is_light={is_light} accent vs sidebar_bg"
            );
            assert!(
                th.toggle_on_track.contrast_ratio(th.toggle_on_knob) >= 4.5,
                "{hex} is_light={is_light} toggle_on_track vs toggle_on_knob"
            );
            assert!(
                th.focus_ring.contrast_ratio(th.card_bg) >= 4.5,
                "{hex} is_light={is_light} focus_ring vs card_bg"
            );
            assert!(
                th.text_primary.contrast_ratio(th.nav_active) >= 7.0,
                "{hex} is_light={is_light} text_primary vs nav_active"
            );
            assert!(
                th.text_primary.contrast_ratio(th.accent_soft) >= 7.0,
                "{hex} is_light={is_light} text_primary vs accent_soft"
            );
        }
    }
}

#[test]
fn invalid_external_uri_custom_shortcut_shows_warning_badge() {
    let cfg = AppConfig {
        custom_apps: vec![CustomAppConfig {
            name: "Bad Link".to_string(),
            path: "file:///C:/a".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let session = SettingsSession::new(cfg, SettingsExternalState::default());
    for lang in [UiLang::ZhCn, UiLang::EnUs] {
        let t = settings_texts(lang);
        let frame = build_layout(
            760.0,
            600.0,
            SettingsPage::ContentShortcuts,
            0.0,
            &session,
            lang,
        );
        let sec = frame
            .sections
            .iter()
            .find(|s| s.title == t.p2_sec_custom)
            .expect("custom shortcuts section");
        match &sec.rows[0].kind {
            SettingsControlKind::ListEntryRow {
                badge,
                badge_warning,
                ..
            } => {
                assert_eq!(badge.as_deref(), Some(t.p2_path_missing));
                assert!(*badge_warning);
            }
            other => panic!("expected ListEntryRow, got {other:?}"),
        }
    }
}

#[test]
fn custom_shortcuts_v2_and_portable_mode_display_and_draft_isolation() {
    let cfg = AppConfig {
        custom_apps: vec![
            CustomAppConfig {
                name: "Chrome Work".to_string(),
                path: r"C:\Apps\chrome.exe".to_string(),
                args: Some("--profile-directory=Work".to_string()),
                working_dir: Some(r"D:\Work".to_string()),
                run_as_admin: false,
            },
            CustomAppConfig {
                name: "Admin Tool".to_string(),
                path: r"C:\Tools\admin.exe".to_string(),
                args: None,
                working_dir: None,
                run_as_admin: true,
            },
            CustomAppConfig {
                name: "Missing Admin".to_string(),
                path: r"D:\Gone\tool.exe".to_string(),
                args: Some("--flag".to_string()),
                working_dir: None,
                run_as_admin: true,
            },
            CustomAppConfig {
                name: "Store Calc".to_string(),
                path: r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".to_string(),
                args: None,
                working_dir: None,
                run_as_admin: false,
            },
        ],
        ..Default::default()
    };
    let mut ext = SettingsExternalState::default();
    ext.missing_custom_paths
        .insert(r"d:\gone\tool.exe".to_string());
    let mut session = SettingsSession::new(cfg, ext);

    for lang in [UiLang::ZhCn, UiLang::EnUs] {
        let t = settings_texts(lang);
        let frame = build_layout(
            760.0,
            600.0,
            SettingsPage::ContentShortcuts,
            0.0,
            &session,
            lang,
        );
        let sec = frame
            .sections
            .iter()
            .find(|s| s.title == t.p2_sec_custom)
            .expect("custom shortcuts section");
        assert_eq!(sec.rows.len(), 5);

        // 第 0 条：带参数+目录、未提权 -> OK 角标 + 副标题含参数/目录 + 参数/目录/清目录/管理员/移除 5 键零重叠且留在卡片内
        match &sec.rows[0].kind {
            SettingsControlKind::ListEntryRow {
                subtitle,
                badge,
                badge_warning,
                actions,
                ..
            } => {
                assert!(subtitle.contains(r"C:\Apps\chrome.exe"));
                assert!(subtitle.contains("--profile-directory=Work"));
                assert!(subtitle.contains(r"D:\Work"));
                assert_eq!(badge.as_deref(), Some(t.p2_path_ok));
                assert!(!badge_warning);
                assert_eq!(actions.len(), 5);
                assert_eq!(actions[0].id, SettingsHitId::CustomShortcutEditArgs(0));
                assert_eq!(actions[0].label, t.p2_custom_args);
                assert_eq!(actions[1].id, SettingsHitId::CustomShortcutSetWorkingDir(0));
                assert_eq!(actions[1].label, t.p2_custom_dir);
                assert_eq!(actions[2].id, SettingsHitId::CustomShortcutClearWorkingDir(0));
                assert_eq!(actions[2].label, t.p2_custom_clear_dir);
                assert_eq!(actions[3].id, SettingsHitId::CustomShortcutToggleAdmin(0));
                assert_eq!(actions[3].label, t.p2_run_as_admin_off);
                assert_eq!(actions[3].tone, ButtonTone::Secondary);
                assert_eq!(actions[4].id, SettingsHitId::CustomShortcutRemove(0));
                for pair in actions.windows(2) {
                    assert!(
                        pair[0].rect.x + pair[0].rect.w < pair[1].rect.x,
                        "custom shortcut buttons overlapped in {lang:?}"
                    );
                }
                for act in actions {
                    assert!(act.rect.x >= sec.card_rect.x + 14.0 - 0.01);
                    assert!(
                        act.rect.x + act.rect.w
                            <= sec.card_rect.x + sec.card_rect.w - 14.0 + 0.01
                    );
                }
            }
            other => panic!("expected ListEntryRow, got {other:?}"),
        }

        // 第 1 条：有效且默认提权、无工作目录 -> 管理员角标 + 参数/目录/取消提权/移除 4 键（不显示清目录）
        match &sec.rows[1].kind {
            SettingsControlKind::ListEntryRow {
                badge,
                badge_warning,
                actions,
                ..
            } => {
                assert_eq!(badge.as_deref(), Some(t.p2_badge_admin));
                assert!(!badge_warning);
                assert_eq!(actions.len(), 4);
                assert_eq!(actions[2].id, SettingsHitId::CustomShortcutToggleAdmin(1));
                assert_eq!(actions[2].label, t.p2_run_as_admin_on);
            }
            other => panic!("expected ListEntryRow, got {other:?}"),
        }

        // 最小窗口宽度 640 DIP 下，5 键依然零重叠且完全留在卡片内
        let compact = build_layout(
            640.0,
            600.0,
            SettingsPage::ContentShortcuts,
            0.0,
            &session,
            lang,
        );
        let compact_sec = compact
            .sections
            .iter()
            .find(|s| s.title == t.p2_sec_custom)
            .expect("compact custom section");
        if let SettingsControlKind::ListEntryRow { actions, .. } = &compact_sec.rows[0].kind {
            assert_eq!(actions.len(), 5);
            for pair in actions.windows(2) {
                assert!(pair[0].rect.x + pair[0].rect.w < pair[1].rect.x);
            }
            for act in actions {
                assert!(act.rect.x >= compact_sec.card_rect.x + 14.0 - 0.01);
                assert!(
                    act.rect.x + act.rect.w
                        <= compact_sec.card_rect.x + compact_sec.card_rect.w - 14.0 + 0.01
                );
            }
        }

        // 第 2 条：路径失效且开启提权 -> 路径失效警告角标优先于管理员角标
        match &sec.rows[2].kind {
            SettingsControlKind::ListEntryRow {
                badge,
                badge_warning,
                ..
            } => {
                assert_eq!(badge.as_deref(), Some(t.p2_path_missing));
                assert!(*badge_warning);
            }
            other => panic!("expected ListEntryRow, got {other:?}"),
        }

        // 第 3 条：UWP 不支持提权 -> 仅保留移除按钮
        match &sec.rows[3].kind {
            SettingsControlKind::ListEntryRow { actions, .. } => {
                assert_eq!(actions.len(), 1);
                assert_eq!(actions[0].id, SettingsHitId::CustomShortcutRemove(3));
            }
            other => panic!("expected ListEntryRow, got {other:?}"),
        }
    }

    // 编辑参数与选择工作目录发出宿主副作用；UWP 与越界安全忽略
    let eff_args = session.dispatch(SettingsAction::ClickControl(
        SettingsHitId::CustomShortcutEditArgs(0),
    ));
    assert!(matches!(
        eff_args.as_slice(),
        [SettingsEffect::RequestEditCustomArgs(0)]
    ));
    let eff_dir = session.dispatch(SettingsAction::ClickControl(
        SettingsHitId::CustomShortcutSetWorkingDir(0),
    ));
    assert!(matches!(
        eff_dir.as_slice(),
        [SettingsEffect::RequestPickCustomWorkingDir(0)]
    ));
    assert!(session
        .dispatch(SettingsAction::ClickControl(
            SettingsHitId::CustomShortcutEditArgs(3)
        ))
        .is_empty());
    assert!(session
        .dispatch(SettingsAction::ClickControl(
            SettingsHitId::CustomShortcutSetWorkingDir(99)
        ))
        .is_empty());

    // 清除工作目录仅修改 draft（保护 baseline），标记脏但不触发预览
    assert!(session
        .dispatch(SettingsAction::ClickControl(
            SettingsHitId::CustomShortcutClearWorkingDir(0)
        ))
        .is_empty());
    assert_eq!(session.draft.custom_apps[0].working_dir, None);
    assert_eq!(
        session.baseline.custom_apps[0].working_dir.as_deref(),
        Some(r"D:\Work")
    );
    assert!(session.is_dirty());
    assert!(!session.can_preview());
    assert!(needs_app_rescan(&session.baseline, &session.draft));

    // 点击切换管理员仅改 draft（不改 baseline）、不触发视觉预览、但触发 needs_app_rescan
    assert!(session
        .dispatch(SettingsAction::ClickControl(
            SettingsHitId::CustomShortcutToggleAdmin(0)
        ))
        .is_empty());
    assert!(session.draft.custom_apps[0].run_as_admin);
    assert!(!session.baseline.custom_apps[0].run_as_admin);
    assert!(session.is_dirty());
    assert!(!session.can_preview());
    assert!(needs_app_rescan(&session.baseline, &session.draft));

    // UWP 与越界索引点击安全忽略
    assert!(session
        .dispatch(SettingsAction::ClickControl(
            SettingsHitId::CustomShortcutToggleAdmin(3)
        ))
        .is_empty());
    assert!(!session.draft.custom_apps[3].run_as_admin);
    assert!(session
        .dispatch(SettingsAction::ClickControl(
            SettingsHitId::CustomShortcutToggleAdmin(99)
        ))
        .is_empty());

    // 第 3 页备份卡片：portable_mode=false 无提示；portable_mode=true 显示便携模式只读提示且布局零重叠
    for lang in [UiLang::ZhCn, UiLang::EnUs] {
        let t = settings_texts(lang);
        session.external.portable_mode = false;
        let frame_std = build_layout(
            760.0,
            600.0,
            SettingsPage::AppearanceBackup,
            0.0,
            &session,
            lang,
        );
        let backup_std = frame_std
            .sections
            .iter()
            .find(|s| s.title == t.p3_sec_backup)
            .expect("backup section std");
        assert!(backup_std.rows[0].note.is_none());

        session.external.portable_mode = true;
        let frame_port = build_layout(
            620.0,
            600.0,
            SettingsPage::AppearanceBackup,
            0.0,
            &session,
            lang,
        );
        let backup_port = frame_port
            .sections
            .iter()
            .find(|s| s.title == t.p3_sec_backup)
            .expect("backup section portable");
        assert_eq!(
            backup_port.rows[0].note.as_deref(),
            Some(t.p3_backup_portable_note)
        );
        assert!(backup_port.rows[0].rect.h > backup_std.rows[0].rect.h);
        for (label, rect) in collect_all_rects(&frame_port) {
            assert_rect_valid(rect, &label);
        }
    }
}

#[test]
fn page3_list_density_control_previews_without_rescan_and_reverts_on_cancel() {
    use super::state::visual_config_diff;
    use crate::core::config::ListDensity;

    let mut session = SettingsSession::new(AppConfig::default(), SettingsExternalState::default());

    // 1. 第 3 页「视觉与玻璃」卡片紧随图标风格后展示 2 选 1 列表密度分段控件，双语文案零 CJK 污染 EnUs
    for lang in [UiLang::ZhCn, UiLang::EnUs] {
        let t = settings_texts(lang);
        if lang == UiLang::EnUs {
            for copy in [
                t.p3_list_density_title,
                t.p3_list_density_desc,
                t.p3_list_density_cozy,
                t.p3_list_density_compact,
            ] {
                assert!(!contains_cjk_or_fullwidth(copy), "EnUs CJK leak: {copy}");
            }
        }
        for width in [760.0, 620.0] {
            let frame = build_layout(
                width,
                600.0,
                SettingsPage::AppearanceBackup,
                0.0,
                &session,
                lang,
            );
            let visual = frame
                .sections
                .iter()
                .find(|s| s.title == t.p3_sec_visual)
                .expect("visual section");
            let icon_idx = visual
                .rows
                .iter()
                .position(|r| r.label == t.p3_icon_style_title)
                .expect("icon style row");
            let density_row = &visual.rows[icon_idx + 1];
            assert_eq!(density_row.label, t.p3_list_density_title);
            assert_eq!(density_row.description, Some(t.p3_list_density_desc));
            match &density_row.kind {
                SettingsControlKind::SegmentedChoice {
                    options,
                    selected_index,
                } => {
                    assert_eq!(options.len(), 2);
                    assert_eq!(options[0].id, SettingsHitId::ListDensity(ListDensity::Cozy));
                    assert_eq!(options[0].label, t.p3_list_density_cozy);
                    assert_eq!(
                        options[1].id,
                        SettingsHitId::ListDensity(ListDensity::Compact)
                    );
                    assert_eq!(options[1].label, t.p3_list_density_compact);
                    assert_eq!(*selected_index, Some(0));
                }
                other => panic!("expected SegmentedChoice, got {other:?}"),
            }
            for (label, rect) in collect_all_rects(&frame) {
                assert_rect_valid(rect, &label);
            }
        }
    }

    // 2. 点击切换 Compact：仅修改 draft、触发可预览视觉差异、零重扫
    let effects = session.dispatch(SettingsAction::ClickControl(SettingsHitId::ListDensity(
        ListDensity::Compact,
    )));
    assert!(effects.is_empty());
    assert_eq!(session.draft.resolved_list_density(), ListDensity::Compact);
    assert_eq!(session.baseline.resolved_list_density(), ListDensity::Cozy);
    assert!(session.is_dirty());
    assert!(visual_config_diff(&session.baseline, &session.draft));
    assert!(session.can_preview());
    assert!(!needs_app_rescan(&session.baseline, &session.draft));

    // 3. 预览与取消闭环：预览发出 Compact 快照，取消发出 RevertPreview 并无损还原 Cozy 基线
    let preview_effects = session.dispatch(SettingsAction::ClickPreview);
    assert!(matches!(
        preview_effects.as_slice(),
        [SettingsEffect::PreviewConfig(cfg)] if cfg.resolved_list_density() == ListDensity::Compact
    ));
    assert!(session.is_previewing());

    let cancel_effects = session.dispatch(SettingsAction::ClickCancel);
    assert_eq!(cancel_effects.len(), 2);
    assert!(matches!(
        &cancel_effects[0],
        SettingsEffect::RevertPreview(cfg) if cfg.resolved_list_density() == ListDensity::Cozy
    ));
    assert!(matches!(&cancel_effects[1], SettingsEffect::CloseWindow));
    assert_eq!(session.draft.resolved_list_density(), ListDensity::Cozy);
    assert!(!session.is_dirty());
    assert!(!session.is_previewing());
}

#[test]
fn page2_recent_launches_clear_and_page3_ambient_position_preview_lifecycle() {
    use super::state::visual_config_diff;
    use crate::core::ambient_clock::AmbientPosition;

    let mut ext = SettingsExternalState::default();
    let mut session = SettingsSession::new(AppConfig::default(), ext.clone());

    // 1. 第 2 页底部卡片在 0 条记录时禁用「清空记录」，点击不触发副作用
    for lang in [UiLang::ZhCn, UiLang::EnUs] {
        let t = settings_texts(lang);
        let frame = build_layout(760.0, 600.0, SettingsPage::ContentShortcuts, 0.0, &session, lang);
        let health = frame.sections.iter().find(|s| s.title == t.p2_sec_health).expect("health section");
        let recent_row = health.rows.iter().find(|r| r.label == t.p2_recent_title).expect("recent row");
        assert_eq!(recent_row.note.as_deref(), Some(texts::recent_launches_badge(0, lang).as_str()));
        match &recent_row.kind {
            SettingsControlKind::ActionButton { id, tone, enabled, .. } => {
                assert_eq!(*id, SettingsHitId::ClearRecentLaunches);
                assert_eq!(*tone, ButtonTone::Danger);
                assert!(!*enabled);
            }
            other => panic!("expected ActionButton, got {other:?}"),
        }
    }
    assert!(session.dispatch(SettingsAction::ClickControl(SettingsHitId::ClearRecentLaunches)).is_empty());

    // 2. 有记录时启用按钮，点击发 RequestClearRecentLaunches 且不污染 draft；外部清零保留未保存草稿
    ext.recent_launch_count = 3;
    session.update_external(ext.clone());
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::AmbientPosition(AmbientPosition::Center)));
    assert_eq!(session.draft.resolved_ambient_position(), AmbientPosition::Center);
    assert_eq!(session.baseline.resolved_ambient_position(), AmbientPosition::Edge);
    let clear_eff = session.dispatch(SettingsAction::ClickControl(SettingsHitId::ClearRecentLaunches));
    assert!(matches!(clear_eff.as_slice(), [SettingsEffect::RequestClearRecentLaunches]));
    ext.recent_launch_count = 0;
    session.update_external(ext);
    assert_eq!(session.draft.resolved_ambient_position(), AmbientPosition::Center);
    assert_eq!(texts::recent_launches_badge(1, UiLang::EnUs), "1 item (hashed)");
    assert_eq!(texts::recent_launches_badge(3, UiLang::ZhCn), "已记录 3 项（仅哈希）");

    // 3. 第 3 页空桌面卡片含 3 选 1 欣赏态位置控件，支持实时预览、零重扫与取消无损还原
    for lang in [UiLang::ZhCn, UiLang::EnUs] {
        let t = settings_texts(lang);
        for width in [760.0, 620.0] {
            let frame = build_layout(width, 600.0, SettingsPage::AppearanceBackup, 0.0, &session, lang);
            let amb = frame.sections.iter().find(|s| s.title == t.p3_sec_ambient).expect("ambient section");
            let pos_row = amb.rows.iter().find(|r| r.label == t.p3_ambient_pos_title).expect("ambient pos row");
            match &pos_row.kind {
                SettingsControlKind::SegmentedChoice { options, selected_index } => {
                    assert_eq!(options.len(), 3);
                    assert_eq!(options[0].id, SettingsHitId::AmbientPosition(AmbientPosition::Edge));
                    assert_eq!(options[1].id, SettingsHitId::AmbientPosition(AmbientPosition::Center));
                    assert_eq!(options[2].id, SettingsHitId::AmbientPosition(AmbientPosition::Opposite));
                    assert_eq!(*selected_index, Some(1));
                }
                other => panic!("expected SegmentedChoice, got {other:?}"),
            }
            for (label, rect) in collect_all_rects(&frame) {
                assert_rect_valid(rect, &label);
            }
        }
    }
    assert!(visual_config_diff(&session.baseline, &session.draft));
    assert!(session.can_preview());
    assert!(!needs_app_rescan(&session.baseline, &session.draft));
    let preview = session.dispatch(SettingsAction::ClickPreview);
    assert!(matches!(
        preview.as_slice(),
        [SettingsEffect::PreviewConfig(cfg)] if cfg.resolved_ambient_position() == AmbientPosition::Center
    ));
    let cancel = session.dispatch(SettingsAction::ClickCancel);
    assert!(matches!(
        cancel.as_slice(),
        [SettingsEffect::RevertPreview(cfg), SettingsEffect::CloseWindow]
            if cfg.resolved_ambient_position() == AmbientPosition::Edge
    ));
    assert_eq!(session.draft.resolved_ambient_position(), AmbientPosition::Edge);
    let _ = session.dispatch(SettingsAction::ClickControl(SettingsHitId::AmbientPosition(AmbientPosition::Opposite)));
    assert_eq!(session.draft.appearance.ambient_position, "opposite");
}

#[test]
fn page3_data_and_logs_dir_buttons_emit_host_effects_without_dirtying_draft() {
    let mut session = SettingsSession::new(AppConfig::default(), SettingsExternalState::default());

    for lang in [UiLang::ZhCn, UiLang::EnUs] {
        let t = settings_texts(lang);
        if lang == UiLang::EnUs {
            for copy in [
                t.p3_dirs_title,
                t.p3_dirs_desc,
                t.p3_open_data_dir,
                t.p3_open_logs_dir,
            ] {
                assert!(!contains_cjk_or_fullwidth(copy), "EnUs CJK leak: {copy}");
            }
        }
        for width in [760.0, 620.0] {
            let frame = build_layout(
                width,
                600.0,
                SettingsPage::AppearanceBackup,
                0.0,
                &session,
                lang,
            );
            let backup = frame
                .sections
                .iter()
                .find(|s| s.title == t.p3_sec_backup)
                .expect("backup section");
            let dirs_row = backup
                .rows
                .iter()
                .find(|r| r.label == t.p3_dirs_title)
                .expect("data & logs dir row");
            assert_eq!(dirs_row.description, Some(t.p3_dirs_desc));
            match &dirs_row.kind {
                SettingsControlKind::ActionGroup { buttons } => {
                    assert_eq!(buttons.len(), 2);
                    assert_eq!(buttons[0].id, SettingsHitId::OpenDataDir);
                    assert_eq!(buttons[0].label, t.p3_open_data_dir);
                    assert!(buttons[0].enabled);
                    assert_eq!(buttons[1].id, SettingsHitId::OpenLogsDir);
                    assert_eq!(buttons[1].label, t.p3_open_logs_dir);
                    assert!(buttons[1].enabled);
                }
                other => panic!("expected ActionGroup, got {other:?}"),
            }
            for (label, rect) in collect_all_rects(&frame) {
                assert_rect_valid(rect, &label);
            }
        }
    }

    let eff_data = session.dispatch(SettingsAction::ClickControl(SettingsHitId::OpenDataDir));
    assert!(matches!(eff_data.as_slice(), [SettingsEffect::RequestOpenDataDir]));
    let eff_logs = session.dispatch(SettingsAction::ClickControl(SettingsHitId::OpenLogsDir));
    assert!(matches!(eff_logs.as_slice(), [SettingsEffect::RequestOpenLogsDir]));
    assert!(!session.is_dirty());
}

#[test]
fn narrow_640_five_button_custom_row_stacks_without_overlap() {
    let mut cfg = AppConfig::default();
    cfg.custom_apps.push(CustomAppConfig {
        name: "PowerTool".to_string(),
        path: r"C:\Tools\power.exe".to_string(),
        args: Some("--fast".to_string()),
        working_dir: Some(r"C:\Work".to_string()),
        run_as_admin: true,
    });
    let session = SettingsSession::new(cfg, SettingsExternalState::default());
    for lang in [UiLang::ZhCn, UiLang::EnUs] {
        let frame = build_layout(640.0, 520.0, SettingsPage::ContentShortcuts, 0.0, &session, lang);
        let custom_sec = &frame.sections[1];
        let row = &custom_sec.rows[0];
        let SettingsControlKind::ListEntryRow { actions, subtitle, .. } = &row.kind else {
            panic!("expected ListEntryRow");
        };
        assert_eq!(actions.len(), 5, "lang={lang:?} should have 5 custom shortcut buttons");
        let text_h = if subtitle.is_empty() { 34.0 } else { 50.0 };
        let card_left = custom_sec.card_rect.x + 14.0 - 0.01;
        let card_right = custom_sec.card_rect.x + custom_sec.card_rect.w - 14.0 + 0.01;
        for act in actions {
            assert!(act.rect.x >= card_left, "lang={lang:?} act={act:?} overflows left");
            assert!(act.rect.x + act.rect.w <= card_right, "lang={lang:?} act={act:?} overflows right");
            assert!(act.rect.y >= row.rect.y + text_h, "lang={lang:?} button must sit below text");
            assert!(act.rect.y + act.rect.h <= row.rect.y + row.rect.h + 0.01);
        }
        for pair in actions.windows(2) {
            assert!(rect_intersect(pair[0].rect, pair[1].rect).is_none(), "lang={lang:?} button overlap");
            assert!(pair[0].rect.x + pair[0].rect.w <= pair[1].rect.x + 0.01);
        }
    }
}

#[test]
fn visual_preview_excludes_non_visual_draft_changes() {
    let baseline = AppConfig::default();
    let mut session = SettingsSession::new(baseline.clone(), SettingsExternalState::default());

    // 同时修改非视觉字段与纯视觉字段
    session.draft.edge.side = "left".to_string();
    session.draft.edge.hover_delay_ms = 999;
    session.draft.filters.include_uwp = !baseline.filters.include_uwp;
    session.draft.favorites.apps.push("FakeApp".to_string());
    session.draft.appearance.auto_power_saver = !baseline.appearance.auto_power_saver;
    session.draft.appearance.language = "en-US".to_string();
    session.draft.appearance.theme = "light".to_string();
    session.draft.appearance.glass_density = "crystal".to_string();
    session.draft.appearance.ambient_position = "center".to_string();

    let built = super::state::build_visual_preview_config(&session.baseline, &session.draft);
    assert_eq!(built.appearance.theme, "light");
    assert_eq!(built.appearance.glass_density, "crystal");
    assert_eq!(built.appearance.ambient_position, "center");
    assert_eq!(built.edge.side, baseline.edge.side);
    assert_eq!(built.edge.hover_delay_ms, baseline.edge.hover_delay_ms);
    assert_eq!(built.filters.include_uwp, baseline.filters.include_uwp);
    assert_eq!(built.favorites.apps, baseline.favorites.apps);
    assert_eq!(
        built.appearance.auto_power_saver,
        baseline.appearance.auto_power_saver
    );
    assert_eq!(built.appearance.language, baseline.appearance.language);

    let effects = session.dispatch(SettingsAction::ClickPreview);
    match effects.as_slice() {
        [SettingsEffect::PreviewConfig(cfg)] => {
            assert_eq!(cfg.appearance.theme, "light");
            assert_eq!(cfg.edge.hover_delay_ms, baseline.edge.hover_delay_ms);
            assert_eq!(cfg.favorites.apps, baseline.favorites.apps);
        }
        other => panic!("expected single PreviewConfig effect, got {other:?}"),
    }
    assert!(session.is_previewing());
    assert!(!session.is_preview_stale());
}

#[test]
fn sync_from_external_config_three_way_merge_preserves_unconflicted_draft() {
    let baseline = AppConfig::default();
    let mut session = SettingsSession::new(baseline.clone(), SettingsExternalState::default());

    // 用户在第 1 页改了触发延迟与玻璃密度（尚未保存）
    session.draft.edge.hover_delay_ms = 420;
    session.draft.appearance.glass_density = "minimal".to_string();
    // 同时也改了 theme，稍后模拟外部也改了 theme（冲突应以外部为准）
    session.draft.appearance.theme = "light".to_string();

    // 外部（如托盘/子编辑器）改了语言、新增了别名、并把 theme 改成 dark
    let mut live_cfg = baseline.clone();
    live_cfg.appearance.language = "en-US".to_string();
    live_cfg.appearance.theme = "dark".to_string();
    live_cfg.set_app_aliases("WeChat", &["wx".to_string()]);

    session.sync_from_external_config(live_cfg.clone(), SettingsExternalState::default());

    assert_eq!(session.baseline.appearance.language, "en-US");
    assert_eq!(session.baseline.appearance.theme, "dark");
    assert!(!session.is_previewing());

    // 未冲突的草稿保留
    assert_eq!(session.draft.edge.hover_delay_ms, 420);
    assert_eq!(session.draft.appearance.glass_density, "minimal");
    // 外部改动的字段（含冲突字段）以最新外部配置为准
    assert_eq!(session.draft.appearance.language, "en-US");
    assert_eq!(session.draft.appearance.theme, "dark");
    assert_eq!(session.draft.app_aliases("WeChat"), vec!["wx".to_string()]);
    assert!(session.is_dirty());
}

#[test]
fn narrow_and_default_widths_keep_trigger_zone_and_sidebar_labels_untruncated() {
    let session = SettingsSession::new(sample_config(), sample_external());
    for (w, h) in [(760.0, 580.0), (640.0, 520.0)] {
        for lang in [UiLang::ZhCn, UiLang::EnUs] {
            let frame = build_layout(w, h, SettingsPage::TriggerQuiet, 0.0, &session, lang);
            for (name, rect) in collect_all_rects(&frame) {
                assert_rect_valid(rect, &format!("{w}x{h} {lang:?} {name}"));
            }
            for pair in frame.nav_items.windows(2) {
                assert!(rect_intersect(pair[0].rect, pair[1].rect).is_none());
            }
            if w <= 640.0 {
                assert_eq!(frame.nav_items.len(), 3);
                for nav in &frame.nav_items {
                    // painter.rs uses left=12.0, right=4.0 => net width = nav.rect.w - 16.0
                    let net_text_w = nav.rect.w - 16.0;
                    assert!(
                        net_text_w >= 148.0,
                        "{w}x{h} {lang:?} nav '{}' net_text_w={net_text_w:.1} < 148.0",
                        nav.label
                    );
                }
                assert!(frame.nav_items.iter().any(|n| n.label == settings_texts(UiLang::EnUs).nav_appearance_backup || lang != UiLang::EnUs));
            }
            let zone_row = frame.sections[0]
                .rows
                .iter()
                .find(|r| matches!(&r.kind, SettingsControlKind::SegmentedChoice { options, .. } if options.iter().any(|o| matches!(o.id, SettingsHitId::TriggerZone(_)))))
                .expect("TriggerZone segmented row");
            let SettingsControlKind::SegmentedChoice { options, .. } = &zone_row.kind else {
                unreachable!();
            };
            assert_eq!(options.len(), 2);
            for opt in options {
                let need_w = super::pages::btn_width_for(opt.label);
                assert!(
                    opt.rect.w + 0.01 >= need_w,
                    "{w}x{h} {lang:?} opt '{}' w={:.1} < need={need_w:.1}",
                    opt.label,
                    opt.rect.w
                );
            }
            assert!(rect_intersect(options[0].rect, options[1].rect).is_none());
        }
    }
}

#[test]
fn page3_music_toggles_render_disable_cascade_preview_and_dirty_check() {
    use super::state::{config_eq, visual_config_diff};

    let mut cfg = sample_config();
    cfg.music.enabled = true;
    cfg.music.spectrum_enabled = true;
    let mut session = SettingsSession::new(cfg.clone(), sample_external());
    assert!(!session.is_dirty());
    assert!(config_eq(&session.baseline, &session.draft));

    // 双语渲染与默认启用状态校验
    for lang in [UiLang::ZhCn, UiLang::EnUs] {
        let t = settings_texts(lang);
        let frame = build_layout(760.0, 900.0, SettingsPage::AppearanceBackup, 0.0, &session, lang);
        let vis = frame
            .sections
            .iter()
            .find(|s| s.title == t.p3_sec_visual)
            .expect("visual section");
        let music_row = vis
            .rows
            .iter()
            .find(|r| r.label == t.p3_music_enabled_title)
            .expect("music enabled row");
        let spec_row = vis
            .rows
            .iter()
            .find(|r| r.label == t.p3_music_spectrum_title)
            .expect("music spectrum row");
        assert!(music_row.enabled);
        assert!(spec_row.enabled);
        assert!(frame.focus_order.contains(&SettingsHitId::MusicEnabledToggle));
        assert!(frame.focus_order.contains(&SettingsHitId::MusicSpectrumToggle));
    }

    // 单独切换频谱开关：dirty、visual_config_diff、预览与取消还原均正确生效
    assert!(session.dispatch(SettingsAction::ClickControl(SettingsHitId::MusicSpectrumToggle)).is_empty());
    assert!(!session.draft.music.spectrum_enabled);
    assert!(session.is_dirty());
    assert!(!config_eq(&session.baseline, &session.draft));
    assert!(visual_config_diff(&session.baseline, &session.draft));
    let effects = session.dispatch(SettingsAction::ClickPreview);
    match effects.as_slice() {
        [SettingsEffect::PreviewConfig(preview)] => {
            assert!(preview.music.enabled);
            assert!(!preview.music.spectrum_enabled);
        }
        other => panic!("expected PreviewConfig, got {other:?}"),
    }

    // 关闭总开关后：从属频谱开关置灰禁用，不可聚焦、不可命中、点击不改写状态
    assert!(session.dispatch(SettingsAction::ClickControl(SettingsHitId::MusicEnabledToggle)).is_empty());
    assert!(!session.draft.music.enabled);
    let disabled_frame = build_layout(760.0, 1200.0, SettingsPage::AppearanceBackup, 0.0, &session, UiLang::ZhCn);
    let vis = disabled_frame
        .sections
        .iter()
        .find(|s| s.title == settings_texts(UiLang::ZhCn).p3_sec_visual)
        .expect("visual section");
    let spec_row = vis
        .rows
        .iter()
        .find(|r| r.label == settings_texts(UiLang::ZhCn).p3_music_spectrum_title)
        .expect("music spectrum row");
    assert!(!spec_row.enabled);
    assert!(!disabled_frame.focus_order.contains(&SettingsHitId::MusicSpectrumToggle));
    let (spec_rect, _) = disabled_frame
        .control_rect(&SettingsHitId::MusicSpectrumToggle)
        .expect("spec control rect");
    assert!(disabled_frame
        .hit_test(spec_rect.x + spec_rect.w * 0.5, spec_rect.y + spec_rect.h * 0.5)
        .is_none());
    let prev_spec = session.draft.music.spectrum_enabled;
    assert!(session.dispatch(SettingsAction::ClickControl(SettingsHitId::MusicSpectrumToggle)).is_empty());
    assert_eq!(session.draft.music.spectrum_enabled, prev_spec);

    // 取消后撤销预览并无损恢复基线
    let cancel_effects = session.dispatch(SettingsAction::ClickCancel);
    assert!(matches!(cancel_effects.as_slice(), [SettingsEffect::RevertPreview(_), SettingsEffect::CloseWindow]));
    assert!(config_eq(&session.baseline, &session.draft));
    assert!(session.draft.music.enabled && session.draft.music.spectrum_enabled);
}

#[test]
fn page3_live_backdrop_five_segments_fit_narrow_640_without_overlap() {
    let mut cfg = sample_config();
    cfg.appearance.live_backdrop_refresh = true;
    cfg.appearance.live_backdrop_interval_ms = 200;
    let session = SettingsSession::new(cfg, sample_external());
    for lang in [UiLang::ZhCn, UiLang::EnUs] {
        let t = settings_texts(lang);
        let frame = build_layout(640.0, 520.0, SettingsPage::AppearanceBackup, 0.0, &session, lang);
        let runtime = frame
            .sections
            .iter()
            .find(|s| s.title == t.p3_sec_runtime)
            .expect("runtime section");
        let live_row = runtime
            .rows
            .iter()
            .find(|r| r.label == t.p3_live_title)
            .expect("live backdrop row");
        let SettingsControlKind::SegmentedChoice { options, selected_index } = &live_row.kind else {
            panic!("expected SegmentedChoice for live backdrop row");
        };
        assert_eq!(options.len(), 5);
        assert_eq!(*selected_index, Some(4));
        let expected_labels = [t.p3_live_off, t.p3_live_eco, t.p3_live_standard, t.p3_live_fast, t.p3_live_ultra];
        for (opt, lbl) in options.iter().zip(expected_labels) {
            assert_eq!(opt.label, lbl);
            assert!(opt.rect.w >= 46.0, "option {lbl:?} too narrow: {}", opt.rect.w);
            assert!(opt.rect.x >= runtime.card_rect.x && opt.rect.x + opt.rect.w <= runtime.card_rect.x + runtime.card_rect.w);
        }
        for pair in options.windows(2) {
            assert!(rect_intersect(pair[0].rect, pair[1].rect).is_none());
        }
    }
}

#[test]
fn page3_version_updates_card_bilingual_layout_and_primary_button_state_machine() {
    use crate::core::settings_ui::texts::update_status_note;
    use crate::core::updater::{FallbackReason, SemVer, UpdateErrorKind, UpdateStatus};
    use super::state::{build_visual_preview_config, merge_external_config_preserving_draft};

    let version = SemVer::new(1, 8, 0);
    let mut session = SettingsSession::new(sample_config(), sample_external());
    let toggle_before = session.draft.updates.auto_check;
    let effects = session.dispatch(SettingsAction::ClickControl(
        SettingsHitId::UpdateAutoCheckToggle,
    ));
    assert!(effects.is_empty());
    assert_eq!(session.draft.updates.auto_check, !toggle_before);
    assert_eq!(session.baseline.updates.auto_check, toggle_before);
    assert!(session.is_dirty());
    assert!(!needs_app_rescan(&session.baseline, &session.draft));
    assert!(!session.can_preview(), "updates.auto_check 不是视觉预览项");

    // 状态矩阵：主操作钮标签/启用态与点击副作用严格对应。
    let cases = [
        (
            UpdateStatus::Idle,
            SettingsHitId::CheckUpdates,
            true,
            false,
        ),
        (
            UpdateStatus::Checking { manual: true },
            SettingsHitId::CheckUpdates,
            false,
            false,
        ),
        (
            UpdateStatus::Downloading {
                version,
                progress_pct: Some(45),
            },
            SettingsHitId::CheckUpdates,
            false,
            false,
        ),
        (
            UpdateStatus::Verifying { version },
            SettingsHitId::CheckUpdates,
            false,
            false,
        ),
        (
            UpdateStatus::Restarting { version },
            SettingsHitId::CheckUpdates,
            false,
            false,
        ),
        (
            UpdateStatus::UpToDate {
                current: version,
                latest: version
            },
            SettingsHitId::CheckUpdates,
            true,
            false,
        ),
        (
            UpdateStatus::Failed {
                kind: UpdateErrorKind::Network,
            },
            SettingsHitId::CheckUpdates,
            true,
            false,
        ),
        (
            UpdateStatus::Available { version },
            SettingsHitId::ApplyUpdate,
            true,
            true,
        ),
        (
            UpdateStatus::FallbackDownloaded {
                version,
                zip_path: "C:\\Users\\Alice\\Downloads\\EdgeWave-v1.8.0-windows-x64.zip".to_string(),
                reason: FallbackReason::ReadOnlyDir,
            },
            SettingsHitId::RevealUpdateFile,
            true,
            false,
        ),
    ];

    for (status, want_id, want_enabled, want_apply_ready) in &cases {
        for lang in [UiLang::ZhCn, UiLang::EnUs] {
            let t = settings_texts(lang);
            session.external.update_status = status.clone();
            let frame = build_layout(
                640.0,
                520.0,
                SettingsPage::AppearanceBackup,
                0.0,
                &session,
                lang,
            );
            // 所有矩形有限、非负，卡片/行/按钮之间零重叠且按钮完全留在卡片内。
            for (label, rect) in collect_all_rects(&frame) {
                assert_rect_valid(rect, &format!("640x520 {lang:?} {label}"));
            }
            let s5 = frame
                .sections
                .iter()
                .find(|s| s.title == t.p3_sec_updates)
                .expect("版本与更新卡片必须存在");
            assert_eq!(s5.rows.len(), 2);
            assert!(rect_intersect(s5.rows[0].rect, s5.rows[1].rect).is_none());
            let auto = &s5.rows[0];
            assert_eq!(auto.label, t.p3_updates_auto_title);
            match &auto.kind {
                SettingsControlKind::ToggleSwitch { id, checked, .. } => {
                    assert_eq!(id, &SettingsHitId::UpdateAutoCheckToggle);
                    assert_eq!(*checked, session.draft.updates.auto_check);
                }
                other => panic!("auto check row must be toggle, got {other:?}"),
            }
            let version_row = &s5.rows[1];
            assert_eq!(version_row.label, t.p3_updates_version_title);
            assert_eq!(
                version_row.description,
                Some(match lang {
                    UiLang::ZhCn => concat!("当前版本 v", env!("CARGO_PKG_VERSION")),
                    UiLang::EnUs => concat!("Current version v", env!("CARGO_PKG_VERSION")),
                })
            );
            assert_eq!(
                version_row.note.as_deref(),
                Some(update_status_note(status, lang).as_str())
            );
            let SettingsControlKind::ActionGroup { buttons } = &version_row.kind else {
                panic!("version row must be ActionGroup");
            };
            assert_eq!(buttons.len(), 2);
            assert!(rect_intersect(buttons[0].rect, buttons[1].rect).is_none());
            for b in buttons {
                assert!(b.rect.x >= s5.card_rect.x);
                assert!(
                    b.rect.x + b.rect.w <= s5.card_rect.x + s5.card_rect.w + 0.01,
                    "button {:?} overflows card at 640x520",
                    b.label
                );
            }
            assert_eq!(buttons[0].id, *want_id);
            assert_eq!(buttons[0].enabled, *want_enabled);
            assert_eq!(buttons[0].tone, ButtonTone::Primary);
            assert_eq!(buttons[1].id, SettingsHitId::OpenReleasesPage);
            assert_eq!(buttons[1].tone, ButtonTone::Secondary);
            assert!(buttons[1].enabled);

            // 滚到底部使卡片 5 进入 640×520 视口后验证命中测试：禁用主钮阻断命中防重入。
            let bottom = build_layout(
                640.0,
                520.0,
                SettingsPage::AppearanceBackup,
                frame.max_scroll,
                &session,
                lang,
            );
            let bottom_s5 = bottom
                .sections
                .iter()
                .find(|s| s.title == t.p3_sec_updates)
                .expect("底部滚动帧版本与更新卡片");
            let SettingsControlKind::ActionGroup {
                buttons: bottom_buttons,
            } = &bottom_s5.rows[1].kind
            else {
                panic!("version row must be ActionGroup in scrolled frame");
            };
            let primary_rect = bottom_buttons[0].rect;
            let frame_hit = bottom
                .hit_test(
                    primary_rect.x + primary_rect.w * 0.5,
                    primary_rect.y + primary_rect.h * 0.5,
                );
            if *want_enabled {
                assert_eq!(frame_hit.map(|h| h.id), Some((*want_id).clone()));
            } else {
                assert!(frame_hit.is_none(), "busy primary button must be non-clickable");
            }
            // 主钮点击（状态机独立于布局）只在该状态允许时产出对应副作用。
            let mut probe = session.clone();
            probe.external.update_status = status.clone();
            let effects = probe.dispatch(SettingsAction::ClickControl((*want_id).clone()));
            match want_id {
                SettingsHitId::ApplyUpdate => {
                    assert!(matches!(effects.as_slice(), [SettingsEffect::RequestApplyUpdate]));
                    assert!(*want_apply_ready);
                }
                SettingsHitId::RevealUpdateFile => {
                    assert!(matches!(effects.as_slice(), [SettingsEffect::RequestRevealUpdateFile]));
                }
                SettingsHitId::CheckUpdates => {
                    if *want_enabled {
                        assert!(matches!(effects.as_slice(), [SettingsEffect::RequestCheckUpdates]));
                    } else {
                        assert!(effects.is_empty());
                    }
                }
                _ => {}
            }
            // 「打开发布页」始终可用且产出白名单打开副作用。
            let open_effects =
                probe.dispatch(SettingsAction::ClickControl(SettingsHitId::OpenReleasesPage));
            assert!(matches!(
                open_effects.as_slice(),
                [SettingsEffect::RequestOpenReleasesPage]
            ));
        }
    }

    // Available 状态外的 ApplyUpdate / FallbackDownloaded 外的 RevealUpdateFile 点击均安全忽略。
    session.external.update_status = UpdateStatus::Idle;
    assert!(session
        .dispatch(SettingsAction::ClickControl(SettingsHitId::ApplyUpdate))
        .is_empty());
    assert!(session
        .dispatch(SettingsAction::ClickControl(SettingsHitId::RevealUpdateFile))
        .is_empty());

    // 三方合并保留未保存的 updates.auto_check 草稿，且不会把它塞进视觉预览配置。
    let base = AppConfig::default();
    let mut draft = base.clone();
    draft.updates.auto_check = true;
    let mut live = base.clone();
    live.edge.side = "right".to_string();
    let merged = merge_external_config_preserving_draft(&base, &draft, &live);
    assert!(merged.updates.auto_check);
    assert_eq!(merged.edge.side, "right");
    let preview = build_visual_preview_config(&base, &draft);
    assert!(!preview.updates.auto_check, "视觉预览不包含 updates 项");
}

#[test]
fn up_to_date_note_distinguishes_equal_and_newer_local_versions() {
    use crate::core::settings_ui::texts::{update_status_note, update_uptodate_toast};
    use crate::core::updater::{SemVer, UpdateStatus};

    let current = SemVer::new(1, 8, 1);
    let older = SemVer::new(1, 7, 1);

    // `current == latest`：保持「当前已是最新版本」的清晰表述。
    let equal = UpdateStatus::UpToDate {
        current,
        latest: current,
    };
    assert_eq!(
        update_status_note(&equal, UiLang::ZhCn),
        "当前已是最新版本 v1.8.1"
    );
    assert_eq!(
        update_status_note(&equal, UiLang::EnUs),
        "You're on the latest version v1.8.1"
    );
    assert_eq!(
        update_uptodate_toast(current, current, UiLang::ZhCn),
        "当前已是最新版本 v1.8.1"
    );
    assert_eq!(
        update_uptodate_toast(current, current, UiLang::EnUs),
        "You're on the latest version v1.8.1"
    );

    // `current > latest`：必须明确区分「当前版本高于线上最新」，不得显示「已是最新」。
    let newer = UpdateStatus::UpToDate {
        current,
        latest: older,
    };
    assert_eq!(
        update_status_note(&newer, UiLang::ZhCn),
        "当前版本 v1.8.1 已高于线上最新 v1.7.1"
    );
    assert_eq!(
        update_status_note(&newer, UiLang::EnUs),
        "Current v1.8.1 is newer than latest release v1.7.1"
    );
    assert_eq!(
        update_uptodate_toast(current, older, UiLang::ZhCn),
        "当前版本 v1.8.1 已高于线上最新 v1.7.1"
    );
    assert_eq!(
        update_uptodate_toast(current, older, UiLang::EnUs),
        "Current v1.8.1 is newer than latest release v1.7.1"
    );
}
