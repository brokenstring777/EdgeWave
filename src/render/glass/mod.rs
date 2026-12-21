/*
 * Qyin Liquid Glass 2.0.0 — Native Direct3D 11 Real-Refraction Renderer
 * Ported from Qyin24/qyin-liquid-glass (GlassShader.java / optics.js)
 * Copyright (c) 2026 Qyin24 | SPDX-License-Identifier: MIT
 */

mod capture;
mod pipeline;
mod shaders;

pub use capture::downsample_bgra_64x36;
pub use pipeline::{GlassLensDraw, QyinGlassRenderer};
