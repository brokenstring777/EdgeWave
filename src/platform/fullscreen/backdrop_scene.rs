use std::time::{Duration, Instant};

/// 跟踪面板后方窗口 Z 序与几何指纹，带变化防抖与矩形基线重置。
#[derive(Debug, Default)]
pub struct BackdropSceneTracker {
    last_rect: Option<(i32, i32, i32, i32)>,
    last_fp: Option<u64>,
    pending_emit_at: Option<Instant>,
}

impl BackdropSceneTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.last_rect = None;
        self.last_fp = None;
        self.pending_emit_at = None;
    }

    pub fn observe(
        &mut self,
        now: Instant,
        rect_px: (i32, i32, i32, i32),
        fp: u64,
        settle_delay: Duration,
    ) -> bool {
        if self.last_rect != Some(rect_px) {
            self.last_rect = Some(rect_px);
            self.last_fp = Some(fp);
            self.pending_emit_at = None;
            return false;
        }
        if self.last_fp != Some(fp) {
            self.last_fp = Some(fp);
            self.pending_emit_at = Some(now + settle_delay);
            return false;
        }
        if self.pending_emit_at.is_some_and(|due| now >= due) {
            self.pending_emit_at = None;
            return true;
        }
        false
    }
}
