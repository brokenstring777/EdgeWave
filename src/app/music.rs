use super::{AppState, ClickOutcome};
use crate::core::layout::HitTarget;
use crate::core::music::{now_unix_ms, MusicCommand, MusicCoverImage, MusicSnapshot};

impl AppState {
    pub(crate) fn update_music_hover(&mut self, x: f32, y: f32) -> bool {
        if !self.music.can_show() {
            let was = self.music.is_expanded();
            self.music.set_expanded(false);
            if was {
                self.rebuild_layout();
            }
            return was;
        }
        if !self.music.is_expanded() {
            let entered = self
                .layout
                .music_strip_rect
                .is_some_and(|r| r.contains(x, y));
            if entered {
                self.music.set_expanded(true);
                self.rebuild_layout();
                return true;
            }
            return false;
        }
        let inside = self.layout.music_strip.as_ref().is_some_and(|m| {
            let r = m.rect;
            x >= r.x - 4.0 && x <= r.x + r.w + 4.0 && y >= r.y - 4.0 && y <= r.y + r.h + 4.0
        });
        if inside {
            false
        } else {
            self.music.set_expanded(false);
            self.rebuild_layout();
            true
        }
    }

    pub(crate) fn collapse_music_hover(&mut self) -> bool {
        let was = self.music.is_expanded();
        if was {
            self.music.set_expanded(false);
            self.rebuild_layout();
        }
        was
    }

    pub(super) fn music_click_outcome(&self, target: &HitTarget) -> Option<ClickOutcome> {
        let command = match target {
            HitTarget::MusicPrev => MusicCommand::Previous,
            HitTarget::MusicPlayPause => MusicCommand::PlayPause,
            HitTarget::MusicNext => MusicCommand::Next,
            _ => return None,
        };
        Some(ClickOutcome::MusicCommand(command))
    }

    pub(crate) fn apply_music_snapshot(&mut self, snapshot: Option<MusicSnapshot>) {
        let now = now_unix_ms();
        let visible = self.is_visible();
        let old_key = self.music.snapshot.as_ref().map(|s| s.track_key);
        let new_key = snapshot.as_ref().map(|s| s.track_key);
        self.music.set_snapshot(snapshot, now, visible);
        if old_key != new_key || self.music.snapshot.is_none() {
            self.music_cover = None;
        }
        self.rebuild_layout();
    }

    pub(crate) fn apply_music_cover(
        &mut self,
        track_key: u64,
        width: u32,
        height: u32,
        bgra: Vec<u8>,
    ) {
        if self
            .music
            .snapshot
            .as_ref()
            .is_some_and(|s| s.track_key == track_key)
        {
            self.music_cover = Some(MusicCoverImage {
                track_key,
                width,
                height,
                bgra,
                content_hash: 0,
            });
        }
    }

    pub fn on_music_panel_shown(&mut self) {
        self.music.on_panel_shown(now_unix_ms());
        self.rebuild_layout();
    }

    pub fn on_music_panel_hidden(&mut self) {
        self.music.set_expanded(false);
        self.music.on_panel_hidden(now_unix_ms());
    }
}
