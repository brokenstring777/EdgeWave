use super::*;

#[test]
fn allowed_uris_are_classified_and_scheme_lowercased_preserving_rest_case() {
    let cases = [
        ("https://example.com", "https://example.com", AllowedUriScheme::Https),
        (
            "HTTPS://github.com/A/b?X=1#Top",
            "https://github.com/A/b?X=1#Top",
            AllowedUriScheme::Https,
        ),
        ("http://localhost:3000", "http://localhost:3000", AllowedUriScheme::Http),
        (
            "http://127.0.0.1:8080/api",
            "http://127.0.0.1:8080/api",
            AllowedUriScheme::Http,
        ),
        ("ms-settings:", "ms-settings:", AllowedUriScheme::MsSettings),
        ("ms-settings:sound", "ms-settings:sound", AllowedUriScheme::MsSettings),
        (
            "MS-SETTINGS:Display",
            "ms-settings:Display",
            AllowedUriScheme::MsSettings,
        ),
        (
            "https://[::1]:8443/Path",
            "https://[::1]:8443/Path",
            AllowedUriScheme::Https,
        ),
        (
            "https://[::1]:8443/ok",
            "https://[::1]:8443/ok",
            AllowedUriScheme::Https,
        ),
        ("http://[::1]/ok", "http://[::1]/ok", AllowedUriScheme::Http),
        (
            "HTTP://LOCALHOST:3000/Path?Q=AbC",
            "http://localhost:3000/Path?Q=AbC",
            AllowedUriScheme::Http,
        ),
    ];
    for (raw, expected, scheme) in cases {
        assert_eq!(classify_custom_target(raw), Ok(CustomTargetKind::AllowedUri(scheme)), "{raw}");
        assert_eq!(parse_allowed_uri(raw), Ok((scheme, expected.to_string())), "{raw}");
    }
}

#[test]
fn windows_drive_unc_and_spaced_paths_are_local_paths() {
    for raw in [
        r"C:\Windows\notepad.exe",
        "D:/My Apps/tool.exe",
        r"\\server\share\app.exe",
        r"C:\Program Files (x86)\App\app.exe",
        "C:/users/me/My Tools/app.exe",
        "notepad.exe",
    ] {
        assert_eq!(classify_custom_target(raw), Ok(CustomTargetKind::LocalPath), "{raw}");
        assert!(parse_allowed_uri(raw).is_err(), "{raw} must not parse as URI");
    }
}

#[test]
fn dangerous_schemes_malformed_uris_and_dirty_inputs_are_rejected() {
    for raw in [
        "javascript:alert(1)",
        "vbscript:msgbox(1)",
        "data:text/html,abc",
        "file:///C:/Windows/cmd.exe",
        "cmd:whoami",
        "powershell:-Command calc",
        "search-ms:query=foo",
        "ms-msdt:id=PCWUTL",
        "ftp://a.com",
        "https://",
        "https:///path",
        "http://",
        "https://evil.com\\foo",
        "https://a.com/x y",
        "ms-settings://sound",
        "ms-settings:sound\\foo",
        "ms-settings:sound!",
        "https://user@evil.com",
        "https://evil.com:99999",
        "https://[::1]evil.com/path",
        "https://[::1]abc",
        "http://example.com:",
        "http://[::1]:",
        "https://",
        "  ",
        "https://a.com\r\nX-Injected: 1",
        "C:\\app\0.exe",
        "https://a.com/\"onclick\"",
        "https://a.com/`id`",
        "https://a.com/\t",
    ] {
        assert!(classify_custom_target(raw).is_err(), "must reject: {raw:?}");
        assert!(parse_allowed_uri(raw).is_err(), "must reject URI: {raw:?}");
    }
    let long = format!("https://example.com/{}", "a".repeat(MAX_CUSTOM_TARGET_BYTES));
    assert!(classify_custom_target(&long).is_err());
    assert!(parse_allowed_uri(&long).is_err());
}

#[test]
fn redaction_strips_uri_path_query_and_fragment() {
    let redacted = redact_target_for_log("https://example.com/token?secret=abc#frag");
    assert_eq!(redacted, "https://example.com");
    assert!(!redacted.contains("secret=abc"));
    assert!(!redacted.contains("#frag"));
    assert_eq!(
        redact_target_for_log("HTTP://localhost:3000/private?k=v"),
        "http://localhost:3000"
    );
    assert_eq!(redact_target_for_log("MS-SETTINGS:Display"), "ms-settings:Display");
    let local = redact_target_for_log(r"C:\Users\Alice\secret.exe");
    assert!(!local.contains("Alice"));
}

#[test]
fn redaction_strips_userinfo_and_backslash_tail() {
    let userinfo = redact_target_for_log("https://user:SecretPass@example.com/a?token=1");
    assert_eq!(userinfo, "https://example.com");
    assert!(!userinfo.contains("user"));
    assert!(!userinfo.contains("SecretPass"));
    assert!(!userinfo.contains("token"));

    let backslash = redact_target_for_log(r"https://evil.com\secret");
    assert_eq!(backslash, "https://evil.com");
    assert!(!backslash.contains("secret"));

    assert_eq!(redact_target_for_log("https://user:pass@/path"), "https://[redacted]");
}

#[test]
fn outer_quoted_local_paths_are_accepted_while_quoted_uris_stay_rejected() {
    assert_eq!(strip_outer_quotes(r#" "C:\Program Files\App\app.exe" "#), r"C:\Program Files\App\app.exe");
    assert_eq!(strip_outer_quotes(r#""C:\foo\"bar.exe""#), r#""C:\foo\"bar.exe""#);

    assert_eq!(
        classify_custom_target(r#""C:\Program Files\App\app.exe""#),
        Ok(CustomTargetKind::LocalPath)
    );
    assert!(is_local_path_target(r#""D:/Tools/my app.exe""#));
    assert!(is_local_path_target(r#""\\server\share\tool.exe""#));
    assert!(classify_custom_target(r#""C:\foo\"bar.exe""#).is_err());
    assert!(classify_custom_target(r#""""#).is_err());
    assert!(classify_custom_target(r#""https://example.com""#).is_err());
    assert!(parse_allowed_uri(r#""https://example.com""#).is_err());
}
