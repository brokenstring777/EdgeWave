/*
 * Qyin Liquid Glass 2.0.0 — Native Direct3D 11 Real-Refraction Renderer
 * Ported from Qyin24/qyin-liquid-glass (GlassShader.java / optics.js)
 * Copyright (c) 2026 Qyin24 | SPDX-License-Identifier: MIT
 */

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
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC,
    HGDIOBJ, SRCCOPY,
};

const FULLSCREEN_VS_HLSL: &str = r#"
struct VSOut {
    float4 pos : SV_Position;
    float2 uv  : TEXCOORD0;
};
VSOut main(uint id : SV_VertexID) {
    VSOut o;
    float2 uv = float2((id << 1) & 2, id & 2);
    o.uv = uv;
    o.pos = float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    return o;
}
"#;

const BLUR_PS_HLSL: &str = r#"
Texture2D srcTex : register(t0);
SamplerState linSamp : register(s0);
cbuffer BlurCB : register(b0) {
    float2 dir;
    float2 invSize;
};
struct PSIn {
    float4 pos : SV_Position;
    float2 uv  : TEXCOORD0;
};
float4 main(PSIn i) : SV_Target {
    static const float w[5] = { 0.227027, 0.1945946, 0.1216216, 0.054054, 0.016216 };
    float4 acc = srcTex.Sample(linSamp, i.uv) * w[0];
    [unroll]
    for (int k = 1; k < 5; k++) {
        float2 off = dir * invSize * (float(k) * 1.55);
        acc += srcTex.Sample(linSamp, i.uv + off) * w[k];
        acc += srcTex.Sample(linSamp, i.uv - off) * w[k];
    }
    return float4(acc.rgb, 1.0);
}
"#;

/// 青音液态玻璃 2.0 原生 D3D11 HLSL 片元着色器（逐公式移植自 `GlassShader.java` / `optics.js`）。
const QYIN_GLASS_PS_HLSL: &str = r#"
Texture2D sceneTex   : register(t0);
Texture2D frostedTex : register(t1);
SamplerState linSamp : register(s0);

cbuffer GlassCB : register(b0) {
    float4 box;           // cx_dip, cy_dip, half_w_dip, half_h_dip
    float4 stretchLight;  // sx, sy, light_x, light_y
    float4 atlasPanel;    // backdrop_w_dip, backdrop_h_dip, backdrop_origin_x_dip, opacity_mul
    float4 params0;       // kind, power, pulse, pixel
    float4 params1;       // bend, focus, finish, thickness
    float4 params2;       // frost, coat, darkInk, corner_override
    float4 viewportDpi;   // panel_w_dip, panel_h_dip, dpi_scale, panel_alpha
};

struct PSIn {
    float4 pos : SV_Position;
    float2 uv  : TEXCOORD0;
};

static const float3 LUMA = float3(0.2126, 0.7152, 0.0722);

float sq(float a) { return a * a; }
float sat(float a) { return saturate(a); }
float band(float x, float w) { return exp(-sq(x / max(w, 0.0001))); }

float3 sampleScene(float2 uv) {
    return sceneTex.Sample(linSamp, clamp(uv, float2(0.001, 0.001), float2(0.999, 0.999))).rgb;
}

float3 sampleFrosted(float2 uv) {
    return frostedTex.Sample(linSamp, clamp(uv, float2(0.001, 0.001), float2(0.999, 0.999))).rgb;
}

float3 rich(float3 rgb, float k) {
    float y = dot(rgb, LUMA);
    float3 v = rgb - y;
    float headroom = min(
        y / (0.0001 - min(0.0, min(v.r, min(v.g, v.b)))),
        (1.0 - y) / (0.0001 + max(0.0, max(v.r, max(v.g, v.b))))
    );
    return y + v * min(k, max(1.0, headroom));
}

