use super::*;

fn assert_header(bytes: &[u8]) {
    assert!(bytes.len() >= DROPFILES_HEADER_BYTES);
    assert_eq!(u32::from_le_bytes(bytes[0..4].try_into().unwrap()), 20);
    assert_eq!(i32::from_le_bytes(bytes[4..8].try_into().unwrap()), 0);
    assert_eq!(i32::from_le_bytes(bytes[8..12].try_into().unwrap()), 0);
    assert_eq!(i32::from_le_bytes(bytes[12..16].try_into().unwrap()), 0);
    assert_eq!(i32::from_le_bytes(bytes[16..20].try_into().unwrap()), 1);
}

fn assert_utf16_path_and_double_nul(bytes: &[u8], path: &str) {
    let mut expected: Vec<u16> = path.encode_utf16().collect();
    expected.push(0);
    expected.push(0);
    let actual: Vec<u16> = bytes[DROPFILES_HEADER_BYTES..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    assert_eq!(actual, expected);
    assert_eq!(bytes.len(), DROPFILES_HEADER_BYTES + expected.len() * 2);
}

#[test]
fn dropfiles_header_is_exact_20_bytes_little_endian_unicode() {
    let payload = encode_dropfiles_utf16(r"C:\Docs\a.txt").expect("encode");
    assert_header(&payload);
    assert_eq!(&payload[0..4], &20u32.to_le_bytes());
    assert_eq!(&payload[16..20], &1i32.to_le_bytes());
}

#[test]
fn dropfiles_encodes_ascii_spaces_and_chinese_paths_with_double_nul() {
    for path in [
        r"C:\Docs\report.txt",
        r"C:\My Documents\Project Alpha\draft 2026.docx",
        r"C:\用户\桌面\报告 最终版.pdf",
        r"D:\日本語フォルダ\ファイル.txt",
    ] {
        let payload = encode_dropfiles_utf16(path).expect("encode");
        assert_header(&payload);
        assert_utf16_path_and_double_nul(&payload, path);
    }
}

#[test]
fn dropfiles_rejects_empty_blank_nul_and_parent_navigation_paths() {
    for path in [
        "",
        "   ",
        "\t\n",
        "C:\\Docs\\a\0b.txt",
        "a\0",
        "..",
        r"C:\Docs\..",
        "C:/Docs/..",
        r"C:\foo\..\",
        "C:/foo/../",
    ] {
        assert!(
            encode_dropfiles_utf16(path).is_err(),
            "must reject path: {path:?}"
        );
        assert!(validate_file_path(path).is_err(), "must reject: {path:?}");
    }
    for allowed in [r"C:\Docs\a..b.txt", r"C:\dir\report..final.pdf"] {
        assert_eq!(validate_file_path(allowed).ok(), Some(allowed));
        assert!(encode_dropfiles_utf16(allowed).is_ok());
    }
}

#[test]
fn shortcut_copy_file_guard_closes_scope_and_preserves_text_copy() {
    assert!(can_copy_file_via_shortcut(false, true, false, false, false));
    assert!(can_copy_file_via_shortcut(false, true, true, false, false));
    // 快筛有文本但无显式全选时仍允许复制文件，仅显式全选/IME 组合态保留文本输入行为。
    assert!(can_copy_file_via_shortcut(false, true, true, false, false));
    assert!(!can_copy_file_via_shortcut(false, true, true, true, false));
    // 搜索态、非真实目录弹出层、IME 组合态一律不拦截 Ctrl+C。
    assert!(!can_copy_file_via_shortcut(true, true, false, false, false));
    assert!(!can_copy_file_via_shortcut(false, false, false, false, false));
    assert!(!can_copy_file_via_shortcut(false, true, false, false, true));
}
