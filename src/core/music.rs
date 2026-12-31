use crate::core::spring::JellySpring;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// `[music]` 配置段；旧配置缺省时由 `#[serde(default)]` 自动补齐。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct MusicConfig {
    pub enabled: bool,
    pub spectrum_enabled: bool,
    pub show_in_ambient: bool,
    pub paused_hide_minutes: u64,
    pub ignored_apps: Vec<String>,
}

impl Default for MusicConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            spectrum_enabled: true,
            show_in_ambient: false,
            paused_hide_minutes: 5,
            ignored_apps: Vec::new(),
        }
    }
}

impl MusicConfig {
    pub fn paused_hide_ms(&self) -> u64 {
        self.paused_hide_minutes.saturating_mul(60_000)
    }

    pub fn is_ignored(&self, app_id: &str, aumid: &str) -> bool {
        app_identity_is_ignored(&self.ignored_apps, app_id, aumid)
    }
}

fn normalize_identity(raw: &str) -> String {
    raw.trim()
        .trim_matches('"')
        .replace('/', "\\")
        .to_ascii_lowercase()
}

fn identity_variants(raw: &str) -> Vec<String> {
    let full = normalize_identity(raw);
    if full.is_empty() {
        return Vec::new();
    }
    let mut out = vec![full.clone()];
    let leaf = full.rsplit('\\').next().unwrap_or(&full).to_string();
    if leaf != full {
        out.push(leaf.clone());
    }
    if let Some((_, after)) = leaf.rsplit_once('!') {
        if !after.is_empty() {
            out.push(after.to_string());
        }
    }
    if let Some(stem) = leaf.strip_suffix(".exe") {
        if !stem.is_empty() {
            out.push(stem.to_string());
        }
    }
    out
}

