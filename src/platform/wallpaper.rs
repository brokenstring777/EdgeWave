use crate::core::logger;
use crate::core::theme_luminance::{
    decide_light_theme, is_likely_black_frame_bgra, sample_edge_theme_bgra,
};
use std::fs;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{BOOL, ERROR_SUCCESS, GENERIC_READ, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmGetColorizationColor;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HALFTONE, HBITMAP, HDC, HGDIOBJ, SRCCOPY,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE,
    REG_DWORD,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, FindWindowW, GetClassNameW, GetWindowRect, IsWindowVisible,
    SendMessageTimeoutW, SystemParametersInfoW, SMTO_ABORTIFHUNG, SMTO_BLOCK, SPI_GETDESKWALLPAPER,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_NULL,
};

const SAMPLE_W: u32 = 64;
const SAMPLE_H: u32 = 36;
const PW_RENDERFULLCONTENT_RAW: u32 = 2;
/// 动态壁纸窗口 `WM_NULL` 探活超时（毫秒）。
const DYNAMIC_PROBE_TIMEOUT_MS: u32 = 120;
/// `PrintWindow` 隔离执行上限；超时即回退 DWM/系统主题，避免挂死 StaWorker。
const PRINT_WINDOW_TIMEOUT: Duration = Duration::from_millis(400);
/// 等待 `PrintWindow` 期间响应退出取消的轮询片长。
const PRINT_WINDOW_CANCEL_SLICE: Duration = Duration::from_millis(20);

static PRINT_WINDOW_TIMEOUT_LOGGED: AtomicBool = AtomicBool::new(false);

fn print_window_in_flight() -> &'static Arc<AtomicBool> {
    static GATE: OnceLock<Arc<AtomicBool>> = OnceLock::new();
    GATE.get_or_init(|| Arc::new(AtomicBool::new(false)))
}

#[derive(Debug, PartialEq, Eq)]
enum BoundedOutcome<T> {
    Completed(Option<T>),
    Cancelled,
    TimedOut,
    Busy,
}

struct InFlightResetGuard(Arc<AtomicBool>);

impl Drop for InFlightResetGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// 在独立短命线程中执行可能阻塞的跨进程抓取，并支持有界超时、退出快速取消与单次在途熔断。
fn run_bounded_with_cancel<T: Send + 'static>(
    in_flight: &Arc<AtomicBool>,
    timeout: Duration,
    poll_slice: Duration,
    shutdown: &AtomicBool,
    work: impl FnOnce() -> Option<T> + Send + 'static,
) -> BoundedOutcome<T> {
    if shutdown.load(Ordering::Acquire) {
        return BoundedOutcome::Cancelled;
    }
    if in_flight
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return BoundedOutcome::Busy;
    }
    let flag = Arc::clone(in_flight);
    let (tx, rx) = mpsc::sync_channel::<Option<T>>(1);
    if thread::Builder::new()
        .name("ew-wp-capture".to_string())
        .spawn(move || {
            let _guard = InFlightResetGuard(flag);
            let res = work();
            let _ = tx.send(res);
        })
        .is_err()
    {
        in_flight.store(false, Ordering::Release);
        return BoundedOutcome::Completed(None);
    }

    let deadline = Instant::now() + timeout;
    let slice = poll_slice.max(Duration::from_millis(1));
    loop {
        if shutdown.load(Ordering::Acquire) {
            return BoundedOutcome::Cancelled;
        }
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            return BoundedOutcome::TimedOut;
        };
        if remaining.is_zero() {
            return BoundedOutcome::TimedOut;
        }
        match rx.recv_timeout(remaining.min(slice)) {
            Ok(val) => return BoundedOutcome::Completed(val),
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => return BoundedOutcome::Completed(None),
        }
    }
}

#[derive(Debug, Clone)]
pub struct WallpaperThemeSample {
    pub is_light: bool,
    pub luminance: Option<f32>,
    pub accent_rgb: Option<[u8; 3]>,
    pub is_dynamic: bool,
    pub source: String,
}

struct RegKeyGuard(HKEY);

impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 当前结构体独占注册表键句柄，析构时关闭一次。
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

struct ScreenDcGuard(HDC);

impl Drop for ScreenDcGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 释放由 GetDC(None) 获取的屏幕设备上下文。
            unsafe {
                ReleaseDC(None, self.0);
            }
        }
    }
}

