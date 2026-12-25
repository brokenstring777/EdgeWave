use crate::core::logger;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{
    SHFileOperationW, ShellExecuteExW, ShellExecuteW, FOF_ALLOWUNDO, FO_DELETE,
    SEE_MASK_CLASSNAME, SEE_MASK_INVOKEIDLIST, SHELLEXECUTEINFOW, SHFILEOPSTRUCTW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// 检测本机是否安装 WinRust 的 `rust-explorer.exe`，用于无缝联动打开文件夹与定位文件。
pub fn detect_rust_explorer() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        candidates.push(PathBuf::from(pf).join(r"rust-explorer\rust-explorer.exe"));
    }
    candidates.push(PathBuf::from(r"C:\Program Files\rust-explorer\rust-explorer.exe"));
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        candidates.push(PathBuf::from(local).join(r"Programs\rust-explorer\rust-explorer.exe"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// 打开目录：若本机安装了 `rust-explorer.exe` 则优先用其打开，否则回退系统默认资源管理器。
pub fn open_folder(dir: &str) -> Result<(), String> {
    if let Some(rx) = detect_rust_explorer() {
        match Command::new(&rx).arg(dir).spawn() {
            Ok(_) => {
                logger::info(&format!(
                    "已通过 rust-explorer 打开目录: {}",
                    logger::redact_path(dir)
                ));
                return Ok(());
            }
            Err(err) => {
                logger::warn(&format!("rust-explorer 打开目录失败，回退系统打开: {err}"));
            }
        }
    }
    shell_execute_open_folder(dir)
}

/// 以显式 `folder` 壳类打开目录，失败时回退 `explore` 动词。
/// 规范化尾反斜杠可避免 `ShellExecuteW("open", "<dir>")` 在同级存在同名 `.lnk` / `.exe` 时
/// 被 Windows 优先匹配为应用目标（例如 `Desktop\demo` 误开 `Desktop\Demo.lnk`）。
fn shell_execute_open_folder(dir: &str) -> Result<(), String> {
    let Some(dir_target) = crate::core::paths::format_dir_path_for_shell_open(dir) else {
        let msg = format!(
            "打开目录失败：路径为空或包含非法空字符: {}",
            logger::redact_path(dir)
        );
        logger::warn(&msg);
        return Err(msg);
    };
    let wide_dir: Vec<u16> = dir_target
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_CLASSNAME,
        lpVerb: w!("open"),
        lpFile: PCWSTR(wide_dir.as_ptr()),
        lpClass: w!("folder"),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: wide_dir 为带空终止的 UTF-16 缓冲区，在 ShellExecuteExW 调用期间保持存活且不被修改；
    // info 已设置 cbSize、lpFile、lpClass 与 lpVerb；未请求 SEE_MASK_NOCLOSEPROCESS，无需释放句柄。
    let opened = unsafe { ShellExecuteExW(&mut info) }.is_ok();
    if opened {
        logger::info(&format!(
            "已通过 ShellExecuteExW(folder) 打开目录: {}",
            logger::redact_path(dir)
        ));
        return Ok(());
    }

    logger::warn(&format!(
        "ShellExecuteExW(folder) 打开目录失败，回退 ShellExecuteW(explore): {}",
        logger::redact_path(dir)
    ));
    // SAFETY: wide_dir 带空终止且在 ShellExecuteW 调用期间保持存活；lpVerb 为静态宽字符 "explore"，
    // 其余参数为空，返回值 > 32 表示成功。
    let ret = unsafe {
        ShellExecuteW(
            None,
            w!("explore"),
            PCWSTR(wide_dir.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    let code = ret.0 as isize;
    if code <= 32 {
        let msg = format!(
            "ShellExecuteW(explore) 打开目录失败 (code={code}): {}",
            logger::redact_path(dir)
        );
        logger::error(&msg);
        return Err(msg);
    }
    logger::info(&format!(
        "已通过 ShellExecuteW(explore) 打开目录: {}",
        logger::redact_path(dir)
    ));
    Ok(())
}

fn detect_windows_terminal() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(|local| PathBuf::from(local).join(r"Microsoft\WindowsApps\wt.exe"))
        .filter(|p| p.is_file())
}

fn detect_pwsh() -> Option<PathBuf> {
    if let Some(pf) = std::env::var_os("ProgramFiles").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(pf).join(r"PowerShell\7\pwsh.exe");
        if p.is_file() {
            return Some(p);
        }
    }
    let path_env = std::env::var_os("PATH")?;
    std::env::split_paths(&path_env)
        .map(|dir| dir.join("pwsh.exe"))
        .find(|p| p.is_file())
}

fn try_shell_execute_terminal(exe: &str, args: Option<&str>, dir: &str) -> Result<(), isize> {
    let wide_exe = HSTRING::from(exe);
    let wide_args = args.map(HSTRING::from);
    let wide_dir = HSTRING::from(dir);
    let lp_params = wide_args
        .as_ref()
        .map_or_else(PCWSTR::null, |s| PCWSTR(s.as_ptr()));
    let lp_dir = PCWSTR(wide_dir.as_ptr());

    // SAFETY: wide_exe、wide_args、wide_dir 在整个 ShellExecuteW 调用期间保持存活，
    // 其空终止 UTF-16 缓冲区指针均有效；返回值 > 32 表示启动成功。
    let ret = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &wide_exe,
            lp_params,
            lp_dir,
            SW_SHOWNORMAL,
        )
    };
    let code = ret.0 as isize;
    if code > 32 {
        Ok(())
    } else {
        Err(code)
    }
}

/// 在独立可见终端中打开指定目录：按 Windows Terminal -> PowerShell -> cmd.exe 逐级回退，
/// 统一经 `ShellExecuteW` 拉起并全程对路径脱敏记录日志。
pub fn open_in_terminal(dir: &str) -> Result<(), String> {
    let trimmed = dir.trim();
    let shown = logger::redact_path(trimmed);
    if trimmed.is_empty() || !Path::new(trimmed).is_dir() {
        let msg = format!("目标目录不存在或非目录，无法在终端打开: {shown}");
        logger::warn(&msg);
        return Err(msg);
    }

    if let Some(wt_args) = crate::core::paths::format_wt_dir_args(trimmed) {
        let wt_exe = detect_windows_terminal()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "wt.exe".to_string());
        match try_shell_execute_terminal(&wt_exe, Some(&wt_args), trimmed) {
            Ok(()) => {
                logger::info(&format!("已通过 Windows Terminal 打开目录: {shown}"));
                return Ok(());
            }
            Err(code) => {
                logger::warn(&format!(
                    "Windows Terminal 打开目录失败 (code={code})，回退 PowerShell: {shown}"
                ));
            }
        }
    }

    if let Some(pwsh) = detect_pwsh() {
        let pwsh_str = pwsh.to_string_lossy();
        match try_shell_execute_terminal(&pwsh_str, Some("-NoExit"), trimmed) {
            Ok(()) => {
                logger::info(&format!("已通过 pwsh 打开目录: {shown}"));
                return Ok(());
            }
            Err(code) => {
                logger::warn(&format!(
                    "pwsh 打开目录失败 (code={code})，回退 powershell.exe: {shown}"
                ));
            }
        }
    }

    match try_shell_execute_terminal("powershell.exe", Some("-NoExit"), trimmed) {
        Ok(()) => {
            logger::info(&format!("已通过 PowerShell 打开目录: {shown}"));
            return Ok(());
        }
        Err(code) => {
            logger::warn(&format!(
                "PowerShell 打开目录失败 (code={code})，回退 cmd.exe: {shown}"
            ));
        }
    }

    match try_shell_execute_terminal("cmd.exe", None, trimmed) {
        Ok(()) => {
            logger::info(&format!("已通过 cmd.exe 打开目录: {shown}"));
            Ok(())
        }
        Err(code) => {
            let msg = format!("终端启动全部失败 (cmd code={code}): {shown}");
            logger::error(&msg);
            Err(msg)
        }
    }
}

