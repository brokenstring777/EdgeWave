//! 纯 Win32 `WM_DROPFILES` 外部拖放处理模块（零 OLE COM，RAII 释放 `HDROP`）。

use super::host_lifecycle::try_borrow_host;
use super::WindowHost;
use crate::app::TopBarMode;
use crate::core::drop_import::{self, DropTargetZone, DroppedPath, MAX_DROP_BATCH_ITEMS};
use crate::core::layout::HitTarget;
use crate::core::logger;
use crate::core::model::FolderKind;
use std::ffi::c_void;
use std::path::Path;
use windows::Win32::Foundation::{HWND, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Shell::{DragFinish, DragQueryFileW, DragQueryPoint, HDROP};

struct HDropGuard(HDROP);

impl Drop for HDropGuard {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            // SAFETY: 拥有本次 WM_DROPFILES 传入的 HDROP，析构时无条件释放避免句柄泄漏。
            unsafe { DragFinish(self.0) };
        }
    }
}

/// 释放重入路径上无法立即消费的 `WM_DROPFILES` 句柄，杜绝 `HDROP` 泄漏。
///
/// # Safety
/// `wparam` 必须来自当前尚未释放的 `WM_DROPFILES` 消息。
pub(super) unsafe fn finish_drop_handle(wparam: WPARAM) {
    let _guard = HDropGuard(HDROP(wparam.0 as *mut c_void));
}

fn resolve_drop_zone(host: &WindowHost, x_dip: f32, y_dip: f32) -> DropTargetZone {
    if let Some(pop) = &host.app.layout.popover {
        if pop.panel_rect.contains(x_dip, y_dip) {
            if let Some(s) = host.app.open_folder_spec().filter(|s| s.kind == FolderKind::AppGroup) {
                return DropTargetZone::AppGroup { group_id: s.id.clone(), group_name: s.name.clone() };
            }
        }
    }
    if let TopBarMode::EditAppGroup { group_id, group_name, .. } = &host.app.top_bar {
        return DropTargetZone::AppGroup { group_id: group_id.clone(), group_name: group_name.clone() };
    }
    if let HitTarget::FolderRow(fid) = host.app.layout.hit_test(x_dip, y_dip) {
        if let Some(s) = host.app.snapshot.folders.iter().find(|f| f.id == fid && f.kind == FolderKind::AppGroup) {
            return DropTargetZone::AppGroup { group_id: s.id.clone(), group_name: s.name.clone() };
        }
    }
    DropTargetZone::DrawerList {
        pin_to_favorites: host.app.active_slot == 0 && !host.app.is_search_active(),
    }
}

/// 判断路径是否位于指定目录之下（统一分隔符并忽略大小写，仅比较父路径层级）。
fn path_within_dir(path: &Path, dir: &Path) -> bool {
    let norm = |p: &Path| {
        p.to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase()
    };
    let dir_norm = norm(dir);
    if dir_norm.is_empty() {
        return false;
    }
    let path_norm = norm(path);
    path_norm.starts_with(&format!("{dir_norm}\\"))
        || path.parent().map(norm).is_some_and(|parent| parent == dir_norm)
}

/// 读取 `HDROP` 中的最多 `MAX_DROP_BATCH_ITEMS` 条有效本地路径。
///
/// # Safety
/// `hdrop` 必须为有效且尚未调用 `DragFinish` 的 `HDROP` 句柄。
unsafe fn collect_dropped_paths(hdrop: HDROP) -> Vec<DroppedPath> {
    // SAFETY: 调用方确保 hdrop 有效且未释放。
    let count = (unsafe { DragQueryFileW(hdrop, 0xFFFF_FFFF, None) } as usize).min(MAX_DROP_BATCH_ITEMS);
    let mut items = Vec::with_capacity(count);
    for idx in 0..count {
        // SAFETY: idx < total，先查询不含结尾 NUL 的 UTF-16 长度。
        let len = unsafe { DragQueryFileW(hdrop, idx as u32, None) } as usize;
        if len == 0 {
            continue;
        }
        let mut buf = vec![0u16; len + 1];
        // SAFETY: 缓冲长度 len + 1 足以容纳路径与结尾 NUL。
        let take = (unsafe { DragQueryFileW(hdrop, idx as u32, Some(&mut buf)) } as usize).min(len);
        if take == 0 {
            continue;
        }
        let raw = String::from_utf16_lossy(&buf[..take]);
        let trimmed = raw.trim();
        let path = Path::new(trimmed);
        if !trimmed.is_empty() && path.exists() {
            items.push(DroppedPath { path: trimmed.to_string(), is_dir: path.is_dir() });
        }
    }
    items
}

