//! Runtime rendering quality presets and CPU-side pass timing helpers.
//!
//! The renderer keeps these values backend-neutral so the Android GLES backend
//! and the video path can select the same quality policy.
//!
//! `render_scale` is ignored with MSAA: GLES cannot scale while resolving.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QualityPreset {
    Low,
    Medium,
    High,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderQuality {
    pub render_scale: f32,
    pub shadow_map_size: u32,
    pub msaa_samples: u8,
    pub anisotropy: f32,
    pub ssao_strength: f32,
    pub bloom_threshold: f32,
}

impl RenderQuality {
    pub const fn low() -> Self {
        Self { render_scale: 0.70, shadow_map_size: 512, msaa_samples: 0, anisotropy: 1.0, ssao_strength: 0.0, bloom_threshold: 1.2 }
    }
    pub const fn medium() -> Self {
        Self { render_scale: 0.85, shadow_map_size: 768, msaa_samples: 2, anisotropy: 2.0, ssao_strength: 0.18, bloom_threshold: 1.1 }
    }
    pub const fn high() -> Self {
        Self { render_scale: 1.0, shadow_map_size: 1024, msaa_samples: 4, anisotropy: 4.0, ssao_strength: 0.28, bloom_threshold: 1.0 }
    }
    pub const fn preset(preset: QualityPreset) -> Self {
        match preset { QualityPreset::Low => Self::low(), QualityPreset::Medium => Self::medium(), QualityPreset::High => Self::high() }
    }
    pub fn sanitized(mut self) -> Self {
        self.render_scale = self.render_scale.clamp(0.5, 1.0);
        self.shadow_map_size = self.shadow_map_size.clamp(256, 2048).next_power_of_two();
        self.msaa_samples = match self.msaa_samples { 0 | 2 | 4 => self.msaa_samples, _ => 4 };
        self.anisotropy = self.anisotropy.clamp(1.0, 16.0);
        self.ssao_strength = self.ssao_strength.clamp(0.0, 1.0);
        self.bloom_threshold = self.bloom_threshold.max(0.0);
        self
    }
    pub fn dimensions(self, width: u32, height: u32) -> (u32, u32) {
        let q = self.sanitized();
        (((width as f32 * q.render_scale).round() as u32).max(1), ((height as f32 * q.render_scale).round() as u32).max(1))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PassTimings {
    pub shadow_us: u64,
    pub opaque_us: u64,
    pub resolve_us: u64,
    pub readback_us: u64,
}
impl PassTimings {
    pub const fn total_us(self) -> u64 { self.shadow_us + self.opaque_us + self.resolve_us + self.readback_us }
    pub const fn frame_ms(self) -> f32 { self.total_us() as f32 / 1000.0 }
    pub const fn fps(self) -> f32 { let ms = self.frame_ms(); if ms > 0.0 { 1000.0 / ms } else { 0.0 } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presets_are_sane_for_gles3() {
        for preset in [QualityPreset::Low, QualityPreset::Medium, QualityPreset::High] {
            let q = RenderQuality::preset(preset).sanitized();
            assert!((0.5..=1.0).contains(&q.render_scale));
            assert!(q.shadow_map_size.is_power_of_two());
            assert!(matches!(q.msaa_samples, 0 | 2 | 4));
        }
    }
    #[test]
    fn invalid_values_are_clamped() {
        let q = RenderQuality { render_scale: 4.0, shadow_map_size: 17, msaa_samples: 8, anisotropy: 99.0, ssao_strength: -1.0, bloom_threshold: -2.0 }.sanitized();
        assert_eq!(q.render_scale, 1.0); assert_eq!(q.shadow_map_size, 256); assert_eq!(q.msaa_samples, 4);
        assert_eq!(q.anisotropy, 16.0); assert_eq!(q.ssao_strength, 0.0); assert_eq!(q.bloom_threshold, 0.0);
    }
    #[test]
    fn timing_converts_to_fps() {
        let t = PassTimings { shadow_us: 5_000, opaque_us: 10_000, resolve_us: 5_000, readback_us: 0 };
        assert_eq!(t.total_us(), 20_000); assert_eq!(t.frame_ms(), 20.0); assert_eq!(t.fps(), 50.0);
    }
}
