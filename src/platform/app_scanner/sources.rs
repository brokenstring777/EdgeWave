use super::RawItem;
use crate::core::app_dedup::AppSource;
use crate::core::config::{expand_env_vars, AppConfig};
use crate::core::logger;
use crate::core::model::{AppKind, CustomLaunchOptions};
use crate::core::theme_luminance::is_uwp_aumid;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::{HSTRING, Interface};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Com::{
    CoCreateInstance, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ,
};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellLinkW,
    SHGetKnownFolderItem, ShellLink, KF_FLAG_DEFAULT, SIGDN_NORMALDISPLAY,
    SIGDN_PARENTRELATIVEPARSING, SLGP_RAWPATH,
};

/// 枚举 `FOLDERID_AppsFolder` 中的 Microsoft Store / UWP 应用（仅保留真实 AUMID，不混入传统开始菜单项）。
pub(super) fn collect_uwp_items(config: &AppConfig, out: &mut Vec<RawItem>, shutdown: &AtomicBool) {
    // SAFETY: 在 STA 线程调用 Shell KnownFolder 与 IEnumShellItems，所有 PWSTR 均通过 CoTaskMemFree 释放。
    unsafe {
        let Ok(folder): windows::core::Result<IShellItem> =
            SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, HANDLE::default())
        else {
            logger::warn("无法打开 FOLDERID_AppsFolder，跳过 UWP 扫描");
            return;
        };

        let Ok(enum_items): windows::core::Result<IEnumShellItems> =
            folder.BindToHandler(None, &BHID_EnumItems)
        else {
            logger::warn("无法绑定 AppsFolder 枚举器，跳过 UWP 扫描");
            return;
        };

        let mut batch: [Option<IShellItem>; 16] = Default::default();
        loop {
            if shutdown.load(Ordering::Acquire) {
                return;
            }
            let mut fetched = 0u32;
            let _ = enum_items.Next(&mut batch, Some(&mut fetched));
            if fetched == 0 {
                break;
            }
            for slot in batch.iter_mut().take(fetched as usize) {
                if shutdown.load(Ordering::Acquire) {
                    return;
                }
                let Some(item) = slot.take() else {
                    continue;
                };
                let Some(aumid) = shell_item_display_name(&item, SIGDN_PARENTRELATIVEPARSING)
                else {
                    continue;
                };
                if !is_uwp_aumid(&aumid) {
                    continue;
                }
                let Some(display_name) = shell_item_display_name(&item, SIGDN_NORMALDISPLAY) else {
                    continue;
                };
                if display_name.is_empty() || config.is_excluded(&display_name) {
                    continue;
                }
                out.push(RawItem {
                    source: AppSource::Uwp,
                    name: display_name,
                    target: format!(r"shell:AppsFolder\{aumid}"),
                    kind: AppKind::Uwp,
                    is_custom: false,
                    custom_launch: None,
                });
            }
        }
    }
}

pub(super) unsafe fn shell_item_display_name(
    item: &IShellItem,
    sigdn: windows::Win32::UI::Shell::SIGDN,
) -> Option<String> {
    let pwstr = item.GetDisplayName(sigdn).ok()?;
    let result = pwstr.to_string().ok();
    CoTaskMemFree(Some(pwstr.0.cast()));
    result.map(|s| s.trim().to_string())
}

