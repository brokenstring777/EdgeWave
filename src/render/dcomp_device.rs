use crate::core::logger;
use windows::core::Interface;
use windows::Win32::Foundation::{BOOL, D2DERR_RECREATE_TARGET, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1,
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0,
    D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11RenderTargetView, ID3D11Texture2D,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIDevice3, IDXGIFactory2, IDXGISurface, IDXGISwapChain1,
    DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_PRESENT, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

pub struct DCompDevice {
    d3d_device: ID3D11Device,
    d3d_ctx: ID3D11DeviceContext,
    _dxgi_device: IDXGIDevice,
    _d2d_factory: ID2D1Factory1,
    _d2d_device: ID2D1Device,
    d2d_ctx: ID2D1DeviceContext,
    swap_chain: IDXGISwapChain1,
    _dcomp_device: IDCompositionDevice,
    _dcomp_target: IDCompositionTarget,
    _dcomp_visual: IDCompositionVisual,
    target_bitmap: Option<ID2D1Bitmap1>,
    backbuffer_rtv: Option<ID3D11RenderTargetView>,
    hwnd: HWND,
    width_px: u32,
    height_px: u32,
    dpi: f32,
}

impl DCompDevice {
    pub fn new(hwnd: HWND, width_px: u32, height_px: u32, dpi: f32) -> Result<Self, String> {
        let width_px = width_px.max(1);
        let height_px = height_px.max(1);
        let dpi = dpi.max(96.0);

        // SAFETY: 所有 COM/DirectX 对象按规范顺序初始化，生命周期由 struct 字段持有。
        unsafe {
            let (d3d_device, d3d_ctx) = create_d3d11_device()?;
            let dxgi_device: IDXGIDevice = d3d_device
                .cast()
                .map_err(|e| format!("cast IDXGIDevice 失败: {e}"))?;
            let dxgi_adapter = dxgi_device
                .GetAdapter()
                .map_err(|e| format!("GetAdapter 失败: {e}"))?;
            let dxgi_factory: IDXGIFactory2 = dxgi_adapter
                .GetParent()
                .map_err(|e| format!("GetParent IDXGIFactory2 失败: {e}"))?;

            let d2d_factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                    .map_err(|e| format!("D2D1CreateFactory 失败: {e}"))?;
            let d2d_device = d2d_factory
                .CreateDevice(&dxgi_device)
                .map_err(|e| format!("D2D CreateDevice 失败: {e}"))?;
            let d2d_ctx = d2d_device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                .map_err(|e| format!("CreateDeviceContext 失败: {e}"))?;

            // 红线 7：透明 DirectComposition 表面严格使用 Grayscale 文字抗锯齿，杜绝 ClearType 彩边
            d2d_ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);

            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: width_px,
                Height: height_px,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: BOOL(0),
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: 0,
            };

            let swap_chain = dxgi_factory
                .CreateSwapChainForComposition(&dxgi_device, &desc, None)
                .map_err(|e| format!("CreateSwapChainForComposition 失败: {e}"))?;

            let dcomp_device: IDCompositionDevice = DCompositionCreateDevice(&dxgi_device)
                .map_err(|e| format!("DCompositionCreateDevice 失败: {e}"))?;
            let dcomp_target = dcomp_device
                .CreateTargetForHwnd(hwnd, true)
                .map_err(|e| format!("CreateTargetForHwnd 失败: {e}"))?;
            let dcomp_visual = dcomp_device
                .CreateVisual()
                .map_err(|e| format!("CreateVisual 失败: {e}"))?;

            dcomp_visual
                .SetContent(&swap_chain)
                .map_err(|e| format!("Visual.SetContent 失败: {e}"))?;
            dcomp_target
                .SetRoot(&dcomp_visual)
                .map_err(|e| format!("Target.SetRoot 失败: {e}"))?;
            dcomp_device
                .Commit()
                .map_err(|e| format!("DComp.Commit 失败: {e}"))?;

            let mut dev = Self {
                d3d_device,
                d3d_ctx,
                _dxgi_device: dxgi_device,
                _d2d_factory: d2d_factory,
                _d2d_device: d2d_device,
                d2d_ctx,
                swap_chain,
                _dcomp_device: dcomp_device,
                _dcomp_target: dcomp_target,
                _dcomp_visual: dcomp_visual,
                target_bitmap: None,
                backbuffer_rtv: None,
                hwnd,
                width_px,
                height_px,
                dpi,
            };
            dev.bind_backbuffer_with_dpi(dpi)?;
            Ok(dev)
        }
    }

    pub fn context(&self) -> &ID2D1DeviceContext {
        &self.d2d_ctx
    }

    pub fn d3d_device(&self) -> &ID3D11Device {
        &self.d3d_device
    }

    pub fn d3d_context(&self) -> &ID3D11DeviceContext {
        &self.d3d_ctx
    }

    pub fn backbuffer_rtv(&self) -> Option<&ID3D11RenderTargetView> {
        self.backbuffer_rtv.as_ref()
    }

    /// 当且仅当 D2D target bitmap 与 D3D11 backbuffer RTV 均已成功绑定时返回 `true`。
    pub fn has_bound_targets(&self) -> bool {
        self.target_bitmap.is_some() && self.backbuffer_rtv.is_some()
    }

    pub fn size_px(&self) -> (u32, u32) {
        (self.width_px, self.height_px)
    }

    pub fn size_dip(&self) -> (f32, f32) {
        let scale = self.dpi / 96.0;
        (self.width_px as f32 / scale, self.height_px as f32 / scale)
    }

    pub fn dpi(&self) -> f32 {
        self.dpi
    }

    pub fn resize(&mut self, width_px: u32, height_px: u32, dpi: f32) -> Result<(), String> {
        let width_px = width_px.max(1);
        let height_px = height_px.max(1);
        let dpi = dpi.max(96.0);

        if should_skip_resize(
            self.has_bound_targets(),
            self.width_px,
            self.height_px,
            width_px,
            height_px,
        ) {
            if (dpi - self.dpi).abs() > f32::EPSILON {
                self.dpi = dpi;
                // SAFETY: 仅同步逻辑 DPI，未变动后台缓冲。
                unsafe {
                    self.d2d_ctx.SetDpi(dpi, dpi);
                }
            }
            return Ok(());
        }

        // 红线 6：ResizeBuffers 前必须先 SetTarget(None) 并显式 drop 旧 target bitmap 与 RTV
        // SAFETY: 解除所有对旧 BackBuffer 的引用后安全重建缓冲。
        unsafe {
            self.d2d_ctx.SetTarget(None);
            self.d3d_ctx.OMSetRenderTargets(None, None);
            drop(self.target_bitmap.take());
            drop(self.backbuffer_rtv.take());
            if let Err(err) = self.swap_chain.ResizeBuffers(
                0,
                width_px,
                height_px,
                DXGI_FORMAT_UNKNOWN,
                DXGI_SWAP_CHAIN_FLAG(0),
            ) {
                let msg = format!("SwapChain.ResizeBuffers({width_px}x{height_px}) 失败: {err}");
                logger::warn(&msg);
                return Err(msg);
            }
        }

        // 仅在 bind_backbuffer_with_dpi 全部成功后才提交新尺寸与 DPI；
        // 失败时保留旧尺寸记录且目标未绑定，使下一次同尺寸调用能真正重试，并在下次 render 触发既有设备重建。
        self.bind_backbuffer_with_dpi(dpi)?;
        self.width_px = width_px;
        self.height_px = height_px;
        self.dpi = dpi;
        Ok(())
    }

    pub fn present(&self) -> windows::core::Result<()> {
        // SAFETY: Present(1, 0) 同步显示器 VSync 提交帧。
        unsafe { self.swap_chain.Present(1, DXGI_PRESENT(0)).ok() }
    }

    /// 清理驱动管线临时状态并提示 DXGI 回收可驱逐的 GPU 暂存内存。
    pub fn trim_gpu_memory(&self) {
        // SAFETY: ClearState/Flush 与 IDXGIDevice3::Trim 均为只清理暂存资源的幂等调用；
        // 若驱动/系统不支持 IDXGIDevice3 则安全忽略。
        unsafe {
            self.d3d_ctx.ClearState();
            self.d3d_ctx.Flush();
            if let Ok(dxgi3) = self._dxgi_device.cast::<IDXGIDevice3>() {
                dxgi3.Trim();
            }
        }
    }

    /// 隐藏收起态将 SwapChain 安全缩至 1×1 并调用 `Trim`，真实释放后台缓冲与 GPU 临时内存。
    pub fn shrink_for_hidden(&mut self) {
        if self.width_px > 4 || self.height_px > 4 {
            if let Err(err) = self.resize(1, 1, self.dpi) {
                logger::warn(&format!("隐藏态缩容 SwapChain(1x1) 失败: {err}"));
            }
        }
        self.trim_gpu_memory();
    }

    pub fn recreate(&mut self) -> Result<(), String> {
        logger::warn("检测到图形设备丢失，正在重建 DirectComposition / Direct2D 设备");
        // SAFETY: 重建前释放旧目标，确保原有 SwapChain 可干净卸载。
        unsafe {
            self.d2d_ctx.SetTarget(None);
            self.d3d_ctx.OMSetRenderTargets(None, None);
            drop(self.target_bitmap.take());
            drop(self.backbuffer_rtv.take());
        }
        let rebuilt = Self::new(self.hwnd, self.width_px, self.height_px, self.dpi)?;
        *self = rebuilt;
        Ok(())
    }

    pub fn is_device_lost(err: &windows::core::Error) -> bool {
        matches!(
            err.code(),
            D2DERR_RECREATE_TARGET | DXGI_ERROR_DEVICE_REMOVED | DXGI_ERROR_DEVICE_RESET
        )
    }

    fn bind_backbuffer_with_dpi(&mut self, dpi: f32) -> Result<(), String> {
        // SAFETY: 从当前 SwapChain 获取 0 号表面并同时绑定到 D2D1 DeviceContext 与 D3D11 RTV。
        unsafe {
            let surface: IDXGISurface = self.swap_chain.GetBuffer(0).map_err(|e| {
                let msg = format!("SwapChain.GetBuffer(0) 失败: {e}");
                logger::warn(&msg);
                msg
            })?;
            let tex: ID3D11Texture2D = self.swap_chain.GetBuffer(0).map_err(|e| {
                let msg = format!("SwapChain.GetBuffer(0) Texture2D 失败: {e}");
                logger::warn(&msg);
                msg
            })?;

            let mut rtv: Option<ID3D11RenderTargetView> = None;
            self.d3d_device
                .CreateRenderTargetView(&tex, None, Some(&mut rtv))
                .map_err(|e| {
                    let msg = format!("CreateRenderTargetView 失败: {e}");
                    logger::warn(&msg);
                    msg
                })?;
            let rtv = require_rtv(rtv).inspect_err(|msg| logger::warn(msg))?;

            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi,
                dpiY: dpi,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };

            let bitmap = self
                .d2d_ctx
                .CreateBitmapFromDxgiSurface(&surface, Some(&props))
                .map_err(|e| {
                    let msg = format!("CreateBitmapFromDxgiSurface 失败: {e}");
                    logger::warn(&msg);
                    msg
                })?;

            self.d2d_ctx.SetTarget(&bitmap);
            self.d2d_ctx.SetDpi(dpi, dpi);
            self.target_bitmap = Some(bitmap);
            self.backbuffer_rtv = Some(rtv);
            Ok(())
        }
    }
}

