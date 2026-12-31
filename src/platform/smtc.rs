mod cover;
#[cfg(test)]
mod tests;
mod worker;

use crate::core::model::AppEvent;
use crate::core::music::{MusicCommand, MusicConfig, MusicSessionRaw, PlaybackStatus};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::core::RuntimeType;
use windows::Foundation::{AsyncStatus, IAsyncOperation};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionMediaProperties,
    GlobalSystemMediaTransportControlsSessionPlaybackInfo as PlaybackInfo,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as NativeStatus,
};
use windows::Storage::Streams::IRandomAccessStreamReference;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

const ASYNC_TIMEOUT: Duration = Duration::from_millis(1500);
const SHUTDOWN_JOIN_BOUND: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SmtcCommand {
    RefreshSessions,
    SendCommand(MusicCommand),
    UpdateConfig(MusicConfig),
    Shutdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WakeReason {
    Sessions,
    Current,
    Media,
    Playback,
    Timeline,
}

impl WakeReason {
    pub(super) fn priority(self) -> u8 {
        match self {
            Self::Sessions | Self::Current => 3,
            Self::Media => 2,
            Self::Playback => 1,
            Self::Timeline => 0,
        }
    }
}

pub(super) fn merge_wake_reason(current: WakeReason, incoming: WakeReason) -> WakeReason {
    if incoming.priority() > current.priority() {
        incoming
    } else {
        current
    }
}

pub(super) fn coalesce_wake_and_command<I>(
    initial: WakeReason,
    iter: I,
) -> (WakeReason, Option<SmtcCommand>)
where
    I: IntoIterator<Item = InternalMsg>,
{
    let mut merged = initial;
    for msg in iter {
        match msg {
            InternalMsg::Wake(reason) => merged = merge_wake_reason(merged, reason),
            InternalMsg::Command(cmd) => return (merged, Some(cmd)),
        }
    }
    (merged, None)
}

pub(super) enum InternalMsg {
    Command(SmtcCommand),
    Wake(WakeReason),
}

pub struct SmtcHandle {
    tx: Sender<InternalMsg>,
    done_rx: Receiver<()>,
    thread: Option<JoinHandle<()>>,
    stop: Arc<AtomicBool>,
}

impl SmtcHandle {
    pub fn spawn(
        hwnd_raw: isize,
        wake_msg: u32,
        event_tx: Sender<AppEvent>,
        config: MusicConfig,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let worker = worker::SmtcWorker {
            rx,
            tx: tx.clone(),
            event_tx,
            done_tx,
            hwnd_raw,
            wake_msg,
            config,
            stop: Arc::clone(&stop),
            manager: None,
            sessions_token: None,
            current_token: None,
            subs: Vec::new(),
            subscriptions_dirty: true,
            force_cover_refresh: true,
            active_session: None,
            last_sent: None,
            cover_track_key: None,
            cover_hash: None,
            retry_deadline: None,
        };
        let thread = thread::Builder::new()
            .name("edgewave-smtc".to_string())
            .spawn(move || worker.run())
            .ok();
        Self {
            tx,
            done_rx,
            thread,
            stop,
        }
    }

    pub fn refresh_sessions(&self) {
        let _ = self
            .tx
            .send(InternalMsg::Command(SmtcCommand::RefreshSessions));
    }

    pub fn send_command(&self, command: MusicCommand) {
        let _ = self
            .tx
            .send(InternalMsg::Command(SmtcCommand::SendCommand(command)));
    }

    pub fn update_config(&self, config: MusicConfig) {
        let _ = self
            .tx
            .send(InternalMsg::Command(SmtcCommand::UpdateConfig(config)));
    }

    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = self.tx.send(InternalMsg::Command(SmtcCommand::Shutdown));
        let finished = match self.done_rx.recv_timeout(SHUTDOWN_JOIN_BOUND) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => true,
            Err(RecvTimeoutError::Timeout) => false,
        };
        if finished {
            if let Some(handle) = self.thread.take() {
                let _ = handle.join();
            }
        }
    }
}

impl Drop for SmtcHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub(super) fn wait_async<T: RuntimeType + 'static>(
    operation: &IAsyncOperation<T>,
    stop: &AtomicBool,
) -> Result<T, String> {
    let deadline = Instant::now() + ASYNC_TIMEOUT;
    loop {
        if stop.load(Ordering::Acquire) {
            let _ = operation.Cancel();
            return Err("异步操作因停止信号取消".to_string());
        }
        let status = operation.Status().map_err(|e| e.to_string())?;
        if status == AsyncStatus::Completed {
            return operation.GetResults().map_err(|e| e.to_string());
        }
        if status == AsyncStatus::Canceled {
            return Err("异步操作已取消".to_string());
        }
        if status == AsyncStatus::Error {
            return Err("异步操作返回错误".to_string());
        }
        if Instant::now() >= deadline {
            let _ = operation.Cancel();
            return Err("异步操作超时 (1.5s)".to_string());
        }
        thread::sleep(Duration::from_millis(10));
    }
}

