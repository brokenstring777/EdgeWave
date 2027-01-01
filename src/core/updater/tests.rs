use super::*;

const HEX_EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
const HEX_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
const HEX_LONG_SEGMENT: &str =
    "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1";
const HEX_MILLION_A: &str = "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0";

#[test]
fn sha256_matches_fips_180_4_vectors_and_streaming_chunks() {
    assert_eq!(Sha256::digest_hex_lower(b""), HEX_EMPTY);
    assert_eq!(Sha256::digest_hex_lower(b"abc"), HEX_ABC);
    assert_eq!(
        Sha256::digest_hex_lower(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        HEX_LONG_SEGMENT
    );

    let mut million = Sha256::new();
    let block = [b'a'; 1000];
    for _ in 0..1000 {
        million.update(&block);
    }
    assert_eq!(million.finalize_hex_lower(), HEX_MILLION_A);

    // 跨 55/56/63/64/65 字节补位边界：流式分块必须与一次性摘要完全一致。
    for len in [0usize, 1, 55, 56, 57, 63, 64, 65, 119, 127, 128, 129, 1000] {
        let data: Vec<u8> = (0..len).map(|i| (i * 31 + 7) as u8).collect();
        let expected = Sha256::digest_hex_lower(&data);
        let mut streamed = Sha256::new();
        for chunk in data.chunks(7) {
            streamed.update(chunk);
        }
        assert_eq!(streamed.finalize_hex_lower(), expected, "len={len}");
        assert_eq!(expected.len(), 64);
        assert!(expected.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
    }
}

#[test]
fn semver_parses_stable_tags_and_orders_versions() {
    assert_eq!(SemVer::parse_stable("v1.2.3"), Some(SemVer::new(1, 2, 3)));
    assert_eq!(SemVer::parse_stable("V2.0.0"), Some(SemVer::new(2, 0, 0)));
    assert_eq!(SemVer::parse_stable("1.7.1"), Some(SemVer::new(1, 7, 1)));
    assert_eq!(SemVer::parse_stable("  v10.20.30  "), Some(SemVer::new(10, 20, 30)));
    assert_eq!(SemVer::new(1, 8, 0).tag(), "v1.8.0");

    for bad in [
        "", "v", "1", "1.2", "1.2.3.4", "1..3", "1.2.x", "-1.2.3", "1.-2.3",
        "1.2.3-rc.1", "v1.8.0-beta.1", "1.2.3+build.5", "1.2.3 rc1",
    ] {
        assert_eq!(SemVer::parse_stable(bad), None, "should reject {bad:?}");
    }

    // 稳定版升级、同版本、降级。
    let current = SemVer::new(1, 7, 1);
    assert!(SemVer::new(1, 8, 0) > current);
    assert!(SemVer::new(1, 7, 1) == current);
    assert!(!(current > SemVer::new(1, 8, 0)));
    assert!(SemVer::new(2, 0, 0) > current);
    assert!(current > SemVer::new(1, 6, 9));
    assert_eq!(current_version().to_string(), env!("CARGO_PKG_VERSION"));
}

#[test]
fn latest_tag_location_accepts_official_url_relative_and_query() {
    let expected = Ok(SemVer::new(1, 2, 3));
    assert_eq!(
        parse_latest_tag_from_location("https://github.com/brokenstring777/EdgeWave/releases/tag/v1.2.3"),
        expected
    );
    assert_eq!(
        parse_latest_tag_from_location("https://github.com/brokenstring777/EdgeWave/releases/tag/v1.2.3/"),
        expected
    );
    assert_eq!(
        parse_latest_tag_from_location("https://github.com/brokenstring777/EdgeWave/releases/tag/v1.2.3?x=1#frag"),
        expected
    );
    assert_eq!(
        parse_latest_tag_from_location("/brokenstring777/EdgeWave/releases/tag/v1.2.3"),
        expected
    );
    assert_eq!(
        parse_latest_tag_from_location("  https://github.com/brokenstring777/EdgeWave/releases/tag/V1.2.3  "),
        expected
    );

    for bad in [
        "https://github.com/other/EdgeWave/releases/tag/v1.2.3",
        "https://github.com/brokenstring777/EdgeWave/releases/tag/v1.2.3-rc.1",
        "https://github.com/brokenstring777/EdgeWave/releases/tag/v1.2.3+meta",
        "https://github.com/brokenstring777/EdgeWave/releases/tag/latest",
        "https://github.com/brokenstring777/EdgeWave/releases/tag/v1.2",
        "https://github.com/brokenstring777/EdgeWave/releases/tag/v1.2.3/extra",
        "http://github.com/brokenstring777/EdgeWave/releases/tag/v1.2.3",
        "https://evil.example/brokenstring777/EdgeWave/releases/tag/v1.2.3",
        "https://github.com/brokenstring777/EdgeWave/releases/latest",
        "",
    ] {
        assert_eq!(
            parse_latest_tag_from_location(bad),
            Err(UpdateErrorKind::ParseFailed),
            "should reject {bad:?}"
        );
    }
}

#[test]
fn allowed_download_url_whitelists_four_hosts_and_blocks_spoofing() {
    let allowed = [
        "https://github.com/brokenstring777/EdgeWave/releases/download/v1.2.3/EdgeWave-v1.2.3-windows-x64.zip",
        "https://github.com/brokenstring777/EdgeWave/",
        "https://API.GitHub.com/repos/brokenstring777/EdgeWave/releases/assets/1",
        "https://objects.githubusercontent.com/github-production-release-asset-2e65be/123?sig=abc",
        "https://release-assets.githubusercontent.com/github-production-release-asset/456",
        "https://GitHub.com:443/brokenstring777/EdgeWave/releases/download/v1.2.3/SHA256SUMS.txt",
    ];
    for url in allowed {
        assert!(validate_allowed_download_url(url), "should allow {url}");
    }

    let rejected = [
        "http://github.com/brokenstring777/EdgeWave/releases/download/v1.2.3/x.zip",
        "https://evil.example/github.com/brokenstring777/EdgeWave/x.zip",
        "https://github.com.evil.example/brokenstring777/EdgeWave/x.zip",
        "https://github.com@evil.example/brokenstring777/EdgeWave/x.zip",
        "https://user:pass@github.com/brokenstring777/EdgeWave/x.zip",
        "https://github.com/other/repo/releases/download/v1.2.3/x.zip",
        "https://github.com/brokenstring777/EdgeWave-evil/x.zip",
        "https://api.github.com/repos/other/EdgeWave/releases/assets/1",
        "https://objects.githubusercontent.com.evil.example/x",
        "https://raw.githubusercontent.com/brokenstring777/EdgeWave/main/x",
        "ftp://github.com/brokenstring777/EdgeWave/x.zip",
        "https://github.com/brokenstring777/EdgeWave/../other/x.zip",
        "https://github.com:8443/brokenstring777/EdgeWave/x.zip",
        "https://github.com/brokenstring777/EdgeWave/x.zip\n",
        "https://github.com/brokenstring777/EdgeWave/x y.zip",
        " https://github.com/brokenstring777/EdgeWave/x.zip",
        "https://github.com/brokenstring777/EdgeWave\\x.zip",
        "",
    ];
    for url in rejected {
        assert!(!validate_allowed_download_url(url), "should reject {url:?}");
    }
}

#[test]
fn release_asset_urls_are_canonical_and_whitelisted() {
    let ver = SemVer::new(1, 8, 0);
    let urls = build_release_asset_urls(ver);
    assert_eq!(
        urls.release_page,
        "https://github.com/brokenstring777/EdgeWave/releases/tag/v1.8.0"
    );
    assert_eq!(
        urls.zip_url,
        "https://github.com/brokenstring777/EdgeWave/releases/download/v1.8.0/EdgeWave-v1.8.0-windows-x64.zip"
    );
    assert_eq!(
        urls.checksums_url,
        "https://github.com/brokenstring777/EdgeWave/releases/download/v1.8.0/SHA256SUMS.txt"
    );
    assert!(validate_allowed_download_url(&urls.release_page));
    assert!(validate_allowed_download_url(&urls.zip_url));
    assert!(validate_allowed_download_url(&urls.checksums_url));
}

fn hex(ch: char) -> String {
    std::iter::repeat_n(ch, 64).collect()
}

#[test]
fn sha256sums_requires_exact_zip_and_exe_lines_with_lowercase_hex() {
    let ver = SemVer::new(1, 8, 0);
    let zip_hash = format!("{}{}", "A".repeat(32), "b".repeat(32));
    let exe_hash = "0123456789abcdef".repeat(4);
    let content = format!(
        "{}  EdgeWave-v1.8.0-windows-x64.zip\n{}  EdgeWave-v1.8.0-windows-x64/EdgeWave.exe\n",
        zip_hash, exe_hash
    );
    let parsed = parse_sha256sums(&content, ver).expect("正常双行必须解析成功");
    assert_eq!(parsed.zip_sha256, zip_hash.to_ascii_lowercase());
    assert_eq!(parsed.exe_sha256, exe_hash);

    // 额外无关行不影响目标两行提取。
    let extra = format!("{}  notes.txt\n{content}", hex('1'));
    assert_eq!(parse_sha256sums(&extra, ver), Ok(parsed.clone()));

    // 缺 EXE 行。
    let missing_exe = format!("{}  EdgeWave-v1.8.0-windows-x64.zip\n", zip_hash);
    assert_eq!(
        parse_sha256sums(&missing_exe, ver),
        Err(UpdateErrorKind::ParseFailed)
    );

    // 缺 ZIP 行。
    let missing_zip = format!("{}  EdgeWave-v1.8.0-windows-x64/EdgeWave.exe\n", exe_hash);
    assert_eq!(
        parse_sha256sums(&missing_zip, ver),
        Err(UpdateErrorKind::ParseFailed)
    );

    // 非 64 位 hex / 含非 hex 字符。
    let short_zip = format!(
        "{}  EdgeWave-v1.8.0-windows-x64.zip\n{}  EdgeWave-v1.8.0-windows-x64/EdgeWave.exe\n",
        "a".repeat(63),
        exe_hash
    );
    assert_eq!(
        parse_sha256sums(&short_zip, ver),
        Err(UpdateErrorKind::ParseFailed)
    );
    let non_hex = format!(
        "{}g  EdgeWave-v1.8.0-windows-x64.zip\n{}  EdgeWave-v1.8.0-windows-x64/EdgeWave.exe\n",
        "a".repeat(63),
        exe_hash
    );
    assert_eq!(
        parse_sha256sums(&non_hex, ver),
        Err(UpdateErrorKind::ParseFailed)
    );

    // 同名冲突重复行。
    let dup_zip = format!(
        "{h}  EdgeWave-v1.8.0-windows-x64.zip\n{h}  EdgeWave-v1.8.0-windows-x64.zip\n{e}  EdgeWave-v1.8.0-windows-x64/EdgeWave.exe\n",
        h = zip_hash,
        e = exe_hash
    );
    assert_eq!(
        parse_sha256sums(&dup_zip, ver),
        Err(UpdateErrorKind::ParseFailed)
    );
    let dup_exe = format!(
        "{h}  EdgeWave-v1.8.0-windows-x64.zip\n{e}  EdgeWave-v1.8.0-windows-x64/EdgeWave.exe\n{e}  EdgeWave-v1.8.0-windows-x64/EdgeWave.exe\n",
        h = zip_hash,
        e = exe_hash
    );
    assert_eq!(
        parse_sha256sums(&dup_exe, ver),
        Err(UpdateErrorKind::ParseFailed)
    );

    // 版本不匹配（目标 v1.8.0，内容为 v1.7.1）视为缺失。
    let wrong_ver = format!(
        "{h}  EdgeWave-v1.7.1-windows-x64.zip\n{e}  EdgeWave-v1.7.1-windows-x64/EdgeWave.exe\n",
        h = zip_hash,
        e = exe_hash
    );
    assert_eq!(
        parse_sha256sums(&wrong_ver, ver),
        Err(UpdateErrorKind::ParseFailed)
    );

    // 畸形行（缺文件名、单段、多列）直接报错。
    let malformed_extra_col = format!("{}  onlyhash.zip name", hex('a'));
    let malformed_hash_only = hex('a');
    for bad in ["deadbeef", malformed_extra_col.as_str(), malformed_hash_only.as_str()] {
        assert_eq!(
            parse_sha256sums(bad, ver),
            Err(UpdateErrorKind::ParseFailed),
            "malformed content should fail: {bad:?}"
        );
    }
}

#[test]
fn install_dir_classification_handles_package_managers_and_readonly() {
    let normal = r"C:\Program Files\EdgeWave\EdgeWave.exe";
    assert_eq!(classify_install_dir(normal, true), UpdateApplyMode::InPlaceReplace);
    assert_eq!(
        classify_install_dir(normal, false),
        UpdateApplyMode::Fallback(FallbackReason::ReadOnlyDir)
    );

    for (path, writable) in [
        (r"C:\Users\Alice\scoop\apps\edgewave\current\EdgeWave.exe", true),
        (r"C:\Users\Alice\AppData\Local\Microsoft\WinGet\Packages\EdgeWave.exe", false),
        (r"D:\WinGet\Packages\EdgeWave\EdgeWave.exe", true),
        (r"C:\Program Files\WindowsApps\EdgeWave_1.0\x64\EdgeWave.exe", true),
        ("C:/Users/Alice/SCOOP/APPS/EdgeWave/EdgeWave.exe", true),
        ("d:/Apps/MICROSOFT/WINGET/EdgeWave.exe", true),
    ] {
        assert_eq!(
            classify_install_dir(path, writable),
            UpdateApplyMode::Fallback(FallbackReason::PackageManager),
            "path={path}"
        );
    }
    // 仅大小写/斜杠差异的普通目录仍走原地替换。
    assert_eq!(
        classify_install_dir("C:/Tools/EdgeWave/EDGEWAVE.EXE", true),
        UpdateApplyMode::InPlaceReplace
    );
}

#[test]
fn auto_check_gate_requires_enabled_and_full_day_since_last_check() {
    assert!(!should_auto_check(false, 1_000_000, 0));
    assert!(!should_auto_check(true, 86_399, 0));
    assert!(should_auto_check(true, 86_400, 0));
    assert!(!should_auto_check(true, 100_000 + 86_399, 100_000));
    assert!(should_auto_check(true, 100_000 + 86_400, 100_000));
    // 时钟回拨（now < last）按 saturating_sub=0 安全跳过，不触发自动检查。
    assert!(!should_auto_check(true, 50_000, 100_000));
    assert!(!should_auto_check(true, 0, 0));
    assert!(!should_auto_check(false, u64::MAX, 0));
}

#[test]
fn update_state_timestamp_codec_roundtrips_and_rejects_garbage() {
    for value in [0u64, 1, 86_400, 1_700_000_000, 4_294_967_296] {
        let encoded = encode_update_state(value);
        assert_eq!(encoded, format!("{value}\n"));
        assert_eq!(decode_update_state(&encoded), Some(value));
    }
    assert_eq!(decode_update_state("  12345 \r\n"), Some(12_345));
    for bad in ["", "   ", "abc", "-1", "12.5", "12 34", "123abc", "0x10"] {
        assert_eq!(decode_update_state(bad), None, "should reject {bad:?}");
    }
}

#[test]
fn update_status_busy_flag_marks_non_reentrant_stages() {
    let v = SemVer::new(1, 8, 0);
    assert!(!UpdateStatus::Idle.is_busy());
    assert!(UpdateStatus::Checking { manual: true }.is_busy());
    assert!(!UpdateStatus::UpToDate {
        current: v,
        latest: v
    }
    .is_busy());
    assert!(!UpdateStatus::Available { version: v }.is_busy());
    assert!(UpdateStatus::Downloading {
        version: v,
        progress_pct: Some(5)
    }
    .is_busy());
    assert!(UpdateStatus::Verifying { version: v }.is_busy());
    assert!(!UpdateStatus::FallbackDownloaded {
        version: v,
        zip_path: "C:\\Users\\Alice\\Downloads\\EdgeWave.zip".to_string(),
        reason: FallbackReason::ReadOnlyDir,
    }
    .is_busy());
    assert!(UpdateStatus::Restarting { version: v }.is_busy());
    assert!(!UpdateStatus::Failed {
        kind: UpdateErrorKind::Network
    }
    .is_busy());
    assert!(!UpdateConfig::default().auto_check);
}

#[test]
fn up_to_date_status_carries_both_current_and_latest_versions() {
    let current = SemVer::new(1, 8, 1);
    let same = SemVer::new(1, 8, 1);
    let older = SemVer::new(1, 7, 1);
    let status = UpdateStatus::UpToDate {
        current,
        latest: same,
    };
    assert!(!status.is_busy());
    match status {
        UpdateStatus::UpToDate { current, latest } => {
            assert_eq!(current, SemVer::new(1, 8, 1));
            assert_eq!(latest, SemVer::new(1, 8, 1));
            assert!(current == latest, "相同版本必须走「已是最新」分支");
            assert!(current > older, "本地高于线上时必须能被文案区分");
        }
        other => panic!("expected UpToDate, got {other:?}"),
    }
}
