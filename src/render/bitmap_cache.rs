use crate::core::icon_normalize::decode_png_to_premul_bgra;
use crate::core::logger;
use crate::core::model::DecodedIcon;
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
            if self.entries.contains_key(path) {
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
            let loaded = decode_png_to_premul_bgra(Path::new(path))
                .and_then(|(w, h, bgra)| upload_bgra_bitmap(ctx, w, h, &bgra));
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
}