/// 处理主窗口收到的 `WM_DROPFILES` 消息，并在所有返回路径通过 RAII 释放 `HDROP`。
///
/// # Safety
/// 必须在主 UI 线程调用，`hwnd` 需为主窗口句柄，`wparam` 需来自当前尚未释放的 `WM_DROPFILES`。
pub(super) unsafe fn handle_drop_files(hwnd: HWND, wparam: WPARAM) -> LRESULT {
    let guard = HDropGuard(HDROP(wparam.0 as *mut c_void));
    let hdrop = guard.0;
    if hdrop.0.is_null() {
        return LRESULT(0);
    }
    // SAFETY: try_borrow_host 在 UI 线程检查重入标志并独占借用宿主。
    let Some(mut host) = (unsafe { try_borrow_host(hwnd) }) else {
        return LRESULT(0);
    };
    if !host.app.is_expanded || host.app.is_ambient {
        return LRESULT(0);
    }
    if let Some(pending) = host.pending_hide {
        if pending.cancelable_by_pointer_move {
            host.cancel_pending_hide();
        } else {
            return LRESULT(0);
        }
    }

    let mut pt = POINT::default();
    // SAFETY: hdrop 在 guard 存活期间有效，pt 指向本栈帧可写 POINT。
    let _ = unsafe { DragQueryPoint(hdrop, &mut pt) };
    let scale = host.current_dpi() / 96.0;
    let zone = resolve_drop_zone(&host, pt.x as f32 / scale, pt.y as f32 / scale);

    // SAFETY: hdrop 经上方非空校验且 guard 尚未析构。
    let items = unsafe { collect_dropped_paths(hdrop) };
    if items.is_empty() {
        return LRESULT(0);
    }
    let mut existing_apps: Vec<(String, String)> = host
        .app
        .snapshot
        .all_apps_flat()
        .into_iter()
        .map(|a| (a.name, a.target))
        .collect();
    let reopen_group_id = match &zone {
        DropTargetZone::AppGroup { group_id, .. }
            if host.app.open_folder_id.as_deref() == Some(group_id.as_str()) => Some(group_id.clone()),
        _ => None,
    };

    let mut cfg = host.saved_config_for_mutation();
    let desktop_dirs = if cfg.should_scan_desktop() {
        crate::platform::app_scanner::collect_desktop_dirs()
    } else {
        Vec::new()
    };
    for item in &items {
        if item.is_dir {
            continue;
        }
        let p = Path::new(&item.path);
        if desktop_dirs.is_empty() || !desktop_dirs.iter().any(|d| path_within_dir(p, d)) {
            continue;
        }
        let file_name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let override_display = [file_name, stem].iter().find_map(|name| {
            if name.is_empty() {
                return None;
            }
            cfg.override_key_for_app(name)
                .and_then(|key| cfg.overrides.get(&key))
                .and_then(|entry| entry.display_name.as_deref())
                .map(str::trim)
                .filter(|display| !display.is_empty())
        });
        let hidden = cfg.filters.hidden_apps.iter().find(|h| {
            let ht = h.trim();
            !ht.is_empty()
                && (( !file_name.is_empty() && ht.eq_ignore_ascii_case(file_name))
                    || (!stem.is_empty() && ht.eq_ignore_ascii_case(stem))
                    || override_display.is_some_and(|dn| ht.eq_ignore_ascii_case(dn)))
        });
        if let Some(hidden) = hidden {
            existing_apps.push((hidden.clone(), item.path.clone()));
        }
    }
    let summary = drop_import::apply_drop_import(&mut cfg, &items, &existing_apps, &zone);
    let completing_onboarding = host.app.onboarding_active && summary.changed;
    if completing_onboarding {
        cfg.onboarding_completed = true;
    }
    if summary.changed {
        let reopen_names = reopen_group_id.as_deref().and_then(|gid| {
            cfg.resolved_folders()
                .into_iter()
                .find(|f| f.id == gid && f.kind == FolderKind::AppGroup)
                .map(|f| f.app_names)
        });
        if !host.persist_and_rescan(cfg) {
            return LRESULT(0);
        }
        if completing_onboarding {
            let _ = host.app.dismiss_onboarding();
            logger::info("用户通过外部拖放完成首次运行欢迎引导");
        }
        logger::info(&format!(
            "外部拖放导入完成: 新增文件夹={}, 新增应用={}, 入组={}, 置顶已有={}, 跳过重复={}",
            summary.folders_added, summary.apps_added, summary.group_added,
            summary.pinned_existing, summary.skipped_duplicates
        ));
        if let Some(gid) = reopen_group_id {
            if let Some(names) = reopen_names {
                if let Some(spec) = host.app.snapshot.folders.iter_mut().find(|f| f.id == gid) {
                    spec.app_names = names;
                }
            }
            host.open_folder_popover(&gid);
        }
    }
    if let Some(msg) = drop_import::format_drop_toast(&summary, host.app.ui_lang) {
        host.show_toast(&msg);
    }
    LRESULT(0)
}
