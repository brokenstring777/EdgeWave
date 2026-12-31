//! 零依赖纯 Rust 音频频谱分析（原地基-2 Cooley-Tukey FFT + 20 段对数频带 + 峰值 AGC + 非对称阻尼）。
//!
//! 严格隔离在 `src/core/` 内：零 `unsafe`、零 `windows::` 导入、完全可脱离声卡单测。

use std::f32::consts::PI;

pub const SPECTRUM_BANDS: usize = 20;
pub const SPECTRUM_SETTLED_THRESHOLD: f32 = 0.005;

const MIN_FREQ_HZ: f32 = 45.0;
const MAX_FREQ_HZ: f32 = 14_000.0;

/// 相对峰值 AGC 参数：40 dB 动态窗口，慢回落约 12 dB/s，静音底噪门限 -72 dBFS。
const AGC_WINDOW_DB: f32 = 40.0;
const AGC_DECAY_DB_PER_SEC: f32 = 12.0;
const NOISE_FLOOR_DB: f32 = -72.0;
const INITIAL_PEAK_DB: f32 = -36.0;

/// 非对称时间阻尼：快起（28 s⁻¹）、柔和回落（7.5 s⁻¹）。
const LAMBDA_UP: f32 = 28.0;
const LAMBDA_DOWN: f32 = 7.5;

/// 按采样率自适应选择 FFT 点数：`<= 48 kHz` → 2048，`48–96 kHz` → 4096，`> 96 kHz` → 8192。
pub const fn select_fft_size(sample_rate: u32) -> usize {
    if sample_rate <= 48_000 {
        2048
    } else if sample_rate <= 96_000 {
        4096
    } else {
        8192
    }
}

/// 供 UI 渲染线程按需拉取的无阻塞频谱快照。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpectrumSnapshot {
    pub bands: [f32; SPECTRUM_BANDS],
    pub active: bool,
    pub degraded: bool,
}

impl Default for SpectrumSnapshot {
    fn default() -> Self {
        Self {
            bands: [0.0; SPECTRUM_BANDS],
            active: false,
            degraded: false,
        }
    }
}

impl SpectrumSnapshot {
    pub fn is_settled(&self) -> bool {
        self.bands.iter().all(|&v| v < SPECTRUM_SETTLED_THRESHOLD)
    }
}

/// 供 `music_painter` 直接消费的频谱渲染状态（含交互视觉让渡平滑系数）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpectrumRenderState {
    pub bands: [f32; SPECTRUM_BANDS],
    /// 振幅缩放系数：常态 `1.0`，滑选/拖拽时平滑压低至 `0.30`。
    pub amp_scale: f32,
    /// 不透明度缩放系数：常态 `1.0`，滑选/拖拽时平滑压低至 `0.40`。
    pub alpha_scale: f32,
    /// 仅在允许频谱且回环采集活跃或处于衰减尾声时为 `true`。
    pub ribbon_active: bool,
}

impl Default for SpectrumRenderState {
    fn default() -> Self {
        Self {
            bands: [0.0; SPECTRUM_BANDS],
            amp_scale: 1.0,
            alpha_scale: 1.0,
            ribbon_active: false,
        }
    }
}

impl SpectrumRenderState {
    pub fn is_visible_wave(&self) -> bool {
        self.ribbon_active
            && self
                .bands
                .iter()
                .any(|&v| v >= SPECTRUM_SETTLED_THRESHOLD)
    }
}

/// 原地基-2 Cooley-Tukey 复数 FFT（`re.len() == im.len()` 且必须为 2 的幂）。
pub fn fft_radix2_in_place(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    debug_assert_eq!(n, im.len());
    debug_assert!(n.is_power_of_two());
    if n <= 1 || n != im.len() || !n.is_power_of_two() {
        return;
    }

    // 位反转重排
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while (j & bit) != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    // 蝶形迭代
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let angle = -2.0 * PI / (len as f32);
        let wlen_re = angle.cos();
        let wlen_im = angle.sin();
        let mut start = 0usize;
        while start < n {
            let mut w_re = 1.0_f32;
            let mut w_im = 0.0_f32;
            for k in 0..half {
                let even = start + k;
                let odd = even + half;
                let tr = re[odd] * w_re - im[odd] * w_im;
                let ti = re[odd] * w_im + im[odd] * w_re;
                re[odd] = re[even] - tr;
                im[odd] = im[even] - ti;
                re[even] += tr;
                im[even] += ti;
                let next_re = w_re * wlen_re - w_im * wlen_im;
                let next_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_re;
                w_im = next_im;
            }
            start += len;
        }
        len <<= 1;
    }
}

