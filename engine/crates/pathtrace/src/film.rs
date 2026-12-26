//! Linear HDR image and the ways to turn it into a file.
use engine_core::Vec3;

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Tonemap {
    /// ACES-like curve.
    #[default]
    Filmic,
    /// Minimal AgX fit: bright colours roll off towards white.
    Agx,
}

pub struct Film {
    pub width: u32,
    pub height: u32,
    /// Linear radiance, top row first.
    pub pixels: Vec<Vec3>,
    pub rays: u64,
    /// Samples taken over all pixels.
    pub samples: u64,
}

fn filmic(c: f32) -> f32 {
    let c = (c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14);
    c.clamp(0.0, 1.0).powf(1.0 / 2.2)
}

fn agx(c: Vec3) -> [f32; 3] {
    let inset = [
        0.842479 * c.x + 0.078434 * c.y + 0.079224 * c.z,
        0.042328 * c.x + 0.878469 * c.y + 0.079166 * c.z,
        0.042376 * c.x + 0.078434 * c.y + 0.879143 * c.z,
    ];
    let [r, g, b] = inset.map(|v| {
        let x = (v.max(1e-10).log2().clamp(-12.47393, 4.026069) + 12.47393) / 16.5;
        let x2 = x * x;
        let x4 = x2 * x2;
        15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232
    });
    [
        1.196879 * r - 0.098021 * g - 0.099030 * b,
        -0.052897 * r + 1.151903 * g - 0.098961 * b,
        -0.052972 * r - 0.098043 * g + 1.151074 * b,
    ]
    .map(|v| v.clamp(0.0, 1.0))
}

impl Film {
    /// Display-ready RGB8.
    pub fn to_rgb8(&self, tonemap: Tonemap) -> Vec<u8> {
        self.pixels
            .iter()
            .flat_map(|&c| match tonemap {
                Tonemap::Filmic => [c.x, c.y, c.z].map(filmic),
                Tonemap::Agx => agx(c),
            })
            .map(|v| (v * 255.0 + 0.5) as u8)
            .collect()
    }

    /// Radiance `.hdr` (flat RGBE), keeping the full range.
    pub fn to_hdr(&self) -> Vec<u8> {
        let mut file = format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y {} +X {}\n", self.height, self.width).into_bytes();
        for c in &self.pixels {
            let top = c.x.max(c.y).max(c.z);
            if top < 1e-32 {
                file.extend_from_slice(&[0; 4]);
                continue;
            }
            // top = m * 2^e with m in 0.5..1
            let e = top.log2().floor() as i32 + 1;
            let k = 256.0 / 2.0f32.powi(e);
            let byte = |v: f32| (v * k).clamp(0.0, 255.0) as u8;
            file.extend_from_slice(&[byte(c.x), byte(c.y), byte(c.z), (e + 128) as u8]);
        }
        file
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn film(pixels: Vec<Vec3>) -> Film {
        Film { width: pixels.len() as u32, height: 1, pixels, rays: 0, samples: 0 }
    }

    #[test]
    fn agx_rises_with_brightness_from_black() {
        let grey = |v: f32| film(vec![Vec3::new(v, v, v)]).to_rgb8(Tonemap::Agx)[0];
        assert!(grey(0.0) < 3);
        assert!(grey(0.18) > 90 && grey(0.18) < 160);
        assert!(grey(1.0) > grey(0.18) && grey(8.0) > grey(1.0));
    }

    #[test]
    fn hdr_keeps_values_above_one() {
        let file = film(vec![Vec3::new(8.0, 2.0, 0.0)]).to_hdr();
        let p = &file[file.len() - 4..];
        let k = 2.0f32.powi(p[3] as i32 - 136);
        assert!((p[0] as f32 * k - 8.0).abs() < 0.1 && (p[1] as f32 * k - 2.0).abs() < 0.1);
    }
}
