#![windows_subsystem = "windows"]

mod app;
mod core;
mod platform;
mod render;

use crate::core::{config, logger};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

struct ComStaGuard;

impl ComStaGuard {
    fn init() -> Result<Self, String> {
        // SAFETY: 在主 UI 线程启动时初始化单线程套间 COM，并在退出作用域时配对反初始化。
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                .ok()
                .map_err(|e| format!("CoInitializeEx 失败: {e}"))?;
        }
        Ok(Self)
    }
}

impl Drop for ComStaGuard {
    fn drop(&mut self) {
        // SAFETY: 与 init() 成对调用，且仅在主线程退出前执行一次。
        unsafe {
            CoUninitialize();
        }
    }
}

struct CliArgs {
    smoke_ms: Option<u32>,
    show_on_start: bool,
    smoke_uwp: bool,
    wait_pid: Option<u32>,
}

fn parse_cli() -> CliArgs {
    let mut smoke_ms = None;
    let mut show_on_start = false;
    let mut smoke_uwp = false;
    let mut wait_pid = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--smoke-ms" {
            if let Some(val) = args.next() {
                if let Ok(ms) = val.parse::<u32>() {
                    smoke_ms = Some(ms.clamp(100, 30_000));
                }
            }
        } else if arg == "--show" {
            show_on_start = true;
        } else if arg == "--smoke-uwp" {
            smoke_uwp = true;
        } else if arg == "--wait-pid" {
            if let Some(val) = args.next() {
                if let Ok(pid) = val.parse::<u32>() {
                    if pid != 0 {
                        wait_pid = Some(pid);
                    }
                }
            }
        }
    }
    CliArgs {
        smoke_ms,
        show_on_start,
        smoke_uwp,
        wait_pid,
    }
}

fn main() {
    // 红线 7：入口第一行启用 Per-Monitor DPI Awareness V2
    // SAFETY: 进程启动初期调用，无线程竞争。
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    // 启用 Windows 10/11 原生深色菜单主题（托盘菜单与“更多系统选项”同步暗色）
    platform::shell_menu::enable_dark_native_menus();

    logger::init();
    logger::info("EdgeWave V1.0 启动");
    if crate::core::paths::is_portable_mode() {
        logger::info(
            "已启用绿色便携模式 (portable.flag)，配置、图标缓存与日志统一存放在便携数据目录",
        );
    }

    let cli = parse_cli();
    let system_lang = platform::detect_system_ui_lang();
    let mut cfg = config::load_or_create_for_lang(system_lang);
    logger::set_diagnostic_enabled(cfg.diagnostic_logging);
    if cli.smoke_uwp {
        cfg.filters.source = "desktop+uwp".to_string();
        cfg.filters.include_uwp = true;
    }

    logger::info(&format!(
        "配置加载完成: side={}, theme={}, accent_follow={}, ambient={}, source={}, uwp_active={}, hotkey_on={}, hotkey={}, folders={}",
        cfg.edge.side,
        cfg.appearance.theme,
        cfg.appearance.follow_wallpaper_accent,
        cfg.appearance.desktop_ambient,
        cfg.filters.source,
        cfg.should_scan_uwp(),
        cfg.is_hotkey_enabled(),
        cfg.hotkey_display_label(),
        cfg.folders.len()
    ));

    let _com = match ComStaGuard::init() {
        Ok(guard) => guard,
        Err(err) => {
            logger::error(&err);
            return;
        }
    };

    // 更新接管：等待旧进程完全退出（在 FindWindowW 单实例检测之前），随后清理同目录 .old/.new 残留。
    if let Some(pid) = cli.wait_pid {
        logger::info(&format!(
            "检测到更新接管参数 --wait-pid，等待旧进程退出 (pid={pid})"
        ));
        platform::updater::wait_for_parent_pid(
            pid,
            platform::updater::WAIT_PARENT_DEFAULT_TIMEOUT_MS,
        );
    }
    if cli.smoke_ms.is_none() {
        let attempts = if cli.wait_pid.is_some() { 5 } else { 1 };
        for attempt in 0..attempts {
            if platform::updater::cleanup_old_binary() {
                break;
            }
            if attempt + 1 < attempts {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
    }

    // 若已启用开机自启，启动时校验路径与 StartupApproved 状态，防止移动 exe 后失效
    if cli.smoke_ms.is_none() && !crate::core::paths::is_portable_mode() {
        platform::autostart::sync_if_enabled();
    }

    if let Err(err) = render::window::run_app(cfg, cli.smoke_ms, cli.show_on_start) {
        logger::error(&format!("EdgeWave V1.0 运行异常: {err}"));
        std::process::exit(1);
    }

    logger::info("EdgeWave V1.0 正常退出");
}