/// 生成 Hann 汉宁窗系数。
fn build_hann_window(size: usize) -> Vec<f32> {
    if size <= 1 {
        return vec![1.0; size];
    }
    let denom = (size - 1) as f32;
    (0..size)
        .map(|i| 0.5 * (1.0 - (2.0 * PI * (i as f32) / denom).cos()))
        .collect()
}

/// 计算 20 段对数频带的 `[start_bin, end_bin)` 范围（覆盖约 `45 Hz – 14 kHz`）。
fn build_log_band_bins(sample_rate: u32, fft_size: usize) -> [(usize, usize); SPECTRUM_BANDS] {
    let sr = sample_rate.max(8_000) as f32;
    let nyquist = sr * 0.5;
    let max_hz = MAX_FREQ_HZ.min(nyquist * 0.96).max(MIN_FREQ_HZ * 2.0);
    let min_hz = MIN_FREQ_HZ.min(max_hz * 0.5);
    let ratio = max_hz / min_hz;
    let bin_hz = sr / (fft_size as f32);
    let max_bin = fft_size / 2;

    let mut ranges = [(1usize, 2usize); SPECTRUM_BANDS];
    for (i, slot) in ranges.iter_mut().enumerate() {
        let f0 = min_hz * ratio.powf((i as f32) / (SPECTRUM_BANDS as f32));
        let f1 = min_hz * ratio.powf(((i + 1) as f32) / (SPECTRUM_BANDS as f32));
        let mut lo = (f0 / bin_hz).floor() as usize;
        let mut hi = (f1 / bin_hz).ceil() as usize;
        lo = lo.clamp(1, max_bin.saturating_sub(1));
        hi = hi.clamp(lo + 1, max_bin);
        *slot = (lo, hi);
    }
    ranges
}

/// 温和高频斜率补偿（以 0..19 索引映射到约 0 dB .. +7.5 dB）。
fn tilt_gain_db(band_index: usize) -> f32 {
    let t = (band_index as f32) / ((SPECTRUM_BANDS - 1) as f32);
    7.5 * t
}

/// 3 点空间平滑（边界保持自身为主权重，避免孤立主峰被过度压低）。
fn smooth_spatial(input: &[f32; SPECTRUM_BANDS]) -> [f32; SPECTRUM_BANDS] {
    let mut out = [0.0_f32; SPECTRUM_BANDS];
    for i in 0..SPECTRUM_BANDS {
        let left = if i > 0 { input[i - 1] } else { input[i] * 0.5 };
        let right = if i + 1 < SPECTRUM_BANDS {
            input[i + 1]
        } else {
            input[i] * 0.5
        };
        out[i] = (0.15 * left + 0.70 * input[i] + 0.15 * right).clamp(0.0, 1.0);
    }
    out
}

/// 实时音频频谱分析器（自带固定容量环形缓冲、Hann 窗、AGC 与非对称时间阻尼）。
pub struct SpectrumAnalyzer {
    fft_size: usize,
    window: Vec<f32>,
    window_rms: f32,
    band_bins: [(usize, usize); SPECTRUM_BANDS],
    ring: Vec<f32>,
    ring_pos: usize,
    re: Vec<f32>,
    im: Vec<f32>,
    peak_db: f32,
    bands: [f32; SPECTRUM_BANDS],
}

