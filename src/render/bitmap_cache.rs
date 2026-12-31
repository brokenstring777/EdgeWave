use crate::core::icon_normalize::decode_png_to_premul_bgra;
use crate::core::logger;
use crate::core::model::DecodedIcon;
use crate::core::music::MusicCoverImage;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use windows::core::Interface;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap1, ID2D1Brush, ID2D1DeviceContext, ID2D1SolidColorBrush, D2D1_BITMAP_OPTIONS_NONE,
    D2D1_BITMAP_PROPERTIES1,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

pub const MUSIC_COVER_CACHE_KEY: &str = "__edgewave_music_cover__";

/// GPU 资源缓存：预上传的 `ID2D1Bitmap1` 图标位图 + 复用型 `ID2D1SolidColorBrush`。
#[derive(Default)]
pub struct BitmapCache {
    entries: HashMap<String, Option<ID2D1Bitmap1>>,
    solid_brush: Option<(ID2D1SolidColorBrush, ID2D1Brush)>,
}

impl BitmapCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.solid_brush = None;
    }

    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 仅释放已缓存的图标位图，保留可复用的纯色画刷。
    #[allow(dead_code)]
    pub fn clear_entries_only(&mut self) {
        self.entries.clear();
    }

    /// 裁剪不再属于 `keep` 集合的缓存项，返回实际移除数量。
    pub fn retain_keys(&mut self, keep: &HashSet<String>) -> usize {
        let before = self.entries.len();
        self.entries.retain(|k, _| keep.contains(k));
        before - self.entries.len()
    }

    /// 单项失效：立即移除指定缓存图路径对应的 GPU 位图（无论此前上传成功或失败占位），
    /// 下次绘制该路径时会重新从磁盘 PNG 解码上传，旧盘面不会残留。
    pub fn invalidate_path(&mut self, path: &str) {
        self.entries.remove(path);
    }

    pub fn invalidate_music_cover(&mut self) {
        self.entries.remove(MUSIC_COVER_CACHE_KEY);
    }

    pub fn get_or_upload_music_cover(
        &mut self,
        ctx: &ID2D1DeviceContext,
        cover: Option<&MusicCoverImage>,
    ) -> Option<&ID2D1Bitmap1> {
        let cover = cover?;
        if !self.entries.contains_key(MUSIC_COVER_CACHE_KEY) {
            let uploaded =
                upload_bgra_bitmap(ctx, cover.width, cover.height, &cover.bgra);
            if let Err(err) = &uploaded {
                logger::warn(&format!("上传音乐封面位图失败: {err}"));
            }
            self.entries
                .insert(MUSIC_COVER_CACHE_KEY.to_string(), uploaded.ok());
        }
        self.entries
            .get(MUSIC_COVER_CACHE_KEY)
            .and_then(|entry| entry.as_ref())
    }

    /// 该路径是否已有成功上传的有效 GPU 位图（缺失或失败占位 `None` 都不算）。
    pub fn has_valid_bitmap(&self, path: &str) -> bool {
        has_valid_entry(&self.entries, path)
    }

    /// 移除所有加载/上传失败留下的 `None` 占位项，保留已经成功上传的有效 GPU 位图，
    /// 让下次预解码上传或绘制加载可以重新尝试。
    pub fn invalidate_failed_entries(&mut self) {
        retain_valid_entries(&mut self.entries);
    }

    /// 获取可复用纯色画刷（每帧零 COM 分配，仅调用 `SetColor` 切色）。
    pub fn solid_brush(
        &mut self,
        ctx: &ID2D1DeviceContext,
    ) -> windows::core::Result<(ID2D1SolidColorBrush, ID2D1Brush)> {
        if let Some((ref sb, ref b)) = self.solid_brush {
            return Ok((sb.clone(), b.clone()));
        }
        let init_color = D2D1_COLOR_F {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        // SAFETY: 在主 UI 线程创建一次纯色画刷并长期复用，设备丢失时通过 clear() 重建。
        let sb = unsafe { ctx.CreateSolidColorBrush(&init_color, None)? };
        let b: ID2D1Brush = sb.cast()?;
        self.solid_brush = Some((sb.clone(), b.clone()));
        Ok((sb, b))
    }

    /// 批量将后台线程已预解码的 Premultiplied BGRA 图标直接上传至 GPU，消除滑动时磁盘 IO 与 PNG 解码卡顿。
    pub fn upload_predecoded(
        &mut self,
        ctx: &ID2D1DeviceContext,
        icons: &HashMap<String, DecodedIcon>,
    ) {
        for (path, icon) in icons {
            if self.has_valid_bitmap(path) {
                continue;
            }
            let uploaded = upload_bgra_bitmap(ctx, icon.width, icon.height, &icon.premul_bgra);
            if let Err(err) = &uploaded {
                logger::warn(&format!(
                    "预上传图标位图失败 ({}): {err}",
                    logger::redact_path(path)
                ));
            }
            self.entries.insert(path.clone(), uploaded.ok());
        }
    }

    pub fn get_or_load(&mut self, ctx: &ID2D1DeviceContext, path: &str) -> Option<&ID2D1Bitmap1> {
        if !self.entries.contains_key(path) {
            let file_path = Path::new(path);
            let loaded = match decode_png_to_premul_bgra(file_path) {
                Ok((w, h, bgra)) => upload_bgra_bitmap(ctx, w, h, &bgra),
                Err(err) => {
                    if is_inside_icon_cache_dir(file_path) {
                        let _ = std::fs::remove_file(file_path);
                    }
                    Err(err)
                }
            };
            if let Err(err) = &loaded {
                logger::warn(&format!(
                    "加载图标位图失败 ({}): {err}",
                    logger::redact_path(path)
                ));
            }
            self.entries.insert(path.to_string(), loaded.ok());
        }
        self.entries.get(path).and_then(|opt| opt.as_ref())
    }
}

