/*
 * Qyin Liquid Glass 2.0.0 — Native Direct3D 11 Real-Refraction Renderer
 * Ported from Qyin24/qyin-liquid-glass (GlassShader.java / optics.js)
 * Copyright (c) 2026 Qyin24 | SPDX-License-Identifier: MIT
 */

use std::slice;
use windows::core::PCSTR;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Buffer, ID3D11Device, ID3D11RenderTargetView, ID3D11ShaderResourceView,
    ID3D11Texture2D, D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_RENDER_TARGET,
    D3D11_BIND_SHADER_RESOURCE, D3D11_BUFFER_DESC, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

pub(super) unsafe fn compile_hlsl(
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

pub(super) unsafe fn blob_bytes(blob: &ID3DBlob) -> &[u8] {
    slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize())
}

pub(super) unsafe fn create_cbuffer(
    device: &ID3D11Device,
    byte_width: u32,
) -> Result<ID3D11Buffer, String> {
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

/// 将 32-bit BGRA 图像最近邻步进采样为 `64×36` 缩略图，供壁纸取色与明暗判断复用。
pub(super) fn downsample_bgra_64x36(w: u32, h: u32, bgra: &[u8]) -> Option<Vec<u8>> {
    const DST_W: usize = 64;
    const DST_H: usize = 36;
    if w == 0 || h == 0 {
        return None;
    }
    let expected = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    if bgra.len() < expected {
        return None;
    }
    let sw = w as usize;
    let sh = h as usize;
    let mut out = vec![0u8; DST_W * DST_H * 4];
    for dy in 0..DST_H {
        let sy = (dy * sh + sh / 2) / DST_H;
        let sy = sy.min(sh - 1);
        for dx in 0..DST_W {
            let sx = (dx * sw + sw / 2) / DST_W;
            let sx = sx.min(sw - 1);
            let src_idx = (sy * sw + sx) * 4;
            let dst_idx = (dy * DST_W + dx) * 4;
            out[dst_idx..dst_idx + 4].copy_from_slice(&bgra[src_idx..src_idx + 4]);
        }
    }
    Some(out)
}
