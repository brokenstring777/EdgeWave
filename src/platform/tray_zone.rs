use windows::core::w;
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetAncestor, GetClassNameW, GetCursorPos, GetWindowRect, WindowFromPoint,
    GA_ROOT,
};

fn is_overflow_tray_class(class_name: &str) -> bool {
    class_name == "TopLevelWindowForOverflowXamlIsland"
        || class_name == "NotifyIconOverflowWindow"
}

fn point_in_taskbar_tray_zone(
    pt: (i32, i32),
    root_rc: (i32, i32, i32, i32),
    tray_rc: Option<(i32, i32, i32, i32)>,
) -> bool {
    let (px, py) = pt;
    let root_w = (root_rc.2 - root_rc.0).max(0);
    let root_h = (root_rc.3 - root_rc.1).max(0);
    let is_vertical = root_h > root_w;
    if is_vertical {
        if let Some((tl, tt, tr, tb)) = tray_rc {
            let top_pad = (root_w * 3 / 2).clamp(48, 160);
            px >= tl - 4 && px <= tr + 4 && py >= tt - top_pad && py <= tb
        } else {
            let zone_h = (root_h / 4).clamp(200, 480);
            px >= root_rc.0 && px <= root_rc.2 && py >= root_rc.3 - zone_h && py <= root_rc.3
        }
    } else if let Some((tl, tt, tr, tb)) = tray_rc {
        let left_pad = (root_h * 3 / 2).clamp(48, 160);
        px >= tl - left_pad && px <= tr && py >= tt - 4 && py <= tb + 4
    } else {
        let zone_w = (root_w / 4).clamp(240, 640);
        px >= root_rc.2 - zone_w && px <= root_rc.2 && py >= root_rc.1 && py <= root_rc.3
    }
}

pub(super) fn is_point_in_system_tray(pt: POINT) -> bool {
    // SAFETY: 只读查询光标下顶层窗口类名与托盘区域矩形，不修改任何外部窗口状态。
    unsafe {
        let hwnd = WindowFromPoint(pt);
        if hwnd.0.is_null() {
            return false;
        }
        let root = GetAncestor(hwnd, GA_ROOT);
        if root.0.is_null() {
            return false;
        }
        let mut buf = [0u16; 128];
        let len = GetClassNameW(root, &mut buf) as usize;
        if len == 0 {
            return false;
        }
        let cls = String::from_utf16_lossy(&buf[..len]);
        if is_overflow_tray_class(&cls) {
            return true;
        }
        if cls != "Shell_TrayWnd" && cls != "Shell_SecondaryTrayWnd" {
            return false;
        }
        let mut root_rc = RECT::default();
        if GetWindowRect(root, &mut root_rc).is_err() {
            return false;
        }
        let tray_rc = FindWindowExW(root, None, w!("TrayNotifyWnd"), None)
            .ok()
            .filter(|h| !h.0.is_null())
            .and_then(|tray_hwnd| {
                let mut rc = RECT::default();
                GetWindowRect(tray_hwnd, &mut rc)
                    .ok()
                    .map(|_| (rc.left, rc.top, rc.right, rc.bottom))
            });
        point_in_taskbar_tray_zone(
            (pt.x, pt.y),
            (root_rc.left, root_rc.top, root_rc.right, root_rc.bottom),
            tray_rc,
        )
    }
}

pub(super) fn query_cursor_pos() -> Option<POINT> {
    let mut pt = POINT::default();
    // SAFETY: 只读查询全局光标物理坐标，不使用全局鼠标钩子。
    unsafe { GetCursorPos(&mut pt).ok().map(|_| pt) }
}

pub(super) fn is_any_mouse_button_down() -> bool {
    // SAFETY: GetAsyncKeyState 高位 0x8000 表示按键当前按下。
    unsafe {
        (GetAsyncKeyState(i32::from(VK_LBUTTON.0)) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(i32::from(VK_RBUTTON.0)) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(i32::from(VK_MBUTTON.0)) as u16 & 0x8000) != 0
    }
}

