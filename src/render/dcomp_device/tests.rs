use super::*;
use windows::Win32::Foundation::{
    E_INVALIDARG, E_OUTOFMEMORY, ERROR_CLASS_ALREADY_EXISTS, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_POPUP,
};

unsafe extern "system" fn test_dcomp_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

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

#[test]
fn resize_error_classifies_device_lost_hresults_precisely() {
    for code in [
        DXGI_ERROR_DEVICE_REMOVED,
        DXGI_ERROR_DEVICE_RESET,
        D2DERR_RECREATE_TARGET,
    ] {
        let win_err = windows::core::Error::from_hresult(code);
        let resize_err = ResizeError::from_win_err("ResizeBuffers 失败", &win_err);
        assert!(resize_err.device_lost, "code={code:?} 必须判定为 device_lost");
        assert!(DCompDevice::is_device_lost(&win_err));
        assert!(resize_err.to_string().contains("ResizeBuffers 失败"));
    }

    for code in [E_INVALIDARG, E_OUTOFMEMORY] {
        let win_err = windows::core::Error::from_hresult(code);
        let resize_err = ResizeError::from_win_err("普通错误", &win_err);
        assert!(!resize_err.device_lost, "普通错误 {code:?} 不得误判为 device_lost");
        assert!(!DCompDevice::is_device_lost(&win_err));
    }

    let other = ResizeError::other("RTV 为空");
    assert!(!other.device_lost);
    assert_eq!(other.to_string(), "RTV 为空");
}

#[test]
fn dcomp_detach_composition_is_idempotent_and_allows_same_hwnd_recreation() {
    // 1. 无条件验证 WARP D3D11 设备 GetDeviceRemovedReason 健康探针
    // SAFETY: 创建临时 WARP 设备并查询只读 GetDeviceRemovedReason 状态。
    unsafe {
        let levels = [D3D_FEATURE_LEVEL_11_0];
        let mut dev: Option<ID3D11Device> = None;
        let mut ctx: Option<ID3D11DeviceContext> = None;
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_WARP,
            None,
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut dev),
            None,
            Some(&mut ctx),
        )
        .expect("WARP D3D11 设备创建应成功");
        let dev = dev.expect("WARP device");
        assert!(dev.GetDeviceRemovedReason().is_ok());
    }

    // 2. 在支持 DComp 的桌面会话中，验证同一 HWND 解绑 -> Drop -> 再次 CreateTargetForHwnd 零 0x88980800 冲突
    struct TestHwndGuard(HWND);
    impl Drop for TestHwndGuard {
        fn drop(&mut self) {
            if !self.0.0.is_null() {
                // SAFETY: 销毁测试创建的隐藏窗口。
                unsafe {
                    let _ = DestroyWindow(self.0);
                }
            }
        }
    }

    // SAFETY: 注册一次性隐藏测试窗口类用于验证 DComp Target 反复绑定与解绑。
    let hwnd_guard = unsafe {
        let hinstance = GetModuleHandleW(None).expect("GetModuleHandleW");
        let class_name = windows::core::w!("EdgeWaveDCompTestWindow");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(test_dcomp_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        let reg = RegisterClassExW(&wc);
        assert!(
            reg != 0 || windows::Win32::Foundation::GetLastError() == ERROR_CLASS_ALREADY_EXISTS
        );
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name,
            windows::core::w!("EdgeWaveDCompTest"),
            WS_POPUP,
            0,
            0,
            64,
            64,
            None,
            None,
            hinstance,
            None,
        )
        .expect("CreateWindowExW 测试窗口应成功");
        TestHwndGuard(hwnd)
    };

    // 若运行于无 DWM 合成器的受限环境则跳过 DComp Target 实测；桌面环境下必须全套通过
    let Ok(mut first) = DCompDevice::new(hwnd_guard.0, 64, 64, 96.0) else {
        return;
    };
    assert!(first.is_healthy());
    assert!(first.has_bound_targets());

    // 连续两次调用 detach_composition 必须幂等且立即释放绑定目标
    first.detach_composition();
    assert!(first.composition_detached);
    assert!(!first.has_bound_targets());
    first.detach_composition();
    assert!(first.composition_detached);
    assert!(!first.has_bound_targets());
    drop(first);

    // 解绑并 Drop 后立刻在同一个 HWND 上重建，绝不可触发 0x88980800
    let mut second = DCompDevice::new(hwnd_guard.0, 64, 64, 96.0)
        .expect("解绑释放旧设备后对同一 HWND 再次 CreateTargetForHwnd 必须成功");
    assert!(second.is_healthy());
    assert!(second.has_bound_targets());
    second.detach_composition();
    drop(second);
}