/// 在文件管理器中定位并选中指定文件：优先联动 `rust-explorer.exe --select`，否则回退 `explorer.exe /select,`。
pub fn reveal_in_explorer(target: &str) -> Result<(), String> {
    if let Some(rx) = detect_rust_explorer() {
        match Command::new(&rx).arg("--select").arg(target).spawn() {
            Ok(_) => {
                logger::info(&format!(
                    "已通过 rust-explorer 定位文件: {}",
                    logger::redact_path(target)
                ));
                return Ok(());
            }
            Err(err) => {
                logger::warn(&format!("rust-explorer --select 失败，回退 explorer.exe: {err}"));
            }
        }
    }
    let arg = format!("/select,{target}");
    Command::new("explorer.exe")
        .arg(arg)
        .spawn()
        .map_err(|e| format!("打开文件所在位置失败: {e}"))?;
    logger::info(&format!(
        "已通过 explorer.exe 定位文件: {}",
        logger::redact_path(target)
    ));
    Ok(())
}

/// 使用 Windows `ShellExecuteW` 启动 `.lnk` 快捷方式、`.exe`、`.url` 或普通文件/目录。
pub fn launch_path(target: &str, as_admin: bool) -> Result<(), String> {
    launch_path_with_options(target, None, None, as_admin)
}

