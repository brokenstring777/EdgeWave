use super::{rgba_to_premultiplied_bgra, MAX_CUSTOM_ICON_PNG_PIXELS, MAX_CUSTOM_ICON_PNG_SIDE};
use std::fs::File;
use std::path::Path;

/// 解码磁盘 PNG 为直通 RGBA（支持 RGB/RGBA/灰度/灰度+Alpha/调色板，16 位剥离为 8 位）。
pub fn decode_png_straight_rgba(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let file = File::open(path).map_err(|e| format!("打开 PNG 失败: {e}"))?;
    let mut decoder = png::Decoder::new(file);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("读取 PNG 信息失败: {e}"))?;
    let width = reader.info().width;
    let height = reader.info().height;
    if width == 0
        || height == 0
        || width > MAX_CUSTOM_ICON_PNG_SIDE
        || height > MAX_CUSTOM_ICON_PNG_SIDE
        || u64::from(width) * u64::from(height) > MAX_CUSTOM_ICON_PNG_PIXELS
    {
        return Err(format!(
            "PNG 尺寸超出安全上限: {width}x{height}"
        ));
    }

    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("解码 PNG 帧失败: {e}"))?;
    let bytes = &buf[..info.buffer_size()];

    let straight_rgba = match info.color_type {
        png::ColorType::Rgba => bytes.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for rgb in bytes.as_chunks::<3>().0 {
                out.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for ga in bytes.as_chunks::<2>().0 {
                out.extend_from_slice(&[ga[0], ga[0], ga[0], ga[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for &g in bytes {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        other => return Err(format!("不支持的 PNG 颜色类型: {other:?}")),
    };

    Ok((info.width, info.height, straight_rgba))
}

/// 从磁盘 PNG 文件解码并转换为 Direct2D 所需的 Premultiplied BGRA（可在后台线程安全运行）。
pub fn decode_png_to_premul_bgra(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let (width, height, straight_rgba) = decode_png_straight_rgba(path)?;
    let bgra = rgba_to_premultiplied_bgra(&straight_rgba);
    Ok((width, height, bgra))
}
