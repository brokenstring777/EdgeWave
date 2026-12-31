use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

pub(super) fn print_window_in_flight() -> &'static Arc<AtomicBool> {
    static GATE: OnceLock<Arc<AtomicBool>> = OnceLock::new();
    GATE.get_or_init(|| Arc::new(AtomicBool::new(false)))
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum BoundedOutcome<T> {
    Completed(Option<T>),
    Cancelled,
    TimedOut,
    Busy,
}

pub(super) struct InFlightResetGuard(pub(super) Arc<AtomicBool>);

impl Drop for InFlightResetGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// 在独立短命线程中执行可能阻塞的跨进程抓取，并支持有界超时、退出快速取消与单次在途熔断。
pub(super) fn run_bounded_with_cancel<T: Send + 'static>(
    in_flight: &Arc<AtomicBool>,
    timeout: Duration,
    poll_slice: Duration,
    shutdown: &AtomicBool,
    work: impl FnOnce() -> Option<T> + Send + 'static,
) -> BoundedOutcome<T> {
    if shutdown.load(Ordering::Acquire) {
        return BoundedOutcome::Cancelled;
    }
    if in_flight
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return BoundedOutcome::Busy;
    }
    let flag = Arc::clone(in_flight);
    let (tx, rx) = mpsc::sync_channel::<Option<T>>(1);
    if thread::Builder::new()
        .name("ew-wp-capture".to_string())
        .spawn(move || {
            // 先于 `tx.send`（或 panic 展开关闭 `tx`）释放熔断门，
            // 借助 channel 的 happens-before 保证主线程收到结果时 `in_flight` 已为 `false`。
            let guard = InFlightResetGuard(flag);
            let res = work();
            drop(guard);
            let _ = tx.send(res);
        })
        .is_err()
    {
        in_flight.store(false, Ordering::Release);
        return BoundedOutcome::Completed(None);
    }

    let deadline = Instant::now() + timeout;
    let slice = poll_slice.max(Duration::from_millis(1));
    loop {
        if shutdown.load(Ordering::Acquire) {
            return BoundedOutcome::Cancelled;
        }
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            return BoundedOutcome::TimedOut;
        };
        if remaining.is_zero() {
            return BoundedOutcome::TimedOut;
        }
        match rx.recv_timeout(remaining.min(slice)) {
            Ok(val) => return BoundedOutcome::Completed(val),
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => return BoundedOutcome::Completed(None),
        }
    }
}
