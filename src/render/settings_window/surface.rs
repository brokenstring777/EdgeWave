//! 设置面板独立纯色不透明 Direct2D `ID2D1DCRenderTarget` + GDI 内存双缓冲表面。
//!
//! 采用纯软件光栅化与 `CreateDIBSection` 32 位 BGRA 离屏缓冲，彻底规避双显卡 / Win11 Build 26300 /
//! 同进程 D3D11+DComp 环境下 `ID2D1HwndRenderTarget` 的白屏呈现问题；
//! 严格零 D3D11、零背景抓屏、零 DirectComposition 叠层，所有 GDI/COM 对象随窗口关闭/Drop 立即成对释放。

use crate::core::logger;
use crate::core::settings_ui::RgbaColor;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;
use windows::Win32::Foundation::{BOOL, D2DERR_RECREATE_TARGET, HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory1, ID2D1RenderTarget,
    ID2D1SolidColorBrush, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, SRCCOPY,
};

/// Windows 11 原生沉浸式深色标题栏属性 ID（本地定义避免扩展外部依赖）。
const DWMWA_USE_IMMERSIVE_DARK_MODE: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(20);

/// 纯 Rust `RgbaColor` 零成本转换为 `D2D1_COLOR_F`。
#[inline]
pub(super) const fn to_d2d_color(c: RgbaColor) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

/// 同步 Windows 11 原生标题栏明暗外观（旧系统不支持时静默忽略）。
pub(super) fn apply_dwm_dark_mode(hwnd: HWND, is_light: bool) {
    let use_dark = BOOL(i32::from(!is_light));
    // SAFETY: hwnd 由当前线程创建且存活，传入局部 BOOL 指针与准确字节长度。
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&use_dark as *const BOOL).cast::<c_void>(),
            size_of::<BOOL>() as u32,
        );
    }
}

/// 独占持有 32 位 BGRA 离屏 DIBSection 与内存 DC 的 RAII 守卫（析构逆序还原并释放全部 GDI 句柄）。
struct DibBackBuffer {
    mem_dc: HDC,
    bitmap: HBITMAP,
    old_obj: HGDIOBJ,
    width_px: u32,
    height_px: u32,
}

impl DibBackBuffer {
    fn new(width_px: u32, height_px: u32) -> Result<Self, String> {
        let width_px = width_px.max(1);
        let height_px = height_px.max(1);
        // SAFETY: CreateCompatibleDC(None) 创建与屏幕兼容的内存 DC，CreateDIBSection 创建顶向下 32bpp BGRA 位图；
        // 任一步骤失败均立即清理已分配句柄，绝无 GDI 泄漏。
        unsafe {
            let mem_dc = CreateCompatibleDC(None);
            if mem_dc.0.is_null() {
                return Err("设置面板 CreateCompatibleDC 失败".to_string());
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width_px as i32,
                    biHeight: -(height_px as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = null_mut();
            let bitmap = match CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bm) if !bm.0.is_null() => bm,
                Ok(_) => {
                    let _ = DeleteDC(mem_dc);
                    return Err("设置面板 CreateDIBSection 返回空句柄".to_string());
                }
                Err(e) => {
                    let _ = DeleteDC(mem_dc);
                    return Err(format!("设置面板 CreateDIBSection 失败: {e}"));
                }
            };
            let old_obj = SelectObject(mem_dc, HGDIOBJ(bitmap.0));
            if old_obj.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
                let _ = DeleteDC(mem_dc);
                return Err("设置面板 SelectObject 绑定离屏位图失败".to_string());
            }
            Ok(Self {
                mem_dc,
                bitmap,
                old_obj,
                width_px,
                height_px,
            })
        }
    }
}

impl Drop for DibBackBuffer {
    fn drop(&mut self) {
        // SAFETY: 必须先将旧 GDI 对象选回内存 DC，再依次销毁 DIB 位图与内存 DC。
        unsafe {
            if !self.mem_dc.0.is_null() && !self.old_obj.0.is_null() {
                let _ = SelectObject(self.mem_dc, self.old_obj);
            }
            if !self.bitmap.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
            }
            if !self.mem_dc.0.is_null() {
                let _ = DeleteDC(self.mem_dc);
            }
        }
    }
}

/// 设置面板专用纯色软件渲染表面。
/// 字段声明顺序保证析构时先释放画刷、再释放渲染目标、最后释放工厂与 GDI 离屏缓冲。
pub(super) struct SettingsSurface {
    brush: Option<ID2D1SolidColorBrush>,
    target: Option<ID2D1DCRenderTarget>,
    factory: Option<ID2D1Factory1>,
    back_buffer: Option<DibBackBuffer>,
    width_px: u32,
    height_px: u32,
    dpi: f32,
}

impl SettingsSurface {
    pub(super) fn new(_hwnd: HWND, width_px: u32, height_px: u32, dpi: f32) -> Result<Self, String> {
        let mut surface = Self {
            brush: None,
            target: None,
            factory: None,
            back_buffer: None,
            width_px: width_px.max(1),
            height_px: height_px.max(1),
            dpi: dpi.max(96.0),
        };
        surface.ensure_ready()?;
        Ok(surface)
    }

