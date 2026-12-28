/*
 * Qyin Liquid Glass 2.0.0 — Native Direct3D 11 Real-Refraction Renderer
 * Ported from Qyin24/qyin-liquid-glass (GlassShader.java / optics.js)
 * Copyright (c) 2026 Qyin24 | SPDX-License-Identifier: MIT
 */

use super::capture::{release_prev_if_settled, BackdropTextures};
use super::d3d_helpers::{blob_bytes, compile_hlsl, create_cbuffer};
use super::shaders::{BLUR_PS_HLSL, FULLSCREEN_VS_HLSL, QYIN_GLASS_PS_HLSL};
use crate::core::logger;
use crate::core::model::RectF;
use crate::core::qyin_glass::{GlassLensKind, GlassStyle};
use crate::core::theme_transition::DEFAULT_THEME_TRANSITION_SEC;
use crate::render::dcomp_device::DCompDevice;
use std::mem::size_of;
use windows::core::s;
use windows::Win32::Foundation::{BOOL, RECT};
use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::{
    ID3D11BlendState, ID3D11Buffer, ID3D11Device, ID3D11PixelShader, ID3D11RasterizerState,
    ID3D11SamplerState, ID3D11VertexShader, D3D11_BLEND_DESC, D3D11_BLEND_INV_SRC_ALPHA,
    D3D11_BLEND_ONE, D3D11_BLEND_OP_ADD, D3D11_COLOR_WRITE_ENABLE_ALL, D3D11_CULL_NONE,
    D3D11_FILL_SOLID, D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_RASTERIZER_DESC,
    D3D11_RENDER_TARGET_BLEND_DESC, D3D11_SAMPLER_DESC, D3D11_TEXTURE_ADDRESS_CLAMP,
    D3D11_VIEWPORT,
};

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct BlurCB {
    pub(super) dir: [f32; 2],
    pub(super) inv_size: [f32; 2],
}

pub(super) const CROSSFADE_DONE_EPS: f32 = 0.999;

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct GlassCB {
    box_rect: [f32; 4],
    stretch_light: [f32; 4],
    atlas_panel: [f32; 4],
    params0: [f32; 4],
    params1: [f32; 4],
    params2: [f32; 4],
    viewport_dpi: [f32; 4],
    crossfade: [f32; 4],
}

const _: () = assert!(size_of::<GlassCB>().is_multiple_of(16));

/// 折射背景双纹理 420 ms 缓动时钟（稳态 `active = false`、`blend = 1.0`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct BackdropCrossfadeClock {
    elapsed_sec: f32,
    duration_sec: f32,
    blend: f32,
    active: bool,
}

impl Default for BackdropCrossfadeClock {
    fn default() -> Self {
        Self {
            elapsed_sec: DEFAULT_THEME_TRANSITION_SEC,
            duration_sec: DEFAULT_THEME_TRANSITION_SEC,
            blend: 1.0,
            active: false,
        }
    }
}

impl BackdropCrossfadeClock {
    pub(super) fn start(&mut self, duration_sec: f32) {
        self.duration_sec = if duration_sec.is_finite() {
            duration_sec.max(0.05)
        } else {
            DEFAULT_THEME_TRANSITION_SEC
        };
        self.elapsed_sec = 0.0;
        self.blend = 0.0;
        self.active = true;
    }

    pub(super) fn snap(&mut self) {
        self.elapsed_sec = self.duration_sec;
        self.blend = 1.0;
        self.active = false;
    }

    pub(super) fn tick(&mut self, dt_sec: f32) -> bool {
        if !self.active {
            return false;
        }
        let dt = if dt_sec.is_finite() {
            dt_sec.max(0.0)
        } else {
            0.0
        };
        self.elapsed_sec = (self.elapsed_sec + dt).min(self.duration_sec);
        let p = (self.elapsed_sec / self.duration_sec.max(0.05)).clamp(0.0, 1.0);
        let inv = 1.0 - p;
        self.blend = (1.0 - inv * inv * inv).clamp(0.0, 1.0);
        if self.blend >= CROSSFADE_DONE_EPS || p >= 1.0 {
            self.blend = 1.0;
            self.active = false;
        }
        self.active
    }

    pub(super) fn is_active(&self) -> bool {
        self.active
    }

    pub(super) fn blend(&self) -> f32 {
        if self.active { self.blend } else { 1.0 }
    }
}

