/// 28 项字母轨固定标签：0 = 常用首页 `★`，1..=26 = `A`..`Z`，27 = `#`。
pub const RAIL_COUNT: usize = 28;
pub const RAIL_LABELS: [&str; RAIL_COUNT] = [
    "★", "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R",
    "S", "T", "U", "V", "W", "X", "Y", "Z", "#",
];

const LAMBDA: f32 = 22.0;
const MAX_SCALE_BOOST: f32 = 0.55;
const OPACITY_IDLE: f32 = 0.62;
const OPACITY_EMPTY: f32 = 0.20;
const OPACITY_PEAK_BOOST: f32 = 0.38;

#[derive(Debug, Clone, Copy)]
struct PointerSample {
    x: f32,
    y: f32,
}

/// 高斯波浪物理 + 帧率无关指数阻尼 + 斜向移出安全通道锁（纯数学，无 unsafe）。
#[derive(Debug, Clone)]
pub struct WavePhysics {
    pub offsets: [f32; RAIL_COUNT],
    pub scales: [f32; RAIL_COUNT],
    pub opacities: [f32; RAIL_COUNT],
    target_offsets: [f32; RAIL_COUNT],
    target_scales: [f32; RAIL_COUNT],
    target_opacities: [f32; RAIL_COUNT],
    has_items: [bool; RAIL_COUNT],
    pub is_scrubbing: bool,
    pub pointer_y: f32,
    pub max_offset_px: f32,
    pub sigma_px: f32,
    pub exit_lock_ms: u64,
    pub dir: f32, // 左侧 +1.0，右侧 -1.0
    samples: [PointerSample; 3],
    sample_count: usize,
    lock_until_ms: u64,
}

impl WavePhysics {
    pub fn new(max_offset_px: f32, sigma_px: f32, exit_lock_ms: u64, is_right: bool) -> Self {
        let mut has_items = [false; RAIL_COUNT];
        has_items[0] = true;
        let mut opacities = [OPACITY_EMPTY; RAIL_COUNT];
        opacities[0] = OPACITY_IDLE;
        Self {
            offsets: [0.0; RAIL_COUNT],
            scales: [1.0; RAIL_COUNT],
            opacities,
            target_offsets: [0.0; RAIL_COUNT],
            target_scales: [1.0; RAIL_COUNT],
            target_opacities: opacities,
            has_items,
            is_scrubbing: false,
            pointer_y: 0.0,
            max_offset_px: max_offset_px.max(0.0),
            sigma_px: sigma_px.max(8.0),
            exit_lock_ms,
            dir: if is_right { -1.0 } else { 1.0 },
            samples: [PointerSample { x: 0.0, y: 0.0 }; 3],
            sample_count: 0,
            lock_until_ms: 0,
        }
    }

    #[allow(dead_code)]
    pub fn set_params(&mut self, max_offset_px: f32, sigma_px: f32, exit_lock_ms: u64, is_right: bool) {
        self.max_offset_px = max_offset_px.max(0.0);
        self.sigma_px = sigma_px.max(8.0);
        self.exit_lock_ms = exit_lock_ms;
        self.dir = if is_right { -1.0 } else { 1.0 };
    }

    pub fn set_non_empty_slots(&mut self, non_empty: [bool; RAIL_COUNT]) {
        self.has_items = non_empty;
        self.has_items[0] = true;
        if !self.is_scrubbing {
            self.recompute_rest_targets();
        }
    }

    pub fn slot_has_items(&self, slot: usize) -> bool {
        self.has_items.get(slot).copied().unwrap_or(false)
    }

