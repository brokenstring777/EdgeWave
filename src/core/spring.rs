//! 统一二阶欠阻尼果冻弹簧原语（纯数学，零 `unsafe`，零 `windows::`）。
//!
//! 默认自然频率 `OMEGA_N = 26.0` rad/s、阻尼比 `ZETA = 0.64`，
//! 单位阶跃响应产生约 7.3% 的柔和过冲并在约 280–320 ms 视觉收口。

/// 默认自然频率（rad/s）。
pub const OMEGA_N: f32 = 26.0;
/// 默认阻尼比（欠阻尼，`0 < ZETA < 1`）。
pub const ZETA: f32 = 0.64;

/// 半隐式欧拉积分最大子步长（秒），确保大帧间隔（如 `0.05 s`）下绝不数值发散。
const MAX_SUBSTEP_SEC: f32 = 0.004;
/// 单帧积分时间钳制上限（秒）。
const MAX_DT_SEC: f32 = 0.05;
/// 位置收敛阈值。
const SETTLE_VALUE_EPS: f32 = 0.0015;
/// 速度收敛阈值。
const SETTLE_VELOCITY_EPS: f32 = 0.015;

#[inline]
fn sanitize_finite(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v } else { fallback }
}

/// 一维欠阻尼果冻弹簧阻尼器。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JellySpring {
    value: f32,
    velocity: f32,
    target: f32,
}

impl Default for JellySpring {
    fn default() -> Self {
        Self::new(0.0)
    }
}

impl JellySpring {
    pub fn new(initial: f32) -> Self {
        let v = sanitize_finite(initial, 0.0);
        Self {
            value: v,
            velocity: 0.0,
            target: v,
        }
    }

    pub fn snap_to(&mut self, value: f32) {
        let v = sanitize_finite(value, 0.0);
        self.value = v;
        self.velocity = 0.0;
        self.target = v;
    }

    pub fn set_target(&mut self, target: f32, reduced: bool) {
        let t = sanitize_finite(target, self.target);
        self.target = t;
        if reduced {
            self.value = t;
            self.velocity = 0.0;
        }
    }

    #[allow(dead_code)]
    pub fn kick_velocity(&mut self, dv: f32) {
        if dv.is_finite() {
            self.velocity += dv;
            if !self.velocity.is_finite() {
                self.velocity = 0.0;
            }
        }
    }

    pub fn set_state(&mut self, value: f32, velocity: f32, target: f32) {
        self.target = sanitize_finite(target, 0.0);
        self.value = sanitize_finite(value, self.target);
        self.velocity = sanitize_finite(velocity, 0.0);
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    #[allow(dead_code)]
    pub fn velocity(&self) -> f32 {
        self.velocity
    }

    #[allow(dead_code)]
    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn is_settled(&self) -> bool {
        (self.target - self.value).abs() < SETTLE_VALUE_EPS
            && self.velocity.abs() < SETTLE_VELOCITY_EPS
    }

    /// 推进一帧；收敛或启用 `reduced` 时精准吸附 `value = target; velocity = 0.0` 并返回 `false`。
    pub fn tick(&mut self, dt_sec: f32, reduced: bool) -> bool {
        if reduced || !self.value.is_finite() || !self.target.is_finite() {
            self.snap_to(self.target);
            return false;
        }
        if !self.velocity.is_finite() {
            self.velocity = 0.0;
        }
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        let dt_total = sanitize_finite(dt_sec, 0.0).clamp(0.0, MAX_DT_SEC);
        if dt_total == 0.0 {
            return true;
        }

        let stiffness = OMEGA_N * OMEGA_N;
        let damping = 2.0 * ZETA * OMEGA_N;
        let mut remaining = dt_total;
        while remaining > 0.0 {
            let h = remaining.min(MAX_SUBSTEP_SEC);
            let accel = stiffness * (self.target - self.value) - damping * self.velocity;
            self.velocity += accel * h;
            self.value += self.velocity * h;
            remaining -= h;
        }

        if !self.value.is_finite() || !self.velocity.is_finite() {
            self.snap_to(self.target);
            return false;
        }
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }
}

/// 欠阻尼二阶系统单位阶跃响应闭式解析解，供错峰列表行零分配求值。
///
/// - `elapsed_sec <= 0.0` 或非有限值时返回 `0.0`；
/// - 收敛尾部平滑收口至 `1.0`。
pub fn underdamped_step_response(elapsed_sec: f32, omega_n: f32, zeta: f32) -> f32 {
    if !elapsed_sec.is_finite() || elapsed_sec <= 0.0 {
        return 0.0;
    }
    if !omega_n.is_finite() || omega_n <= 0.0 {
        return 1.0;
    }
    let z = if zeta.is_finite() {
        zeta.clamp(0.0, 0.999)
    } else {
        ZETA
    };
    let env = (-z * omega_n * elapsed_sec).exp();
    if env < 0.0005 {
        return 1.0;
    }
    let root = (1.0 - z * z).max(1e-6).sqrt();
    let wd = omega_n * root;
    let theta = wd * elapsed_sec;
    let response = 1.0 - env * (theta.cos() + (z / root) * theta.sin());
    if response.is_finite() {
        response
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests;
