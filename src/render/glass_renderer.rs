/*
 * Qyin Liquid Glass 2.0.0 — Native Direct3D 11 Real-Refraction Renderer
 * Ported from Qyin24/qyin-liquid-glass (GlassShader.java / optics.js)
 * Copyright (c) 2026 Qyin24 | SPDX-License-Identifier: MIT
 */

// 原路径对外 API 兼容门面；实现位于 `render::glass` 子模块。
pub use crate::render::glass::{clamp_capture_size_px, GlassLensDraw, QyinGlassRenderer};
