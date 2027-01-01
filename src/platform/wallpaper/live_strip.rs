//! 动态壁纸实时折射窄条抓取：缓存 `WorkerW` 渲染子窗 `HWND`、复用 GDI 缓冲与懒驻留空闲自毁抓帧线程。

mod bgra_pool;
mod gdi_cache;

use self::gdi_cache::LiveStripGdiCache;
#[cfg(test)]
pub(super) use self::gdi_cache::{should_rebuild_full_buffer, should_rebuild_out_buffer};
pub use self::bgra_pool::{
    clear_live_strip_bgra_pool, recycle_live_strip_bgra, LiveStripBgraGuard,
};

use super::bounded::{print_window_in_flight, BoundedOutcome, InFlightResetGuard};
use super::dynamic::{
    find_dynamic_wallpaper_hwnd, is_dynamic_wallpaper_tree_responsive, is_hwnd_responsive,
};
use super::{
    DYNAMIC_PROBE_TIMEOUT_MS, PRINT_WINDOW_CANCEL_SLICE, PRINT_WINDOW_TIMEOUT,
    PRINT_WINDOW_TIMEOUT_LOGGED,
};
use crate::core::logger;
use crate::core::theme_luminance::is_likely_black_frame_bgra;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsWindow, IsWindowVisible};

/// 专用抓帧工作线程空闲超时；到期立即释放全部 GDI 位图/DC 并退出线程。
pub(super) const LIVE_STRIP_IDLE_TIMEOUT: Duration = Duration::from_secs(5);

static CACHED_DYNAMIC_HWND: AtomicIsize = AtomicIsize::new(0);
static NEXT_WORKER_ID: AtomicU64 = AtomicU64::new(1);
static LIVE_STRIP_WORKER: Mutex<Option<StripWorkerHandle>> = Mutex::new(None);

/// 缓存 `HWND` 矩形有效性判定（纯逻辑可测）：宽高均需 `>= 200 px`。
pub(super) fn is_valid_cached_hwnd_rect(rect: (i32, i32, i32, i32)) -> bool {
    (rect.2 - rect.0) >= 200 && (rect.3 - rect.1) >= 200
}

struct StripCaptureJob {
    target_raw: isize,
    strip_x: i32,
    strip_y: i32,
    strip_w_px: u32,
    strip_h_px: u32,
    in_flight_guard: InFlightResetGuard,
    reply_tx: mpsc::SyncSender<Option<(u32, u32, Vec<u8>)>>,
}

enum StripWorkerCmd {
    Capture(StripCaptureJob),
    Release,
}

struct StripWorkerHandle {
    id: u64,
    tx: mpsc::SyncSender<StripWorkerCmd>,
}

struct WorkerSlotCleanupGuard(u64);

impl Drop for WorkerSlotCleanupGuard {
    fn drop(&mut self) {
        let mut slot = LIVE_STRIP_WORKER.lock().unwrap_or_else(|e| e.into_inner());
        if slot.as_ref().is_some_and(|h| h.id == self.0) {
            *slot = None;
        }
    }
}

