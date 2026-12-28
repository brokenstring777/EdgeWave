use crate::core::logger;
use std::fs;
use std::path::{Path, PathBuf};
use windows::core::{w, HSTRING, Interface, PCWSTR};
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HANDLE};
use windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW;
use windows::Win32::System::Com::{
    CoCreateInstance, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, STGM,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_BINARY, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Startup, IShellLinkW, SHGetKnownFolderPath, ShellLink, KF_FLAG_DEFAULT,
};

const RUN_SUBKEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const STARTUP_APPROVED_RUN: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const STARTUP_APPROVED_FOLDER: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder");
const VALUE_NAME: PCWSTR = w!("EdgeWave");
const SHORTCUT_FILE_NAME: &str = "EdgeWave.lnk";

struct RegKeyGuard(HKEY);

impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 当前结构体独占打开的注册表键，析构时关闭一次。
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

/// 判定 Windows `StartupApproved` 二进制标志是否处于“已禁用”状态。
/// Windows 规范：首字节为偶数（如 `0x02`、`0x06`）表示允许自启，奇数（如 `0x03`、`0x07`）表示已被任务管理器禁用。
pub fn is_startup_approved_disabled(bytes: &[u8]) -> bool {
    bytes.first().is_some_and(|&b| (b & 0x01) == 1)
}

/// 启动时自启校验纯决策结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncDecision {
    None,
    KeepDisabled,
    UpdateRunPath,
    UpdateShortcutPath,
}

/// 判定启动时是否允许执行自启路径自愈：
/// 若用户或 Windows 已通过 `StartupApproved` 禁用，则严格保持禁用，严禁自动重新启用。
pub fn decide_sync_action(
    has_run: bool,
    run_matches: bool,
    run_disabled: bool,
    has_shortcut: bool,
    shortcut_matches: bool,
    shortcut_disabled: bool,
) -> SyncDecision {
    if has_run {
        if run_disabled {
            return SyncDecision::KeepDisabled;
        }
        return if run_matches {
            SyncDecision::None
        } else {
            SyncDecision::UpdateRunPath
        };
    }
    if has_shortcut {
        if shortcut_disabled {
            return SyncDecision::KeepDisabled;
        }
        return if shortcut_matches {
            SyncDecision::None
        } else {
            SyncDecision::UpdateShortcutPath
        };
    }
    SyncDecision::None
}

/// 查询当前用户是否已有效启用自启（Run 注册表通道或 Startup 快捷方式通道任一生效且未被禁用）。
pub fn is_enabled() -> bool {
    let run_active = read_run_value().is_some()
        && !is_approved_entry_disabled(STARTUP_APPROVED_RUN, VALUE_NAME);
    if run_active {
        return true;
    }
    if let Some(lnk) = startup_shortcut_path() {
        let lnk_wide = HSTRING::from(SHORTCUT_FILE_NAME);
        if lnk.is_file()
            && !is_approved_entry_disabled(STARTUP_APPROVED_FOLDER, PCWSTR(lnk_wide.as_ptr()))
        {
            return true;
        }
    }
    false
}

/// 便携模式禁止修改宿主机开机自启的纯守卫逻辑。
pub(crate) fn check_portable_autostart_guard(portable_mode: bool) -> Result<(), String> {
    if portable_mode {
        return Err("当前处于绿色便携模式（存在 portable.flag），已禁止修改系统开机自启，以免覆盖或影响宿主机安装".to_string());
    }
    Ok(())
}

