    use super::*;
    use crate::core::model::AppKind;
    use crate::core::pinyin_index;

    fn mock_app(name: &str, fav: bool) -> AppEntry {
        let (letter, full, initials) = pinyin_index::build_index(name);
        AppEntry {
            id: name.to_string(),
            name: name.to_string(),
            kind: AppKind::Shortcut,
            target: format!("C:\\{name}.lnk"),
            letter,
            pinyin_full: full,
            pinyin_initials: initials,
            aliases: Vec::new(),
            icon_path: None,
            is_favorite: fav,
            is_custom: false,
        }
    }

    #[test]
    fn hotkey_parse_and_format_normalizes_order() {
        let hk = HotkeySpec::parse("shift + ctrl + space").expect("valid hotkey");
        assert!(hk.ctrl && hk.shift && !hk.alt && !hk.win);
        assert_eq!(hk.vk, 0x20);
        assert_eq!(hk.display_label(), "Ctrl+Shift+Space");

        let alt_z = HotkeySpec::parse("Alt+z").expect("valid Alt+Z");
        assert_eq!(alt_z.vk, 0x5A);
        assert_eq!(alt_z.display_label(), "Alt+Z");

        assert!(HotkeySpec::parse("").is_none());
        assert!(HotkeySpec::parse("Z").is_none()); // 无修饰键不允许
        assert!(HotkeySpec::parse("Alt+InvalidKey").is_none());
    }

    #[test]
    fn hotkey_from_key_press_ignores_lone_modifiers_and_escape() {
        assert!(HotkeySpec::from_key_press(false, true, false, false, 0x12).is_none()); // Alt 自身
        assert!(HotkeySpec::from_key_press(false, true, false, false, 0x1B).is_none()); // Esc
        assert!(HotkeySpec::from_key_press(false, false, false, false, 0x5A).is_none()); // 无修饰键

        let hk = HotkeySpec::from_key_press(true, true, false, false, 0x4B).expect("Ctrl+Alt+K");
        assert_eq!(hk.display_label(), "Ctrl+Alt+K");
    }

    #[test]
    fn pinyin_and_chinese_search_ranks_accurately() {
        let apps = vec![
            mock_app("微信", true),
            mock_app("网易云音乐", false),
            mock_app("Visual Studio Code", false),
            mock_app("Google Chrome", true),
        ];

        // 拼音首字母匹配：wx -> 微信
        let r1 = filter_apps(&apps, "wx");
        assert_eq!(r1.first().map(|a| a.name.as_str()), Some("微信"));

        // 全拼前缀匹配：wangyi -> 网易云音乐
        let r2 = filter_apps(&apps, "wangyi");
        assert_eq!(r2.first().map(|a| a.name.as_str()), Some("网易云音乐"));

        // 英文首字母缩写：vsc -> Visual Studio Code
        let r3 = filter_apps(&apps, "vsc");
        assert_eq!(r3.first().map(|a| a.name.as_str()), Some("Visual Studio Code"));

        // 中文直接匹配
        let r4 = filter_apps(&apps, "云音");
        assert_eq!(r4.first().map(|a| a.name.as_str()), Some("网易云音乐"));

        // 空查询返回全部
        assert_eq!(filter_apps(&apps, "  ").len(), 4);
    }

    #[test]
    fn multi_token_search_matches_out_of_order_and_mixed_pinyin() {
        let apps = vec![
            mock_app("Visual Studio Code", false),
            mock_app("Google Chrome", false),
            mock_app("微信", false),
            mock_app("网易云音乐", false),
            mock_app("Alpha", false),
        ];

        // 跨词序命中英文应用
        let r1 = filter_apps(&apps, "code visual");
        assert_eq!(
            r1.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            vec!["Visual Studio Code"]
        );

        // 拼音分词命中中文应用
        let r2 = filter_apps(&apps, "wei xin");
        assert_eq!(
            r2.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            vec!["微信"]
        );

        // 中英混拼/跨字段不误命中
        assert!(filter_apps(&apps, "code chrome").is_empty());

        // 中英混合词项匹配
        let r3 = filter_apps(&apps, "微 xin");
        assert_eq!(
            r3.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            vec!["微信"]
        );

        // 单字母 ASCII 不走子序列回退噪点，多字符未出现也不命中
        assert!(filter_apps(&apps, "alpha z").is_empty());
        assert!(filter_apps(&apps, "a z").is_empty());
        // 完整整串前缀仍优先返回
        let r4 = filter_apps(&apps, "visual studio");
        assert_eq!(r4.first().map(|a| a.name.as_str()), Some("Visual Studio Code"));
    }

    #[test]
    fn recent_launches_boost_empty_and_same_tier_queries() {
        let apps = vec![
            mock_app("Code Alpha", true),
            mock_app("Code Beta", false),
            mock_app("Code Gamma", false),
            mock_app("Note One", true),
        ];
        let mut recent = RecentLaunches::default();
        recent.record_launch(&apps[2].target, 200);
        recent.record_launch(&apps[1].target, 500);
        recent.record_launch(&apps[1].target, 550);
        recent.record_launch(&apps[3].target, 400);

        // 空查询：收藏优先，同组内最近启动排前
        let empty = filter_apps_with_recency(&apps, "", &recent);
        assert_eq!(
            empty.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            vec!["Note One", "Code Alpha", "Code Beta", "Code Gamma"]
        );

        // 非空查询：同 tier=1（前缀命中）下最近启动优先，未启动者回退收藏优先与名称长度
        let code = filter_apps_with_recency(&apps, "code", &recent);
        assert_eq!(
            code.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            vec!["Code Beta", "Code Gamma", "Code Alpha"]
        );
    }

    fn mock_app_with_aliases(name: &str, aliases: &[&str]) -> AppEntry {
        let mut app = mock_app(name, false);
        app.aliases = aliases.iter().map(|s| (*s).to_string()).collect();
        app
    }

    #[test]
    fn alias_exact_prefix_and_contains_beat_name_only_tiers() {
        let apps = vec![
            mock_app_with_aliases("腾讯微信", &["wx"]),
            mock_app("WxTool", false),
            mock_app("WPS Office", false),
        ];
        // 别的应用仅名称前缀/包含命中 wx 时，带精确别名 wx 的微信应排在最前（tier 0 优于 tier 1/4）。
        let r = filter_apps(&apps, "wx");
        assert_eq!(r.first().map(|a| a.name.as_str()), Some("腾讯微信"));
    }

    #[test]
    fn alias_chinese_and_pinyin_alias_match_with_own_pinyin_index() {
        let apps = vec![
            mock_app_with_aliases("微信", &["聊天", "weixin-chat"]),
            mock_app("天气", false),
        ];
        // 中文别名直接命中。
        let r1 = filter_apps(&apps, "聊天");
        assert_eq!(r1.first().map(|a| a.name.as_str()), Some("微信"));
        // 中文别名的拼音首字母（聊天 -> lt）命中。
        let r2 = filter_apps(&apps, "lt");
        assert_eq!(r2.first().map(|a| a.name.as_str()), Some("微信"));
        // 英文别名自身前缀命中。
        let r3 = filter_apps(&apps, "weixin-c");
        assert_eq!(r3.first().map(|a| a.name.as_str()), Some("微信"));
        // 中文别名的全拼前缀命中（liaotian）。
        let r4 = filter_apps(&apps, "liaot");
        assert_eq!(r4.first().map(|a| a.name.as_str()), Some("微信"));
    }

    #[test]
    fn alias_participates_in_multi_token_matching_across_name_and_alias() {
        let apps = vec![
            mock_app_with_aliases("微信", &["wechat", "wx"]),
            mock_app("网易云音乐", false),
            mock_app("Visual Studio Code", false),
        ];
        // 两个 token 均落在别名上。
        let r1 = filter_apps(&apps, "we chat");
        assert_eq!(r1.first().map(|a| a.name.as_str()), Some("微信"));
        // token 可以分别跨名称与别名命中。
        let r2 = filter_apps(&apps, "微 wx");
        assert_eq!(r2.first().map(|a| a.name.as_str()), Some("微信"));
        // 无 alias 的应用不受影响。
        let r3 = filter_apps(&apps, "code visual");
        assert_eq!(r3.first().map(|a| a.name.as_str()), Some("Visual Studio Code"));
        assert!(filter_apps(&apps, "wx chrome").is_empty());
    }
