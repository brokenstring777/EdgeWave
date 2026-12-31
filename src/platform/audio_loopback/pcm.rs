//! 音频采样格式解码、多声道下混与设备失效退避策略（纯逻辑，零 `unsafe`）。

use std::time::Duration;

pub(super) const WAVE_FORMAT_PCM: u16 = 0x0001;
pub(super) const WAVE_FORMAT_IEEE_FLOAT: u16 = 0x0003;
pub(super) const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;

/// 采样编码格式（纯逻辑，供转换与单测复用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleEncoding {
    Float32,
    Pcm16,
}

/// 解析混音格式标签为支持的采样编码（兼容 IEEE Float32、PCM16 与 Extensible）。
pub fn decode_format_tag(
    format_tag: u16,
    bits_per_sample: u16,
    subformat_is_float: bool,
    subformat_is_pcm: bool,
) -> Option<SampleEncoding> {
    match format_tag {
        WAVE_FORMAT_IEEE_FLOAT if bits_per_sample == 32 => Some(SampleEncoding::Float32),
        WAVE_FORMAT_PCM if bits_per_sample == 16 => Some(SampleEncoding::Pcm16),
        WAVE_FORMAT_EXTENSIBLE => {
            if subformat_is_float && bits_per_sample == 32 {
                Some(SampleEncoding::Float32)
            } else if subformat_is_pcm && bits_per_sample == 16 {
                Some(SampleEncoding::Pcm16)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// 将交错多声道 PCM16 或 IEEE Float32 字节流下混为单声道 `f32`（`[-1.0, 1.0]`）。
pub fn convert_interleaved_to_mono_f32(
    bytes: &[u8],
    channels: usize,
    encoding: SampleEncoding,
    out: &mut Vec<f32>,
) {
    out.clear();
    if channels == 0 || bytes.is_empty() {
        return;
    }
    let sample_bytes = match encoding {
        SampleEncoding::Float32 => 4,
        SampleEncoding::Pcm16 => 2,
    };
    let frame_bytes = channels * sample_bytes;
    let frame_count = bytes.len() / frame_bytes;
    if frame_count == 0 {
        return;
    }
    out.reserve(frame_count);
    let inv_ch = 1.0 / (channels as f32);
    for frame in bytes.chunks_exact(frame_bytes) {
        let mut sum = 0.0_f32;
        match encoding {
            SampleEncoding::Float32 => {
                for &ch in frame.as_chunks::<4>().0 {
                    let v = f32::from_le_bytes(ch);
                    if v.is_finite() {
                        sum += v.clamp(-2.0, 2.0);
                    }
                }
            }
            SampleEncoding::Pcm16 => {
                for &ch in frame.as_chunks::<2>().0 {
                    sum += i16::from_le_bytes(ch) as f32 / 32_768.0;
                }
            }
        }
        out.push((sum * inv_ch).clamp(-1.0, 1.0));
    }
}

/// 设备失效时的有界退避策略：最多重试 3 次，延迟 250 / 500 / 1000 ms。
#[derive(Debug, Clone)]
pub struct RetryBackoff {
    attempts: usize,
}

impl Default for RetryBackoff {
    fn default() -> Self {
        Self::new()
    }
}

impl RetryBackoff {
    pub const DELAYS_MS: [u64; 3] = [250, 500, 1_000];

    pub const fn new() -> Self {
        Self { attempts: 0 }
    }

    pub fn next_delay(&mut self) -> Option<Duration> {
        let delay_ms = *Self::DELAYS_MS.get(self.attempts)?;
        self.attempts += 1;
        Some(Duration::from_millis(delay_ms))
    }

    pub fn reset(&mut self) {
        self.attempts = 0;
    }

    #[cfg(test)]
    pub fn attempts(&self) -> usize {
        self.attempts
    }
}