fn should_skip_resize(
    has_bound_targets: bool,
    cur_w: u32,
    cur_h: u32,
    new_w: u32,
    new_h: u32,
) -> bool {
    has_bound_targets && cur_w == new_w && cur_h == new_h
}

fn require_rtv<T>(rtv: Option<T>) -> Result<T, String> {
    rtv.ok_or_else(|| "CreateRenderTargetView 未返回有效 RTV (None)".to_string())
}

unsafe fn create_d3d11_device() -> Result<(ID3D11Device, ID3D11DeviceContext), String> {
    let feature_levels = [
        D3D_FEATURE_LEVEL_11_1,
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
    ];

    let mut device: Option<ID3D11Device> = None;
    let mut ctx: Option<ID3D11DeviceContext> = None;
    let hw_result = D3D11CreateDevice(
        None,
        D3D_DRIVER_TYPE_HARDWARE,
        None,
        D3D11_CREATE_DEVICE_BGRA_SUPPORT,
        Some(&feature_levels),
        D3D11_SDK_VERSION,
        Some(&mut device),
        None,
        Some(&mut ctx),
    );

    if hw_result.is_ok() {
        if let (Some(dev), Some(c)) = (device, ctx) {
            logger::info("D3D11 硬件加速设备初始化成功");
            return Ok((dev, c));
        }
    }

    logger::warn("D3D11 硬件设备初始化失败，自动降级为 WARP 软件渲染");
    let mut warp_device: Option<ID3D11Device> = None;
    let mut warp_ctx: Option<ID3D11DeviceContext> = None;
    D3D11CreateDevice(
        None,
        D3D_DRIVER_TYPE_WARP,
        None,
        D3D11_CREATE_DEVICE_BGRA_SUPPORT,
        Some(&feature_levels),
        D3D11_SDK_VERSION,
        Some(&mut warp_device),
        None,
        Some(&mut warp_ctx),
    )
    .map_err(|e| format!("D3D11 WARP 设备初始化失败: {e}"))?;

    match (warp_device, warp_ctx) {
        (Some(dev), Some(c)) => Ok((dev, c)),
        _ => Err("D3D11CreateDevice 未返回设备或上下文句柄".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_skip_requires_bound_targets_and_matching_dimensions() {
        assert!(should_skip_resize(true, 320, 1080, 320, 1080));
        assert!(!should_skip_resize(true, 320, 1080, 560, 1080));
        // 上次 resize/bind 失败导致未绑定目标时，同尺寸重试绝不可早退
        assert!(!should_skip_resize(false, 320, 1080, 320, 1080));
        assert!(!should_skip_resize(false, 320, 1080, 560, 1080));
    }

    #[test]
    fn require_rtv_rejects_none_and_accepts_some() {
        assert!(require_rtv::<u32>(None).is_err());
        assert_eq!(require_rtv(Some(42u32)).unwrap(), 42);
    }
}