/// 启动时自动校验与路径自愈：
/// - 若用户从未开启自启，不做任何修改；
/// - 若已被用户在 Windows 任务管理器/设置中禁用（`StartupApproved`），保持禁用状态；
/// - 仅在已启用且未被禁用、且当前 `.exe` 路径变化时更新路径。
pub fn sync_if_enabled() {
    if crate::core::paths::is_portable_mode() {
        return;
    }
    let Ok(current_exe) = std::env::current_exe() else {
        return;
    };
    let expected_quoted = format!("\"{}\"", current_exe.to_string_lossy());
    let cur_str = current_exe.to_string_lossy();

    let existing_run = read_run_value();
    let run_matches = existing_run
        .as_deref()
        .is_some_and(|v| v.eq_ignore_ascii_case(&expected_quoted));
    let run_disabled = existing_run.is_some()
        && is_approved_entry_disabled(STARTUP_APPROVED_RUN, VALUE_NAME);

    let shortcut_path = startup_shortcut_path().filter(|p| p.is_file());
    let (shortcut_matches, shortcut_disabled) = if let Some(ref lnk) = shortcut_path {
        let target = read_shortcut_target(lnk);
        let matches = target
            .as_deref()
            .is_some_and(|t| t.eq_ignore_ascii_case(&cur_str));
        let lnk_wide = HSTRING::from(SHORTCUT_FILE_NAME);
        let disabled =
            is_approved_entry_disabled(STARTUP_APPROVED_FOLDER, PCWSTR(lnk_wide.as_ptr()));
        (matches, disabled)
    } else {
        (false, false)
    };

    match decide_sync_action(
        existing_run.is_some(),
        run_matches,
        run_disabled,
        shortcut_path.is_some(),
        shortcut_matches,
        shortcut_disabled,
    ) {
        SyncDecision::None => {}
        SyncDecision::KeepDisabled => {
            logger::info("检测到登录自启已被用户或系统禁用，保持禁用状态且不自动修复");
        }
        SyncDecision::UpdateRunPath => {
            let old_label = existing_run
                .as_deref()
                .map(logger::redact_path)
                .unwrap_or_default();
            let new_label = logger::redact_path(&expected_quoted);
            logger::info(&format!(
                "检测到登录自启路径变化且未禁用，更新 Run 路径: {old_label} -> {new_label}"
            ));
            if let Err(err) = write_and_verify_run_value(&expected_quoted) {
                logger::warn(&format!("更新登录自启 Run 路径失败: {err}"));
            }
        }
        SyncDecision::UpdateShortcutPath => {
            if let Some(ref lnk) = shortcut_path {
                logger::info("检测到启动文件夹自启快捷方式路径变化且未禁用，更新快捷方式目标");
                if let Err(err) = create_shortcut(lnk, &current_exe) {
                    logger::warn(&format!("更新启动文件夹自启快捷方式失败: {err}"));
                }
            }
        }
    }
}

/// 响应用户在托盘菜单中主动切换「登录 Windows 后自动启动」：
/// - 启用时：清除残留 `StartupApproved` 禁用标记并写入 `HKCU\...\Run\EdgeWave` 并回读校验；
///   若写入被系统策略或权限拦截，立即返回明确错误，不静默回退绕过限制。
/// - 关闭时：同时清理 `Run` 注册表项、Startup 目录快捷方式与两处 `StartupApproved` 记录。
pub fn set_enabled(enabled: bool) -> Result<(), String> {
    check_portable_autostart_guard(crate::core::paths::is_portable_mode())?;
    let lnk_name_wide = HSTRING::from(SHORTCUT_FILE_NAME);

    if !enabled {
        let mut errors: Vec<String> = Vec::new();
        if let Err(e) = delete_reg_value(RUN_SUBKEY, VALUE_NAME) {
            errors.push(e);
        }
        let _ = delete_reg_value(STARTUP_APPROVED_RUN, VALUE_NAME);
        let _ = delete_reg_value(STARTUP_APPROVED_FOLDER, PCWSTR(lnk_name_wide.as_ptr()));

        if let Some(lnk) = startup_shortcut_path() {
            if lnk.exists() {
                if let Err(e) = fs::remove_file(&lnk) {
                    errors.push(format!(
                        "删除启动目录快捷方式失败 ({}): {e}",
                        logger::redact_path(&lnk.to_string_lossy())
                    ));
                }
            }
        }

        if errors.is_empty() {
            logger::info("已关闭登录 Windows 后自动启动（注册表与启动目录已同步清理）");
            Ok(())
        } else {
            Err(errors.join("；"))
        }
    } else {
        let exe = std::env::current_exe().map_err(|e| format!("获取当前程序路径失败: {e}"))?;
        let quoted = format!("\"{}\"", exe.to_string_lossy());

        // 用户主动开启时清除历史 StartupApproved 禁用标记；若被策略拦截则明确报错终止
        delete_reg_value(STARTUP_APPROVED_RUN, VALUE_NAME)?;
        delete_reg_value(STARTUP_APPROVED_FOLDER, PCWSTR(lnk_name_wide.as_ptr()))?;

        // 主通道：写入 HKCU\...\Run 并回读校验；若被策略/权限拦截则明确失败，绝不静默绕过
        write_and_verify_run_value(&quoted)?;

        // 避免双通道重复自启：若此前存在历史遗留 Startup 快捷方式则顺手清理
        if let Some(lnk) = startup_shortcut_path() {
            if lnk.exists() {
                let _ = fs::remove_file(&lnk);
            }
        }
        logger::info(&format!(
            "已启用登录 Windows 后自动启动（Run 通道校验通过）: {}",
            logger::redact_path(&quoted)
        ));
        Ok(())
    }
}

