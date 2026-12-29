use super::capture::{
    can_crossfade_backdrop, clamp_capture_size_px, downsample_bgra_64x36, release_prev_if_settled,
    BackdropGeometry,
};
use super::d3d_helpers::{compile_hlsl, create_tex2d};
use super::pipeline::{BackdropCrossfadeClock, GlassCB, QyinGlassRenderer, CROSSFADE_DONE_EPS};
use super::shaders::{BLUR_PS_HLSL, FULLSCREEN_VS_HLSL, QYIN_GLASS_PS_HLSL};
use crate::core::theme_transition::DEFAULT_THEME_TRANSITION_SEC;
use std::mem::size_of;
use windows::core::s;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};

#[test]
fn glass_cb_is_16_byte_aligned_for_d3d11_cbuffer() {
    assert!(size_of::<GlassCB>().is_multiple_of(16));
    assert_eq!(size_of::<GlassCB>(), 128);
}

#[test]
fn hlsl_shaders_with_dual_backdrop_crossfade_compile_cleanly() {
    // SAFETY: 纯 CPU 离线编译三个 HLSL 源码，验证 register(t2/t3) 与 GlassCB 布局零语法/绑定错误。
    unsafe {
        compile_hlsl(FULLSCREEN_VS_HLSL, "qyin_vs.hlsl", s!("main"), s!("vs_4_0"))
            .expect("VS 编译应成功");
        compile_hlsl(BLUR_PS_HLSL, "qyin_blur.hlsl", s!("main"), s!("ps_4_0"))
            .expect("Blur PS 编译应成功");
        compile_hlsl(QYIN_GLASS_PS_HLSL, "qyin_glass.hlsl", s!("main"), s!("ps_4_0"))
            .expect("Glass Crossfade PS 编译应成功");
    }
}

#[test]
fn downsample_bgra_64x36_samples_quadrants_and_rejects_invalid_input() {
    assert!(downsample_bgra_64x36(0, 10, &[]).is_none());
    assert!(downsample_bgra_64x36(10, 0, &[]).is_none());
    assert!(downsample_bgra_64x36(4, 4, &[0u8; 63]).is_none());

    let (w, h) = (128u32, 72u32);
    let mut src = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            let px = if x < w / 2 && y < h / 2 {
                [10, 20, 30, 255]
            } else if x >= w / 2 && y < h / 2 {
                [40, 50, 60, 255]
            } else if x < w / 2 {
                [70, 80, 90, 255]
            } else {
                [100, 110, 120, 255]
            };
            src[idx..idx + 4].copy_from_slice(&px);
        }
    }
    let thumb = downsample_bgra_64x36(w, h, &src).expect("有效缓冲应返回 64x36 缩略图");
    assert_eq!(thumb.len(), 64 * 36 * 4);
    assert_eq!(&thumb[0..4], &[10, 20, 30, 255]);
    let tr = 63 * 4;
    assert_eq!(&thumb[tr..tr + 4], &[40, 50, 60, 255]);
    let bl = (35 * 64) * 4;
    assert_eq!(&thumb[bl..bl + 4], &[70, 80, 90, 255]);
    let br = (35 * 64 + 63) * 4;
    assert_eq!(&thumb[br..br + 4], &[100, 110, 120, 255]);
}

#[test]
fn clamp_capture_size_px_keeps_portrait_4k_and_bounds_extremes() {
    assert_eq!(clamp_capture_size_px(1240, 3840), (1240, 3840));
    assert_eq!(clamp_capture_size_px(4096, 6000), (2048, 4320));
    assert_eq!(clamp_capture_size_px(0, 0), (1, 1));
}

#[test]
fn can_crossfade_requires_same_monitor_size_and_anchor() {
    let base = BackdropGeometry {
        screen_x_px: 0,
        screen_y_px: 0,
        width_px: 620,
        height_px: 1080,
        backdrop_w_dip: 620.0,
        backdrop_h_dip: 1080.0,
        anchor_right: false,
    };
    assert!(!can_crossfade_backdrop(true, None, base), "首次抓屏禁止 Crossfade");
    assert!(
        !can_crossfade_backdrop(false, Some(base), base),
        "未请求 Crossfade 禁止启用"
    );
    assert!(
        can_crossfade_backdrop(true, Some(base), base),
        "同屏同尺寸同锚点允许 Crossfade"
    );
    assert!(
        !can_crossfade_backdrop(
            true,
            Some(base),
            BackdropGeometry {
                screen_x_px: 1920,
                ..base
            },
        ),
        "切换屏幕即使同分辨率也禁止 Crossfade"
    );
    assert!(
        !can_crossfade_backdrop(
            true,
            Some(base),
            BackdropGeometry {
                anchor_right: true,
                ..base
            },
        ),
        "anchor_right 变化禁止 Crossfade"
    );
    assert!(
        !can_crossfade_backdrop(
            true,
            Some(base),
            BackdropGeometry {
                width_px: 360,
                ..base
            },
        ),
        "像素宽度变化禁止 Crossfade"
    );
    assert!(
        !can_crossfade_backdrop(
            true,
            Some(base),
            BackdropGeometry {
                backdrop_w_dip: 310.0,
                ..base
            },
        ),
        "DPI/DIP 尺寸变化禁止 Crossfade"
    );
}