float3 temper(float3 body, float3 gleam, float3 tint, float daylight, float pressure, float thin, float faint) {
    float energy = max(0.0, dot(gleam, LUMA));
    float peak = lerp(0.563, 0.317, faint) + lerp(0.24, 0.187, faint) * daylight;
    peak += pressure * lerp(0.16, 0.119, faint) * (1.0 - 0.48 * daylight);
    float lobe = lerp(lerp(0.395, 0.16, faint), 1.0, thin);
    float intensity = (1.0 - exp(-energy * lerp(1.41, 1.23, faint))) * peak * lobe;
    float3 silver = tint + 0.13 * (gleam - float3(energy, energy, energy));
    return body + max(float3(0.0, 0.0, 0.0), 1.0 - body) * intensity * silver;
}

float4 main(PSIn input) : SV_Target {
    float dpiScale = max(viewportDpi.z, 1.0);
    float panelAlpha = saturate(viewportDpi.w);
    float opacityMul = saturate(atlasPanel.w);
    if (panelAlpha * opacityMul <= 0.002) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float2 posDip = input.pos.xy / dpiScale;
    float2 local = posDip - box.xy;

    float2 stretch = max(stretchLight.xy, float2(0.5, 0.5));
    float2 light = stretchLight.zw;
    float2 atlasSize = max(atlasPanel.xy, float2(1.0, 1.0));
    float2 backdropOrigin = float2(atlasPanel.z, 0.0);

    float kind = params0.x;
    float power = params0.y;
    float pulse = params0.z;
    float pixel = params0.w;

    float bend = params1.x;
    float focus = params1.y;
    float finish = params1.z;
    float thickness = params1.w;

    float frost = params2.x;
    float coat = params2.y;
    float darkInk = params2.z;
    float cornerOverride = params2.w;

    bool thumb = kind > 2.5;
    bool button = (kind < 0.5) || thumb;
    bool isBase = (kind > 0.5) && (kind < 1.5);
    bool isTab = (kind > 1.5) && (kind < 2.5);
    float down = sat(power);

    float2 b = box.zw / stretch;
    float2 u = local / max(box.zw, float2(0.5, 0.5));
    float2 model = local / stretch;
    float minB = min(b.x, b.y);
    float r = (cornerOverride > 0.5) ? min(minB, cornerOverride) : minB;
    float2 circle = model - clamp(model, r - b, b - r);
    float dist = length(circle);
    float d = r - dist;
    float2 normal = circle / stretch;
    normal /= max(length(normal), 0.00001);

    float aa = 0.62 * pixel;
    if (d < -aa) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float2 world = local + box.xy;
    float height = min(0.52 * r, 27.0) * (1.0 + 0.20 * down - 0.09 * pulse);
    float travel = min(0.86 * r, 49.0) * (1.0 + 0.12 * down - 0.08 * pulse);
    if (isBase) {
        height = min(24.0, r * 0.68);
        travel = 23.0;
    }
    if (isTab) {
        height = 6.0 + 6.0 * down;
        travel = 4.0 + 11.0 * down;
    }
    height = max(0.01, min(r, height * thickness));

    float t = sat(1.0 - max(0.0, d) / height);
    float arc = t * (1.0 + (button ? 0.68 : 0.22) * (1.0 - t));
    float roll = 1.0 - sqrt(max(0.0, 1.0 - arc * arc));
    float path = bend * travel * roll;
    float2 ray = world - normal * path;
    if (thumb) {
        ray = box.xy + (ray - box.xy) * float2(1.0 - bend * down * 0.09, 1.0 - bend * down * (0.39 - 0.16 * u.x * u.x));
    }
    float2 uv = (ray - backdropOrigin) / atlasSize;

    float3 vSoft = sampleFrosted(uv);
    float3 clearCol = sampleScene(uv);
    float3 c = lerp(vSoft, clearCol, (0.438 + 0.13 * down) * (1.0 - 0.44 * t));
    if (thumb) {
        c = lerp(vSoft, clearCol, 0.78 + 0.22 * down);
    }
    if (isBase || isTab) {
        float2 off = float2(4.3, 4.3) / atlasSize;
        c = 0.28 * vSoft + 0.18 * (
            sampleFrosted(uv + off) +
            sampleFrosted(uv - off) +
            sampleFrosted(uv + float2(off.x, -off.y)) +
            sampleFrosted(uv + float2(-off.x, off.y))
        );
        c = lerp(c, vSoft, 0.20 + (isTab ? 0.28 * down : 0.0));
    }
    c = lerp(clearCol, c, saturate(frost));
    c = rich(c, button ? 1.40 : 1.29);

    float bright = smoothstep(0.29, 0.93, dot(c, LUMA));
    c *= 1.0 - bright * lerp(button ? 0.34 : 0.38, 0.055, darkInk);

    float2 sun = normalize(float2(-0.69, -0.74) + light * 0.52);
    float cosine = dot(normal, sun);
    float alignment = abs(cosine);
    float head = max(cosine, 0.0);
    float tail = max(-cosine, 0.0);
    float sheen = max(0.0, dot(u, sun));
    float rim = band(d - 0.58, aa + 0.43);
    float vSub = band(d - 1.35, 1.84);
    float nd = 1.0 - t;
    float tilt = dot(normal, float2(-sun.y, sun.x));
    float edgeWidth = 0.72 + 0.22 * tilt + 0.23 * down - 0.07 * pulse;
    float line1 = band(d - 1.35 * edgeWidth, 0.48 + 0.35 * pixel);
    float line2 = band(d - height * (0.23 + 0.048 * tilt + 0.03 * down), 0.65 + 0.032 * height);
    float meniscus = band(d - height * 0.21, height * 0.205);

    float scan = nd * 2.25 + 0.08 * tilt + 0.05 * pulse - 0.06 * down;
    float glancing = band(0.025 + normal.y * (0.484 - scan * 1.03) - 0.24 * normal.x, 0.155);
    float2 eye = box.xy + float2(0.96 * local.x, 0.0) - backdropOrigin;
    float3 horizon = sampleFrosted((eye + float2(0.0, -22.0 + 6.0 * normal.y)) / atlasSize);
    float3 lake = sampleFrosted((eye + float2(0.0, 19.0 - 5.0 * normal.y)) / atlasSize);
    float3 wall = lerp(lake * 0.72, horizon, glancing);

    float haze = dot(c, LUMA);
    float2 spot = u - light;
    float touch = exp(-3.2 * dot(spot, spot)) * down;
    float mirror = band(nd - 0.215, 0.13);
    float facet = pow(alignment, 4.0);
    float3 reflection = sampleFrosted((eye + float2(4.0 * normal.x, -15.0 * normal.y)) / atlasSize);

    bool toned = finish > 0.5;
    float faint = step(1.5, finish);
    float3 field = 0.34 * vSoft + 0.22 * horizon + 0.22 * lake + 0.22 * reflection;
    float day = smoothstep(0.048, 0.82, dot(field, LUMA));
    float3 tint = clamp(float3(0.944, 0.974, 1.0) + (field - dot(field, LUMA)) * 0.52, 0.74, 1.115);
    float thin = max(band(d - 0.90, 1.04 + 0.45 * aa), 0.56 * line2);
    float lift = toned ? lerp(0.64, 0.36, faint) : 1.0;

    if (button) {
        float large = smoothstep(34.0, 68.0, r);
        float2 envPoint = box.xy + float2(0.91 * local.x, -1.4 * local.y) - sun * (7.0 + r * 0.14) - backdropOrigin;
        float3 env = sampleFrosted(envPoint / atlasSize);
        float2 spectral = normal * bend * roll * (2.4 + 2.9 * large) / atlasSize;
        float3 through = float3(
            sampleFrosted(uv + spectral).r,
            vSoft.g,
            sampleFrosted(uv - spectral).b
        );

        c += (through - vSoft) * t * 1.4;
        float3 transparentBody = c;
        if (toned) {
            c = lerp(c, tint, lerp(0.032, 0.019, faint) + lerp(0.033, 0.015, faint) * sheen * sheen);
            c += tint * (1.0 - day) * lerp(0.029, 0.020, faint);
        } else {
            c = lerp(c, float3(0.92, 0.96, 1.0), 0.032 + 0.058 * sheen * sheen);
        }
        c = lerp(transparentBody, c, coat);
        if (thumb) {
            c = lerp(c, tint, (0.13 - 0.09 * down) * coat);
        }
        c *= 1.0 - 0.135 * t * t - 0.075 * band(nd - 0.32, 0.21);
        c = lerp(c, env, 0.19 * t * t * bend);
        c = lerp(c, wall, (0.465 + 0.065 * down) * meniscus * bend);
        c += lift * (0.046 * down + 0.34 * touch) * (1.0 - 0.72 * smoothstep(0.25, 0.93, haze));
        c *= 1.0 - (0.12 - 0.09 * darkInk) * exp(-dot(u, u) * 2.8) * smoothstep(0.38, 0.93, haze);

        float3 material = c;
        float spark = pow(max(0.0, dot(normal, normalize(float2(-0.82, -0.49) + 0.38 * light))), 22.0);
        float pool = pow(max(0.0, dot(normal, normalize(float2(0.26, 0.96) - 0.4 * light))), 7.0);
        c += float3(0.92, 0.97, 1.0) * (0.035 + 0.27 * head * head + 0.07 * tail) * vSub;
        c += float3(0.65, 0.86, 1.0) * (0.03 + 0.22 * pool) * band(nd - 0.235 - 0.035 * pulse, 0.073);
        c += float3(0.93, 0.98, 1.0) * 0.55 * spark * band(d - height * 0.17, 1.27);
        c += float3(0.62, 0.75, 1.0) * pool * (0.17 + 0.05 * down) * band(nd - 0.51, 0.27);
        c += rim * (0.06 + 0.81 * facet);
        float entry = pow(head, 5.0);
        float exitLight = pow(tail, 11.0);
        c += reflection * mirror * (0.062 + 0.068 * (1.0 - alignment));
        c += float3(1.0, 0.99, 0.95) * line1 * (0.64 * entry + 0.12 * exitLight);
        c += float3(0.83, 0.91, 1.0) * line2 * (0.55 * exitLight + 0.21 * spark);
        c += float3(0.86, 0.95, 1.0) * 0.125 * sheen * sheen;
        c += 0.14 * band(nd - 0.47, 0.048) * spark;
        c += float3(1.0, 0.92, 0.83) * band(d - 1.35, 1.08) * (0.36 * pow(tail, 15.0));
        c += float3(0.82, 0.92, 1.0) * band(nd - 0.49, 0.20) * 0.19 * pow(max(0.0, dot(normal, normalize(float2(-0.92, -0.34) + 0.25 * light))), 9.0);
        if (toned) {
            float3 bounce = tint * pool * band(nd - 0.32, 0.13) * lerp(0.031, 0.016, faint) * (1.0 - day);
            c = temper(material + bounce, c - material, tint, day, down, thin, faint);
        }
    }

    if (isBase || isTab) {
        float proximity = band((world.y - focus) / max(1.0, box.w * 0.35), 1.22);
        c = lerp(c, float3(0.055, 0.066, 0.127), (0.19 - 0.102 * darkInk) * coat);
        if (toned) {
            c += tint * (lerp(0.048, 0.033, faint) + lerp(0.025, 0.014, faint) * sheen * sheen);
        } else {
            c += float3(0.88, 0.93, 1.0) * (0.044 + 0.066 * sheen * sheen);
        }
        c += reflection * (isBase ? 0.11 : 0.13) * (t * t + 0.37 * mirror);
        c = lerp(c, wall, bend * meniscus * (isBase ? 0.175 : 0.18 + 0.18 * down));
        float3 dockBody = c;
        if (!toned) {
            c += line1 * facet * 0.19;
        }
        if (isBase) {
            c += lift * power * proximity * 0.24;
            c *= 1.0 - 0.14 * t;
            dockBody = c;
            if (toned) {
                c += line1 * facet * 0.19;
            }
            c += float3(0.88, 0.92, 1.0) * (rim * (0.045 + 0.59 * alignment * alignment) + vSub * (0.04 + 0.065 * alignment));
            c += float3(0.6, 0.78, 1.0) * band(nd - 0.16, 0.165) * 0.16 * tail;
            if (toned) {
                c = temper(dockBody, c - dockBody, tint, day, down, thin, faint);
            }
        } else {
            if (toned) {
                c = lerp(c, tint, lerp(0.142, 0.102, faint) * coat - 0.067 * down * coat);
            } else {
                c = lerp(c, float3(0.85, 0.92, 1.0), (0.14 - 0.11 * down) * coat);
            }
            float glimmer = band(u.y + 0.40 + 0.23 * u.x, 0.47);
            c += lift * horizon * (0.046 + 0.09 * down) * glimmer;
            c += lift * float3(0.82, 0.91, 1.0) * (0.035 * glimmer + down * (0.036 + 0.245 * exp(-3.7 * dot(spot, spot))));
            dockBody = c;
            if (toned) {
                c += line1 * facet * 0.19;
            }
            c += float3(0.68, 0.88, 1.0) * line2 * (0.055 + 0.27 * tail * down);
            c *= 1.0 - (0.16 + 0.24 * down) * band(d - 2.0, 3.0 + 2.0 * down);
            c += float3(0.91, 0.96, 1.0) * (rim * (0.035 + alignment * alignment * (0.61 + 0.27 * down))
                + vSub * (0.05 + (0.08 + 0.1 * down) * head));
            c += float3(0.65, 0.83, 1.0) * band(d - 4.1, 2.4) * (0.19 + 0.15 * down) * tail;
            if (toned) {
                dockBody *= 1.0 - (0.16 + 0.24 * down) * band(d - 2.0, 3.0 + 2.0 * down);
                c = temper(dockBody, c - dockBody, tint, day, down, thin, faint);
            }
        }
    }

    c *= 1.0 - darkInk * day * (0.105 * rim + 0.058 * vSub);
    float alpha = smoothstep(-aa, aa, d) * panelAlpha * opacityMul;
    return float4(saturate(c) * alpha, alpha);
}
"#;

