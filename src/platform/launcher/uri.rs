//! 白名单协议直达启动：仅允许 `https` / `http` / `ms-settings`，杜绝参数与提权绕过。

use crate::core::custom_target::{parse_allowed_uri, redact_target_for_log};
use crate::core::logger;
use windows::core::{w, HSTRING};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// 二次防御校验后通过 `ShellExecuteW("open", uri, null, null)` 打开白名单 URI。
/// 严禁传 `lpParameters`、`lpDirectory` 或 `"runas"`。
pub fn open_allowed_uri(uri: &str) -> Result<(), String> {
    let (_, normalized) = parse_allowed_uri(uri)?;
    let wide = HSTRING::from(&normalized);
    // SAFETY: wide 在整个 ShellExecuteW 调用期间保持存活；lpParameters/lpDirectory 均为空，
    // 动词固定为 "open"，绝不走提权；返回值 > 32 表示启动成功。
    let ret = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &wide,
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    let code = ret.0 as isize;
    if code <= 32 {
        let msg = format!(
            "打开白名单链接失败 (code={code}): {}",
            redact_target_for_log(&normalized)
        );
        logger::warn(&msg);
        return Err(msg);
    }
    logger::info(&format!(
        "已打开白名单链接: {}",
        redact_target_for_log(&normalized)
    ));
    Ok(())
}
