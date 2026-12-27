//! Edge-aware à-trous denoiser guided by first-hit albedo, normal and the
//! measured per-pixel variance.
use engine_core::Vec3;

#[derive(Clone, Copy)]
pub(crate) struct Pixel {
    pub colour: Vec3,
    pub albedo: Vec3,
    /// Zero where no surface was hit.
    pub normal: Vec3,
    /// Variance of the mean luminance of `colour / albedo`.
    pub variance: f32,
}

pub(crate) fn luminance(c: Vec3) -> f32 {
    0.2126 * c.x + 0.7152 * c.y + 0.0722 * c.z
}

pub(crate) fn demodulate(c: Vec3, a: Vec3) -> Vec3 {
    Vec3::new(c.x / (a.x + 0.01), c.y / (a.y + 0.01), c.z / (a.z + 0.01))
}

fn modulate(c: Vec3, a: Vec3) -> Vec3 {
    Vec3::new(c.x * (a.x + 0.01), c.y * (a.y + 0.01), c.z * (a.z + 0.01))
}

/// Cut single pixels far brighter than all their neighbours ("sparkles").
fn clamp_fireflies(pixels: &mut [Pixel], width: usize) {
    let height = pixels.len() / width;
    let source: Vec<f32> = pixels.iter().map(|p| luminance(p.colour)).collect();
    for y in 1..height.saturating_sub(1) {
        for x in 1..width.saturating_sub(1) {
            let i = y * width + x;
            let (mut first, mut second) = (0.0f32, 0.0f32);
            for j in [i - width - 1, i - width, i - width + 1, i - 1, i + 1, i + width - 1, i + width, i + width + 1] {
                if source[j] > first {
                    second = first;
                    first = source[j];
                } else if source[j] > second {
                    second = source[j];
                }
            }
            if source[i] > second && source[i] > 1e-4 {
                pixels[i].colour = pixels[i].colour * (second / source[i]);
            }
        }
    }
}

/// `level` is 1 (light), 2 (medium) or 3 (strong). There is no off.
pub(crate) fn denoise(pixels: &mut [Pixel], width: usize, threads: usize, level: u8) {
    let height = pixels.len() / width;
    let (passes, strength) = match level {
        0 | 1 => (3, 2.0),
        2 => (5, 3.0),
        _ => (5, 6.0),
    };
    for p in pixels.iter_mut() {
        p.colour = demodulate(p.colour, p.albedo);
    }
    if level >= 2 {
        clamp_fireflies(pixels, width);
    }
    let mut source = pixels.to_vec();
    let rows = height.div_ceil(threads).max(1);
    for pass in 0..passes {
        let step = 1isize << pass;
        std::thread::scope(|scope| {
            for (chunk, out) in pixels.chunks_mut(rows * width).enumerate() {
                let source = &source;
                scope.spawn(move || {
                    for (i, out) in out.iter_mut().enumerate() {
                        let index = chunk * rows * width + i;
                        *out = filter(source, width, height, index % width, index / width, step, strength);
                    }
                });
            }
        });
        source.copy_from_slice(pixels);
    }
    for p in pixels.iter_mut() {
        p.colour = modulate(p.colour, p.albedo);
    }
}

fn filter(source: &[Pixel], width: usize, height: usize, x: usize, y: usize, step: isize, strength: f32) -> Pixel {
    const KERNEL: [f32; 3] = [0.375, 0.25, 0.0625];
    let at = |x: isize, y: isize| &source[y.clamp(0, height as isize - 1) as usize * width + x.clamp(0, width as isize - 1) as usize];
    let (x, y) = (x as isize, y as isize);
    let centre = *at(x, y);
    // A single pixel's variance estimate is itself noisy: blur it first.
    let mut variance = 0.0;
    for dy in -1..=1isize {
        for dx in -1..=1isize {
            variance += at(x + dx, y + dy).variance * (0.25 / (1 << (dx.abs() + dy.abs())) as f32);
        }
    }
    let tolerance = strength * variance.sqrt() + 1e-3;
    let lum = luminance(centre.colour);
    let flat = centre.normal.dot(centre.normal) < 0.25;
    let (mut colour, mut spread, mut total) = (Vec3::ZERO, 0.0, 0.0);
    for dy in -2..=2isize {
        for dx in -2..=2isize {
            let (qx, qy) = (x + dx * step, y + dy * step);
            if qx < 0 || qy < 0 || qx >= width as isize || qy >= height as isize {
                continue;
            }
            let q = at(qx, qy);
            let normal = if flat {
                if q.normal.dot(q.normal) < 0.25 { 1.0 } else { 0.0 }
            } else {
                centre.normal.normalized().dot(q.normal.normalized()).max(0.0).powi(64)
            };
            let da = centre.albedo - q.albedo;
            let edge = (lum - luminance(q.colour)).abs() / tolerance + da.dot(da) * 100.0;
            let w = KERNEL[dx.unsigned_abs()] * KERNEL[dy.unsigned_abs()] * normal * (-edge).exp();
            colour += q.colour * w;
            spread += q.variance * w * w;
            total += w;
        }
    }
    if total <= 0.0 {
        return centre;
    }
    Pixel { colour: colour * (1.0 / total), variance: spread / (total * total), ..centre }
}
