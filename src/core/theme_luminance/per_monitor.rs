//! 多屏异壁纸纯逻辑模块：矩形匹配、`DWPOS_SPAN` / 虚拟桌面裁剪、纯色背景转换与按屏独立迟滞缓存。
//!
//! 严禁引入任何 `unsafe` 或 `windows::` 导入，全部几何与状态机逻辑可脱离 GUI 全量单测。

use super::hysteresis::{
    DynamicPollHealth, ThemeStabilizeInput, ThemeStabilizeOutput, WallpaperThemeStabilizer,
};
use super::{sample_edge_theme_bgra, EdgeThemeMetrics};
use crate::core::model::{MonitorKey, MonitorSampleTarget};
use std::collections::HashMap;

/// 物理像素矩形 `(left, top, right, bottom)`。
pub type RectPx = (i32, i32, i32, i32);

/// 带条目索引的物理像素矩形，用于 `IDesktopWallpaper` 屏幕匹配。
pub type IndexedRectPx = (usize, RectPx);

/// 某块屏幕在虚拟桌面大包围盒或动态壁纸宿主位图中的归一化裁剪区间 `[u0, u1] × [v0, v1]`。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NormalizedCrop {
    pub u0: f32,
    pub u1: f32,
    pub v0: f32,
    pub v1: f32,
}

/// 将 Win32 `COLORREF` (`0x00BBGGRR`) 解包为标准 sRGB `[r, g, b]`。
#[inline]
pub const fn colorref_to_rgb(colorref: u32) -> [u8; 3] {
    [
        (colorref & 0xFF) as u8,
        ((colorref >> 8) & 0xFF) as u8,
        ((colorref >> 16) & 0xFF) as u8,
    ]
}

/// 由纯色壁纸 sRGB 值直接构造精确的 `EdgeThemeMetrics`（复用与像素采样完全一致的 CIE L* 与 OKLCH 判定）。
pub fn solid_color_theme_metrics(rgb: [u8; 3]) -> EdgeThemeMetrics {
    let mut bgra = [0u8; 4 * 4 * 4];
    for px in bgra.as_chunks_mut::<4>().0 {
        px[0] = rgb[2];
        px[1] = rgb[1];
        px[2] = rgb[0];
        px[3] = 255;
    }
    sample_edge_theme_bgra(4, 4, &bgra, false).unwrap_or(EdgeThemeMetrics {
        luminance: 0.0,
        accent_rgb: None,
        hue_profile: super::HueProfile::default(),
    })
}

/// 在一组物理矩形条目 `(entry_idx, (left, top, right, bottom))` 中为目标屏幕匹配最佳条目索引：
/// 1. 物理矩形完全一致优先；
/// 2. 其次按正交集面积最大（先以 `i64` 计算边长、再以 `i128` 乘积防 `i32` / `i64` 溢出）；
/// 3. 无正交集返回 `None`。完整支持主屏左侧/上方的负坐标。
pub fn match_rect_entry(
    entries: &[IndexedRectPx],
    target: &MonitorSampleTarget,
) -> Option<usize> {
    if target.right <= target.left || target.bottom <= target.top {
        return None;
    }
    let target_rect = (target.left, target.top, target.right, target.bottom);
    if let Some(&(idx, _)) = entries.iter().find(|&&(_, rc)| rc == target_rect) {
        return Some(idx);
    }

    let mut best_idx = None;
    let mut best_area = 0i128;
    for &(entry_idx, (el, et, er, eb)) in entries {
        if er <= el || eb <= et {
            continue;
        }
        let ix = (i64::from(er.min(target.right)) - i64::from(el.max(target.left))).max(0);
        let iy = (i64::from(eb.min(target.bottom)) - i64::from(et.max(target.top))).max(0);
        if ix == 0 || iy == 0 {
            continue;
        }
        let area = i128::from(ix) * i128::from(iy);
        if area > best_area {
            best_area = area;
            best_idx = Some(entry_idx);
        }
    }
    best_idx
}

/// 批量将 `IDesktopWallpaper` 返回的 `(entry_idx, rect)` 映射到每个 `MonitorSampleTarget`。
pub fn match_wallpaper_entries(
    entries: &[IndexedRectPx],
    monitors: &[MonitorSampleTarget],
) -> Vec<Option<usize>> {
    monitors
        .iter()
        .map(|m| match_rect_entry(entries, m))
        .collect()
}