#[repr(C)]
#[derive(Clone, Copy)]
struct BlurCB {
    dir: [f32; 2],
    inv_size: [f32; 2],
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

struct BackdropTextures {
    width_px: u32,
    height_px: u32,
    backdrop_w_dip: f32,
    backdrop_h_dip: f32,
    anchor_right: bool,
    _scene_tex: ID3D11Texture2D,
    scene_srv: ID3D11ShaderResourceView,
    _tmp_tex: ID3D11Texture2D,
    tmp_srv: ID3D11ShaderResourceView,
    tmp_rtv: ID3D11RenderTargetView,
    _frosted_tex: ID3D11Texture2D,
    frosted_srv: ID3D11ShaderResourceView,
    frosted_rtv: ID3D11RenderTargetView,
    blur_w: u32,
    blur_h: u32,
}

struct ScreenDcGuard(HDC);
impl Drop for ScreenDcGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 成对释放 GetDC(None)。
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
            // SAFETY: 成对销毁 CreateCompatibleDC。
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
            // SAFETY: 成对销毁 CreateCompatibleBitmap。
            unsafe {
                let _ = DeleteObject(HGDIOBJ(self.0.0));
            }
        }
    }
}

pub struct QyinGlassRenderer {
    vs: ID3D11VertexShader,
    blur_ps: ID3D11PixelShader,
    glass_ps: ID3D11PixelShader,
    blur_cb: ID3D11Buffer,
    glass_cb: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    blend_premul: ID3D11BlendState,
    rasterizer: ID3D11RasterizerState,
    backdrop: Option<BackdropTextures>,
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

