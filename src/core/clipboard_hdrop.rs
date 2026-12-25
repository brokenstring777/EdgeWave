//! 纯逻辑 `DROPFILES` / `CF_HDROP` 字节编码器（零 `unsafe` / 零 `windows::`）。
//! 供 `platform/launcher.rs` 写入剪贴板，格式遵循 Win32 `DROPFILES` Unicode 规范。

pub const DROPFILES_HEADER_BYTES: usize = 20;

/// 校验单条待复制路径，拒绝空路径、仅空白路径、内嵌 NUL 与返回上级 `..` 行。
pub fn validate_file_path(path: &str) -> Result<&str, String> {
    if path.trim().is_empty() || path.contains('\0') {
        return Err("路径为空或包含内嵌 NUL，无法复制文件".to_string());
    }
    let normalized = path.replace('/', "\\");
    if normalized.trim_end_matches('\\').rsplit('\\').next().unwrap_or("") == ".." {
        return Err("返回上级行不可作为复制文件目标".to_string());
    }
    Ok(path)
}

/// 编码单条路径为 `CF_HDROP` 完整字节流：20 字节小端 `DROPFILES` 头 +
/// UTF-16LE 路径 + 路径终止 `\0` + 列表终止 `\0`（双 NUL 结尾）。
pub fn encode_dropfiles_utf16(path: &str) -> Result<Vec<u8>, String> {
    let path = validate_file_path(path)?;
    let mut payload = Vec::with_capacity(DROPFILES_HEADER_BYTES + (path.len() + 2) * 2);
    // DROPFILES { pFiles: u32 = 20, pt: POINT { x: 0, y: 0 }, fNC: 0, fWide: 1 }
    payload.extend_from_slice(&(DROPFILES_HEADER_BYTES as u32).to_le_bytes());
    payload.extend_from_slice(&0i32.to_le_bytes());
    payload.extend_from_slice(&0i32.to_le_bytes());
    payload.extend_from_slice(&0i32.to_le_bytes());
    payload.extend_from_slice(&1i32.to_le_bytes());
    for unit in path.encode_utf16() {
        payload.extend_from_slice(&unit.to_le_bytes());
    }
    payload.extend_from_slice(&[0, 0]);
    payload.extend_from_slice(&[0, 0]);
    Ok(payload)
}

/// 宿主快捷键是否允许触发文件本体复制：仅真实目录弹出层、无搜索/模态编辑，
/// 且不与弹出层快筛文本框复制冲突（快筛显式全选复制文本或 IME 组合态时保留文本行为）。
pub fn can_copy_file_via_shortcut(
    search_active: bool,
    real_directory_popover_open: bool,
    popover_filter_active: bool,
    active_editor_has_selection: bool,
    ime_composing: bool,
) -> bool {
    real_directory_popover_open
        && !search_active
        && !ime_composing
        && (!popover_filter_active || !active_editor_has_selection)
}

#[cfg(test)]
mod tests;