/// 单枚需要由 D3D11 青音 2.0 着色器绘制的液态玻璃镜片描述。
#[derive(Debug, Clone, Copy)]
pub struct GlassLensDraw {
    pub rect: RectF,
    pub kind: GlassLensKind,
    pub stretch: (f32, f32),
    pub light: (f32, f32),
    pub power: f32,
    pub pulse: f32,
    pub focus_y: f32,
    pub opacity: f32,
    pub corner_override: f32,
    pub clip_rect: Option<RectF>,
}

impl GlassLensDraw {
    pub fn button(rect: RectF, corner_override: f32) -> Self {
        Self {
            rect,
            kind: GlassLensKind::Button,
            stretch: (1.0, 1.0),
            light: (0.0, 0.0),
            power: 0.0,
            pulse: 0.0,
            focus_y: rect.y + rect.h * 0.5,
            opacity: 1.0,
            corner_override,
            clip_rect: None,
        }
    }

    pub fn base(rect: RectF, corner_override: f32) -> Self {
        Self {
            rect,
            kind: GlassLensKind::Base,
            stretch: (1.0, 1.0),
            light: (0.0, 0.0),
            power: 0.0,
            pulse: 0.0,
            focus_y: rect.y + rect.h * 0.5,
            opacity: 1.0,
            corner_override,
            clip_rect: None,
        }
    }

    pub fn tab(rect: RectF, corner_override: f32) -> Self {
        Self {
            rect,
            kind: GlassLensKind::Tab,
            stretch: (1.0, 1.0),
            light: (0.0, 0.0),
            power: 0.0,
            pulse: 0.0,
            focus_y: rect.y + rect.h * 0.5,
            opacity: 1.0,
            corner_override,
            clip_rect: None,
        }
    }
}

pub struct QyinGlassRenderer {
    pub(super) vs: ID3D11VertexShader,
    pub(super) blur_ps: ID3D11PixelShader,
    glass_ps: ID3D11PixelShader,
    pub(super) blur_cb: ID3D11Buffer,
    glass_cb: ID3D11Buffer,
    pub(super) sampler: ID3D11SamplerState,
    blend_premul: ID3D11BlendState,
    pub(super) rasterizer: ID3D11RasterizerState,
    pub(super) backdrop: Option<BackdropTextures>,
    pub(super) last_capture_sig: Option<(i32, i32, u32, u32, u32, bool)>,
    pub(super) backdrop_crossfade: BackdropCrossfadeClock,
}

impl QyinGlassRenderer {
    pub fn new(device: &ID3D11Device) -> Result<Self, String> {
        // SAFETY: 使用 Windows 内置 d3dcompiler_47 编译青音 2.0 顶点/模糊/折射片元着色器。
        unsafe {
            let vs_blob = compile_hlsl(FULLSCREEN_VS_HLSL, "qyin_vs.hlsl", s!("main"), s!("vs_4_0"))?;
            let blur_blob = compile_hlsl(BLUR_PS_HLSL, "qyin_blur.hlsl", s!("main"), s!("ps_4_0"))?;
            let glass_blob =
                compile_hlsl(QYIN_GLASS_PS_HLSL, "qyin_glass.hlsl", s!("main"), s!("ps_4_0"))?;

            let mut vs: Option<ID3D11VertexShader> = None;
            device
                .CreateVertexShader(blob_bytes(&vs_blob), None, Some(&mut vs))
                .map_err(|e| format!("CreateVertexShader 失败: {e}"))?;

            let mut blur_ps: Option<ID3D11PixelShader> = None;
            device
                .CreatePixelShader(blob_bytes(&blur_blob), None, Some(&mut blur_ps))
                .map_err(|e| format!("CreatePixelShader(blur) 失败: {e}"))?;

            let mut glass_ps: Option<ID3D11PixelShader> = None;
            device
                .CreatePixelShader(blob_bytes(&glass_blob), None, Some(&mut glass_ps))
                .map_err(|e| format!("CreatePixelShader(glass) 失败: {e}"))?;

            let blur_cb = create_cbuffer(device, size_of::<BlurCB>() as u32)?;
            let glass_cb = create_cbuffer(device, size_of::<GlassCB>() as u32)?;

            let samp_desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                MaxLOD: f32::MAX,
                ..Default::default()
            };
            let mut sampler: Option<ID3D11SamplerState> = None;
            device
                .CreateSamplerState(&samp_desc, Some(&mut sampler))
                .map_err(|e| format!("CreateSamplerState 失败: {e}"))?;

            let mut blend_desc = D3D11_BLEND_DESC::default();
            blend_desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: BOOL(1),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            let mut blend_premul: Option<ID3D11BlendState> = None;
            device
                .CreateBlendState(&blend_desc, Some(&mut blend_premul))
                .map_err(|e| format!("CreateBlendState 失败: {e}"))?;

            let rast_desc = D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_SOLID,
                CullMode: D3D11_CULL_NONE,
                ScissorEnable: BOOL(1),
                DepthClipEnable: BOOL(1),
                ..Default::default()
            };
            let mut rasterizer: Option<ID3D11RasterizerState> = None;
            device
                .CreateRasterizerState(&rast_desc, Some(&mut rasterizer))
                .map_err(|e| format!("CreateRasterizerState 失败: {e}"))?;

