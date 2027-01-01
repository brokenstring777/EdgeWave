//! 一次性后台更新任务的取数/下载/安装编排（运行于 `ew-updater` 线程，经事件通道回传主窗口）。

use super::{apply, winhttp};
use crate::core::logger;
use crate::core::model::AppEvent;
use crate::core::updater::{SemVer, UpdateErrorKind, UpdateStatus};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub(super) enum UpdaterJob {
    Check { manual: bool },
    Apply { version: SemVer },
}

pub(super) struct Waker {
    hwnd_raw: isize,
    wake_msg: u32,
    tx: Sender<AppEvent>,
}

impl Waker {
    pub(super) fn new(hwnd_raw: isize, wake_msg: u32, tx: Sender<AppEvent>) -> Self {
        Self {
            hwnd_raw,
            wake_msg,
            tx,
        }
    }

    fn emit(&self, status: UpdateStatus) {
        let _ = self.tx.send(AppEvent::UpdateStatusChanged(status));
        if self.hwnd_raw != 0 && self.wake_msg != 0 {
            // SAFETY: 仅向主窗口投递无数据唤醒消息；窗口已销毁时 PostMessageW 安全失败。
            unsafe {
                let _ = PostMessageW(
                    HWND(self.hwnd_raw as *mut _),
                    self.wake_msg,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }
}

pub(super) fn run_job(job: UpdaterJob, waker: &Waker, stop: &AtomicBool) {
    match job {
        UpdaterJob::Check { manual } => run_check(manual, waker, stop),
        UpdaterJob::Apply { version } => run_apply(version, waker, stop),
    }
}

fn run_check(manual: bool, waker: &Waker, stop: &AtomicBool) {
    logger::info(&format!("开始检查更新（manual={manual}）"));
    if stop.load(Ordering::Relaxed) {
        waker.emit(UpdateStatus::Failed {
            kind: UpdateErrorKind::Cancelled,
        });
        return;
    }
    match winhttp::fetch_latest_tag(stop) {
        Ok(latest) => {
            let current = crate::core::updater::current_version();
            if latest > current {
                logger::info(&format!(
                    "发现新版本: latest={}, current={}",
                    latest.tag(),
                    current.tag()
                ));
                waker.emit(UpdateStatus::Available { version: latest });
            } else {
                logger::info(&format!(
                    "当前已是最新版本: current={}, latest={}",
                    current.tag(),
                    latest.tag()
                ));
                waker.emit(UpdateStatus::UpToDate { current, latest });
            }
        }
        Err(kind) => {
            if kind == UpdateErrorKind::Cancelled {
                logger::info("更新检查已取消");
            } else {
                logger::warn(&format!("检查更新失败: kind={kind:?}"));
            }
            waker.emit(UpdateStatus::Failed { kind });
        }
    }
}

fn run_apply(version: SemVer, waker: &Waker, stop: &AtomicBool) {
    logger::info(&format!("开始下载并校验更新: version={}", version.tag()));
    let mut on_progress = |pct: Option<u8>| {
        waker.emit(UpdateStatus::Downloading {
            version,
            progress_pct: pct,
        });
    };
    let mut on_verifying = || {
        waker.emit(UpdateStatus::Verifying { version });
    };
    let staged = match apply::stage_and_verify(version, stop, &mut on_progress, &mut on_verifying) {
        Ok(staged) => staged,
        Err(kind) => {
            log_apply_error("下载校验", kind);
            waker.emit(UpdateStatus::Failed { kind });
            return;
        }
    };
    match apply::apply_staged(version, &staged, stop) {
        Ok(status) => {
            match &status {
                UpdateStatus::Restarting { .. } => {
                    logger::info("更新已就地替换，新进程已拉起并携带 --wait-pid");
                }
                UpdateStatus::FallbackDownloaded { .. } => {
                    logger::info("更新已降级复制到下载目录，等待用户手动覆盖");
                }
                _ => {}
            }
            waker.emit(status);
        }
        Err(kind) => {
            log_apply_error("解压替换", kind);
            waker.emit(UpdateStatus::Failed { kind });
        }
    }
}

fn log_apply_error(stage: &str, kind: UpdateErrorKind) {
    if kind == UpdateErrorKind::Cancelled {
        logger::info(&format!("更新{stage}已取消"));
    } else {
        logger::warn(&format!("更新{stage}失败: kind={kind:?}"));
    }
}
