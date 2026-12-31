use super::{WindowHost, WM_APP_WAKE};
use crate::core::music::MusicCommand;
use crate::platform::smtc::SmtcHandle;

impl WindowHost {
    pub(super) fn sync_music_service(&mut self) {
        if self.app.config.music.enabled {
            if let Some(handle) = &self.smtc {
                handle.update_config(self.app.config.music.clone());
            } else {
                self.smtc = Some(SmtcHandle::spawn(
                    self.hwnd.0 as isize,
                    WM_APP_WAKE,
                    self.event_tx.clone(),
                    self.app.config.music.clone(),
                ));
            }
        } else {
            self.stop_music_service();
            self.bitmaps.invalidate_music_cover();
            self.app.music_cover = None;
        }
    }

    pub(super) fn stop_music_service(&mut self) {
        if let Some(mut handle) = self.smtc.take() {
            handle.shutdown();
        }
    }

    pub(super) fn send_music_command(&mut self, command: MusicCommand) {
        if let Some(handle) = &self.smtc {
            handle.send_command(command);
        }
    }

    pub(super) fn refresh_music_sessions(&self) {
        if let Some(handle) = &self.smtc {
            handle.refresh_sessions();
        }
    }
}