/// 计算多块显示器物理矩形的虚拟桌面总包围盒 `(min_left, min_top, max_right, max_bottom)`。
pub fn virtual_desktop_bounds(rects: &[(i32, i32, i32, i32)]) -> Option<(i32, i32, i32, i32)> {
    let mut bounds: Option<(i32, i32, i32, i32)> = None;
    for &(l, t, r, b) in rects {
        if r <= l || b <= t {
            continue;
        }
        bounds = Some(match bounds {
            None => (l, t, r, b),
            Some((bl, bt, br, bb)) => (bl.min(l), bt.min(t), br.max(r), bb.max(b)),
        });
    }
    bounds
}

/// 计算单块屏幕在虚拟桌面/宿主位图大包围盒中的归一化裁剪区间 `[u0, u1] × [v0, v1]`。
/// 所有输出分量夹紧到 `[0.0, 1.0]`，并对零/负尺寸包围盒与无交集场景做安全防护。
pub fn normalized_crop_in_bounds(
    target: (i32, i32, i32, i32),
    bounds: (i32, i32, i32, i32),
) -> Option<NormalizedCrop> {
    let (tl, tt, tr, tb) = target;
    let (bl, bt, br, bb) = bounds;
    let bw = i64::from(br) - i64::from(bl);
    let bh = i64::from(bb) - i64::from(bt);
    if bw <= 0 || bh <= 0 || tr <= tl || tb <= tt {
        return None;
    }

    let u0 = ((i64::from(tl) - i64::from(bl)) as f64 / bw as f64).clamp(0.0, 1.0) as f32;
    let u1 = ((i64::from(tr) - i64::from(bl)) as f64 / bw as f64).clamp(0.0, 1.0) as f32;
    let v0 = ((i64::from(tt) - i64::from(bt)) as f64 / bh as f64).clamp(0.0, 1.0) as f32;
    let v1 = ((i64::from(tb) - i64::from(bt)) as f64 / bh as f64).clamp(0.0, 1.0) as f32;
    if u1 <= u0 || v1 <= v0 {
        return None;
    }
    Some(NormalizedCrop { u0, u1, v0, v1 })
}

/// 按归一化区间安全裁剪 32-bit BGRA 图像子区域，供 `DWPOS_SPAN` 全景图与动态壁纸整屏抓帧复用。
pub fn crop_bgra_normalized(
    width: u32,
    height: u32,
    bgra: &[u8],
    crop: NormalizedCrop,
) -> Option<(u32, u32, Vec<u8>)> {
    if width == 0 || height == 0 {
        return None;
    }
    let w = width as usize;
    let h = height as usize;
    let expected = w.checked_mul(h)?.checked_mul(4)?;
    if bgra.len() < expected {
        return None;
    }
    let u0 = crop.u0.clamp(0.0, 1.0);
    let u1 = crop.u1.clamp(0.0, 1.0);
    let v0 = crop.v0.clamp(0.0, 1.0);
    let v1 = crop.v1.clamp(0.0, 1.0);
    if !(u1 > u0 && v1 > v0) {
        return None;
    }

    let x0 = ((u0 * width as f32).floor() as usize).min(w - 1);
    let x1 = ((u1 * width as f32).ceil() as usize).clamp(x0 + 1, w);
    let y0 = ((v0 * height as f32).floor() as usize).min(h - 1);
    let y1 = ((v1 * height as f32).ceil() as usize).clamp(y0 + 1, h);

    let cw = x1 - x0;
    let ch = y1 - y0;
    let mut out = Vec::with_capacity(cw * ch * 4);
    for y in y0..y1 {
        let row_start = (y * w + x0) * 4;
        let row_end = row_start + cw * 4;
        out.extend_from_slice(&bgra[row_start..row_end]);
    }
    Some((cw as u32, ch as u32, out))
}

/// 单块显示器独立的壁纸主题迟滞状态与最新缓存结果。
#[derive(Debug, Clone, PartialEq)]
pub struct MonitorThemeSlot {
    pub stabilizer: WallpaperThemeStabilizer,
    pub auto_is_light: Option<bool>,
    pub wallpaper_accent: Option<[u8; 3]>,
    pub is_dynamic: bool,
    pub poll_health: DynamicPollHealth,
}

impl Default for MonitorThemeSlot {
    fn default() -> Self {
        Self {
            stabilizer: WallpaperThemeStabilizer::new(),
            auto_is_light: None,
            wallpaper_accent: None,
            is_dynamic: false,
            poll_health: DynamicPollHealth::Normal,
        }
    }
}

/// 单屏观测输出，附带变化前后对比供宿主决定是否需要刷新调色板与日志。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorThemeOutput {
    pub stabilize: ThemeStabilizeOutput,
    pub prev_is_light: Option<bool>,
    pub prev_accent: Option<[u8; 3]>,
    pub changed: bool,
}