struct MemDcGuard(HDC);

impl Drop for MemDcGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 销毁由 CreateCompatibleDC 创建的内存 DC。
            unsafe {
                let _ = DeleteDC(self.0);
            }
        }
    }
}

struct BitmapGuard(HBITMAP);

impl Drop for BitmapGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 销毁由 CreateCompatibleBitmap 创建的位图。
            unsafe {
                let _ = DeleteObject(HGDIOBJ(self.0.0));
            }
        }
    }
}

/// 轻量壁纸指纹（用于检测 Windows 幻灯片循环换图或第三方壁纸替换，零图像解码开销）。
pub fn current_wallpaper_fingerprint() -> Option<(u64, u64)> {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let transcoded = PathBuf::from(appdata).join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
        if let Ok(meta) = fs::metadata(&transcoded) {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            return Some((mtime, meta.len()));
        }
    }
    if let Some(p) = query_spi_desktop_wallpaper() {
        if let Ok(meta) = fs::metadata(&p) {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            return Some((mtime, meta.len()));
        }
    }
    None
}

/// 在已初始化 STA COM 的后台线程中采样壁纸亮度与主题色；若进程正在退出则尽快取消返回 `None`。
/// 分级策略：
/// 1. 若检测到 WorkerW 下的动态壁纸子窗口，先做非阻塞探活并在有界超时内缩略采样；
/// 2. 否则解码当前静态/幻灯片壁纸（优先最新 TranscodedWallpaper / SPI 路径）；
/// 3. 若动态壁纸卡顿/黑帧或静态图不可读，自动回退 DWM 主题色 + SystemUsesLightTheme。
pub fn sample_auto_theme_in_sta_cancellable(
    is_right: bool,
    prev_is_light: Option<bool>,
    shutdown: &AtomicBool,
) -> Option<WallpaperThemeSample> {
    if shutdown.load(Ordering::Acquire) {
        return None;
    }

    // 通道 1：检测动态壁纸引擎宿主窗口（Wallpaper Engine / Lively / WinRust 视频层）
    if let Some(dyn_hwnd) = find_dynamic_wallpaper_hwnd() {
        if shutdown.load(Ordering::Acquire) {
            return None;
        }
        if is_dynamic_wallpaper_tree_responsive(dyn_hwnd, DYNAMIC_PROBE_TIMEOUT_MS) {
            let target_raw = dyn_hwnd.0 as isize;
            match run_bounded_with_cancel(
                print_window_in_flight(),
                PRINT_WINDOW_TIMEOUT,
                PRINT_WINDOW_CANCEL_SLICE,
                shutdown,
                move || capture_window_thumbnail_bgra(HWND(target_raw as *mut _)),
            ) {
                BoundedOutcome::Cancelled => return None,
                BoundedOutcome::Completed(Some(bgra)) => {
                    PRINT_WINDOW_TIMEOUT_LOGGED.store(false, Ordering::Release);
                    if !is_likely_black_frame_bgra(&bgra) {
                        if let Some(metrics) =
                            sample_edge_theme_bgra(SAMPLE_W, SAMPLE_H, &bgra, is_right)
                        {
                            let is_light = decide_light_theme(metrics.luminance, prev_is_light);
                            let accent = metrics.accent_rgb.or_else(query_dwm_accent_rgb);
                            return Some(WallpaperThemeSample {
                                is_light,
                                luminance: Some(metrics.luminance),
                                accent_rgb: accent,
                                is_dynamic: true,
                                source: "WorkerW(动态壁纸实时帧)".to_string(),
                            });
                        }
                    }
                }
                BoundedOutcome::TimedOut => {
                    if !PRINT_WINDOW_TIMEOUT_LOGGED.swap(true, Ordering::AcqRel) {
                        logger::warn("动态壁纸缩略抓帧超时，已回退系统/DWM 主题色");
                    }
                }
                BoundedOutcome::Busy | BoundedOutcome::Completed(None) => {}
            }
        } else if !PRINT_WINDOW_TIMEOUT_LOGGED.swap(true, Ordering::AcqRel) {
            logger::warn("检测到动态壁纸窗口暂未响应，已回退系统/DWM 主题色");
        }
        if shutdown.load(Ordering::Acquire) {
            return None;
        }
        // 动态壁纸处于硬件保护/独占 DXGI 返回黑帧或暂未响应时，回退 DWM 主题色 + 系统明暗
        let sys_light = query_system_uses_light_theme().unwrap_or(false);
        return Some(WallpaperThemeSample {
            is_light: sys_light,
            luminance: None,
            accent_rgb: query_dwm_accent_rgb(),
            is_dynamic: true,
            source: "DWM主题色(动态壁纸硬件层回退)".to_string(),
        });
    }

    if shutdown.load(Ordering::Acquire) {
        return None;
    }

    // 通道 2：静态壁纸或 Windows 幻灯片循环壁纸（WIC 64x36 缩略解码）
    if let Some(wp_path) = resolve_wallpaper_path() {
        if shutdown.load(Ordering::Acquire) {
            return None;
        }
        match decode_wallpaper_thumbnail_bgra(&wp_path) {
            Ok(bgra) => {
                if let Some(metrics) = sample_edge_theme_bgra(SAMPLE_W, SAMPLE_H, &bgra, is_right) {
                    let is_light = decide_light_theme(metrics.luminance, prev_is_light);
                    let accent = metrics.accent_rgb.or_else(query_dwm_accent_rgb);
                    return Some(WallpaperThemeSample {
                        is_light,
                        luminance: Some(metrics.luminance),
                        accent_rgb: accent,
                        is_dynamic: false,
                        source: wp_path.to_string_lossy().into_owned(),
                    });
                }
            }
            Err(err) => {
                logger::warn(&format!(
                    "壁纸缩略图解码失败，回退系统主题 ({}): {err}",
                    logger::redact_path(&wp_path.to_string_lossy())
                ));
            }
        }
    }

    if shutdown.load(Ordering::Acquire) {
        return None;
    }

    // 通道 3：系统明暗 + DWM 强调色回退
    let sys_light = query_system_uses_light_theme().unwrap_or(false);
    Some(WallpaperThemeSample {
        is_light: sys_light,
        luminance: None,
        accent_rgb: query_dwm_accent_rgb(),
        is_dynamic: false,
        source: "SystemUsesLightTheme+DWM".to_string(),
    })
}

