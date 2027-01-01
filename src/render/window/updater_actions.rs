//! 宿主层更新接线：手动/自动检查调度、应用下载、状态事件处理、轻 Toast、
//! 只读降级定位压缩包，以及经由 `WM_CLOSE` 触发的优雅热重启退出。

use super::{WindowHost, TIMER_UPDATE_AUTO_CHECK, WM_APP_WAKE};
use crate::core::logger;
use crate::core::paths;
use crate::core::settings_ui::texts::{
    update_available_toast, update_error_text, update_fallback_toast, update_uptodate_toast,
};
use crate::core::updater::{
    decode_update_state, encode_update_state, should_auto_check, UpdateErrorKind, UpdateStatus,
    RELEASES_PAGE_URL,
};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, PostMessageW, SetTimer, WM_CLOSE};

const AUTO_CHECK_DELAY_MS: u32 = 60_000;

fn unix_now_sec() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl WindowHost {
    /// 仅在隐藏冷启动（`smoke_ms.is_none()`）且配置开启 `updates.auto_check` 时，武装延迟 60s 的一次性定时器。
    pub(super) fn arm_update_auto_check_timer(&mut self) {
        if !self.app.config.updates.auto_check {
            return;
        }
        // SAFETY: 一次性定时器；触发时在 `on_update_auto_check_timer` 首行立即 KillTimer。
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_UPDATE_AUTO_CHECK, AUTO_CHECK_DELAY_MS, None);
        }
        logger::info("已武装自动检查更新定时器（启动后 60s 触发）");
    }

    /// `TIMER_UPDATE_AUTO_CHECK` 到期：读取 `update_state.txt` 判定 24h 间隔后静默发起检查。
    pub(super) fn on_update_auto_check_timer(&mut self) {
        // SAFETY: 一次性定时器，触发即取消。
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_UPDATE_AUTO_CHECK);
        }
        let auto_check = self.app.config.updates.auto_check;
        let last = std::fs::read_to_string(paths::update_state_path())
            .ok()
            .and_then(|content| decode_update_state(&content))
            .unwrap_or(0);
        let now = unix_now_sec();
        if !should_auto_check(auto_check, now, last) {
            logger::info(&format!(
                "自动检查更新已跳过 (auto_check={auto_check}, last={last}, now={now})"
            ));
            return;
        }
        if self.updater.is_busy() || self.update_status.is_busy() {
            logger::info("自动检查更新跳过：已有更新任务在进行");
            return;
        }
        self.start_update_check(false);
    }

    /// 发起更新检查（`manual=true` 为用户主动触发，允许 Toast/警告反馈；`false` 为静默自动检查）。
    pub(super) fn start_update_check(&mut self, manual: bool) {
        if self.updater.is_busy() || self.update_status.is_busy() {
            return;
        }
        self.update_manual_active = manual;
        self.set_update_status(UpdateStatus::Checking { manual });
        let started = self.updater.start_check(
            manual,
            self.hwnd.0 as isize,
            WM_APP_WAKE,
            self.event_tx.clone(),
        );
        if !started {
            logger::warn("启动更新检查线程失败");
            self.set_update_status(UpdateStatus::Failed {
                kind: UpdateErrorKind::Network,
            });
        }
    }

    /// 对已发现的新版本发起下载、校验与安装。
    pub(super) fn start_update_apply(&mut self) {
        if self.updater.is_busy() || self.update_status.is_busy() {
            return;
        }
        let UpdateStatus::Available { version } = self.update_status.clone() else {
            return;
        };
        self.update_manual_active = true;
        self.set_update_status(UpdateStatus::Downloading {
            version,
            progress_pct: Some(0),
        });
        let started = self.updater.start_apply(
            version,
            self.hwnd.0 as isize,
            WM_APP_WAKE,
            self.event_tx.clone(),
        );
        if !started {
            logger::warn("启动更新下载线程失败");
            self.set_update_status(UpdateStatus::Failed {
                kind: UpdateErrorKind::Network,
            });
        }
    }

    /// 降级完成后在资源管理器中选中已校验的压缩包。
    pub(super) fn reveal_update_zip(&mut self) {
        let UpdateStatus::FallbackDownloaded { zip_path, .. } = self.update_status.clone() else {
            return;
        };
        if let Err(err) = crate::platform::updater::reveal_zip_in_explorer(&zip_path) {
            logger::warn(&format!("定位已下载更新压缩包失败: {err}"));
        }
    }

    /// 通过白名单 HTTPS 打开官方发布页。
    pub(super) fn open_releases_page(&mut self) {
        if let Err(err) = crate::platform::launcher::open_allowed_uri(RELEASES_PAGE_URL) {
            logger::warn(&format!("打开发布页失败: {err}"));
        }
    }

    /// 处理 `AppEvent::UpdateStatusChanged`：同步设置页只读状态、反馈 Toast、触发热重启退出。
    pub(super) fn on_update_status_changed(&mut self, status: UpdateStatus) {
        let manual = self.update_manual_active;
        let lang = self.app.ui_lang;
        let was_checking = matches!(self.update_status, UpdateStatus::Checking { .. });

        match &status {
            UpdateStatus::Checking { .. } => logger::info("更新状态: 正在检查"),
            UpdateStatus::UpToDate { current, latest } => {
                if current == latest {
                    logger::info(&format!("更新状态: 已是最新版本 {}", current.tag()));
                } else {
                    logger::info(&format!(
                        "更新状态: 当前版本 {} 高于线上最新 {}",
                        current.tag(),
                        latest.tag()
                    ));
                }
                if was_checking {
                    self.record_update_check_timestamp();
                }
                if manual {
                    let msg = update_uptodate_toast(*current, *latest, lang);
                    self.emit_update_feedback(&msg, false);
                }
            }
            UpdateStatus::Available { version } => {
                logger::info(&format!("更新状态: 发现新版本 {}", version.tag()));
                if was_checking {
                    self.record_update_check_timestamp();
                }
                let msg = update_available_toast(*version, lang);
                if manual {
                    self.emit_update_feedback(&msg, false);
                } else if self.app.is_expanded && !self.app.is_ambient {
                    self.show_toast(&msg);
                } else {
                    self.pending_update_toast = Some(msg);
                }
            }
            UpdateStatus::Downloading {
                version,
                progress_pct,
            } => {
                if *progress_pct == Some(0) {
                    logger::info(&format!("更新状态: 开始下载 {}", version.tag()));
                }
            }
            UpdateStatus::Verifying { version } => {
                logger::info(&format!("更新状态: 正在校验 {}", version.tag()));
            }
            UpdateStatus::FallbackDownloaded { version, reason, .. } => {
                logger::info(&format!(
                    "更新状态: 只读/包管理器降级完成 {} ({reason:?})",
                    version.tag()
                ));
                let msg = update_fallback_toast(*reason, lang);
                self.emit_update_feedback(msg, false);
                self.set_update_status(status.clone());
                self.reveal_update_zip();
                return;
            }
            UpdateStatus::Restarting { version } => {
                logger::info(&format!("更新状态: 正在重启以应用 {}", version.tag()));
                self.set_update_status(status.clone());
                // SAFETY: 向主窗口投递 WM_CLOSE，由消息循环在本次事件处理返回后优雅销毁窗口并退出。
                unsafe {
                    let _ = PostMessageW(self.hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                return;
            }
            UpdateStatus::Failed { kind } => {
                logger::warn(&format!("更新状态: 失败 ({kind:?})"));
                if was_checking {
                    self.record_update_check_timestamp();
                }
                if manual {
                    let msg = update_error_text(*kind, lang);
                    self.emit_update_feedback(msg, *kind != UpdateErrorKind::Cancelled);
                }
            }
            UpdateStatus::Idle => {}
        }
        self.set_update_status(status);
    }

    pub(super) fn flush_pending_update_toast(&mut self) {
        if !self.app.is_expanded || self.app.is_ambient || self.app.toast.is_some() {
            return;
        }
        if let Some(msg) = self.pending_update_toast.take() {
            self.show_toast(&msg);
        }
    }

    fn set_update_status(&mut self, status: UpdateStatus) {
        self.update_status = status;
        self.sync_settings_external_only();
    }

    fn emit_update_feedback(&mut self, msg: &str, warning: bool) {
        if self.app.is_expanded && !self.app.is_ambient {
            self.show_toast(msg);
        } else if warning && self.settings_window.is_none() {
            self.notify_warning(msg);
        }
    }

    /// 以十进制 Unix 秒写入 `update_state.txt`（绝不触碰 `config.toml`）。
    fn record_update_check_timestamp(&self) {
        let path = paths::update_state_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let body = encode_update_state(unix_now_sec());
        if let Err(err) = std::fs::write(&path, body.as_bytes()) {
            logger::warn(&format!(
                "写入更新时间戳状态文件失败 ({}): {err}",
                logger::redact_path(&path.to_string_lossy())
            ));
        }
    }
}