    pub(super) fn ensure_ready(&mut self) -> Result<(), String> {
        if self.target.is_some() && self.brush.is_some() && self.back_buffer.is_some() {
            return Ok(());
        }
        if self.back_buffer.is_none() {
            self.back_buffer = Some(DibBackBuffer::new(self.width_px, self.height_px)?);
        }
        if self.target.is_some() && self.brush.is_some() {
            return Ok(());
        }
        self.reset_target();

        // SAFETY: 单线程 UI 窗口按需创建 ID2D1Factory1 与纯软件不透明 DCRenderTarget。
        unsafe {
            let factory = if let Some(existing) = self.factory.clone() {
                existing
            } else {
                let created: ID2D1Factory1 =
                    D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                        .map_err(|e| format!("设置面板 D2D1CreateFactory 失败: {e}"))?;
                self.factory = Some(created.clone());
                created
            };

            let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                dpiX: self.dpi,
                dpiY: self.dpi,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let target = factory
                .CreateDCRenderTarget(&rt_props)
                .map_err(|e| format!("设置面板 CreateDCRenderTarget 失败: {e}"))?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            target.SetDpi(self.dpi, self.dpi);

            let brush = target
                .CreateSolidColorBrush(&to_d2d_color(RgbaColor::from_hex(0x000000, 1.0)), None)
                .map_err(|e| format!("设置面板 CreateSolidColorBrush 失败: {e}"))?;

            self.brush = Some(brush);
            self.target = Some(target);
        }
        Ok(())
    }

    pub(super) fn resize(&mut self, width_px: u32, height_px: u32, dpi: f32) {
        let next_w = width_px.max(1);
        let next_h = height_px.max(1);
        self.dpi = dpi.max(96.0);
        if self.width_px != next_w || self.height_px != next_h {
            self.width_px = next_w;
            self.height_px = next_h;
            // 尺寸变化时先释放 DCRenderTarget 与画刷，避免其继续持有即将销毁的旧离屏 DC；
            // 下次绘制时按新像素尺寸懒重建（保留 factory 复用）。
            self.reset_target();
            self.back_buffer = None;
        }
        if let Some(target) = self.target.clone() {
            // SAFETY: target 为本结构体持有的有效 DCRenderTarget，同步最新 DPI。
            unsafe {
                target.SetDpi(self.dpi, self.dpi);
            }
        }
    }

    /// 绑定离屏 DIB DC 完成绘制并 `BitBlt` 到 `BeginPaint` 的 `dest_hdc`；
    /// 若捕获 `D2DERR_RECREATE_TARGET` 则自动清空表面并返回 `Ok(false)` 请求下一次重绘。
    pub(super) fn draw<F>(&mut self, dest_hdc: HDC, paint: F) -> Result<bool, String>
    where
        F: FnOnce(&ID2D1RenderTarget, &ID2D1SolidColorBrush),
    {
        self.ensure_ready()?;
        let (Some(target), Some(brush), Some(buf)) = (
            self.target.clone(),
            self.brush.clone(),
            self.back_buffer.as_ref(),
        ) else {
            return Ok(false);
        };
        let bind_rect = RECT {
            left: 0,
            top: 0,
            right: buf.width_px as i32,
            bottom: buf.height_px as i32,
        };
        // SAFETY: BindDC -> SetDpi -> BeginDraw -> EndDraw -> BitBlt 全部在单 UI 线程成对调用；
        // 画刷归属同一 target，内存 DC 与位图在绘制和 BitBlt 期间均保持存活。
        let end_res = unsafe {
            if let Err(err) = target.BindDC(buf.mem_dc, &bind_rect) {
                if err.code() == D2DERR_RECREATE_TARGET {
                    logger::warn("设置面板 BindDC 触发 D2DERR_RECREATE_TARGET，自动重建目标");
                    self.reset_target();
                    return Ok(false);
                }
                logger::warn(&format!("设置面板 BindDC 失败: {err}"));
                return Err(format!("设置面板 BindDC 失败: {err}"));
            }
            target.SetDpi(self.dpi, self.dpi);
            target.BeginDraw();
            paint(&target, &brush);
            target.EndDraw(None, None)
        };
        match end_res {
            Ok(()) => {
                // SAFETY: dest_hdc 由 BeginPaint 提供且非空，buf.mem_dc 含同尺寸完整帧。
                unsafe {
                    if let Err(err) = BitBlt(
                        dest_hdc,
                        0,
                        0,
                        buf.width_px as i32,
                        buf.height_px as i32,
                        buf.mem_dc,
                        0,
                        0,
                        SRCCOPY,
                    ) {
                        logger::warn(&format!("设置面板 BitBlt 失败: {err}"));
                        return Err(format!("设置面板 BitBlt 失败: {err}"));
                    }
                }
                Ok(true)
            }
            Err(err) if err.code() == D2DERR_RECREATE_TARGET => {
                logger::warn("设置面板 EndDraw 触发 D2DERR_RECREATE_TARGET，自动释放并重建目标");
                self.reset_target();
                Ok(false)
            }
            Err(err) => {
                logger::warn(&format!("设置面板 EndDraw 失败: {err}"));
                Err(format!("设置面板 EndDraw 失败: {err}"))
            }
        }
    }

    pub(super) fn reset_target(&mut self) {
        self.brush = None;
        self.target = None;
    }
}

impl Drop for SettingsSurface {
    fn drop(&mut self) {
        self.brush = None;
        self.target = None;
        self.factory = None;
        self.back_buffer = None;
    }
}