fn is_hwnd_responsive(hwnd: HWND, timeout_ms: u32) -> bool {
    let mut _res: usize = 0;
    // SAFETY: WM_NULL 无副作用，SMTO_ABORTIFHUNG | SMTO_BLOCK 在目标卡死时按 timeout_ms 有界返回。
    let ret = unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            timeout_ms,
            Some(&mut _res),
        )
    };
    ret.0 != 0
}

/// 探测动态壁纸宿主及其直接可见渲染子窗口（例如 WorkerW -> WinRustWallpaper）是否及时响应消息。
fn is_dynamic_wallpaper_tree_responsive(target: HWND, timeout_ms: u32) -> bool {
    if !is_hwnd_responsive(target, timeout_ms) {
        return false;
    }
    // SAFETY: 只读遍历直接子窗口句柄并发送无副作用 WM_NULL。
    unsafe {
        let mut child = match FindWindowExW(target, None, None, None) {
            Ok(c) if !c.0.is_null() => c,
            _ => return true,
        };
        for _ in 0..8 {
            if IsWindowVisible(child).as_bool() && !is_hwnd_responsive(child, timeout_ms) {
                return false;
            }
            child = match FindWindowExW(target, child, None, None) {
                Ok(next) if !next.0.is_null() => next,
                _ => break,
            };
        }
    }
    true
}

/// 查找承载动态壁纸的 WorkerW/Progman 渲染子窗口（排除系统 SHELLDLL_DefView 图标层）。
fn find_dynamic_wallpaper_hwnd() -> Option<HWND> {
    let mut found = HWND::default();
    // SAFETY: 同步枚举顶层 WorkerW 窗口，查找挂在底层动态壁纸宿主下的可见渲染子窗口。
    unsafe {
        let ptr = &mut found as *mut HWND as isize;
        let _ = EnumWindows(Some(enum_workerw_proc), LPARAM(ptr));
        if !found.0.is_null() {
            return Some(found);
        }
        if let Ok(progman) = FindWindowW(w!("Progman"), None) {
            if let Some(child) = find_render_child_under(progman) {
                return Some(child);
            }
        }
    }
    None
}