    /// 窗口即将显示前抓取屏幕底层真实画面并生成 GPU 柔化图（排除 EdgeWave 自身、零递归）。
    #[allow(clippy::too_many_arguments)]
    pub fn capture_screen_backdrop(
        &mut self,
        dev: &DCompDevice,
        screen_x_px: i32,
        screen_y_px: i32,
        width_px: u32,
        height_px: u32,
        dpi: f32,
        anchor_right: bool,
    ) {
        let w = width_px.clamp(1, 2048);
        let h = height_px.clamp(1, 2560);
        let Some(bgra) = grab_screen_strip_bgra(screen_x_px, screen_y_px, w, h) else {
            return;
        };
        if let Err(err) = self.upload_and_blur_backdrop(dev, w, h, dpi, anchor_right, &bgra) {
            logger::warn(&format!("更新青音折射背景纹理失败: {err}"));
        }
    }

    fn upload_and_blur_backdrop(
        &mut self,
        dev: &DCompDevice,
        w: u32,
        h: u32,
        dpi: f32,
        anchor_right: bool,
        bgra: &[u8],
    ) -> Result<(), String> {
        let d3d = dev.d3d_device();
        let ctx = dev.d3d_context();
        let scale = (dpi / 96.0).max(1.0);
        let blur_w = (w / 2).max(1);
        let blur_h = (h / 2).max(1);

        // SAFETY: 创建或复用 scene/tmp/frosted 纹理并在 GPU 执行两轮双通道高斯模糊。
        unsafe {
            let need_realloc = match &self.backdrop {
                Some(b) => b.width_px != w || b.height_px != h,
                None => true,
            };
            if need_realloc {
                let (scene_tex, scene_srv, _) = create_tex2d(d3d, w, h, Some(bgra), false)?;
                let (tmp_tex, tmp_srv, tmp_rtv) = create_tex2d(d3d, blur_w, blur_h, None, true)?;
                let (frosted_tex, frosted_srv, frosted_rtv) =
                    create_tex2d(d3d, blur_w, blur_h, None, true)?;
                self.backdrop = Some(BackdropTextures {
                    width_px: w,
                    height_px: h,
                    backdrop_w_dip: w as f32 / scale,
                    backdrop_h_dip: h as f32 / scale,
                    anchor_right,
                    _scene_tex: scene_tex,
                    scene_srv,
                    _tmp_tex: tmp_tex,
                    tmp_srv,
                    tmp_rtv: tmp_rtv.ok_or("tmp RTV 为空")?,
                    _frosted_tex: frosted_tex,
                    frosted_srv,
                    frosted_rtv: frosted_rtv.ok_or("frosted RTV 为空")?,
                    blur_w,
                    blur_h,
                });
            } else if let Some(b) = &mut self.backdrop {
                b.backdrop_w_dip = w as f32 / scale;
                b.backdrop_h_dip = h as f32 / scale;
                b.anchor_right = anchor_right;
                ctx.UpdateSubresource(
                    &b._scene_tex,
                    0,
                    None,
                    bgra.as_ptr().cast(),
                    w * 4,
                    0,
                );
            }

            let Some(b) = &self.backdrop else {
                return Ok(());
            };

            let vp = D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: b.blur_w as f32,
                Height: b.blur_h as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            };
            let full_scissor = RECT {
                left: 0,
                top: 0,
                right: b.blur_w as i32,
                bottom: b.blur_h as i32,
            };
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.IASetInputLayout(None);
            ctx.RSSetState(&self.rasterizer);
            ctx.RSSetViewports(Some(&[vp]));
            ctx.RSSetScissorRects(Some(&[full_scissor]));
            ctx.OMSetBlendState(None, None, 0xFFFF_FFFF);
            ctx.VSSetShader(&self.vs, None);
            ctx.PSSetShader(&self.blur_ps, None);
            ctx.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));

            // Pass 1: scene -> tmp (水平模糊)
            let cb_h = BlurCB {
                dir: [1.0, 0.0],
                inv_size: [1.0 / (b.blur_w as f32), 1.0 / (b.blur_h as f32)],
            };
            ctx.UpdateSubresource(&self.blur_cb, 0, None, (&cb_h as *const BlurCB).cast(), 0, 0);
            ctx.PSSetConstantBuffers(0, Some(&[Some(self.blur_cb.clone())]));
            ctx.OMSetRenderTargets(Some(&[Some(b.tmp_rtv.clone())]), None);
            ctx.PSSetShaderResources(0, Some(&[Some(b.scene_srv.clone())]));
            ctx.Draw(3, 0);

            // Pass 2: tmp -> frosted (垂直模糊)
            ctx.PSSetShaderResources(0, Some(&[None]));
            let cb_v = BlurCB {
                dir: [0.0, 1.0],
                inv_size: [1.0 / (b.blur_w as f32), 1.0 / (b.blur_h as f32)],
            };
            ctx.UpdateSubresource(&self.blur_cb, 0, None, (&cb_v as *const BlurCB).cast(), 0, 0);
            ctx.OMSetRenderTargets(Some(&[Some(b.frosted_rtv.clone())]), None);
            ctx.PSSetShaderResources(0, Some(&[Some(b.tmp_srv.clone())]));
            ctx.Draw(3, 0);

            // Pass 3 & 4: 二次柔化，贴合青音 2.0 约 8-10 DIP 磨砂半径
            ctx.PSSetShaderResources(0, Some(&[None]));
            ctx.UpdateSubresource(&self.blur_cb, 0, None, (&cb_h as *const BlurCB).cast(), 0, 0);
            ctx.OMSetRenderTargets(Some(&[Some(b.tmp_rtv.clone())]), None);
            ctx.PSSetShaderResources(0, Some(&[Some(b.frosted_srv.clone())]));
            ctx.Draw(3, 0);

            ctx.PSSetShaderResources(0, Some(&[None]));
            ctx.UpdateSubresource(&self.blur_cb, 0, None, (&cb_v as *const BlurCB).cast(), 0, 0);
            ctx.OMSetRenderTargets(Some(&[Some(b.frosted_rtv.clone())]), None);
            ctx.PSSetShaderResources(0, Some(&[Some(b.tmp_srv.clone())]));
            ctx.Draw(3, 0);

            ctx.PSSetShaderResources(0, Some(&[None]));
            ctx.OMSetRenderTargets(None, None);
            Ok(())
        }
    }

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

