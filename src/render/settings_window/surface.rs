//! 设置面板独立纯色不透明 Direct2D `HwndRenderTarget` 表面。
//!
//! 严格零 D3D11、零背景抓屏、零 DirectComposition 叠层；所有 COM 对象随窗口关闭/Drop 立即释放。

use crate::core::logger;
use crate::core::settings_ui::RgbaColor;
use std::ffi::c_void;
use std::mem::size_of;
use windows::Win32::Foundation::{BOOL, D2DERR_RECREATE_TARGET, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory1, ID2D1HwndRenderTarget, ID2D1SolidColorBrush,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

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

/// 设置面板专用纯色渲染表面。
/// 字段声明顺序保证析构时先释放画刷、再释放渲染目标、最后释放工厂。
pub(super) struct SettingsSurface {
    brush: Option<ID2D1SolidColorBrush>,
    target: Option<ID2D1HwndRenderTarget>,
    factory: Option<ID2D1Factory1>,
    hwnd: HWND,
    width_px: u32,
    height_px: u32,
    dpi: f32,
}

impl SettingsSurface {
    pub(super) fn new(hwnd: HWND, width_px: u32, height_px: u32, dpi: f32) -> Result<Self, String> {
        let mut surface = Self {
            brush: None,
            target: None,
            factory: None,
            hwnd,
            width_px: width_px.max(1),
            height_px: height_px.max(1),
            dpi: dpi.max(96.0),
        };
        surface.ensure_ready()?;
        Ok(surface)
    }

    pub(super) fn ensure_ready(&mut self) -> Result<(), String> {
        if self.target.is_some() && self.brush.is_some() {
            return Ok(());
        }
        self.reset_target();

        // SAFETY: 单线程 UI 窗口按需创建 ID2D1Factory1 与纯色不透明 HwndRenderTarget。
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
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                dpiX: self.dpi,
                dpiY: self.dpi,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd: self.hwnd,
                pixelSize: D2D_SIZE_U {
                    width: self.width_px.max(1),
                    height: self.height_px.max(1),
                },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            let target = factory
                .CreateHwndRenderTarget(&rt_props, &hwnd_props)
                .map_err(|e| format!("设置面板 CreateHwndRenderTarget 失败: {e}"))?;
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
        self.width_px = width_px.max(1);
        self.height_px = height_px.max(1);
        self.dpi = dpi.max(96.0);

        let Some(target) = self.target.clone() else {
            return;
        };
        // SAFETY: target 为本结构体持有的有效 HwndRenderTarget，先更新 DPI 再按新物理像素 Resize。
        unsafe {
            target.SetDpi(self.dpi, self.dpi);
            let new_size = D2D_SIZE_U {
                width: self.width_px,
                height: self.height_px,
            };
            if let Err(err) = target.Resize(&new_size) {
                if err.code() == D2DERR_RECREATE_TARGET {
                    logger::warn("设置面板 Resize 触发 D2DERR_RECREATE_TARGET，将在下次绘制重建");
                    self.reset_target();
                } else {
                    logger::warn(&format!("设置面板 RenderTarget::Resize 失败: {err}"));
                }
            }
        }
    }

    /// 开始绘制并在闭包返回后提交 `EndDraw`；若捕获 `D2DERR_RECREATE_TARGET` 则自动清空表面并返回 `Ok(false)`。
    pub(super) fn draw<F>(&mut self, paint: F) -> Result<bool, String>
    where
        F: FnOnce(&ID2D1HwndRenderTarget, &ID2D1SolidColorBrush),
    {
        self.ensure_ready()?;
        let (Some(target), Some(brush)) = (self.target.clone(), self.brush.clone()) else {
            return Ok(false);
        };
        // SAFETY: BeginDraw 与 EndDraw 成对调用；画刷归属同一 target，绘制期间均保持存活。
        let end_res = unsafe {
            target.BeginDraw();
            paint(&target, &brush);
            target.EndDraw(None, None)
        };
        match end_res {
            Ok(()) => Ok(true),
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
    }
}