/// 按显示器键隔离的多屏壁纸主题缓存与独立迟滞稳定器集合。
#[derive(Debug, Clone, Default)]
pub struct PerMonitorThemeCache {
    slots: HashMap<MonitorKey, MonitorThemeSlot>,
}

impl PerMonitorThemeCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// 仅推进指定屏幕自己的 `WallpaperThemeStabilizer`，严禁跨屏串扰。
    pub fn observe_monitor(
        &mut self,
        key: MonitorKey,
        input: ThemeStabilizeInput,
        is_dynamic: bool,
    ) -> MonitorThemeOutput {
        let slot = self.slots.entry(key).or_default();
        let prev_is_light = slot.auto_is_light;
        let prev_accent = slot.wallpaper_accent;

        let stabilize = slot.stabilizer.observe(input);
        slot.auto_is_light = Some(stabilize.is_light);
        slot.wallpaper_accent = stabilize.accent_rgb;
        slot.is_dynamic = is_dynamic;
        slot.poll_health = stabilize.poll_health;

        let changed =
            prev_is_light != slot.auto_is_light || prev_accent != slot.wallpaper_accent;
        MonitorThemeOutput {
            stabilize,
            prev_is_light,
            prev_accent,
            changed,
        }
    }

    /// 仅当 `active_keys` 为空或 `key` 仍在在线列表中时写入观测，避免在途旧采样把离线屏重新插回缓存。
    pub fn observe_if_active(
        &mut self,
        active_keys: &[MonitorKey],
        key: MonitorKey,
        input: ThemeStabilizeInput,
        is_dynamic: bool,
    ) -> Option<MonitorThemeOutput> {
        if !active_keys.is_empty() && !active_keys.contains(&key) {
            return None;
        }
        Some(self.observe_monitor(key, input, is_dynamic))
    }

    pub fn get(&self, key: MonitorKey) -> Option<&MonitorThemeSlot> {
        self.slots.get(&key)
    }

    pub fn has_cached(&self, key: MonitorKey) -> bool {
        self.slots
            .get(&key)
            .is_some_and(|slot| slot.auto_is_light.is_some())
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// 侧边 left/right 切换或壁纸变更时清空各屏瞬态迟滞计数与退避档位，保留已稳定结果防闪烁。
    pub fn reset_all_transient(&mut self) {
        for slot in self.slots.values_mut() {
            slot.stabilizer.reset_transient();
            slot.poll_health = DynamicPollHealth::Normal;
        }
    }

    /// `WM_DISPLAYCHANGE` / 热插拔后立即回收已拔出显示器槽位，防止内存滞留。
    pub fn prune_disconnected(&mut self, active_keys: &[MonitorKey]) -> usize {
        let before = self.slots.len();
        self.slots.retain(|k, _| active_keys.contains(k));
        before.saturating_sub(self.slots.len())
    }

    /// 查询当前激活屏的有效主题状态 `(auto_is_light, wallpaper_accent, is_dynamic)`；
    /// 激活屏尚无缓存时无闪烁回退主屏缓存。
    pub fn effective_for(
        &self,
        active_key: MonitorKey,
        primary_key: Option<MonitorKey>,
    ) -> (Option<bool>, Option<[u8; 3]>, bool) {
        if let Some(slot) = self
            .slots
            .get(&active_key)
            .filter(|s| s.auto_is_light.is_some())
        {
            return (slot.auto_is_light, slot.wallpaper_accent, slot.is_dynamic);
        }
        if let Some(pk) = primary_key.filter(|&pk| pk != active_key) {
            if let Some(slot) = self.slots.get(&pk).filter(|s| s.auto_is_light.is_some()) {
                return (slot.auto_is_light, slot.wallpaper_accent, slot.is_dynamic);
            }
        }
        (None, None, false)
    }

    /// 查询当前激活屏的动态壁纸轮询健康档位（缺失时回退主屏，再回退 `Normal`）。
    pub fn poll_health_for(
        &self,
        active_key: MonitorKey,
        primary_key: Option<MonitorKey>,
    ) -> DynamicPollHealth {
        if let Some(slot) = self
            .slots
            .get(&active_key)
            .filter(|s| s.auto_is_light.is_some())
        {
            return slot.poll_health;
        }
        if let Some(pk) = primary_key.filter(|&pk| pk != active_key) {
            if let Some(slot) = self.slots.get(&pk).filter(|s| s.auto_is_light.is_some()) {
                return slot.poll_health;
            }
        }
        DynamicPollHealth::Normal
    }
}
