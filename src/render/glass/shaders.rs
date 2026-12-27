/*
 * Qyin Liquid Glass 2.0.0 — Native Direct3D 11 Real-Refraction Renderer
 * Ported from Qyin24/qyin-liquid-glass (GlassShader.java / optics.js)
 * Copyright (c) 2026 Qyin24 | SPDX-License-Identifier: MIT
 */

pub(super) const FULLSCREEN_VS_HLSL: &str = r#"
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

pub(super) const BLUR_PS_HLSL: &str = r#"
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
pub(super) const QYIN_GLASS_PS_HLSL: &str = r#"
Texture2D sceneTex       : register(t0);
Texture2D frostedTex     : register(t1);
Texture2D prevSceneTex   : register(t2);
Texture2D prevFrostedTex : register(t3);
SamplerState linSamp     : register(s0);

cbuffer GlassCB : register(b0) {
    float4 box;           // cx_dip, cy_dip, half_w_dip, half_h_dip
    float4 stretchLight;  // sx, sy, light_x, light_y
    float4 atlasPanel;    // backdrop_w_dip, backdrop_h_dip, backdrop_origin_x_dip, opacity_mul
    float4 params0;       // kind, power, pulse, pixel
    float4 params1;       // bend, focus, finish, thickness
    float4 params2;       // frost, coat, darkInk, corner_override
    float4 viewportDpi;   // panel_w_dip, panel_h_dip, dpi_scale, panel_alpha
    float4 crossfade;     // backdrop_blend [0..1], 0, 0, 0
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
    float2 cUv = clamp(uv, float2(0.001, 0.001), float2(0.999, 0.999));
    float3 curr = sceneTex.SampleLevel(linSamp, cUv, 0.0).rgb;
    [branch]
    if (crossfade.x >= 0.999) {
        return curr;
    }
    float3 prev = prevSceneTex.SampleLevel(linSamp, cUv, 0.0).rgb;
    return lerp(prev, curr, saturate(crossfade.x));
}

float3 sampleFrosted(float2 uv) {
    float2 cUv = clamp(uv, float2(0.001, 0.001), float2(0.999, 0.999));
    float3 curr = frostedTex.SampleLevel(linSamp, cUv, 0.0).rgb;
    [branch]
    if (crossfade.x >= 0.999) {
        return curr;
    }
    float3 prev = prevFrostedTex.SampleLevel(linSamp, cUv, 0.0).rgb;
    return lerp(prev, curr, saturate(crossfade.x));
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
    c *= 1.0 - bright * lerp(button ? 0.44 : 0.48, 0.055, darkInk);
    float darkBg = 1.0 - smoothstep(0.04, 0.32, dot(c, LUMA));
    c = lerp(c, float3(1.0, 1.0, 1.0), darkBg * 0.24 * darkInk);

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