#[test]
fn backdrop_crossfade_clock_and_prev_slots_release_at_finish_and_snap() {
    let mut clock = BackdropCrossfadeClock::default();
    assert!(!clock.is_active());
    assert_eq!(clock.blend(), 1.0);

    clock.start(DEFAULT_THEME_TRANSITION_SEC);
    assert!(clock.is_active());
    assert_eq!(clock.blend(), 0.0);

    let mut prev_scene = Some(10u32);
    let mut prev_frosted = Some(20u32);

    assert!(clock.tick(0.21));
    assert!((clock.blend() - 0.875).abs() < 1e-3);
    assert!(!release_prev_if_settled(
        clock.blend(),
        &mut prev_scene,
        &mut prev_frosted,
    ));
    assert!(prev_scene.is_some() && prev_frosted.is_some());

    assert!(!clock.tick(0.21));
    assert!(!clock.is_active());
    assert!(clock.blend() >= CROSSFADE_DONE_EPS);
    assert!(release_prev_if_settled(
        clock.blend(),
        &mut prev_scene,
        &mut prev_frosted,
    ));
    assert!(prev_scene.is_none() && prev_frosted.is_none());

    // 中途 snap 立即收敛并释放 prev_*
    clock.start(DEFAULT_THEME_TRANSITION_SEC);
    let mut s2 = Some(30u32);
    let mut f2 = Some(40u32);
    clock.snap();
    assert!(!clock.is_active());
    assert_eq!(clock.blend(), 1.0);
    assert!(release_prev_if_settled(clock.blend(), &mut s2, &mut f2));
    assert!(s2.is_none() && f2.is_none());
}

#[test]
fn warp_renderer_releases_prev_srvs_on_finish_snap_and_clear_backdrop() {
    let mut device: Option<ID3D11Device> = None;
    let levels = [D3D_FEATURE_LEVEL_11_0];
    // SAFETY: 使用 Windows 软件 WARP D3D11 设备执行离屏测试，不依赖实体显卡或窗口。
    let created = unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_WARP,
            None,
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )
    };
    let Ok(()) = created else {
        return;
    };
    let Some(dev) = device else {
        return;
    };
    let mut renderer = QyinGlassRenderer::new(&dev).expect("WARP 设备应成功创建折射管线");

    let build_backdrop = || -> super::capture::BackdropTextures {
        let pixels = vec![255u8; 8 * 8 * 4];
        // SAFETY: 在 WARP 设备上创建 8x8 测试纹理验证 BackdropTextures 与 prev_* 释放路径。
        unsafe {
            let (st, ss, _) = create_tex2d(&dev, 8, 8, Some(&pixels), false).expect("scene");
            let (tt, ts, tr) = create_tex2d(&dev, 4, 4, None, true).expect("tmp");
            let (ft, fs, fr) = create_tex2d(&dev, 4, 4, None, true).expect("frosted");
            let (_, ps, _) = create_tex2d(&dev, 8, 8, Some(&pixels), false).expect("prev scene");
            let (_, pf, _) = create_tex2d(&dev, 4, 4, None, true).expect("prev frosted");
            super::capture::BackdropTextures {
                screen_x_px: 0,
                screen_y_px: 0,
                width_px: 8,
                height_px: 8,
                backdrop_w_dip: 8.0,
                backdrop_h_dip: 8.0,
                anchor_right: false,
                _scene_tex: st,
                scene_srv: ss,
                _tmp_tex: tt,
                tmp_srv: ts,
                tmp_rtv: tr.unwrap(),
                _frosted_tex: ft,
                frosted_srv: fs,
                frosted_rtv: fr.unwrap(),
                prev_scene_srv: Some(ps),
                prev_frosted_srv: Some(pf),
                prev_backdrop_w_dip: 8.0,
                prev_backdrop_h_dip: 8.0,
                prev_anchor_right: false,
                blur_w: 4,
                blur_h: 4,
            }
        }
    };

    // 1. 过渡推进满 420 ms 后 prev_* 必须立刻释放为 None
    renderer.backdrop = Some(build_backdrop());
    renderer.backdrop_crossfade.start(DEFAULT_THEME_TRANSITION_SEC);
    assert!(renderer.is_backdrop_crossfading());
    assert!(renderer.tick_backdrop_crossfade(0.20));
    assert!(renderer.is_backdrop_crossfading());
    assert!(!renderer.tick_backdrop_crossfade(0.25));
    assert!(!renderer.is_backdrop_crossfading());
    let b = renderer.backdrop.as_ref().expect("当前背景纹理应保留");
    assert!(b.prev_scene_srv.is_none());
    assert!(b.prev_frosted_srv.is_none());

    // 2. snap_backdrop_crossfade 立即释放 prev_*
    renderer.backdrop = Some(build_backdrop());
    renderer.backdrop_crossfade.start(DEFAULT_THEME_TRANSITION_SEC);
    renderer.snap_backdrop_crossfade();
    assert!(!renderer.is_backdrop_crossfading());
    let b2 = renderer.backdrop.as_ref().expect("snap 仅释放 prev_*，保留当前纹理");
    assert!(b2.prev_scene_srv.is_none());
    assert!(b2.prev_frosted_srv.is_none());

    // 3. clear_backdrop 立即清空整个背景并停帧
    renderer.backdrop = Some(build_backdrop());
    renderer.backdrop_crossfade.start(DEFAULT_THEME_TRANSITION_SEC);
    renderer.clear_backdrop();
    assert!(!renderer.has_backdrop());
    assert!(!renderer.is_backdrop_crossfading());
    assert_eq!(renderer.backdrop_crossfade.blend(), 1.0);
}
