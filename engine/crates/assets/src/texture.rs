//! Tileable RGBA8 textures generated from seeded noise.

#[derive(Clone, Debug, PartialEq)]
pub struct TextureData {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub type Rgb = [u8; 3];

fn hash(x: u32, y: u32, seed: u32) -> f32 {
    let mut h = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263) ^ seed.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}

/// Smooth noise in 0..=1 that repeats every `nx` by `ny` cells.
fn noise(u: f32, v: f32, nx: u32, ny: u32, seed: u32) -> f32 {
    let (x, y) = (u * nx as f32, v * ny as f32);
    let (ix, iy) = (x as u32, y as u32);
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (fx, fy) = (ease(x.fract()), ease(y.fract()));
    let at = |i: u32, j: u32| hash(i % nx, j % ny, seed);
    let low = at(ix, iy) + (at(ix + 1, iy) - at(ix, iy)) * fx;
    let high = at(ix, iy + 1) + (at(ix + 1, iy + 1) - at(ix, iy + 1)) * fx;
    low + (high - low) * fy
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|k| (a[k] as f32 + (b[k] as f32 - a[k] as f32) * t).round() as u8)
}

fn paint(size: u32, colour: impl Fn(f32, f32) -> Rgb) -> TextureData {
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let [r, g, b] = colour(x as f32 / size as f32, y as f32 / size as f32);
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
    }
    TextureData { width: size, height: size, rgba }
}

/// Six colour cells in a row, for `mesh::cuboid`.
pub fn atlas(faces: [Rgb; 6]) -> TextureData {
    let rgba = faces.iter().flat_map(|c| [c[0], c[1], c[2], 255]).collect();
    TextureData { width: 6, height: 1, rgba }
}

pub fn grass(size: u32) -> TextureData {
    paint(size, |u, v| {
        let t = noise(u, v, 8, 8, 1) * 0.6 + noise(u, v, 48, 48, 2) * 0.4;
        mix([46, 92, 34], [124, 178, 66], t)
    })
}

pub fn dirt(size: u32) -> TextureData {
    paint(size, |u, v| {
        let t = noise(u, v, 6, 6, 3) * 0.7 + noise(u, v, 40, 40, 4) * 0.3;
        mix([82, 55, 34], [150, 110, 72], t)
    })
}

pub fn wood(size: u32) -> TextureData {
    paint(size, |u, v| grain(u, v, 5))
}

/// Floor boards: four planks across U with their own tone and thin seams.
pub fn planks(size: u32) -> TextureData {
    paint(size, |u, v| {
        let plank = (u * 4.0) as u32 % 4;
        let base = grain(u, (v + hash(plank, 0, 20)).fract(), 21 + plank);
        let tone = 0.82 + 0.3 * hash(plank, 1, 22);
        let edge = (u * 4.0).fract().min(1.0 - (u * 4.0).fract());
        let seam = if edge < 0.012 { 0.45 } else { 1.0 };
        base.map(|c| (c as f32 * tone * seam).min(255.0) as u8)
    })
}

/// Soft growth lines running along V, without hard edges.
fn grain(u: f32, v: f32, seed: u32) -> Rgb {
    let warp = noise(u, v, 3, 3, seed) * 1.6 + noise(u, v, 8, 2, seed + 1) * 0.5;
    let line = 0.5 + 0.5 * ((u * 14.0 + warp) * std::f32::consts::TAU).sin();
    let fibre = noise(u, v, 96, 6, seed + 2);
    let patch = noise(u, v, 4, 3, seed + 3);
    mix([104, 63, 34], [172, 118, 70], line * line * 0.3 + fibre * 0.3 + patch * 0.4)
}

/// Vertical blend from `bottom` (V = 0) to `top` (V = 1), for backdrops.
pub fn gradient(bottom: Rgb, top: Rgb) -> TextureData {
    let rgba = (0..64u32)
        .flat_map(|y| {
            let [r, g, b] = mix(bottom, top, y as f32 / 63.0);
            [r, g, b, 255, r, g, b, 255]
        })
        .collect();
    TextureData { width: 2, height: 64, rgba }
}

/// Cream hide with dark patches.
pub fn cow(size: u32) -> TextureData {
    paint(size, |u, v| {
        let t = noise(u, v, 4, 4, 7) * 0.8 + noise(u, v, 16, 16, 8) * 0.2;
        mix([236, 232, 222], [38, 32, 30], (t - 0.55) * 20.0)
    })
}

/// Brushed streaks; tint it with a material colour.
pub fn metal(size: u32) -> TextureData {
    paint(size, |u, v| mix([170, 170, 176], [225, 225, 230], noise(u, v, 4, 96, 9)))
}

pub fn gold(size: u32) -> TextureData {
    paint(size, |u, v| {
        let t = noise(u, v, 5, 5, 10) * 0.5 + noise(u, v, 4, 80, 11) * 0.5;
        mix([196, 150, 52], [255, 219, 120], t)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textures_are_full_size_and_repeatable() {
        for f in [grass, dirt, wood, planks, cow, metal, gold] {
            let t = f(64);
            assert_eq!(t.rgba.len(), 64 * 64 * 4);
            assert_eq!(t, f(64));
            assert!(t.rgba.chunks(4).any(|p| p != &t.rgba[..4]), "flat texture");
        }
        assert_eq!(atlas([[1, 2, 3]; 6]).rgba.len(), 24);
    }
}