/// 使用 Windows `ShellExecuteW` 启动目标，并支持附加启动参数、工作目录与管理员提权。
pub fn launch_path_with_options(
    target: &str,
    args: Option<&str>,
    working_dir: Option<&str>,
    as_admin: bool,
) -> Result<(), String> {
    let trimmed_args = args.map(str::trim).filter(|s| !s.is_empty());
    if !as_admin && trimmed_args.is_none() && Path::new(target).is_dir() {
        return open_folder(target);
    }

    let valid_working_dir = working_dir
        .map(crate::core::config::expand_env_vars)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .and_then(|dir| {
            if Path::new(&dir).is_dir() {
                Some(dir)
            } else {
                logger::warn(&format!(
                    "自定义工作目录不存在或非目录，已回退默认目录 (target={})",
                    logger::redact_path(target)
                ));
                None
            }
        });

    shell_execute_open_with_options(target, trimmed_args, valid_working_dir.as_deref(), as_admin)
}

fn shell_execute_open_with_options(
    target: &str,
    args: Option<&str>,
    working_dir: Option<&str>,
    as_admin: bool,
) -> Result<(), String> {
    let verb = if as_admin { w!("runas") } else { w!("open") };
    let wide_target = HSTRING::from(target);
    let wide_args = args.map(HSTRING::from);
    let wide_dir = working_dir.map(HSTRING::from);
    let lp_params = wide_args
        .as_ref()
        .map_or_else(PCWSTR::null, |s| PCWSTR(s.as_ptr()));
    let lp_dir = wide_dir
        .as_ref()
        .map_or_else(PCWSTR::null, |s| PCWSTR(s.as_ptr()));

    // SAFETY: wide_target、wide_args、wide_dir 在整个 ShellExecuteW 调用期间保持存活，
    // 其空终止 UTF-16 缓冲区指针均有效；返回值 > 32 表示启动成功。
    let ret = unsafe {
        ShellExecuteW(
            None,
            verb,
            &wide_target,
            lp_params,
            lp_dir,
            SW_SHOWNORMAL,
        )
    };
    let code = ret.0 as isize;
    let has_args = wide_args.is_some();
    let has_working_dir = wide_dir.is_some();
    if code <= 32 {
        let msg = format!(
            "ShellExecuteW 启动失败 (code={code}, admin={as_admin}, has_args={has_args}, has_working_dir={has_working_dir}): {}",
            logger::redact_path(target)
        );
        logger::error(&msg);
        return Err(msg);
    }

    logger::info(&format!(
        "已启动目标: {} (admin={as_admin}, has_args={has_args}, has_working_dir={has_working_dir})",
        logger::redact_path(target)
    ));
    Ok(())
}

/// 打开系统原生文件/快捷方式“属性”窗口。
pub fn open_properties(hwnd: HWND, target: &str) -> Result<(), String> {
    let wide_target = HSTRING::from(target);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_INVOKEIDLIST,
        hwnd,
        lpVerb: w!("properties"),
        lpFile: PCWSTR(wide_target.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: wide_target 在 ShellExecuteExW 调用期间保持存活。
    unsafe {
        ShellExecuteExW(&mut info).map_err(|e| {
            format!(
                "打开属性窗口失败 ({}): {e}",
                logger::redact_path(target)
            )
        })?;
    }
    logger::info(&format!("已打开属性窗口: {}", logger::redact_path(target)));
    Ok(())
}

/// 安全将桌面文件或快捷方式移至回收站（带 FOF_ALLOWUNDO，绝不永久硬删）。
pub fn move_to_recycle_bin(hwnd: HWND, target: &str) -> bool {
    let mut wide: Vec<u16> = target.encode_utf16().collect();
    // SHFileOperationW 的 pFrom 要求双空终止字符串
    wide.push(0);
    wide.push(0);

    let mut op = SHFILEOPSTRUCTW {
        hwnd,
        wFunc: FO_DELETE,
        pFrom: PCWSTR(wide.as_ptr()),
        pTo: PCWSTR::null(),
        fFlags: FOF_ALLOWUNDO.0 as u16,
        ..Default::default()
    };

    // SAFETY: wide 双空终止且在 SHFileOperationW 调用期间有效。
    let ret = unsafe { SHFileOperationW(&mut op) };
    let ok = ret == 0 && !op.fAnyOperationsAborted.as_bool();
    if ok {
        logger::info(&format!("已移至回收站: {}", logger::redact_path(target)));
    } else if ret != 0 {
        logger::warn(&format!(
            "移至回收站未完成 (code={ret}): {}",
            logger::redact_path(target)
        ));
    }
    ok
}