unsafe extern "system" fn enum_workerw_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let out = &mut *(lparam.0 as *mut HWND);
    let mut cls = [0u16; 32];
    let len = GetClassNameW(hwnd, &mut cls);
    if len <= 0 {
        return BOOL(1);
    }
    if String::from_utf16_lossy(&cls[..len as usize]) != "WorkerW" {
        return BOOL(1);
    }
    // 跳过包含桌面图标列表 (SHELLDLL_DefView) 的 WorkerW，只看承载动态壁纸的 WorkerW
    if FindWindowExW(hwnd, None, w!("SHELLDLL_DefView"), None).is_ok() {
        return BOOL(1);
    }
    if let Some(child) = find_render_child_under(hwnd) {
        *out = child;
        return BOOL(0);
    }
    BOOL(1)
}

unsafe fn find_render_child_under(parent: HWND) -> Option<HWND> {
    let mut child = FindWindowExW(parent, None, None, None).ok()?;
    while !child.0.is_null() {
        if IsWindowVisible(child).as_bool() {
            let mut cls = [0u16; 64];
            let len = GetClassNameW(child, &mut cls);
            let cname = if len > 0 {
                String::from_utf16_lossy(&cls[..len as usize])
            } else {
                String::new()
            };
            if cname != "SHELLDLL_DefView" && cname != "SysListView32" {
                let mut rc = RECT::default();
                if GetWindowRect(child, &mut rc).is_ok()
                    && (rc.right - rc.left) >= 200
                    && (rc.bottom - rc.top) >= 200
                {
                    return Some(child);
                }
            }
        }
        child = match FindWindowExW(parent, child, None, None) {
            Ok(next) if !next.0.is_null() => next,
            _ => break,
        };
    }
    None
}

/// 将指定动态壁纸窗口抓图并缩放为 `64×36 BGRA` 缩略像素缓冲。
fn capture_window_thumbnail_bgra(target: HWND) -> Option<Vec<u8>> {
    // SAFETY: 所有 GDI DC / Bitmap 均由 RAII Guard 托管并在 SelectObject 恢复原对象后成对释放。
    unsafe {
        let mut rc = RECT::default();
        GetWindowRect(target, &mut rc).ok()?;
        let src_w = (rc.right - rc.left).clamp(1, 3840);
        let src_h = (rc.bottom - rc.top).clamp(1, 2160);

        let screen_dc = ScreenDcGuard(GetDC(None));
        if screen_dc.0.is_invalid() {
            return None;
        }

        let full_dc = MemDcGuard(CreateCompatibleDC(screen_dc.0));
        if full_dc.0.is_invalid() {
            return None;
        }
        let full_bmp = BitmapGuard(CreateCompatibleBitmap(screen_dc.0, src_w, src_h));
        if full_bmp.0.is_invalid() {
            return None;
        }
        let old_full = SelectObject(full_dc.0, HGDIOBJ(full_bmp.0.0));
        let printed = PrintWindow(target, full_dc.0, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT_RAW))
            .as_bool()
            || PrintWindow(target, full_dc.0, PRINT_WINDOW_FLAGS(0)).as_bool();

        if !printed {
            let _ = SelectObject(full_dc.0, old_full);
            return None;
        }

        let thumb_dc = MemDcGuard(CreateCompatibleDC(screen_dc.0));
        if thumb_dc.0.is_invalid() {
            let _ = SelectObject(full_dc.0, old_full);
            return None;
        }
        let thumb_bmp = BitmapGuard(CreateCompatibleBitmap(
            screen_dc.0,
            SAMPLE_W as i32,
            SAMPLE_H as i32,
        ));
        if thumb_bmp.0.is_invalid() {
            let _ = SelectObject(full_dc.0, old_full);
            return None;
        }
        let old_thumb = SelectObject(thumb_dc.0, HGDIOBJ(thumb_bmp.0.0));
        let _ = SetStretchBltMode(thumb_dc.0, HALFTONE);
        let blt_ok = StretchBlt(
            thumb_dc.0,
            0,
            0,
            SAMPLE_W as i32,
            SAMPLE_H as i32,
            full_dc.0,
            0,
            0,
            src_w,
            src_h,
            SRCCOPY,
        )
        .as_bool();

        let _ = SelectObject(full_dc.0, old_full);
        let _ = SelectObject(thumb_dc.0, old_thumb);

        if !blt_ok {
            return None;
        }

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: SAMPLE_W as i32,
                biHeight: -(SAMPLE_H as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0u8; (SAMPLE_W * SAMPLE_H * 4) as usize];
        let lines = GetDIBits(
            screen_dc.0,
            thumb_bmp.0,
            0,
            SAMPLE_H,
            Some(bgra.as_mut_ptr().cast()),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        if lines == 0 {
            return None;
        }
        Some(bgra)
    }
}