    /// 光标在字母轨中移动时更新目标波浪，并返回是否允许切换激活字母（未命中斜向移出锁）。
    pub fn on_rail_pointer(
        &mut self,
        x: f32,
        y: f32,
        now_ms: u64,
        slot_centers: &[f32; RAIL_COUNT],
    ) -> bool {
        self.push_sample(x, y);
        if self.detect_diagonal_exit() {
            self.lock_until_ms = now_ms.saturating_add(self.exit_lock_ms);
        }

        self.is_scrubbing = true;
        self.pointer_y = y;
        let denom = 2.0 * self.sigma_px * self.sigma_px;
        for i in 0..RAIL_COUNT {
            let d = (slot_centers[i] - y).abs();
            let w = (-(d * d) / denom).exp();
            self.target_offsets[i] = self.dir * w * self.max_offset_px;
            self.target_scales[i] = 1.0 + w * MAX_SCALE_BOOST;
            self.target_opacities[i] = if self.has_items[i] {
                OPACITY_IDLE + w * OPACITY_PEAK_BOOST
            } else {
                OPACITY_EMPTY
            };
        }

        now_ms >= self.lock_until_ms
    }

    /// 光标离开字母轨（进入列表区或离开面板）：波浪平滑回弹至静息态。
    pub fn on_leave_rail(&mut self) {
        self.is_scrubbing = false;
        self.sample_count = 0;
        self.recompute_rest_targets();
    }

    /// 面板隐藏/重置时立即归零，避免下次展开残留旧波浪。
    pub fn reset_immediate(&mut self) {
        self.is_scrubbing = false;
        self.sample_count = 0;
        self.lock_until_ms = 0;
        self.recompute_rest_targets();
        self.offsets = self.target_offsets;
        self.scales = self.target_scales;
        self.opacities = self.target_opacities;
    }

    #[allow(dead_code)]
    pub fn is_exit_locked(&self, now_ms: u64) -> bool {
        now_ms < self.lock_until_ms
    }

    /// 帧率无关指数阻尼积分一步，返回当前是否已全部收敛。
    pub fn step_with_reduced(&mut self, dt_sec: f32, reduced: bool) -> bool {
        if reduced {
            self.offsets = [0.0; RAIL_COUNT];
            self.scales = [1.0; RAIL_COUNT];
            self.opacities = self.target_opacities;
            return true;
        }
        self.step(dt_sec)
    }

    pub fn step(&mut self, dt_sec: f32) -> bool {
        let dt = dt_sec.clamp(0.0, 0.05);
        let alpha = 1.0 - (-LAMBDA * dt).exp();

        let mut all_settled = true;
        for i in 0..RAIL_COUNT {
            self.offsets[i] += (self.target_offsets[i] - self.offsets[i]) * alpha;
            self.scales[i] += (self.target_scales[i] - self.scales[i]) * alpha;
            self.opacities[i] += (self.target_opacities[i] - self.opacities[i]) * alpha;

            let d_off = (self.offsets[i] - self.target_offsets[i]).abs();
            let d_sca = (self.scales[i] - self.target_scales[i]).abs();
            let d_opa = (self.opacities[i] - self.target_opacities[i]).abs();
            if d_off >= 0.05 || d_sca >= 0.002 || d_opa >= 0.005 {
                all_settled = false;
            }
        }

        if all_settled {
            self.offsets = self.target_offsets;
            self.scales = self.target_scales;
            self.opacities = self.target_opacities;
        }
        all_settled
    }

    #[allow(dead_code)]
    pub fn is_settled(&self) -> bool {
        for i in 0..RAIL_COUNT {
            if (self.offsets[i] - self.target_offsets[i]).abs() >= 0.05
                || (self.scales[i] - self.target_scales[i]).abs() >= 0.002
                || (self.opacities[i] - self.target_opacities[i]).abs() >= 0.005
            {
                return false;
            }
        }
        true
    }

    fn recompute_rest_targets(&mut self) {
        self.target_offsets = [0.0; RAIL_COUNT];
        self.target_scales = [1.0; RAIL_COUNT];
        for i in 0..RAIL_COUNT {
            self.target_opacities[i] = if self.has_items[i] {
                OPACITY_IDLE
            } else {
                OPACITY_EMPTY
            };
        }
    }

