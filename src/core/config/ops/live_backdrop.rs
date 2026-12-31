use super::{
    DEFAULT_LIVE_BACKDROP_INTERVAL_MS, MAX_LIVE_BACKDROP_INTERVAL_MS,
    MIN_LIVE_BACKDROP_INTERVAL_MS,
};

/// 动态壁纸实时跟随节拍预设（仅在显式开启 `live_backdrop_refresh` 且非 `minimal` 档位下生效）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveBackdropIntervalPreset {
    Ultra,
    Fast,
    Standard,
    Eco,
}

impl LiveBackdropIntervalPreset {
    pub fn from_ms(ms: u64) -> Option<Self> {
        match ms {
            200 => Some(Self::Ultra),
            500 => Some(Self::Fast),
            850 => Some(Self::Standard),
            1500 => Some(Self::Eco),
            _ => None,
        }
    }

    pub fn interval_ms(self) -> u64 {
        match self {
            Self::Ultra => 200,
            Self::Fast => 500,
            Self::Standard => DEFAULT_LIVE_BACKDROP_INTERVAL_MS,
            Self::Eco => 1500,
        }
    }
}

pub fn normalize_live_backdrop_interval_ms(ms: u64) -> u64 {
    if ms == 0 {
        DEFAULT_LIVE_BACKDROP_INTERVAL_MS
    } else {
        ms.clamp(MIN_LIVE_BACKDROP_INTERVAL_MS, MAX_LIVE_BACKDROP_INTERVAL_MS)
    }
}