/// 读取 Windows DWM 当前色彩强调色（ARGB -> RGB）。
pub fn query_dwm_accent_rgb() -> Option<[u8; 3]> {
    let mut argb = 0u32;
    let mut opaque = BOOL(0);
    // SAFETY: 只读查询系统 DWM 主题色。
    unsafe {
        DwmGetColorizationColor(&mut argb, &mut opaque).ok()?;
    }
    let r = ((argb >> 16) & 0xFF) as u8;
    let g = ((argb >> 8) & 0xFF) as u8;
    let b = (argb & 0xFF) as u8;
    Some([r, g, b])
}

fn resolve_wallpaper_path() -> Option<PathBuf> {
    let spi = query_spi_desktop_wallpaper().filter(|p| is_readable_image_candidate(p));
    let transcoded = std::env::var_os("APPDATA")
        .map(|a| PathBuf::from(a).join(r"Microsoft\Windows\Themes\TranscodedWallpaper"))
        .filter(|p| p.is_file());

    // 幻灯片模式下 TranscodedWallpaper 始终保存当前正在展示的那张壁纸；优先选取更新较新的文件
    match (spi, transcoded) {
        (Some(s), Some(t)) => {
            let s_mtime = fs::metadata(&s).and_then(|m| m.modified()).ok();
            let t_mtime = fs::metadata(&t).and_then(|m| m.modified()).ok();
            if t_mtime >= s_mtime {
                Some(t)
            } else {
                Some(s)
            }
        }
        (Some(s), None) => Some(s),
        (None, Some(t)) => Some(t),
        (None, None) => std::env::var_os("LOCALAPPDATA")
            .map(|l| PathBuf::from(l).join(r"rs-shell\wallpaper.bmp"))
            .filter(|p| p.is_file()),
    }
}

fn is_readable_image_candidate(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        None => true, // 例如 TranscodedWallpaper（无扩展名 JPEG）
        Some("jpg" | "jpeg" | "png" | "bmp" | "webp" | "tif" | "tiff" | "dib") => true,
        _ => false,
    }
}

fn query_spi_desktop_wallpaper() -> Option<PathBuf> {
    let mut buf = [0u16; 520];
    // SAFETY: SystemParametersInfoW(SPI_GETDESKWALLPAPER) 写入最多 buf.len() 个 UTF-16 字符。
    unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            Some(buf.as_mut_ptr().cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .ok()?;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..len]).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(PathBuf::from(s))
    }
}