            logger::info("青音液态玻璃 2.0 原生 D3D11 折射着色器编译就绪");
            Ok(Self {
                vs: vs.ok_or("VertexShader 为空")?,
                blur_ps: blur_ps.ok_or("Blur PixelShader 为空")?,
                glass_ps: glass_ps.ok_or("Glass PixelShader 为空")?,
                blur_cb,
                glass_cb,
                sampler: sampler.ok_or("SamplerState 为空")?,
                blend_premul: blend_premul.ok_or("BlendState 为空")?,
                rasterizer: rasterizer.ok_or("RasterizerState 为空")?,
                backdrop: None,
                last_capture_sig: None,
                backdrop_crossfade: BackdropCrossfadeClock::default(),
            })
        }
    }

    pub fn has_backdrop(&self) -> bool {
        self.backdrop.is_some()
    }

    pub fn last_capture_signature(&self) -> Option<(i32, i32, u32, u32, u32, bool)> {
        self.last_capture_sig
    }

    pub fn clear_backdrop(&mut self) {
        if let Some(b) = &mut self.backdrop {
            b.clear_prev();
        }
        self.backdrop = None;
        self.last_capture_sig = None;
        self.backdrop_crossfade.snap();
    }

    pub fn is_backdrop_crossfading(&self) -> bool {
        self.backdrop_crossfade.is_active()
            && self
                .backdrop
                .as_ref()
                .is_some_and(BackdropTextures::has_valid_prev)
    }

    pub fn snap_backdrop_crossfade(&mut self) {
        self.backdrop_crossfade.snap();
        if let Some(b) = &mut self.backdrop {
            b.clear_prev();
        }
    }

    pub fn tick_backdrop_crossfade(&mut self, dt_sec: f32) -> bool {
        let still_active = self.backdrop_crossfade.tick(dt_sec);
        let blend = self.backdrop_crossfade.blend();
        if let Some(b) = &mut self.backdrop {
            if release_prev_if_settled(blend, &mut b.prev_scene_srv, &mut b.prev_frosted_srv)
                || !b.has_valid_prev()
            {
                b.clear_prev();
                self.backdrop_crossfade.snap();
                return false;
            }
        } else {
            self.backdrop_crossfade.snap();
            return false;
        }
        still_active
    }
}