fn is_inside_icon_cache_dir(path: &Path) -> bool {
    let cache_dir = crate::core::paths::icon_cache_dir();
    let norm = |p: &Path| {
        let s = p.to_string_lossy().replace('/', "\\").to_lowercase();
        s.trim_end_matches('\\').to_string()
    };
    let dir_key = norm(&cache_dir);
    let file_key = norm(path);
    !dir_key.is_empty()
        && file_key
            .strip_prefix(&dir_key)
            .is_some_and(|rest| rest.starts_with('\\'))
}

fn should_skip_predecoded<V>(entry: Option<&Option<V>>) -> bool {
    matches!(entry, Some(Some(_)))
}

fn has_valid_entry<V>(entries: &HashMap<String, Option<V>>, path: &str) -> bool {
    should_skip_predecoded(entries.get(path))
}

fn retain_valid_entries<V>(entries: &mut HashMap<String, Option<V>>) {
    entries.retain(|_, value| value.is_some());
}

fn upload_bgra_bitmap(
    ctx: &ID2D1DeviceContext,
    width: u32,
    height: u32,
    premul_bgra: &[u8],
) -> Result<ID2D1Bitmap1, String> {
    let pitch = width.saturating_mul(4);
    let expected = (height as usize).saturating_mul(pitch as usize);
    if width == 0 || height == 0 || premul_bgra.len() < expected {
        return Err("无效的位图尺寸或缓冲大小".to_string());
    }

    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
        ..Default::default()
    };

    // SAFETY: premul_bgra 长度已校验 >= height * pitch，在 CreateBitmap 调用期间有效。
    unsafe {
        ctx.CreateBitmap(
            D2D_SIZE_U { width, height },
            Some(premul_bgra.as_ptr().cast()),
            pitch,
            &props,
        )
        .map_err(|e| format!("D2D CreateBitmap 失败: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retain_keys_prunes_stale_entries_and_returns_removed_count() {
        let mut cache = BitmapCache::new();
        cache.entries.insert("a.png".to_string(), None);
        cache.entries.insert("b.png".to_string(), None);
        cache.entries.insert("c.png".to_string(), None);
        assert_eq!(cache.len(), 3);

        let keep: HashSet<String> = ["b.png", "d.png"].into_iter().map(String::from).collect();
        let removed = cache.retain_keys(&keep);
        assert_eq!(removed, 2);
        assert_eq!(cache.len(), 1);
        assert!(cache.entries.contains_key("b.png"));

        cache.clear_entries_only();
        assert_eq!(cache.len(), 0);
    }

    #[test]
    fn invalidate_path_removes_only_the_target_entry() {
        let mut cache = BitmapCache::new();
        cache.entries.insert("old.png".to_string(), None);
        cache.entries.insert("other.png".to_string(), None);
        assert_eq!(cache.len(), 2);
        cache.invalidate_path("old.png");
        assert_eq!(cache.len(), 1);
        assert!(!cache.entries.contains_key("old.png"));
        assert!(cache.entries.contains_key("other.png"));
        // 再次失效不存在的路径是幂等的。
        cache.invalidate_path("old.png");
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn invalidate_failed_entries_only_drops_none_placeholders() {
        let mut cache = BitmapCache::new();
        cache.entries.insert("failed-a.png".to_string(), None);
        cache.entries.insert("failed-b.png".to_string(), None);
        assert!(!cache.has_valid_bitmap("failed-a.png"));
        assert!(!cache.has_valid_bitmap("missing.png"));
        cache.invalidate_failed_entries();
        assert_eq!(cache.len(), 0);

        // 用同构的 Option<V> 映射验证通用保留逻辑：None 占位被移除，Some 有效项保留。
        let mut entries: HashMap<String, Option<u32>> = HashMap::new();
        entries.insert("valid.png".to_string(), Some(7));
        entries.insert("failed.png".to_string(), None);
        retain_valid_entries(&mut entries);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries.get("valid.png").copied().flatten(), Some(7));
        assert!(!entries.contains_key("failed.png"));
    }

    #[test]
    fn failed_placeholder_does_not_skip_predecoded_upload_but_valid_entry_does() {
        // None 占位：不能被当成有效缓存命中，必须允许新的预解码图覆盖上传。
        assert!(!should_skip_predecoded::<u32>(None));
        assert!(!should_skip_predecoded::<u32>(Some(&None)));
        // 有效 GPU 位图：继续跳过重复上传。
        assert!(should_skip_predecoded::<u32>(Some(&Some(1))));

        let mut entries: HashMap<String, Option<u32>> = HashMap::new();
        entries.insert("failed.png".to_string(), None);
        entries.insert("valid.png".to_string(), Some(1));
        assert!(!has_valid_entry(&entries, "failed.png"));
        assert!(!has_valid_entry(&entries, "missing.png"));
        assert!(has_valid_entry(&entries, "valid.png"));
    }
}