    fn push_sample(&mut self, x: f32, y: f32) {
        if self.sample_count < 3 {
            self.samples[self.sample_count] = PointerSample { x, y };
            self.sample_count += 1;
        } else {
            self.samples[0] = self.samples[1];
            self.samples[1] = self.samples[2];
            self.samples[2] = PointerSample { x, y };
        }
    }

    fn detect_diagonal_exit(&self) -> bool {
        if self.sample_count < 2 {
            return false;
        }
        let is_exit_vec = |a: PointerSample, b: PointerSample| {
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            dx * self.dir > 2.0 && dx.abs() >= dy.abs() * 1.15
        };
        let last = self.samples[self.sample_count - 1];
        let prev = self.samples[self.sample_count - 2];
        let first = self.samples[0];
        is_exit_vec(prev, last) || is_exit_vec(first, last)
    }
}

const ENTER_PANEL_SEC: f32 = 0.15;
const ENTER_LIST_SEC: f32 = 0.24;
const EXIT_PANEL_SEC: f32 = 0.12;

/// 面板淡入（150ms）、退场（120ms）与列表切换错峰滑入（~240ms）动画状态。
#[derive(Debug, Clone)]
pub struct EntranceAnim {
    panel_elapsed: f32,
    list_elapsed: f32,
    exiting: bool,
    exit_elapsed: f32,
    exit_start_alpha: f32,
}

impl Default for EntranceAnim {
    fn default() -> Self {
        Self::new()
    }
}

impl EntranceAnim {
    pub fn new() -> Self {
        Self {
            panel_elapsed: 0.0,
            list_elapsed: 0.0,
            exiting: false,
            exit_elapsed: 0.0,
            exit_start_alpha: 1.0,
        }
    }

    pub fn restart_panel(&mut self) {
        self.panel_elapsed = 0.0;
        self.list_elapsed = 0.0;
        self.exiting = false;
        self.exit_elapsed = 0.0;
        self.exit_start_alpha = 1.0;
    }

    pub fn start_exit(&mut self, reduced: bool) {
        if !self.exiting {
            self.exit_start_alpha = self.panel_alpha().clamp(0.0, 1.0);
            self.exiting = true;
            self.exit_elapsed = 0.0;
        }
        if reduced { self.exit_elapsed = EXIT_PANEL_SEC; }
    }

    pub fn cancel_exit(&mut self) {
        if !self.exiting {
            return;
        }
        let cur_alpha = self.panel_alpha().clamp(0.0, 1.0);
        let t = 1.0 - (1.0 - cur_alpha).cbrt();
        self.panel_elapsed = (t * ENTER_PANEL_SEC).clamp(0.0, ENTER_PANEL_SEC);
        self.list_elapsed = ENTER_LIST_SEC;
        self.exiting = false;
        self.exit_elapsed = 0.0;
        self.exit_start_alpha = 1.0;
    }

    #[allow(dead_code)]
    pub fn is_exiting(&self) -> bool {
        self.exiting
    }

    pub fn is_exit_finished(&self) -> bool {
        self.exiting && self.exit_elapsed >= EXIT_PANEL_SEC
    }

    pub fn restart_list(&mut self) {
        self.list_elapsed = 0.0;
    }

    pub fn step_with_reduced(&mut self, dt_sec: f32, reduced: bool) {
        if reduced {
            if self.exiting {
                self.exit_elapsed = EXIT_PANEL_SEC;
            } else {
                self.panel_elapsed = ENTER_PANEL_SEC;
                self.list_elapsed = ENTER_LIST_SEC;
            }
            return;
        }
        self.step(dt_sec);
    }

    pub fn step(&mut self, dt_sec: f32) {
        let dt = dt_sec.clamp(0.0, 0.05);
        if self.exiting {
            self.exit_elapsed = (self.exit_elapsed + dt).min(EXIT_PANEL_SEC);
            return;
        }
        self.panel_elapsed = (self.panel_elapsed + dt).min(ENTER_PANEL_SEC);
        self.list_elapsed = (self.list_elapsed + dt).min(ENTER_LIST_SEC);
    }