impl QyinGlassRenderer {
    /// 批量将青音 2.0 真实折射玻璃镜片直接绘制到当前 SwapChain BackBuffer 上。
    pub fn draw_lenses(
        &self,
        dev: &DCompDevice,
        lenses: &[GlassLensDraw],
        style: GlassStyle,
        dark_ink: f32,
        panel_alpha: f32,
    ) {
        if lenses.is_empty() || panel_alpha <= 0.002 {
            return;
        }
        let (Some(rtv), Some(b)) = (dev.backbuffer_rtv(), &self.backdrop) else {
            return;
        };

        let ctx = dev.d3d_context();
        let (pw, ph) = dev.size_px();
        let (pw_dip, ph_dip) = dev.size_dip();
        let scale = (dev.dpi() / 96.0).max(1.0);
        let backdrop_origin_x_dip = if b.anchor_right {
            pw_dip - b.backdrop_w_dip
        } else {
            0.0
        };

        // SAFETY: 绑定 SwapChain BackBuffer RTV、预乘混合与青音 2.0 折射着色器，每枚镜片使用紧凑裁剪区绘制。
        unsafe {
            let vp = D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: pw as f32,
                Height: ph as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            };
            ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
            ctx.OMSetBlendState(&self.blend_premul, None, 0xFFFF_FFFF);
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.IASetInputLayout(None);
            ctx.RSSetState(&self.rasterizer);
            ctx.RSSetViewports(Some(&[vp]));
            ctx.VSSetShader(&self.vs, None);
            ctx.PSSetShader(&self.glass_ps, None);
            ctx.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            let effective_blend = if b.has_valid_prev() {
                self.backdrop_crossfade.blend().clamp(0.0, 1.0)
            } else {
                1.0
            };
            let bind_prev = effective_blend < CROSSFADE_DONE_EPS;
            let srvs = if bind_prev {
                [
                    Some(b.scene_srv.clone()),
                    Some(b.frosted_srv.clone()),
                    b.prev_scene_srv.clone(),
                    b.prev_frosted_srv.clone(),
                ]
            } else {
                [
                    Some(b.scene_srv.clone()),
                    Some(b.frosted_srv.clone()),
                    None,
                    None,
                ]
            };
            ctx.PSSetShaderResources(0, Some(&srvs));
            ctx.PSSetConstantBuffers(0, Some(&[Some(self.glass_cb.clone())]));

            for lens in lenses {
                if lens.rect.w <= 1.0 || lens.rect.h <= 1.0 || lens.opacity <= 0.002 {
                    continue;
                }
                let cx = lens.rect.x + lens.rect.w * 0.5;
                let cy = lens.rect.y + lens.rect.h * 0.5;
                let hw = lens.rect.w * 0.5;
                let hh = lens.rect.h * 0.5;
                let sx = lens.stretch.0.clamp(0.6, 1.8);
                let sy = lens.stretch.1.clamp(0.6, 1.8);

                let pad = 3.0;
                let mut left_dip = cx - hw * sx - pad;
                let mut top_dip = cy - hh * sy - pad;
                let mut right_dip = cx + hw * sx + pad;
                let mut bottom_dip = cy + hh * sy + pad;

                if let Some(clip) = lens.clip_rect {
                    left_dip = left_dip.max(clip.x);
                    top_dip = top_dip.max(clip.y);
                    right_dip = right_dip.min(clip.x + clip.w);
                    bottom_dip = bottom_dip.min(clip.y + clip.h);
                }

                let scissor = RECT {
                    left: (left_dip * scale).floor().clamp(0.0, pw as f32) as i32,
                    top: (top_dip * scale).floor().clamp(0.0, ph as f32) as i32,
                    right: (right_dip * scale).ceil().clamp(0.0, pw as f32) as i32,
                    bottom: (bottom_dip * scale).ceil().clamp(0.0, ph as f32) as i32,
                };
                if scissor.right <= scissor.left || scissor.bottom <= scissor.top {
                    continue;
                }

                let cb = GlassCB {
                    box_rect: [cx, cy, hw, hh],
                    stretch_light: [sx, sy, lens.light.0, lens.light.1],
                    atlas_panel: [
                        b.backdrop_w_dip,
                        b.backdrop_h_dip,
                        backdrop_origin_x_dip,
                        lens.opacity.clamp(0.0, 1.0),
                    ],
                    params0: [
                        lens.kind.shader_kind(),
                        lens.power.clamp(0.0, 1.0),
                        lens.pulse.clamp(-1.0, 1.0),
                        1.0 / scale,
                    ],
                    params1: [
                        style.refraction.clamp(0.0, 2.0),
                        lens.focus_y,
                        style.reflection.shader_finish(),
                        style.thickness.clamp(0.2, 2.0),
                    ],
                    params2: [
                        style.frost.clamp(0.0, 2.0),
                        style.opacity.clamp(0.0, 2.0),
                        dark_ink.clamp(0.0, 1.0),
                        lens.corner_override,
                    ],
                    viewport_dpi: [pw_dip, ph_dip, scale, panel_alpha],
                    crossfade: [if bind_prev { effective_blend } else { 1.0 }, 0.0, 0.0, 0.0],
                };
                ctx.UpdateSubresource(
                    &self.glass_cb,
                    0,
                    None,
                    (&cb as *const GlassCB).cast(),
                    0,
                    0,
                );
                ctx.RSSetScissorRects(Some(&[scissor]));
                ctx.Draw(3, 0);
            }

            // 解绑全部 4 个 SRV 槽位（t0..t3）与 RTV，确保紧随其后的 Direct2D BeginDraw 拥有干净状态
            ctx.PSSetShaderResources(0, Some(&[None, None, None, None]));
            ctx.OMSetRenderTargets(None, None);
        }
    }
}