fn decode_wallpaper_thumbnail_bgra(path: &Path) -> Result<Vec<u8>, String> {
    let wide = HSTRING::from(path.as_os_str());
    // SAFETY: 在 STA 线程使用 Windows Imaging Component (WIC) 将任意格式壁纸缩放到 64x36 BGRA。
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("CoCreateInstance(WIC) 失败: {e}"))?;

        let decoder = factory
            .CreateDecoderFromFilename(
                PCWSTR(wide.as_ptr()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .map_err(|e| format!("WIC CreateDecoderFromFilename 失败: {e}"))?;

        let frame = decoder
            .GetFrame(0)
            .map_err(|e| format!("WIC GetFrame(0) 失败: {e}"))?;

        let scaler = factory
            .CreateBitmapScaler()
            .map_err(|e| format!("WIC CreateBitmapScaler 失败: {e}"))?;
        scaler
            .Initialize(&frame, SAMPLE_W, SAMPLE_H, WICBitmapInterpolationModeFant)
            .map_err(|e| format!("WIC BitmapScaler::Initialize 失败: {e}"))?;

        let converter = factory
            .CreateFormatConverter()
            .map_err(|e| format!("WIC CreateFormatConverter 失败: {e}"))?;
        converter
            .Initialize(
                &scaler,
                &GUID_WICPixelFormat32bppBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .map_err(|e| format!("WIC FormatConverter::Initialize 失败: {e}"))?;

        let stride = SAMPLE_W * 4;
        let mut buf = vec![0u8; (stride * SAMPLE_H) as usize];
        converter
            .CopyPixels(std::ptr::null(), stride, &mut buf)
            .map_err(|e| format!("WIC CopyPixels 失败: {e}"))?;
        Ok(buf)
    }
}

fn query_system_uses_light_theme() -> Option<bool> {
    // SAFETY: 只读查询 HKCU Personalize\SystemUsesLightTheme DWORD 值。
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            0,
            KEY_QUERY_VALUE,
            &mut hkey,
        ) != ERROR_SUCCESS
        {
            return None;
        }
        let guard = RegKeyGuard(hkey);

        let mut val = 0u32;
        let mut size = size_of::<u32>() as u32;
        let mut kind = REG_DWORD;
        let err = RegQueryValueExW(
            guard.0,
            w!("SystemUsesLightTheme"),
            None,
            Some(&mut kind),
            Some((&mut val as *mut u32).cast::<u8>()),
            Some(&mut size),
        );
        if err == ERROR_SUCCESS {
            Some(val != 0)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_capture_completes_fast_and_resets_gate() {
        let gate = Arc::new(AtomicBool::new(false));
        let shutdown = AtomicBool::new(false);
        let res = run_bounded_with_cancel(
            &gate,
            Duration::from_millis(300),
            Duration::from_millis(10),
            &shutdown,
            || Some(42usize),
        );
        assert_eq!(res, BoundedOutcome::Completed(Some(42)));
        assert!(!gate.load(Ordering::Acquire));
    }

    #[test]
    fn bounded_capture_cancels_promptly_on_shutdown() {
        let gate = Arc::new(AtomicBool::new(false));
        let shutdown = Arc::new(AtomicBool::new(false));
        let (release_tx, release_rx) = mpsc::channel::<()>();

        let shutdown_trigger = Arc::clone(&shutdown);
        let trigger = thread::spawn(move || {
            thread::sleep(Duration::from_millis(30));
            shutdown_trigger.store(true, Ordering::Release);
        });

        let started = Instant::now();
        let res = run_bounded_with_cancel(
            &gate,
            Duration::from_millis(1000),
            Duration::from_millis(10),
            &shutdown,
            move || {
                let _ = release_rx.recv_timeout(Duration::from_millis(500));
                Some(1usize)
            },
        );
        let elapsed = started.elapsed();
        let _ = release_tx.send(());
        let _ = trigger.join();

        assert_eq!(res, BoundedOutcome::Cancelled);
        assert!(
            elapsed < Duration::from_millis(250),
            "退出取消应在远小于超时值内返回，实际 {:?}",
            elapsed
        );
    }

    #[test]
    fn bounded_capture_times_out_and_circuit_breaks_while_in_flight() {
        let gate = Arc::new(AtomicBool::new(false));
        let shutdown = AtomicBool::new(false);
        let (release_tx, release_rx) = mpsc::channel::<()>();

        let first = run_bounded_with_cancel(
            &gate,
            Duration::from_millis(45),
            Duration::from_millis(10),
            &shutdown,
            move || {
                let _ = release_rx.recv_timeout(Duration::from_millis(600));
                Some(7usize)
            },
        );
        assert_eq!(first, BoundedOutcome::TimedOut);
        assert!(gate.load(Ordering::Acquire));

        let second = run_bounded_with_cancel(
            &gate,
            Duration::from_millis(200),
            Duration::from_millis(10),
            &shutdown,
            || Some(9usize),
        );
        assert_eq!(second, BoundedOutcome::Busy);

        let _ = release_tx.send(());
        let wait_deadline = Instant::now() + Duration::from_millis(500);
        while gate.load(Ordering::Acquire) && Instant::now() < wait_deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!gate.load(Ordering::Acquire));

        let third = run_bounded_with_cancel(
            &gate,
            Duration::from_millis(200),
            Duration::from_millis(10),
            &shutdown,
            || Some(99usize),
        );
        assert_eq!(third, BoundedOutcome::Completed(Some(99)));
    }
}
