use super::cover::{
    decide_cover_publish, decode_cover_from_reference, CoverPublishDecision,
};
use super::{
    coalesce_wake_and_command, map_status, normalize_aumid, quick_read_session, read_controls,
    read_media_properties, try_read_timeline, wait_async, wake_ui, InternalMsg, SmtcCommand,
    WakeReason,
};
use crate::core::logger;
use crate::core::model::AppEvent;
use crate::core::music::{
    select_session, MusicCommand, MusicConfig, MusicSessionRaw, MusicSnapshot, PlaybackStatus,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Foundation::{EventRegistrationToken, TypedEventHandler};
use windows::Media::Control::{
    CurrentSessionChangedEventArgs, GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as SessionManager,
    MediaPropertiesChangedEventArgs, PlaybackInfoChangedEventArgs, SessionsChangedEventArgs,
    TimelinePropertiesChangedEventArgs,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

const COVER_RETRY_DELAY: Duration = Duration::from_millis(350);

pub(super) struct SmtcWorker {
    pub(super) rx: Receiver<InternalMsg>,
    pub(super) tx: Sender<InternalMsg>,
    pub(super) event_tx: Sender<AppEvent>,
    pub(super) done_tx: Sender<()>,
    pub(super) hwnd_raw: isize,
    pub(super) wake_msg: u32,
    pub(super) config: MusicConfig,
    pub(super) stop: Arc<AtomicBool>,
    pub(super) manager: Option<SessionManager>,
    pub(super) sessions_token: Option<EventRegistrationToken>,
    pub(super) current_token: Option<EventRegistrationToken>,
    pub(super) subs: Vec<SessionSub>,
    pub(super) subscriptions_dirty: bool,
    pub(super) force_cover_refresh: bool,
    pub(super) active_session: Option<Session>,
    pub(super) last_sent: Option<MusicSnapshot>,
    pub(super) cover_track_key: Option<u64>,
    pub(super) cover_hash: Option<u64>,
    pub(super) retry_deadline: Option<Instant>,
}

pub(super) struct SessionSub {
    session: Session,
    media: Option<EventRegistrationToken>,
    playback: Option<EventRegistrationToken>,
    timeline: Option<EventRegistrationToken>,
}

impl SessionSub {
    fn detach(self) {
        if let Some(token) = self.media {
            let _ = self.session.RemoveMediaPropertiesChanged(token);
        }
        if let Some(token) = self.playback {
            let _ = self.session.RemovePlaybackInfoChanged(token);
        }
        if let Some(token) = self.timeline {
            let _ = self.session.RemoveTimelinePropertiesChanged(token);
        }
    }
}

impl SmtcWorker {
    pub(super) fn run(mut self) {
        // SAFETY: 本独立线程成对调用 CoInitializeEx(MTA) 与 CoUninitialize。
        let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
        if !com_ok {
            logger::warn("SMTC 线程 COM MTA 初始化失败，音乐脉动带自动降级为无音乐");
        }
        self.ensure_manager();
        self.refresh(false, false);
        let mut pending_command: Option<SmtcCommand> = None;
        loop {
            if self.stop.load(Ordering::Acquire) {
                break;
            }
            let message = if let Some(cmd) = pending_command.take() {
                Some(InternalMsg::Command(cmd))
            } else if let Some(deadline) = self.retry_deadline {
                let now = Instant::now();
                if now >= deadline {
                    self.retry_deadline = None;
                    self.refresh(true, true);
                    continue;
                }
                match self.rx.recv_timeout(deadline - now) {
                    Ok(msg) => Some(msg),
                    Err(RecvTimeoutError::Timeout) => {
                        self.retry_deadline = None;
                        self.refresh(true, true);
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            } else {
                match self.rx.recv() {
                    Ok(msg) => Some(msg),
                    Err(_) => break,
                }
            };
            let Some(msg) = message else {
                continue;
            };
            match msg {
                InternalMsg::Wake(reason) => {
                    let (merged, next_cmd) = coalesce_wake_and_command(reason, self.rx.try_iter());
                    pending_command = next_cmd;
                    if matches!(pending_command, Some(SmtcCommand::Shutdown))
                        || self.stop.load(Ordering::Acquire)
                    {
                        break;
                    }
                    self.handle_wake(merged);
                }
                InternalMsg::Command(SmtcCommand::Shutdown) => break,
                InternalMsg::Command(SmtcCommand::RefreshSessions) => {
                    self.subscriptions_dirty = true;
                    self.force_cover_refresh = true;
                    self.refresh(true, false);
                }
                InternalMsg::Command(SmtcCommand::SendCommand(command)) => {
                    self.send_command(command);
                }
                InternalMsg::Command(SmtcCommand::UpdateConfig(config)) => {
                    self.config = config;
                    self.subscriptions_dirty = true;
                    self.force_cover_refresh = true;
                    self.refresh(true, false);
                }
            }
        }
        for sub in self.subs.drain(..) {
            sub.detach();
        }
        if let Some(manager) = self.manager.take() {
            if let Some(token) = self.sessions_token.take() {
                let _ = manager.RemoveSessionsChanged(token);
            }
            if let Some(token) = self.current_token.take() {
                let _ = manager.RemoveCurrentSessionChanged(token);
            }
        }
        if com_ok {
            // SAFETY: 与本线程 CoInitializeEx 成对调用。
            unsafe { CoUninitialize() };
        }
        let _ = self.done_tx.send(());
    }

    fn ensure_manager(&mut self) -> bool {
        if self.manager.is_some() {
            return true;
        }
        let Ok(operation) = SessionManager::RequestAsync() else {
            return false;
        };
        let Ok(manager) = wait_async(&operation, &self.stop) else {
            return false;
        };
        let wake_sessions = self.tx.clone();
        let handler = TypedEventHandler::<
            SessionManager,
            SessionsChangedEventArgs,
        >::new(move |_, _| {
            let _ = wake_sessions.send(InternalMsg::Wake(WakeReason::Sessions));
            Ok(())
        });
        self.sessions_token = manager.SessionsChanged(&handler).ok();
        let wake_current = self.tx.clone();
        let handler = TypedEventHandler::<
            SessionManager,
            CurrentSessionChangedEventArgs,
        >::new(move |_, _| {
            let _ = wake_current.send(InternalMsg::Wake(WakeReason::Current));
            Ok(())
        });
        self.current_token = manager.CurrentSessionChanged(&handler).ok();
        self.manager = Some(manager);
        true
    }

    fn handle_wake(&mut self, reason: WakeReason) {
        match reason {
            WakeReason::Sessions | WakeReason::Current => {
                self.subscriptions_dirty = true;
                self.force_cover_refresh = true;
            }
            WakeReason::Media => self.force_cover_refresh = true,
            WakeReason::Playback | WakeReason::Timeline => {
                if self.active_session.is_some()
                    && !self.subscriptions_dirty
                    && !self.force_cover_refresh
                    && self.refresh_active_lightweight()
                {
                    return;
                }
            }
        }
        self.refresh(false, false);
    }

    fn refresh_active_lightweight(&mut self) -> bool {
        let (Some(session), Some(prev)) = (self.active_session.clone(), self.last_sent.clone())
        else {
            return false;
        };
        let Ok(info) = session.GetPlaybackInfo() else {
            return false;
        };
        let Ok(native_status) = info.PlaybackStatus() else {
            return false;
        };
        let status = map_status(native_status);
        if status == PlaybackStatus::Closed {
            return false;
        }
        let Some((position_ms, duration_ms)) = try_read_timeline(&session) else {
            return false;
        };
        let (can_play_pause, can_next, can_previous) = read_controls(&info);
        let snapshot = MusicSnapshot {
            track_key: prev.track_key,
            app_id: prev.app_id,
            aumid: prev.aumid,
            title: prev.title,
            artist: prev.artist,
            album: prev.album,
            status,
            position_ms,
            duration_ms,
            captured_at_ms: crate::core::music::now_unix_ms(),
            can_play_pause,
            can_next,
            can_previous,
            has_cover: prev.has_cover,
        };
        self.maybe_publish_snapshot(&snapshot);
        true
    }

    fn subscribe_session(&self, session: &Session) -> SessionSub {
        let wake_media = self.tx.clone();
        let media_handler = TypedEventHandler::<Session, MediaPropertiesChangedEventArgs>::new(
            move |_, _| {
                let _ = wake_media.send(InternalMsg::Wake(WakeReason::Media));
                Ok(())
            },
        );
        let media = session.MediaPropertiesChanged(&media_handler).ok();
        let wake_playback = self.tx.clone();
        let playback_handler = TypedEventHandler::<Session, PlaybackInfoChangedEventArgs>::new(
            move |_, _| {
                let _ = wake_playback.send(InternalMsg::Wake(WakeReason::Playback));
                Ok(())
            },
        );
        let playback = session.PlaybackInfoChanged(&playback_handler).ok();
        let wake_timeline = self.tx.clone();
        let timeline_handler = TypedEventHandler::<Session, TimelinePropertiesChangedEventArgs>::new(
            move |_, _| {
                let _ = wake_timeline.send(InternalMsg::Wake(WakeReason::Timeline));
                Ok(())
            },
        );
        let timeline = session.TimelinePropertiesChanged(&timeline_handler).ok();
        SessionSub {
            session: session.clone(),
            media,
            playback,
            timeline,
        }
    }

    fn resubscribe(&mut self, sessions: &[Session]) {
        for sub in self.subs.drain(..) {
            sub.detach();
        }
        for session in sessions {
            self.subs.push(self.subscribe_session(session));
        }
        self.subscriptions_dirty = false;
    }

    fn publish_none(&mut self) {
        self.active_session = None;
        self.cover_track_key = None;
        self.cover_hash = None;
        self.retry_deadline = None;
        if self.last_sent.take().is_some()
            && self.event_tx.send(AppEvent::MusicUpdated(None)).is_ok()
        {
            wake_ui(self.hwnd_raw, self.wake_msg);
        }
    }

    fn refresh(&mut self, force_cover: bool, retry_done: bool) {
        if !self.ensure_manager() {
            self.publish_none();
            return;
        }
        let manager = match self.manager.clone() {
            Some(manager) => manager,
            None => {
                self.publish_none();
                return;
            }
        };
        let sessions: Vec<Session> = manager
            .GetSessions()
            .map(|list| list.into_iter().collect())
            .unwrap_or_default();
        if self.subscriptions_dirty {
            self.resubscribe(&sessions);
        }
        if sessions.is_empty() {
            self.publish_none();
            return;
        }
        let current_aumid = manager
            .GetCurrentSession()
            .ok()
            .and_then(|session| session.SourceAppUserModelId().ok())
            .map(|value| normalize_aumid(&value.to_string_lossy()));
        let mut entries: Vec<(Session, MusicSessionRaw)> = Vec::new();
        for session in &sessions {
            if let Some(mut raw) = quick_read_session(session) {
                raw.is_current = current_aumid
                    .as_deref()
                    .is_some_and(|id| id == raw.aumid);
                entries.push((session.clone(), raw));
            }
        }
        let raws: Vec<MusicSessionRaw> = entries.iter().map(|(_, raw)| raw.clone()).collect();
        let Some(selected) = select_session(&raws, &self.config) else {
            self.publish_none();
            return;
        };
        let Some(index) = raws.iter().position(|raw| *raw == selected) else {
            self.publish_none();
            return;
        };
        let (session, mut raw) = entries.swap_remove(index);
        let (title, artist, album, thumbnail) = read_media_properties(&session, &self.stop);
        raw.title = title;
        raw.artist = artist;
        raw.album = album;
        raw.has_cover = thumbnail.is_some();
        let snapshot = MusicSnapshot::from_raw(&raw, crate::core::music::now_unix_ms());
        let track_key = snapshot.track_key;
        self.active_session = Some(session);
        self.maybe_publish_snapshot(&snapshot);

        let new_track_for_cover = self.cover_track_key != Some(track_key);
        let should_read_cover =
            new_track_for_cover || force_cover || self.force_cover_refresh || retry_done;
        if should_read_cover {
            self.force_cover_refresh = false;
            if let Some(thumbnail) = thumbnail {
                match decode_cover_from_reference(&thumbnail, track_key, &self.stop) {
                    Ok(image) => {
                        let decision = decide_cover_publish(
                            new_track_for_cover || retry_done,
                            self.cover_hash,
                            image.content_hash,
                            retry_done,
                        );
                        match decision {
                            CoverPublishDecision::Publish => {
                                self.cover_track_key = Some(track_key);
                                self.cover_hash = Some(image.content_hash);
                                self.retry_deadline = None;
                                if self
                                    .event_tx
                                    .send(AppEvent::MusicCoverReady {
                                        track_key,
                                        width: image.width,
                                        height: image.height,
                                        bgra: image.bgra,
                                    })
                                    .is_ok()
                                {
                                    wake_ui(self.hwnd_raw, self.wake_msg);
                                }
                            }
                            CoverPublishDecision::RetryLater => {
                                self.retry_deadline = Some(Instant::now() + COVER_RETRY_DELAY);
                            }
                            CoverPublishDecision::KeepCurrent => {
                                self.cover_track_key = Some(track_key);
                                self.retry_deadline = None;
                            }
                        }
                    }
                    Err(err) => {
                        if new_track_for_cover {
                            self.cover_track_key = Some(track_key);
                            self.cover_hash = None;
                        }
                        self.retry_deadline = None;
                        logger::warn(&format!("SMTC 封面预解码失败，回退音符占位: {err}"));
                    }
                }
            } else {
                self.cover_track_key = Some(track_key);
                self.cover_hash = None;
                self.retry_deadline = None;
            }
        }
    }

    fn maybe_publish_snapshot(&mut self, snapshot: &MusicSnapshot) {
        let same = self.last_sent.as_ref().is_some_and(|previous| {
            previous.track_key == snapshot.track_key
                && previous.status == snapshot.status
                && previous.position_ms == snapshot.position_ms
                && previous.duration_ms == snapshot.duration_ms
                && previous.title == snapshot.title
                && previous.artist == snapshot.artist
                && previous.album == snapshot.album
                && previous.can_play_pause == snapshot.can_play_pause
                && previous.can_next == snapshot.can_next
                && previous.can_previous == snapshot.can_previous
                && previous.has_cover == snapshot.has_cover
        });
        if same {
            return;
        }
        self.last_sent = Some(snapshot.clone());
        if self
            .event_tx
            .send(AppEvent::MusicUpdated(Some(snapshot.clone())))
            .is_ok()
        {
            wake_ui(self.hwnd_raw, self.wake_msg);
        }
    }

    fn send_command(&mut self, command: MusicCommand) {
        let Some(session) = self.active_session.clone() else {
            self.refresh(false, false);
            return;
        };
        let operation = match command {
            MusicCommand::PlayPause => session.TryTogglePlayPauseAsync(),
            MusicCommand::Next => session.TrySkipNextAsync(),
            MusicCommand::Previous => session.TrySkipPreviousAsync(),
        };
        if let Ok(operation) = operation {
            let _ = wait_async(&operation, &self.stop);
        }
        if matches!(command, MusicCommand::Next | MusicCommand::Previous) {
            self.force_cover_refresh = true;
        }
        self.refresh(false, false);
    }
}