fn spawn_strip_worker() -> Option<StripWorkerHandle> {
    let id = NEXT_WORKER_ID.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = mpsc::sync_channel::<StripWorkerCmd>(1);
    thread::Builder::new()
        .name("ew-wp-strip".to_string())
        .spawn(move || {
            let _cleanup = WorkerSlotCleanupGuard(id);
            let mut cache: Option<LiveStripGdiCache> = None;
            let mut pending: Option<StripWorkerCmd> = None;
            loop {
                let cmd = match pending.take() {
                    Some(c) => c,
                    None => match rx.recv_timeout(LIVE_STRIP_IDLE_TIMEOUT) {
                        Ok(c) => c,
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            // 持锁复查队列并摘除槽位，彻底消除超时退出与 `try_send` 的竞态丢单。
                            let mut slot =
                                LIVE_STRIP_WORKER.lock().unwrap_or_else(|e| e.into_inner());
                            match rx.try_recv() {
                                Ok(StripWorkerCmd::Capture(job)) => {
                                    pending = Some(StripWorkerCmd::Capture(job));
                                    continue;
                                }
                                Ok(StripWorkerCmd::Release) | Err(_) => {
                                    if slot.as_ref().is_some_and(|h| h.id == id) {
                                        *slot = None;
                                    }
                                    // 抓帧线程空闲自毁：同步清空帧缓冲回收池，确保 0 字节滞留。
                                    clear_live_strip_bgra_pool();
                                    break;
                                }
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    },
                };

                match cmd {
                    StripWorkerCmd::Capture(job) => {
                        let StripCaptureJob {
                            target_raw,
                            strip_x,
                            strip_y,
                            strip_w_px,
                            strip_h_px,
                            in_flight_guard,
                            reply_tx,
                        } = job;
                        let res = if let Some(c) = match cache.as_mut() {
                            Some(existing) => Some(existing),
                            None => {
                                cache = LiveStripGdiCache::new();
                                cache.as_mut()
                            }
                        } {
                            // SAFETY: 仅本线程独占 `LiveStripGdiCache`，`target_raw` 来自已校验 HWND。
                            match unsafe {
                                c.capture(
                                    HWND(target_raw as *mut _),
                                    strip_x,
                                    strip_y,
                                    strip_w_px,
                                    strip_h_px,
                                )
                            } {
                                Ok(frame) => frame,
                                Err(()) => {
                                    CACHED_DYNAMIC_HWND.store(0, Ordering::Release);
                                    None
                                }
                            }
                        } else {
                            None
                        };
                        // 先于 `reply_tx.send` 释放单飞锁，确保收到回执时门禁已复归。
                        drop(in_flight_guard);
                        let _ = reply_tx.send(res);
                    }
                    StripWorkerCmd::Release => break,
                }
            }
            drop(cache);
        })
        .ok()?;
    Some(StripWorkerHandle { id, tx })
}

fn dispatch_and_wait_strip(
    target_raw: isize,
    strip_x: i32,
    strip_y: i32,
    strip_w_px: u32,
    strip_h_px: u32,
    shutdown: &AtomicBool,
) -> BoundedOutcome<(u32, u32, Vec<u8>)> {
    if shutdown.load(Ordering::Acquire) {
        return BoundedOutcome::Cancelled;
    }
    let gate = print_window_in_flight();
    if gate
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return BoundedOutcome::Busy;
    }
    let (reply_tx, reply_rx) = mpsc::sync_channel::<Option<(u32, u32, Vec<u8>)>>(1);
    let mut job = Some(StripCaptureJob {
        target_raw,
        strip_x,
        strip_y,
        strip_w_px,
        strip_h_px,
        in_flight_guard: InFlightResetGuard(Arc::clone(gate)),
        reply_tx,
    });

    let dispatched_id = {
        let mut slot = LIVE_STRIP_WORKER.lock().unwrap_or_else(|e| e.into_inner());
        let mut sent_id = None;
        for _ in 0..2 {
            if slot.is_none() {
                *slot = spawn_strip_worker();
            }
            let Some(handle) = slot.as_ref() else {
                break;
            };
            let id = handle.id;
            let Some(j) = job.take() else {
                break;
            };
            match handle.tx.try_send(StripWorkerCmd::Capture(j)) {
                Ok(()) => {
                    sent_id = Some(id);
                    break;
                }
                Err(mpsc::TrySendError::Disconnected(StripWorkerCmd::Capture(returned))) => {
                    job = Some(returned);
                    *slot = None;
                }
                Err(mpsc::TrySendError::Full(StripWorkerCmd::Capture(returned))) => {
                    job = Some(returned);
                    break;
                }
                Err(
                    mpsc::TrySendError::Full(StripWorkerCmd::Release)
                    | mpsc::TrySendError::Disconnected(StripWorkerCmd::Release),
                ) => {
                    break;
                }
            }
        }
        sent_id
    };

    let Some(worker_id) = dispatched_id else {
        drop(job);
        return BoundedOutcome::Completed(None);
    };

    let deadline = Instant::now() + PRINT_WINDOW_TIMEOUT;
    let slice = PRINT_WINDOW_CANCEL_SLICE.max(Duration::from_millis(1));
    loop {
        if shutdown.load(Ordering::Acquire) {
            return BoundedOutcome::Cancelled;
        }
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            // 超时熔断：摘除可能卡死的线程引用，避免后续复用死锁通道（`in_flight` 维持锁定防堆叠）。
            let mut slot = LIVE_STRIP_WORKER.lock().unwrap_or_else(|e| e.into_inner());
            if slot.as_ref().is_some_and(|h| h.id == worker_id) {
                *slot = None;
            }
            return BoundedOutcome::TimedOut;
        };
        if remaining.is_zero() {
            let mut slot = LIVE_STRIP_WORKER.lock().unwrap_or_else(|e| e.into_inner());
            if slot.as_ref().is_some_and(|h| h.id == worker_id) {
                *slot = None;
            }
            return BoundedOutcome::TimedOut;
        }
        match reply_rx.recv_timeout(remaining.min(slice)) {
            Ok(val) => return BoundedOutcome::Completed(val),
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let mut slot = LIVE_STRIP_WORKER.lock().unwrap_or_else(|e| e.into_inner());
                if slot.as_ref().is_some_and(|h| h.id == worker_id) {
                    *slot = None;
                }
                return BoundedOutcome::Completed(None);
            }
        }
    }
}

