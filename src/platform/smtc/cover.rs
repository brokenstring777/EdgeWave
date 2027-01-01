use super::wait_async;
use crate::core::music::MusicCoverImage;
use crate::core::model::fnv1a64;
use std::sync::atomic::AtomicBool;
use windows::core::Interface;
use windows::Foundation::IAsyncOperation;
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CoCreateInstance, IStream, CLSCTX_INPROC_SERVER};

pub(super) const COVER_SIZE: u32 = 64;
const MAX_COVER_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CoverPublishDecision {
    Publish,
    RetryLater,
    KeepCurrent,
}

/// 新曲封面与上一曲字节哈希完全一致时，先延迟 350 ms 复读一次，避免 Chromium 双阶段旧封面串台。
pub(super) fn decide_cover_publish(
    track_changed: bool,
    previous_hash: Option<u64>,
    new_hash: u64,
    retry_done: bool,
) -> CoverPublishDecision {
    if !track_changed {
        return if previous_hash == Some(new_hash) {
            CoverPublishDecision::KeepCurrent
        } else {
            CoverPublishDecision::Publish
        };
    }
    if previous_hash == Some(new_hash) && !retry_done {
        CoverPublishDecision::RetryLater
    } else {
        CoverPublishDecision::Publish
    }
}

pub(super) fn read_stream_bytes(
    reference: &IRandomAccessStreamReference,
    stop: &AtomicBool,
) -> Result<Vec<u8>, String> {
    let stream = wait_async(
        &reference.OpenReadAsync().map_err(|e| e.to_string())?,
        stop,
    )
    .map_err(|e| format!("打开封面流失败: {e}"))?;
    let size = stream.Size().map_err(|e| e.to_string())? as usize;
    if size == 0 {
        return Err("封面流为空".to_string());
    }
    if size > MAX_COVER_BYTES {
        return Err(format!("封面流过大: {size} bytes"));
    }
    let input = stream.GetInputStreamAt(0).map_err(|e| e.to_string())?;
    let reader = DataReader::CreateDataReader(&input).map_err(|e| e.to_string())?;
    let load = reader
        .LoadAsync(size as u32)
        .map_err(|e| e.to_string())?;
    let operation: IAsyncOperation<u32> = load.cast().map_err(|e| e.to_string())?;
    let loaded = wait_async(&operation, stop)
        .map_err(|e| format!("读取封面流超时/失败: {e}"))? as usize;
    let mut bytes = vec![0u8; loaded];
    let read_result = reader.ReadBytes(&mut bytes);
    // 无论读取成功与否都显式关闭 reader：COM 释放虽会关闭底层流，但显式关闭可避免流被提前复用。
    let _ = reader.Close();
    read_result.map_err(|e| format!("读取封面字节失败: {e}"))?;
    Ok(bytes)
}

pub(super) fn decode_cover_from_reference(
    reference: &IRandomAccessStreamReference,
    track_key: u64,
    stop: &AtomicBool,
) -> Result<MusicCoverImage, String> {
    let bytes = read_stream_bytes(reference, stop)?;
    decode_cover_from_memory(&bytes, track_key)
}

pub(super) fn decode_cover_from_memory(
    bytes: &[u8],
    track_key: u64,
) -> Result<MusicCoverImage, String> {
    if bytes.is_empty() {
        return Err("封面字节为空".to_string());
    }
    // SAFETY: 全部 WIC COM 对象仅在本线程栈帧存活；输入字节切片与输出缓冲长度均已校验。
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("CoCreateInstance(WIC) 失败: {e}"))?;
        let wic_stream = factory
            .CreateStream()
            .map_err(|e| format!("WIC CreateStream 失败: {e}"))?;
        wic_stream
            .InitializeFromMemory(bytes)
            .map_err(|e| format!("WIC InitializeFromMemory 失败: {e}"))?;
        let com_stream: IStream = wic_stream
            .cast()
            .map_err(|e| format!("WIC IStream 转换失败: {e}"))?;
        let decoder = factory
            .CreateDecoderFromStream(
                &com_stream,
                std::ptr::null(),
                WICDecodeMetadataCacheOnDemand,
            )
            .map_err(|e| format!("WIC CreateDecoderFromStream 失败: {e}"))?;
        let frame = decoder
            .GetFrame(0)
            .map_err(|e| format!("WIC GetFrame(0) 失败: {e}"))?;
        let scaler = factory
            .CreateBitmapScaler()
            .map_err(|e| format!("WIC CreateBitmapScaler 失败: {e}"))?;
        scaler
            .Initialize(
                &frame,
                COVER_SIZE,
                COVER_SIZE,
                WICBitmapInterpolationModeFant,
            )
            .map_err(|e| format!("WIC BitmapScaler::Initialize 失败: {e}"))?;
        let converter = factory
            .CreateFormatConverter()
            .map_err(|e| format!("WIC CreateFormatConverter 失败: {e}"))?;
        converter
            .Initialize(
                &scaler,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .map_err(|e| format!("WIC FormatConverter::Initialize 失败: {e}"))?;
        let stride = COVER_SIZE * 4;
        let mut bgra = vec![0u8; (stride * COVER_SIZE) as usize];
        converter
            .CopyPixels(std::ptr::null(), stride, &mut bgra)
            .map_err(|e| format!("WIC CopyPixels 失败: {e}"))?;
        let content_hash = fnv1a64(&bgra);
        Ok(MusicCoverImage {
            track_key,
            width: COVER_SIZE,
            height: COVER_SIZE,
            bgra,
            content_hash,
        })
    }
}
