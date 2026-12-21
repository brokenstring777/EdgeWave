/*
 * Qyin Liquid Glass 2.0.0 — Native Direct3D 11 Real-Refraction Renderer
 * Ported from Qyin24/qyin-liquid-glass (GlassShader.java / optics.js)
 * Copyright (c) 2026 Qyin24 | SPDX-License-Identifier: MIT
 */

use super::capture::BackdropTextures;
use super::shaders::{BLUR_PS_HLSL, FULLSCREEN_VS_HLSL, QYIN_GLASS_PS_HLSL};
use crate::core::logger;
use crate::core::model::RectF;
use crate::core::qyin_glass::{GlassLensKind, GlassStyle};
use crate::render::dcomp_device::DCompDevice;
use std::mem::size_of;
use std::slice;
use windows::core::{s, PCSTR};
use windows::Win32::Foundation::{BOOL, RECT};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{ID3DBlob, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST};
use windows::Win32::Graphics::Direct3D11::{
    ID3D11BlendState, ID3D11Buffer, ID3D11Device, ID3D11PixelShader,
    ID3D11RasterizerState, ID3D11RenderTargetView, ID3D11SamplerState, ID3D11ShaderResourceView,
    ID3D11Texture2D, ID3D11VertexShader, D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_RENDER_TARGET,
    D3D11_BIND_SHADER_RESOURCE, D3D11_BLEND_DESC, D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_ONE,
    D3D11_BLEND_OP_ADD, D3D11_BUFFER_DESC, D3D11_COLOR_WRITE_ENABLE_ALL, D3D11_CULL_NONE,
    D3D11_FILL_SOLID, D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_RASTERIZER_DESC,
    D3D11_RENDER_TARGET_BLEND_DESC, D3D11_SAMPLER_DESC, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE2D_DESC, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_USAGE_DEFAULT, D3D11_VIEWPORT,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct BlurCB {
    pub(super) dir: [f32; 2],
    pub(super) inv_size: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct GlassCB {
    box_rect: [f32; 4],
    stretch_light: [f32; 4],
    atlas_panel: [f32; 4],
    params0: [f32; 4],
    params1: [f32; 4],
    params2: [f32; 4],
    viewport_dpi: [f32; 4],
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
            })
        }
    }

    pub fn has_backdrop(&self) -> bool {
        self.backdrop.is_some()
    }

    pub fn clear_backdrop(&mut self) {
        self.backdrop = None;
    }
}

impl QyinGlassRenderer {
    /// 批量将青音 2.0 真实折射玻璃镜片直接绘制到当前 SwapChain BackBuffer 上。
    pub fn draw_lenses(
        &self,
        dev: &DCompDevice,
        lenses: &[GlassLensDraw],
        style: GlassStyle,
        dark_ink: bool,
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
            ctx.PSSetShaderResources(
                0,
                Some(&[Some(b.scene_srv.clone()), Some(b.frosted_srv.clone())]),
            );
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
                        if dark_ink { 1.0 } else { 0.0 },
                        lens.corner_override,
                    ],
                    viewport_dpi: [pw_dip, ph_dip, scale, panel_alpha],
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

            // 解绑资源与 RTV，确保紧随其后的 Direct2D BeginDraw 拥有干净状态
            ctx.PSSetShaderResources(0, Some(&[None, None]));
            ctx.OMSetRenderTargets(None, None);
        }
    }
}

unsafe fn compile_hlsl(
    source: &str,
    name: &str,
    entry: PCSTR,
    target: PCSTR,
) -> Result<ID3DBlob, String> {
    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;
    let name_c = std::ffi::CString::new(name).unwrap_or_default();
    let res = D3DCompile(
        source.as_ptr().cast(),
        source.len(),
        PCSTR(name_c.as_ptr().cast()),
        None,
        None,
        entry,
        target,
        0,
        0,
        &mut code,
        Some(&mut errors),
    );
    if let Err(err) = res {
        let msg = errors
            .as_ref()
            .map(|b| String::from_utf8_lossy(blob_bytes(b)).into_owned())
            .unwrap_or_default();
        return Err(format!("D3DCompile({name}) 失败: {err} {msg}"));
    }
    code.ok_or_else(|| format!("D3DCompile({name}) 未返回字节码"))
}

unsafe fn blob_bytes(blob: &ID3DBlob) -> &[u8] {
    slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize())
}

unsafe fn create_cbuffer(device: &ID3D11Device, byte_width: u32) -> Result<ID3D11Buffer, String> {
    let aligned = (byte_width + 15) & !15;
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: aligned,
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
        ..Default::default()
    };
    let mut buf: Option<ID3D11Buffer> = None;
    device
        .CreateBuffer(&desc, None, Some(&mut buf))
        .map_err(|e| format!("CreateBuffer 失败: {e}"))?;
    buf.ok_or_else(|| "CreateBuffer 未返回句柄".to_string())
}

pub(super) unsafe fn create_tex2d(
    device: &ID3D11Device,
    w: u32,
    h: u32,
    init_bgra: Option<&[u8]>,
    as_rtv: bool,
) -> Result<(ID3D11Texture2D, ID3D11ShaderResourceView, Option<ID3D11RenderTargetView>), String> {
    let bind = if as_rtv {
        (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32
    } else {
        D3D11_BIND_SHADER_RESOURCE.0 as u32
    };
    let desc = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: bind,
        ..Default::default()
    };
    let sub = init_bgra.map(|bytes| D3D11_SUBRESOURCE_DATA {
        pSysMem: bytes.as_ptr().cast(),
        SysMemPitch: w * 4,
        SysMemSlicePitch: 0,
    });
    let mut tex: Option<ID3D11Texture2D> = None;
    device
        .CreateTexture2D(&desc, sub.as_ref().map(|s| s as *const _), Some(&mut tex))
        .map_err(|e| format!("CreateTexture2D({w}x{h}) 失败: {e}"))?;
    let tex = tex.ok_or("CreateTexture2D 返回空")?;

    let mut srv: Option<ID3D11ShaderResourceView> = None;
    device
        .CreateShaderResourceView(&tex, None, Some(&mut srv))
        .map_err(|e| format!("CreateShaderResourceView 失败: {e}"))?;
    let srv = srv.ok_or("CreateShaderResourceView 返回空")?;

    let rtv = if as_rtv {
        let mut r: Option<ID3D11RenderTargetView> = None;
        device
            .CreateRenderTargetView(&tex, None, Some(&mut r))
            .map_err(|e| format!("CreateRenderTargetView 失败: {e}"))?;
        r
    } else {
        None
    };

    Ok((tex, srv, rtv))
}