impl SpectrumAnalyzer {
    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate.max(8_000);
        let fft_size = select_fft_size(sr);
        let window = build_hann_window(fft_size);
        let window_sum_sq: f32 = window.iter().map(|w| w * w).sum();
        let window_rms = (window_sum_sq / (fft_size as f32)).sqrt().max(1e-6);
        let band_bins = build_log_band_bins(sr, fft_size);
        Self {
            fft_size,
            window,
            window_rms,
            band_bins,
            ring: vec![0.0; fft_size],
            ring_pos: 0,
            re: vec![0.0; fft_size],
            im: vec![0.0; fft_size],
            peak_db: INITIAL_PEAK_DB,
            bands: [0.0; SPECTRUM_BANDS],
        }
    }

    #[cfg(test)]
    pub fn fft_size(&self) -> usize {
        self.fft_size
    }

    #[cfg(test)]
    pub fn bands(&self) -> [f32; SPECTRUM_BANDS] {
        self.bands
    }

    #[cfg(test)]
    pub fn is_settled(&self) -> bool {
        self.bands.iter().all(|&v| v < SPECTRUM_SETTLED_THRESHOLD)
    }

    /// 推入单声道 `f32` PCM 样本至环形缓冲。
    pub fn push_samples(&mut self, samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
        let n = self.fft_size;
        if samples.len() >= n {
            let tail = &samples[samples.len() - n..];
            self.ring.copy_from_slice(tail);
            self.ring_pos = 0;
            return;
        }
        let first = (n - self.ring_pos).min(samples.len());
        self.ring[self.ring_pos..self.ring_pos + first].copy_from_slice(&samples[..first]);
        let rem = samples.len() - first;
        if rem > 0 {
            self.ring[..rem].copy_from_slice(&samples[first..]);
        }
        self.ring_pos = (self.ring_pos + samples.len()) % n;
    }

    /// 推入指定时长的零样本（用于静音超时或暂停衰减）。
    pub fn push_silence(&mut self, frame_count: usize) {
        if frame_count == 0 {
            return;
        }
        let n = self.fft_size;
        if frame_count >= n {
            self.ring.fill(0.0);
            self.ring_pos = 0;
            return;
        }
        let first = (n - self.ring_pos).min(frame_count);
        self.ring[self.ring_pos..self.ring_pos + first].fill(0.0);
        let rem = frame_count - first;
        if rem > 0 {
            self.ring[..rem].fill(0.0);
        }
        self.ring_pos = (self.ring_pos + frame_count) % n;
    }

    /// 执行一次加窗 FFT → 20 段对数 RMS → 斜率补偿 → 峰值 AGC → 3 点平滑 → 非对称时间阻尼。
    pub fn analyze(&mut self, dt_sec: f32) -> [f32; SPECTRUM_BANDS] {
        let dt = if dt_sec.is_finite() {
            dt_sec.clamp(0.001, 0.25)
        } else {
            0.016
        };
        let n = self.fft_size;
        let pos = self.ring_pos;
        for i in 0..n {
            let sample = self.ring[(pos + i) % n];
            let safe = if sample.is_finite() {
                sample.clamp(-4.0, 4.0)
            } else {
                0.0
            };
            self.re[i] = safe * self.window[i];
            self.im[i] = 0.0;
        }

        fft_radix2_in_place(&mut self.re, &mut self.im);

        // 归一化幅度（乘以 2/N 抵消双边谱并校正 Hann 窗 RMS 增益）
        let norm = 2.0 / ((n as f32) * self.window_rms);
        let mut raw_db = [NOISE_FLOOR_DB - 24.0; SPECTRUM_BANDS];
        let mut frame_max_db = NOISE_FLOOR_DB - 24.0;
        for (idx, &(lo, hi)) in self.band_bins.iter().enumerate() {
            let count = (hi - lo).max(1) as f32;
            let mut sum_sq = 0.0_f32;
            for bin in lo..hi {
                let r = self.re[bin] * norm;
                let im = self.im[bin] * norm;
                sum_sq += r * r + im * im;
            }
            let rms = (sum_sq / count).sqrt();
            let db = if rms > 1e-9 {
                20.0 * rms.log10() + tilt_gain_db(idx)
            } else {
                NOISE_FLOOR_DB - 24.0
            };
            raw_db[idx] = db;
            if db > frame_max_db {
                frame_max_db = db;
            }
        }

        // 相对峰值 AGC：快速跟随更大峰值，约 12 dB/s 慢回落，底噪门限以下不再抬升增益。
        if frame_max_db > self.peak_db {
            self.peak_db = frame_max_db;
        } else {
            let decayed = self.peak_db - AGC_DECAY_DB_PER_SEC * dt;
            let floor_peak = NOISE_FLOOR_DB + AGC_WINDOW_DB * 0.5;
            self.peak_db = decayed.max(frame_max_db).max(floor_peak);
        }

        let mut normalized = [0.0_f32; SPECTRUM_BANDS];
        if frame_max_db > NOISE_FLOOR_DB {
            let low_db = (self.peak_db - AGC_WINDOW_DB).max(NOISE_FLOOR_DB);
            let span = (self.peak_db - low_db).max(6.0);
            for (i, &db) in raw_db.iter().enumerate() {
                if db <= low_db {
                    normalized[i] = 0.0;
                } else {
                    normalized[i] = ((db - low_db) / span).clamp(0.0, 1.0);
                }
            }
        }

        let target = smooth_spatial(&normalized);
        let alpha_up = 1.0 - (-LAMBDA_UP * dt).exp();
        let alpha_down = 1.0 - (-LAMBDA_DOWN * dt).exp();
        for (cur, &tgt) in self.bands.iter_mut().zip(target.iter()) {
            let alpha = if tgt > *cur { alpha_up } else { alpha_down };
            *cur += (tgt - *cur) * alpha;
            if *cur < 0.0005 && tgt == 0.0 {
                *cur = 0.0;
            }
        }
        self.bands
    }
}

#[cfg(test)]
mod tests;