unsafe fn create_tex2d(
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

fn grab_screen_strip_bgra(x: i32, y: i32, w: u32, h: u32) -> Option<Vec<u8>> {
    // SAFETY: 全部 GDI 句柄由 RAII Guard 托管并在 SelectObject 恢复后成对释放。
    unsafe {
        let screen_dc = ScreenDcGuard(GetDC(None));
        if screen_dc.0.is_invalid() {
            return None;
        }
        let mem_dc = MemDcGuard(CreateCompatibleDC(screen_dc.0));
        if mem_dc.0.is_invalid() {
            return None;
        }
        let bmp = BitmapGuard(CreateCompatibleBitmap(screen_dc.0, w as i32, h as i32));
        if bmp.0.is_invalid() {
            return None;
        }
        let old = SelectObject(mem_dc.0, HGDIOBJ(bmp.0.0));
        let ok = BitBlt(mem_dc.0, 0, 0, w as i32, h as i32, screen_dc.0, x, y, SRCCOPY).is_ok();
        let _ = SelectObject(mem_dc.0, old);
        if !ok {
            return None;
        }

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let lines = GetDIBits(
            screen_dc.0,
            bmp.0,
            0,
            h,
            Some(buf.as_mut_ptr().cast()),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        if lines == 0 {
            return None;
        }
        // 确保不透明背景 alpha=255
        for px in buf.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        Some(buf)
    }
}
