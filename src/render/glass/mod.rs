/*
 * Qyin Liquid Glass 2.0.0 — Native Direct3D 11 Real-Refraction Renderer
 * Ported from Qyin24/qyin-liquid-glass (GlassShader.java / optics.js)
 * Copyright (c) 2026 Qyin24 | SPDX-License-Identifier: MIT
 */

mod capture;
mod d3d_helpers;
mod pipeline;
mod shaders;

#[cfg(test)]
mod tests;

pub use capture::clamp_capture_size_px;
pub use pipeline::{GlassLensDraw, QyinGlassRenderer};
