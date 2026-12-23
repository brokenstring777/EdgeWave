use super::bounded::{run_bounded_with_cancel, BoundedOutcome};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

#[test]
fn bounded_capture_completes_fast_and_resets_gate() {
    let gate = Arc::new(AtomicBool::new(false));
    let shutdown = AtomicBool::new(false);
    let res = run_bounded_with_cancel(
        &gate,
        Duration::from_millis(300),
        Duration::from_millis(10),
        &shutdown,
        || Some(42usize),
    );
    assert_eq!(res, BoundedOutcome::Completed(Some(42)));
    assert!(!gate.load(Ordering::Acquire));
}

#[test]
fn bounded_capture_resets_gate_across_iterations_and_panic() {
    let gate = Arc::new(AtomicBool::new(false));
    let shutdown = AtomicBool::new(false);
    for i in 0..100usize {
        let res = run_bounded_with_cancel(
            &gate,
            Duration::from_millis(300),
            Duration::from_millis(10),
            &shutdown,
            move || Some(i),
        );
        assert_eq!(res, BoundedOutcome::Completed(Some(i)));
        assert!(
            !gate.load(Ordering::Acquire),
            "iteration {i}: gate must be released before Completed returns"
        );
    }

    let panicked = run_bounded_with_cancel::<usize>(
        &gate,
        Duration::from_millis(300),
        Duration::from_millis(10),
        &shutdown,
        || panic!("simulated capture panic"),
    );
    assert_eq!(panicked, BoundedOutcome::Completed(None));
    assert!(
        !gate.load(Ordering::Acquire),
        "gate must be released when worker panics"
    );

    let recovered = run_bounded_with_cancel(
        &gate,
        Duration::from_millis(300),
        Duration::from_millis(10),
        &shutdown,
        || Some(123usize),
    );
    assert_eq!(recovered, BoundedOutcome::Completed(Some(123)));
    assert!(!gate.load(Ordering::Acquire));
}

#[test]
fn bounded_capture_cancels_promptly_on_shutdown() {
    let gate = Arc::new(AtomicBool::new(false));
    let shutdown = Arc::new(AtomicBool::new(false));
    let (release_tx, release_rx) = mpsc::channel::<()>();

    let shutdown_trigger = Arc::clone(&shutdown);
    let trigger = thread::spawn(move || {
        thread::sleep(Duration::from_millis(30));
        shutdown_trigger.store(true, Ordering::Release);
    });

    let started = Instant::now();
    let res = run_bounded_with_cancel(
        &gate,
        Duration::from_millis(1000),
        Duration::from_millis(10),
        &shutdown,
        move || {
            let _ = release_rx.recv_timeout(Duration::from_millis(500));
            Some(1usize)
        },
    );
    let elapsed = started.elapsed();
    let _ = release_tx.send(());
    let _ = trigger.join();

    assert_eq!(res, BoundedOutcome::Cancelled);
    assert!(
        elapsed < Duration::from_millis(250),
        "退出取消应在远小于超时值内返回，实际 {:?}",
        elapsed
    );
}

#[test]
fn bounded_capture_times_out_and_circuit_breaks_while_in_flight() {
    let gate = Arc::new(AtomicBool::new(false));
    let shutdown = AtomicBool::new(false);
    let (release_tx, release_rx) = mpsc::channel::<()>();

    let first = run_bounded_with_cancel(
        &gate,
        Duration::from_millis(45),
        Duration::from_millis(10),
        &shutdown,
        move || {
            let _ = release_rx.recv_timeout(Duration::from_millis(600));
            Some(7usize)
        },
    );
    assert_eq!(first, BoundedOutcome::TimedOut);
    assert!(gate.load(Ordering::Acquire));

    let second = run_bounded_with_cancel(
        &gate,
        Duration::from_millis(200),
        Duration::from_millis(10),
        &shutdown,
        || Some(9usize),
    );
    assert_eq!(second, BoundedOutcome::Busy);

    let _ = release_tx.send(());
    let wait_deadline = Instant::now() + Duration::from_millis(500);
    while gate.load(Ordering::Acquire) && Instant::now() < wait_deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(!gate.load(Ordering::Acquire));

    let third = run_bounded_with_cancel(
        &gate,
        Duration::from_millis(200),
        Duration::from_millis(10),
        &shutdown,
        || Some(99usize),
    );
    assert_eq!(third, BoundedOutcome::Completed(Some(99)));
}