pub(super) fn wake_ui(hwnd_raw: isize, wake_msg: u32) {
    if hwnd_raw == 0 {
        return;
    }
    // SAFETY: PostMessageW 向主 UI 线程发送无数据轻量唤醒消息。
    unsafe {
        let _ = PostMessageW(HWND(hwnd_raw as *mut _), wake_msg, WPARAM(0), LPARAM(0));
    }
}

pub(super) fn map_status(status: NativeStatus) -> PlaybackStatus {
    match status.0 {
        4 => PlaybackStatus::Playing,
        5 => PlaybackStatus::Paused,
        3 => PlaybackStatus::Stopped,
        0 => PlaybackStatus::Closed,
        _ => PlaybackStatus::Unknown,
    }
}

pub(super) fn read_controls(info: &PlaybackInfo) -> (bool, bool, bool) {
    match info.Controls() {
        Ok(controls) => (
            controls.IsPlayEnabled().unwrap_or(true)
                || controls.IsPauseEnabled().unwrap_or(false),
            controls.IsNextEnabled().unwrap_or(true),
            controls.IsPreviousEnabled().unwrap_or(true),
        ),
        Err(_) => (true, true, true),
    }
}

pub(super) fn try_read_timeline(session: &Session) -> Option<(u64, u64)> {
    let timeline = session.GetTimelineProperties().ok()?;
    let start = timeline.StartTime().map(|v| v.Duration).unwrap_or(0).max(0);
    let end = timeline.EndTime().map(|v| v.Duration).unwrap_or(0).max(start);
    let position = timeline.Position().map(|v| v.Duration).unwrap_or(0);
    let duration_ms = ((end - start) / 10_000).max(0) as u64;
    let position_ms = ((position - start).max(0) / 10_000) as u64;
    Some((position_ms.min(duration_ms), duration_ms))
}

pub(super) fn read_timeline(session: &Session) -> (u64, u64) {
    try_read_timeline(session).unwrap_or((0, 0))
}

pub(super) fn quick_read_session(session: &Session) -> Option<MusicSessionRaw> {
    let aumid_raw = session.SourceAppUserModelId().ok()?.to_string_lossy();
    let aumid = normalize_aumid(&aumid_raw);
    let info = session.GetPlaybackInfo().ok()?;
    let status = map_status(info.PlaybackStatus().ok()?);
    let (can_play_pause, can_next, can_previous) = read_controls(&info);
    let (position_ms, duration_ms) = read_timeline(session);
    Some(MusicSessionRaw {
        app_id: normalize_process_name(&aumid),
        aumid,
        title: String::new(),
        artist: String::new(),
        album: String::new(),
        status,
        position_ms,
        duration_ms,
        is_current: false,
        can_play_pause,
        can_next,
        can_previous,
        has_cover: false,
    })
}

pub(super) fn read_media_properties(
    session: &Session,
    stop: &AtomicBool,
) -> (
    String,
    String,
    String,
    Option<IRandomAccessStreamReference>,
) {
    let Ok(operation) = session.TryGetMediaPropertiesAsync() else {
        return (String::new(), String::new(), String::new(), None);
    };
    let Ok(props): Result<GlobalSystemMediaTransportControlsSessionMediaProperties, _> =
        wait_async(&operation, stop)
    else {
        return (String::new(), String::new(), String::new(), None);
    };
    let title = props.Title().map(|v| v.to_string_lossy()).unwrap_or_default();
    let artist = props.Artist().map(|v| v.to_string_lossy()).unwrap_or_default();
    let album = props.AlbumTitle().map(|v| v.to_string_lossy()).unwrap_or_default();
    let thumbnail = props.Thumbnail().ok();
    (title, artist, album, thumbnail)
}

pub(crate) fn normalize_aumid(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"');
    let lower = trimmed.replace('/', "\\").to_ascii_lowercase();
    let without_shell = lower.strip_prefix("shell:").unwrap_or(&lower);
    without_shell.trim().to_string()
}

pub(crate) fn normalize_process_name(raw: &str) -> String {
    let normalized = normalize_aumid(raw);
    let leaf = normalized
        .rsplit(['\\', '!'])
        .next()
        .unwrap_or(normalized.as_str());
    leaf.trim_end_matches(".exe").to_string()
}