fn write_and_verify_run_value(quoted_exe: &str) -> Result<(), String> {
    write_run_value(quoted_exe)?;
    let verified = read_run_value().unwrap_or_default();
    if verified.eq_ignore_ascii_case(quoted_exe) {
        Ok(())
    } else {
        Err("Run 注册表回读校验不一致（可能被系统或安全软件拦截）".to_string())
    }
}

fn write_run_value(quoted_exe: &str) -> Result<(), String> {
    // SAFETY: 仅写入当前用户 HKCU\...\Run 键值。
    unsafe {
        let mut hkey = HKEY::default();
        let open_err = RegOpenKeyExW(HKEY_CURRENT_USER, RUN_SUBKEY, 0, KEY_SET_VALUE, &mut hkey);
        if open_err != ERROR_SUCCESS {
            return Err(format_reg_error("打开 Run 注册表键", open_err));
        }
        let guard = RegKeyGuard(hkey);

        let mut wide: Vec<u16> = quoted_exe.encode_utf16().collect();
        wide.push(0);
        let bytes = std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2);
        let err = RegSetValueExW(guard.0, VALUE_NAME, 0, REG_SZ, Some(bytes));
        if err != ERROR_SUCCESS {
            return Err(format_reg_error("写入 Run 注册表值", err));
        }
        Ok(())
    }
}

fn format_reg_error(action: &str, err: windows::Win32::Foundation::WIN32_ERROR) -> String {
    if err == ERROR_ACCESS_DENIED {
        format!("{action}被系统策略或权限拦截 (code={})", err.0)
    } else {
        format!("{action}失败 (code={})", err.0)
    }
}

fn read_run_value() -> Option<String> {
    // SAFETY: 只读查询 HKCU\...\Run\EdgeWave 字符串值。
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_SUBKEY, 0, KEY_QUERY_VALUE, &mut hkey)
            != ERROR_SUCCESS
        {
            return None;
        }
        let guard = RegKeyGuard(hkey);
        let mut kind = REG_VALUE_TYPE(0);
        let mut size = 0u32;
        if RegQueryValueExW(guard.0, VALUE_NAME, None, Some(&mut kind), None, Some(&mut size))
            != ERROR_SUCCESS
            || size < 2
        {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        if RegQueryValueExW(
            guard.0,
            VALUE_NAME,
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr()),
            Some(&mut size),
        ) != ERROR_SUCCESS
        {
            return None;
        }
        let u16s: Vec<u16> = buf
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .take_while(|&ch| ch != 0)
            .collect();
        let val = String::from_utf16_lossy(&u16s).trim().to_string();
        (!val.is_empty()).then_some(val)
    }
}

fn is_approved_entry_disabled(subkey: PCWSTR, value_name: PCWSTR) -> bool {
    // SAFETY: 只读查询 HKCU StartupApproved 二进制项。
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_QUERY_VALUE, &mut hkey) != ERROR_SUCCESS
        {
            return false;
        }
        let guard = RegKeyGuard(hkey);
        let mut kind = REG_BINARY;
        let mut buf = [0u8; 32];
        let mut size = buf.len() as u32;
        if RegQueryValueExW(
            guard.0,
            value_name,
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr()),
            Some(&mut size),
        ) != ERROR_SUCCESS
            || size == 0
        {
            return false;
        }
        is_startup_approved_disabled(&buf[..size as usize])
    }
}

fn delete_reg_value(subkey: PCWSTR, value_name: PCWSTR) -> Result<(), String> {
    // SAFETY: 仅删除当前用户键下的 EdgeWave 条目，键/值不存在视为成功。
    unsafe {
        let mut hkey = HKEY::default();
        let open_err = RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_SET_VALUE, &mut hkey);
        if open_err == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        if open_err != ERROR_SUCCESS {
            return Err(format_reg_error("打开注册表键", open_err));
        }
        let guard = RegKeyGuard(hkey);
        let err = RegDeleteValueW(guard.0, value_name);
        if err != ERROR_SUCCESS && err != ERROR_FILE_NOT_FOUND {
            return Err(format_reg_error("删除注册表值", err));
        }
        Ok(())
    }
}