/// 进程路径 / AUMID 归一化忽略匹配：大小写无关，支持完整路径、进程叶名、`!` 后应用名与 `.exe` 去后缀。
pub fn app_identity_is_ignored(ignored: &[String], app_id: &str, aumid: &str) -> bool {
    let session_variants: Vec<String> = [app_id, aumid]
        .iter()
        .flat_map(|raw| identity_variants(raw))
        .collect();
    if session_variants.is_empty() {
        return false;
    }
    ignored.iter().any(|entry| {
        let wanted = identity_variants(entry);
        wanted.iter().any(|w| session_variants.iter().any(|v| v == w))
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaybackStatus {
    Playing,
    Paused,
    Stopped,
    Closed,
    #[default]
    Unknown,
}

impl PlaybackStatus {
    pub fn rank(self) -> u8 {
        match self {
            Self::Playing => 3,
            Self::Paused => 2,
            Self::Stopped => 1,
            Self::Closed | Self::Unknown => 0,
        }
    }

    pub fn is_playing(self) -> bool {
        matches!(self, Self::Playing)
    }

    pub fn is_paused(self) -> bool {
        matches!(self, Self::Paused)
    }

    pub fn is_stopped_like(self) -> bool {
        matches!(self, Self::Paused | Self::Stopped)
    }
}

/// 平台线程采集到的原生 SMTC 会话（纯数据，便于评分与单测）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicSessionRaw {
    pub app_id: String,
    pub aumid: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub status: PlaybackStatus,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub is_current: bool,
    pub can_play_pause: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub has_cover: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicCommand {
    PlayPause,
    Next,
    Previous,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicSnapshot {
    pub track_key: u64,
    pub app_id: String,
    pub aumid: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub status: PlaybackStatus,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub captured_at_ms: u64,
    pub can_play_pause: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub has_cover: bool,
}

impl MusicSnapshot {
    pub fn from_raw(raw: &MusicSessionRaw, captured_at_ms: u64) -> Self {
        let title = if raw.title.trim().is_empty() {
            app_display_name(raw)
        } else {
            raw.title.trim().to_string()
        };
        let artist = raw.artist.trim().to_string();
        let album = raw.album.trim().to_string();
        Self {
            track_key: track_key_for(&raw.app_id, &raw.aumid, &title, &artist, &album),
            app_id: raw.app_id.trim().to_string(),
            aumid: raw.aumid.trim().to_string(),
            title,
            artist,
            album,
            status: raw.status,
            position_ms: raw.position_ms,
            duration_ms: raw.duration_ms,
            captured_at_ms,
            can_play_pause: raw.can_play_pause,
            can_next: raw.can_next,
            can_previous: raw.can_previous,
            has_cover: raw.has_cover,
        }
    }

    pub fn effective_position_ms(&self, now_ms: u64) -> u64 {
        if self.duration_ms == 0 {
            return 0;
        }
        let base = self.position_ms.min(self.duration_ms);
        if !self.status.is_playing() {
            return base;
        }
        let elapsed = now_ms.saturating_sub(self.captured_at_ms);
        base.saturating_add(elapsed).min(self.duration_ms)
    }

    /// 仅在播放器提供正时长时返回进度；无时长的播放器绝不伪造盲计时。
    pub fn progress_fraction(&self, now_ms: u64) -> Option<f32> {
        if self.duration_ms == 0 {
            return None;
        }
        Some((self.effective_position_ms(now_ms) as f32 / self.duration_ms as f32).clamp(0.0, 1.0))
    }
}

fn app_display_name(raw: &MusicSessionRaw) -> String {
    let candidate = if !raw.aumid.trim().is_empty() {
        raw.aumid.as_str()
    } else {
        raw.app_id.as_str()
    };
    let leaf = candidate
        .trim()
        .trim_matches('"')
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(candidate)
        .rsplit('!')
        .next()
        .unwrap_or(candidate);
    leaf.trim().to_string()
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

pub fn track_key_for(app_id: &str, aumid: &str, title: &str, artist: &str, album: &str) -> u64 {
    let joined = format!(
        "{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}",
        normalize_identity(app_id),
        normalize_identity(aumid),
        title.trim().to_ascii_lowercase(),
        artist.trim().to_ascii_lowercase(),
        album.trim().to_ascii_lowercase()
    );
    fnv1a64(joined.as_bytes())
}

/// 按 `Playing > Paused > Stopped` 评分选取可展示会话；同状态优先系统 current session，跳过 ignored_apps。
pub fn select_session(raws: &[MusicSessionRaw], config: &MusicConfig) -> Option<MusicSessionRaw> {
    let mut best: Option<(u8, bool, &MusicSessionRaw)> = None;
    for raw in raws {
        if raw.status == PlaybackStatus::Closed
            || config.is_ignored(&raw.app_id, &raw.aumid)
        {
            continue;
        }
        let rank = raw.status.rank();
        let replace = match best {
            None => true,
            Some((best_rank, best_current, _)) => {
                rank > best_rank || (rank == best_rank && raw.is_current && !best_current)
            }
        };
        if replace {
            best = Some((rank, raw.is_current, raw));
        }
    }
    best.map(|(_, _, raw)| raw.clone())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicCoverImage {
    pub track_key: u64,
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    pub content_hash: u64,
}

#[derive(Debug, Clone)]
pub struct MusicStripState {
    pub config: MusicConfig,
    pub snapshot: Option<MusicSnapshot>,
    pub expanded: bool,
    expand_spring: JellySpring,
    last_track_key: Option<u64>,
    hidden_pause_since_ms: Option<u64>,
    paused_suppressed: bool,
}

impl MusicStripState {
    pub fn new(config: MusicConfig) -> Self {
        Self {
            config,
            snapshot: None,
            expanded: false,
            expand_spring: JellySpring::new(0.0),
            last_track_key: None,
            hidden_pause_since_ms: None,
            paused_suppressed: false,
        }
    }

    pub fn configure(&mut self, config: MusicConfig) {
        if !config.enabled {
            self.snapshot = None;
            self.expanded = false;
            self.expand_spring.snap_to(0.0);
            self.last_track_key = None;
            self.hidden_pause_since_ms = None;
            self.paused_suppressed = false;
        }
        self.config = config;
    }

    pub fn threshold_ms(&self) -> u64 {
        self.config.paused_hide_ms()
    }

    pub fn set_snapshot(
        &mut self,
        snapshot: Option<MusicSnapshot>,
        now_ms: u64,
        panel_visible: bool,
    ) {
        let new_key = snapshot.as_ref().map(|s| s.track_key);
        let track_changed = new_key != self.last_track_key;
        let playing = snapshot.as_ref().is_some_and(|s| s.status.is_playing());
        if snapshot.is_none() || playing || track_changed {
            self.hidden_pause_since_ms = None;
            self.paused_suppressed = false;
        }
        if let Some(snap) = &snapshot {
            if snap.status.is_paused() {
                if !panel_visible && !self.paused_suppressed {
                    let since = *self.hidden_pause_since_ms.get_or_insert(now_ms);
                    if now_ms.saturating_sub(since) >= self.threshold_ms() {
                        self.paused_suppressed = true;
                    }
                }
            } else if !snap.status.is_stopped_like() {
                self.hidden_pause_since_ms = None;
            }
        }
        self.snapshot = snapshot;
        self.last_track_key = new_key;
        if !self.can_show() {
            self.expanded = false;
            self.expand_spring.snap_to(0.0);
        }
    }

    pub fn on_panel_shown(&mut self, now_ms: u64) {
        let paused = self
            .snapshot
            .as_ref()
            .is_some_and(|s| s.status.is_paused());
        if !paused {
            return;
        }
        if let Some(since) = self.hidden_pause_since_ms {
            if now_ms.saturating_sub(since) >= self.threshold_ms() {
                self.paused_suppressed = true;
                self.expanded = false;
                self.expand_spring.snap_to(0.0);
            }
        }
    }

    pub fn on_panel_hidden(&mut self, now_ms: u64) {
        self.expanded = false;
        self.expand_spring.snap_to(0.0);
        let paused = self
            .snapshot
            .as_ref()
            .is_some_and(|s| s.status.is_paused());
        if paused {
            self.hidden_pause_since_ms.get_or_insert(now_ms);
        } else {
            self.hidden_pause_since_ms = None;
        }
    }

    pub fn is_suppressed_for_pause(&self) -> bool {
        self.paused_suppressed
            && self.snapshot.as_ref().is_some_and(|s| s.status.is_paused())
    }

    pub fn can_show(&self) -> bool {
        self.config.enabled && self.snapshot.is_some() && !self.is_suppressed_for_pause()
    }

    pub fn can_mount(&self, ambient_present: bool, top_bar_active: bool, pin_list_to_top: bool) -> bool {
        self.can_show() && !ambient_present && !top_bar_active && !pin_list_to_top
    }

    pub fn visible_snapshot(&self) -> Option<&MusicSnapshot> {
        self.can_show().then_some(self.snapshot.as_ref()).flatten()
    }

    #[allow(dead_code)]
    pub fn set_expanded(&mut self, expanded: bool) {
        self.set_expanded_with_reduced(expanded, false);
    }

    pub fn set_expanded_with_reduced(&mut self, expanded: bool, reduced: bool) {
        let allowed = self.can_show();
        let next = expanded && allowed;
        self.expanded = next;
        self.expand_spring
            .set_target(if next { 1.0 } else { 0.0 }, reduced || !allowed);
    }

    pub fn tick_expand(&mut self, dt_sec: f32, reduced: bool) -> bool {
        if !self.can_show() {
            self.expanded = false;
            self.expand_spring.snap_to(0.0);
            return false;
        }
        self.expand_spring.tick(dt_sec, reduced)
    }

    pub fn expand_progress(&self) -> f32 {
        self.expand_spring.value()
    }

    pub fn expand_clamped(&self) -> f32 {
        self.expand_spring.value().clamp(0.0, 1.0)
    }

    pub fn is_expanded(&self) -> bool {
        self.expanded && self.can_show()
    }

    pub fn has_progress(&self) -> bool {
        self.visible_snapshot().is_some_and(|s| s.duration_ms > 0)
    }
}

pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests;