/// 显式释放专用抓帧线程及其持有的 GDI 位图/DC 缓存（面板收起、停用实时刷新、深休眠与退出时调用）。
pub fn release_live_strip_cache() {
    let handle = {
        let mut slot = LIVE_STRIP_WORKER.lock().unwrap_or_else(|e| e.into_inner());
        slot.take()
    };
    if let Some(h) = handle {
        let _ = h.tx.try_send(StripWorkerCmd::Release);
        drop(h);
    }
    // 同步清空帧缓冲回收池：面板隐藏 / 停用实时刷新 / 深休眠 / 退出后不再残留大块堆内存。
    clear_live_strip_bgra_pool();
}

fn resolve_cached_dynamic_hwnd() -> Option<HWND> {
    let cached_raw = CACHED_DYNAMIC_HWND.load(Ordering::Acquire);
    if cached_raw != 0 {
        let hwnd = HWND(cached_raw as *mut _);
        // SAFETY: 仅做 O(1) 窗口存活/可见/矩形/消息探活校验。
        let valid = unsafe {
            if IsWindow(hwnd).as_bool() && IsWindowVisible(hwnd).as_bool() {
                let mut rc = RECT::default();
                GetWindowRect(hwnd, &mut rc).is_ok()
                    && is_valid_cached_hwnd_rect((rc.left, rc.top, rc.right, rc.bottom))
                    && is_hwnd_responsive(hwnd, DYNAMIC_PROBE_TIMEOUT_MS)
            } else {
                false
            }
        };
        if valid {
            return Some(hwnd);
        }
        CACHED_DYNAMIC_HWND.store(0, Ordering::Release);
    }

    let found = find_dynamic_wallpaper_hwnd()?;
    if !is_dynamic_wallpaper_tree_responsive(found, DYNAMIC_PROBE_TIMEOUT_MS) {
        return None;
    }
    CACHED_DYNAMIC_HWND.store(found.0 as isize, Ordering::Release);
    Some(found)
}

fn downsample_strip_64x36(w: u32, h: u32, bgra: &[u8]) -> Option<Vec<u8>> {
    const DST_W: usize = 64;
    const DST_H: usize = 36;
    if w == 0 || h == 0 {
        return None;
    }
    let expected = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    if bgra.len() < expected {
        return None;
    }
    let (sw, sh) = (w as usize, h as usize);
    let mut out = vec![0u8; DST_W * DST_H * 4];
    for dy in 0..DST_H {
        let sy = ((dy * sh + sh / 2) / DST_H).min(sh - 1);
        for dx in 0..DST_W {
            let sx = ((dx * sw + sw / 2) / DST_W).min(sw - 1);
            let src = (sy * sw + sx) * 4;
            let dst = (dy * DST_W + dx) * 4;
            out[dst..dst + 4].copy_from_slice(&bgra[src..src + 4]);
        }
    }
    Some(out)
}

/// 动态壁纸实时跟随的后台 WorkerW 直采入口：静态壁纸/宿主无响应/超时/全黑帧一律返回 `None`。
pub fn capture_dynamic_backdrop_strip(
    strip_x: i32,
    strip_y: i32,
    strip_w_px: u32,
    strip_h_px: u32,
    want_thumb: bool,
    shutdown: &AtomicBool,
) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
    if shutdown.load(Ordering::Acquire) {
        return None;
    }
    let target = resolve_cached_dynamic_hwnd()?;
    let outcome = dispatch_and_wait_strip(
        target.0 as isize,
        strip_x,
        strip_y,
        strip_w_px,
        strip_h_px,
        shutdown,
    );
    let (w, h, bgra) = match outcome {
        BoundedOutcome::Completed(Some(frame)) => {
            PRINT_WINDOW_TIMEOUT_LOGGED.store(false, Ordering::Release);
            frame
        }
        BoundedOutcome::TimedOut => {
            CACHED_DYNAMIC_HWND.store(0, Ordering::Release);
            if !PRINT_WINDOW_TIMEOUT_LOGGED.swap(true, Ordering::AcqRel) {
                logger::warn("动态壁纸实时折射抓帧超时，保留当前底图");
            }
            return None;
        }
        _ => return None,
    };
    let thumb = match downsample_strip_64x36(w, h, &bgra) {
        Some(thumb) => thumb,
        None => {
            // 缩略失败：整块帧缓冲直接释放，不进入回收池。
            drop(bgra);
            return None;
        }
    };
    if is_likely_black_frame_bgra(&thumb) {
        // 全黑帧保底：整块帧缓冲直接释放，不进入回收池。
        drop(bgra);
        return None;
    }
    Some((bgra, want_thumb.then_some(thumb)))
}