/// 使用 COM `IShellLinkW` 解析 `.lnk` 的真实目标路径与参数（供跨来源去重）；失败时安全返回 `(None, None)`。
pub(in crate::platform) fn resolve_shortcut_target(lnk_path: &str) -> (Option<String>, Option<String>) {
    // SAFETY: 在已初始化 STA COM 的后台线程中创建 ShellLink 对象并按只读模式读取目标路径与参数。
    unsafe {
        let Ok(link): windows::core::Result<IShellLinkW> =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
        else {
            return (None, None);
        };
        let Ok(persist): windows::core::Result<IPersistFile> = link.cast() else {
            return (None, None);
        };
        if persist.Load(&HSTRING::from(lnk_path), STGM_READ).is_err() {
            return (None, None);
        }

        let mut path_buf = [0u16; 1024];
        let target = link
            .GetPath(&mut path_buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
            .ok()
            .and_then(|_| wide_buf_to_nonempty(&path_buf))
            .map(|s| expand_env_vars(&s));

        let mut args_buf = [0u16; 1024];
        let args = link
            .GetArguments(&mut args_buf)
            .ok()
            .and_then(|_| wide_buf_to_nonempty(&args_buf));

        (target, args)
    }
}

fn wide_buf_to_nonempty(buf: &[u16]) -> Option<String> {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    if end == 0 {
        return None;
    }
    let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
    (!s.is_empty()).then_some(s)
}

pub(super) fn collect_start_menu_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let p = PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs");
        if p.exists() {
            dirs.push(p);
        }
    }
    if let Some(program_data) = std::env::var_os("ProgramData") {
        let p = PathBuf::from(program_data).join(r"Microsoft\Windows\Start Menu\Programs");
        if p.exists() {
            dirs.push(p);
        }
    }
    dirs
}

pub(super) fn collect_custom_items(config: &AppConfig, out: &mut Vec<RawItem>) {
    for custom in &config.custom_apps {
        use crate::core::custom_target::{
            classify_custom_target, parse_allowed_uri, redact_target_for_log, CustomTargetKind,
        };
        match classify_custom_target(&custom.path) {
            Ok(CustomTargetKind::AllowedUri(_)) => {
                let Ok((_, normalized)) = parse_allowed_uri(&custom.path) else {
                    continue;
                };
                let name = if custom.name.trim().is_empty() {
                    crate::core::config::custom_app_display_name(custom)
                } else {
                    custom.name.trim().to_string()
                };
                if !name.is_empty() {
                    out.push(RawItem {
                        source: AppSource::Custom,
                        name,
                        target: normalized,
                        kind: AppKind::Uri,
                        is_custom: true,
                        custom_launch: None,
                    });
                }
                continue;
            }
            Err(_) if custom.is_external_uri() => {
                logger::warn(&format!(
                    "跳过非白名单链接自定义项: {}",
                    redact_target_for_log(&custom.path)
                ));
                continue;
            }
            _ => {}
        }
        let expanded = expand_env_vars(crate::core::custom_target::strip_outer_quotes(&custom.path));
        let lower_expanded = expanded.to_ascii_lowercase();
        let is_shell_uri = lower_expanded.starts_with("shell:appsfolder\\");
        let p = Path::new(&expanded);
        if !is_shell_uri && !p.exists() {
            continue;
        }
        let name = if custom.name.trim().is_empty() {
            let raw_display = super::localized_display_name(&expanded).unwrap_or_else(|| {
                p.file_stem()
                    .or_else(|| p.file_name())
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
            super::clean_launch_display_name(p, !is_shell_uri && p.is_dir(), &raw_display)
        } else {
            custom.name.trim().to_string()
        };
        if !name.is_empty() {
            let kind = if is_shell_uri {
                AppKind::Uwp
            } else {
                super::classify_path(p)
            };
            let (args, working_dir, run_as_admin) = if is_shell_uri {
                (None, None, false)
            } else {
                let args = custom.trimmed_args().map(str::to_string);
                let working_dir = custom
                    .trimmed_working_dir()
                    .map(expand_env_vars)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let run_as_admin = custom.run_as_admin
                    && custom.supports_run_as_admin()
                    && !lower_expanded.starts_with("shell:")
                    && !lower_expanded.ends_with(".url");
                (args, working_dir, run_as_admin)
            };
            let opts = CustomLaunchOptions {
                args,
                working_dir,
                run_as_admin,
            };
            out.push(RawItem {
                source: AppSource::Custom,
                name,
                target: expanded,
                kind,
                is_custom: true,
                custom_launch: opts.has_custom_behavior().then_some(opts),
            });
        }
    }
}

pub(super) fn walk_lnk_files(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 {
        return;
    }
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_lnk_files(&path, out, depth + 1);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
        {
            out.push(path);
        }
    }
}