    pub fn panel_alpha(&self) -> f32 {
        if self.exiting {
            let t = (self.exit_elapsed / EXIT_PANEL_SEC).clamp(0.0, 1.0);
            return (self.exit_start_alpha * (1.0 - ease_in_cubic(t))).clamp(0.0, 1.0);
        }
        ease_out_cubic((self.panel_elapsed / ENTER_PANEL_SEC).clamp(0.0, 1.0))
    }

    /// 返回第 `row_index` 行的 `(alpha_multiplier, slide_offset_dip)`。
    pub fn row_motion(&self, row_index: usize, dir: f32) -> (f32, f32) {
        if self.exiting {
            let t = (self.exit_elapsed / EXIT_PANEL_SEC).clamp(0.0, 1.0);
            return (1.0, -dir * 8.0 * ease_in_cubic(t));
        }
        let delay = (row_index.min(8) as f32) * 0.010;
        let t = ((self.list_elapsed - delay) / 0.14).clamp(0.0, 1.0);
        let eased = ease_out_cubic(t);
        let slide = -dir * 10.0 * (1.0 - eased);
        (eased, slide)
    }

    pub fn is_settled(&self) -> bool {
        if self.exiting {
            self.exit_elapsed >= EXIT_PANEL_SEC
        } else {
            self.panel_elapsed >= ENTER_PANEL_SEC && self.list_elapsed >= ENTER_LIST_SEC
        }
    }
}

fn ease_in_cubic(t: f32) -> f32 {
    t * t * t
}

fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t;
    1.0 - inv * inv * inv
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_centers() -> [f32; RAIL_COUNT] {
        let mut c = [0.0; RAIL_COUNT];
        for (i, v) in c.iter_mut().enumerate() {
            *v = 100.0 + (i as f32) * 20.0;
        }
        c
    }

    #[test]
    fn gaussian_wave_converges_and_settles() {
        let centers = sample_centers();
        let mut wave = WavePhysics::new(18.0, 46.0, 180, false);
        let mut non_empty = [false; RAIL_COUNT];
        non_empty[5] = true;
        wave.set_non_empty_slots(non_empty);

        let allow = wave.on_rail_pointer(16.0, centers[5], 100, &centers);
        assert!(allow);
        assert!(!wave.is_settled());

        for _ in 0..60 {
            wave.step(1.0 / 60.0);
        }
        assert!(wave.is_settled());
        assert!((wave.offsets[5] - 18.0).abs() < 0.06);
        assert!((wave.scales[5] - 1.55).abs() < 0.01);
        assert!((wave.opacities[5] - 1.0).abs() < 0.01);
        assert!((wave.opacities[6] - OPACITY_EMPTY).abs() < 0.01);

        // 移出字母轨后应回弹至 0 并收敛
        wave.on_leave_rail();
        for _ in 0..60 {
            wave.step(1.0 / 60.0);
        }
        assert!(wave.is_settled());
        assert_eq!(wave.offsets[5], 0.0);
        assert_eq!(wave.scales[5], 1.0);
    }

    #[test]
    fn diagonal_exit_locks_active_letter_for_exit_lock_ms() {
        let centers = sample_centers();
        let mut wave = WavePhysics::new(18.0, 46.0, 180, false);

        assert!(wave.on_rail_pointer(10.0, 200.0, 1000, &centers));
        // 向下滑：dy 大于 dx，不触发锁定
        assert!(wave.on_rail_pointer(10.5, 212.0, 1016, &centers));
        assert!(!wave.is_exit_locked(1016));

        // 突然斜向朝右列表移出：dx=+12, dy=+4 -> 触发 180ms 安全锁
        let allowed = wave.on_rail_pointer(22.0, 216.0, 1032, &centers);
        assert!(!allowed);
        assert!(wave.is_exit_locked(1100));
        assert!(!wave.is_exit_locked(1220));
    }

    #[test]
    fn right_side_mirrors_wave_offset_and_exit_direction() {
        let centers = sample_centers();
        let mut wave = WavePhysics::new(18.0, 46.0, 180, true);
        wave.on_rail_pointer(350.0, centers[10], 100, &centers);
        // 向左移出（朝右侧模式的列表方向）应触发锁定
        let allowed = wave.on_rail_pointer(336.0, centers[10] + 3.0, 116, &centers);
        assert!(!allowed);
        for _ in 0..60 {
            wave.step(1.0 / 60.0);
        }
        assert!(wave.offsets[10] < -17.0);
    }

    #[test]
    fn entrance_anim_settles_within_quarter_second() {
        let mut anim = EntranceAnim::new();
        assert!(!anim.is_settled());
        for _ in 0..20 {
            anim.step(1.0 / 60.0);
        }
        assert!(anim.is_settled());
        assert!((anim.panel_alpha() - 1.0).abs() < 1e-4);
        assert_eq!(anim.row_motion(0, 1.0), (1.0, 0.0));
    }

    #[test]
    fn exit_anim_converges_and_respects_reduce_motion() {
        let mut anim = EntranceAnim::new();
        anim.step_with_reduced(0.0, true);
        anim.start_exit(false);
        assert!(anim.is_exiting() && !anim.is_exit_finished() && !anim.is_settled());
        assert!((anim.panel_alpha() - 1.0).abs() < 1e-5);
        for _ in 0..4 { anim.step(1.0 / 60.0); } let mid = anim.panel_alpha(); anim.start_exit(false); assert!(mid < 1.0 && anim.panel_alpha() == mid); for _ in 0..4 { anim.step(1.0 / 60.0); }
        assert!(anim.is_exit_finished() && anim.is_settled() && anim.panel_alpha() == 0.0);
        assert_eq!(anim.row_motion(0, 1.0), (1.0, -8.0));
        assert_eq!(anim.row_motion(3, -1.0), (1.0, 8.0));

        anim.restart_panel();
        anim.step_with_reduced(0.0, true);
        anim.start_exit(true);
        assert!(anim.is_exit_finished() && anim.is_settled() && anim.panel_alpha() == 0.0);
        anim.restart_panel();
        anim.step_with_reduced(0.0, true);
        anim.start_exit(false);
        anim.step_with_reduced(0.001, true);
        assert!(anim.is_exit_finished() && anim.panel_alpha() == 0.0);
    }

    #[test]
    fn cancel_exit_is_continuous_and_mid_enter_exit_keeps_alpha() {
        let mut anim = EntranceAnim::new();
        anim.step_with_reduced(0.0, true);
        anim.start_exit(false);
        for _ in 0..4 { anim.step(0.016); }
        let before = anim.panel_alpha();
        assert!(before > 0.1 && before < 0.99);
        anim.cancel_exit();
        assert!(!anim.is_exiting() && (anim.panel_alpha() - before).abs() < 0.02);
        assert_eq!(anim.row_motion(8, 1.0).0, 1.0);
        for _ in 0..15 { anim.step(0.016); }
        assert!(anim.is_settled() && (anim.panel_alpha() - 1.0).abs() < 1e-4);

        let mut mid = EntranceAnim::new();
        mid.step(0.04);
        let enter_a = mid.panel_alpha();
        assert!(enter_a > 0.1 && enter_a < 0.9);
        mid.start_exit(false);
        assert!((mid.panel_alpha() - enter_a).abs() < 1e-5);
        mid.step(0.05);
        assert!(mid.panel_alpha() < enter_a);
        for _ in 0..10 { mid.step(0.016); }
        assert_eq!(mid.panel_alpha(), 0.0);
    }
}