fn startup_shortcut_path() -> Option<PathBuf> {
    // SAFETY: SHGetKnownFolderPath 返回的 PWSTR 通过 CoTaskMemFree 释放。
    let dir = unsafe {
        let pwstr = SHGetKnownFolderPath(&FOLDERID_Startup, KF_FLAG_DEFAULT, HANDLE::default()).ok()?;
        let p = pwstr.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(pwstr.0.cast()));
        p
    };
    dir.map(|d| d.join(SHORTCUT_FILE_NAME))
}

fn create_shortcut(lnk_path: &Path, exe_path: &Path) -> Result<(), String> {
    if let Some(parent) = lnk_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let exe_w = HSTRING::from(exe_path.as_os_str());
    let work_dir_w = exe_path
        .parent()
        .map(|p| HSTRING::from(p.as_os_str()));
    let lnk_w = HSTRING::from(lnk_path.as_os_str());

    // SAFETY: 在已初始化 STA COM 的主线程通过 IShellLinkW + IPersistFile 创建原生 .lnk 快捷方式。
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("CoCreateInstance(ShellLink) 失败: {e}"))?;
        link.SetPath(&exe_w)
            .map_err(|e| format!("IShellLinkW::SetPath 失败: {e}"))?;
        if let Some(ref wd) = work_dir_w {
            let _ = link.SetWorkingDirectory(wd);
        }
        let _ = link.SetDescription(w!("EdgeWave 边缘启动器"));
        let pf: IPersistFile = link
            .cast()
            .map_err(|e| format!("cast IPersistFile 失败: {e}"))?;
        pf.Save(PCWSTR(lnk_w.as_ptr()), true)
            .map_err(|e| format!("IPersistFile::Save 失败: {e}"))?;
        Ok(())
    }
}

fn read_shortcut_target(lnk_path: &Path) -> Option<String> {
    let lnk_w = HSTRING::from(lnk_path.as_os_str());
    // SAFETY: 只读加载快捷方式并提取目标路径。
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let pf: IPersistFile = link.cast().ok()?;
        pf.Load(PCWSTR(lnk_w.as_ptr()), STGM(0)).ok()?;
        let mut buf = [0u16; 520];
        let mut fd = WIN32_FIND_DATAW::default();
        link.GetPath(&mut buf, &mut fd, 0).ok()?;
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..len]).trim().to_string();
        (!s.is_empty()).then_some(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_approved_disabled_detection_matches_windows_spec() {
        assert!(!is_startup_approved_disabled(&[]));
        assert!(!is_startup_approved_disabled(&[0x02, 0x00, 0x00, 0x00]));
        assert!(!is_startup_approved_disabled(&[0x06, 0x00, 0x00, 0x00]));
        assert!(is_startup_approved_disabled(&[0x03, 0x00, 0x00, 0x00]));
        assert!(is_startup_approved_disabled(&[0x07, 0x00, 0x00, 0x00]));
    }

    #[test]
    fn decide_sync_action_respects_user_disabled_flag() {
        assert_eq!(
            decide_sync_action(false, false, false, false, false, false),
            SyncDecision::None
        );
        assert_eq!(
            decide_sync_action(true, true, false, false, false, false),
            SyncDecision::None
        );
        assert_eq!(
            decide_sync_action(true, false, false, false, false, false),
            SyncDecision::UpdateRunPath
        );
        // 已被禁用时，即便路径变化也严禁自动修复/重新启用
        assert_eq!(
            decide_sync_action(true, false, true, false, false, false),
            SyncDecision::KeepDisabled
        );
        assert_eq!(
            decide_sync_action(true, true, true, true, false, false),
            SyncDecision::KeepDisabled
        );
        assert_eq!(
            decide_sync_action(false, false, false, true, false, true),
            SyncDecision::KeepDisabled
        );
        assert_eq!(
            decide_sync_action(false, false, false, true, false, false),
            SyncDecision::UpdateShortcutPath
        );
        assert_eq!(
            decide_sync_action(false, false, false, true, true, false),
            SyncDecision::None
        );
    }

    #[test]
    fn portable_mode_guard_blocks_autostart_mutation() {
        assert!(check_portable_autostart_guard(false).is_ok());
        let err = check_portable_autostart_guard(true).expect_err("便携模式应拒绝修改开机自启");
        assert!(err.contains("portable.flag"));
    }
}
