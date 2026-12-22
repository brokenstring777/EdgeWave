use windows::core::w;
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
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
    if let Some((tl, tt, tr, tb)) = tray_rc {
        let root_h = (root_rc.3 - root_rc.1).max(0);
        let left_pad = (root_h * 3 / 2).clamp(48, 120);
        px >= tl - left_pad && px <= tr && py >= tt - 4 && py <= tb + 4
    } else {
        let root_w = (root_rc.2 - root_rc.0).max(0);
        let zone_w = (root_w / 4).clamp(240, 480);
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
        // 未找到 TrayNotifyWnd 时回退最右侧 (1920/4).clamp(240, 480) = 480px
        assert!(point_in_taskbar_tray_zone((1440, 1050), root, None));
        assert!(!point_in_taskbar_tray_zone((1439, 1050), root, None));
    }
}