pub(super) fn is_escape_key_down() -> bool {
    // SAFETY: 仅在活跃拖拽期间只读查询 VK_ESCAPE 按下状态，无全局键盘钩子。
    unsafe { (GetAsyncKeyState(i32::from(VK_ESCAPE.0)) as u16 & 0x8000) != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overflow_tray_class_matches_win10_and_win11() {
        assert!(is_overflow_tray_class("TopLevelWindowForOverflowXamlIsland"));
        assert!(is_overflow_tray_class("NotifyIconOverflowWindow"));
        assert!(!is_overflow_tray_class("Shell_TrayWnd"));
        assert!(!is_overflow_tray_class("CabinetWClass"));
    }

    #[test]
    fn taskbar_tray_zone_covers_chevron_and_falls_back_to_right_quarter() {
        let root = (0, 1032, 1920, 1080); // height = 48 -> left_pad = 72
        let tray = Some((1720, 1032, 1920, 1080));
        assert!(point_in_taskbar_tray_zone((1800, 1055), root, tray));
        assert!(point_in_taskbar_tray_zone((1650, 1055), root, tray));
        assert!(!point_in_taskbar_tray_zone((1640, 1055), root, tray));
        assert!(point_in_taskbar_tray_zone((1800, 1029), root, tray));
        assert!(!point_in_taskbar_tray_zone((1800, 1020), root, tray));
        // 未找到 TrayNotifyWnd 时回退最右侧 (1920/4).clamp(240, 640) = 480px
        assert!(point_in_taskbar_tray_zone((1440, 1050), root, None));
        assert!(!point_in_taskbar_tray_zone((1439, 1050), root, None));
    }

    #[test]
    fn top_taskbar_and_4k_200_dpi_tray_zone_scale_correctly() {
        // 顶部水平任务栏
        let top_bar = (0, 0, 1920, 48);
        let top_tray = Some((1720, 0, 1920, 48));
        assert!(point_in_taskbar_tray_zone((1650, 24), top_bar, top_tray));
        assert!(!point_in_taskbar_tray_zone((1640, 24), top_bar, top_tray));
        assert!(point_in_taskbar_tray_zone((1800, 51), top_bar, top_tray));
        assert!(!point_in_taskbar_tray_zone((1800, 55), top_bar, top_tray));

        // 4K 200% 任务栏 (height = 96 -> left_pad = 144, fallback zone_w = 640)
        let bar_4k = (0, 2064, 3840, 2160);
        let tray_4k = Some((3440, 2064, 3840, 2160));
        assert!(point_in_taskbar_tray_zone((3296, 2110), bar_4k, tray_4k));
        assert!(!point_in_taskbar_tray_zone((3295, 2110), bar_4k, tray_4k));
        assert!(point_in_taskbar_tray_zone((3200, 2110), bar_4k, None));
        assert!(!point_in_taskbar_tray_zone((3199, 2110), bar_4k, None));
    }

    #[test]
    fn vertical_left_and_right_taskbars_only_exempt_bottom_tray() {
        // 左侧竖直任务栏 (width = 64, height = 1080 -> top_pad = 96, fallback zone_h = 270)
        let left_bar = (0, 0, 64, 1080);
        let left_tray = Some((0, 900, 64, 1080));
        assert!(point_in_taskbar_tray_zone((32, 950), left_bar, left_tray));
        assert!(point_in_taskbar_tray_zone((32, 804), left_bar, left_tray));
        assert!(!point_in_taskbar_tray_zone((32, 803), left_bar, left_tray));
        // 左右容差仅 ±4px
        assert!(point_in_taskbar_tray_zone((68, 950), left_bar, left_tray));
        assert!(!point_in_taskbar_tray_zone((69, 950), left_bar, left_tray));
        // 顶部开始按钮不得被误判为托盘区
        assert!(!point_in_taskbar_tray_zone((32, 24), left_bar, left_tray));
        assert!(!point_in_taskbar_tray_zone((32, 24), left_bar, None));
        // 无 TrayNotifyWnd 时仅取底部 1/4 = 270px (810..=1080)
        assert!(point_in_taskbar_tray_zone((32, 810), left_bar, None));
        assert!(!point_in_taskbar_tray_zone((32, 809), left_bar, None));

        // 右侧竖直任务栏 (width = 96, height = 1440 -> top_pad = 144, fallback zone_h = 360)
        let right_bar = (2464, 0, 2560, 1440);
        let right_tray = Some((2464, 1200, 2560, 1440));
        assert!(point_in_taskbar_tray_zone((2500, 1056), right_bar, right_tray));
        assert!(!point_in_taskbar_tray_zone((2500, 1055), right_bar, right_tray));
        assert!(point_in_taskbar_tray_zone((2460, 1300), right_bar, right_tray));
        assert!(!point_in_taskbar_tray_zone((2459, 1300), right_bar, right_tray));
        assert!(point_in_taskbar_tray_zone((2500, 1080), right_bar, None));
        assert!(!point_in_taskbar_tray_zone((2500, 1079), right_bar, None));
    }
}
