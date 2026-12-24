use engine_core::Vec3;
use std::f32::consts::{PI, TAU};

/// Same fields as `engine_render::mesh::Vertex`.
#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

#[derive(Clone, Debug, Default)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl MeshData {
    fn push(&mut self, p: Vec3, n: Vec3, uv: [f32; 2]) -> u32 {
        self.vertices.push(Vertex { position: [p.x, p.y, p.z], normal: [n.x, n.y, n.z], uv });
        self.vertices.len() as u32 - 1
    }
}

/// Box whose faces (+X, -X, +Y, -Y, +Z, -Z) each use one sixth of the U range,
/// so `texture::atlas` gives every face its own colour.
pub fn cuboid(half: Vec3) -> MeshData {
    let v = Vec3::new;
    let (x, y, z) = (v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0), v(0.0, 0.0, 1.0));
    let faces = [
        (x, z * -1.0, y),
        (x * -1.0, z, y),
        (y, x, z * -1.0),
        (y * -1.0, x, z),
        (z, x, y),
        (z * -1.0, x * -1.0, y),
    ];
    let mut m = MeshData::default();
    for (f, (n, a, b)) in faces.into_iter().enumerate() {
        let first = m.vertices.len() as u32;
        for (s, t) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = n + a * s + b * t;
            let p = v(p.x * half.x, p.y * half.y, p.z * half.z);
            // Stay inside the cell so filtering does not bleed between faces.
            let u = (f as f32 + 0.5 + s * 0.45) / 6.0;
            m.push(p, n, [u, 0.5 + t * 0.5]);
        }
        m.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }
    m
}

/// Box with rounded edges and corners; every face shows the whole texture.
pub fn rounded_box(half: Vec3, radius: f32, segments: u32) -> MeshData {
    let radius = radius.min(half.x.min(half.y).min(half.z) * 0.999).max(1e-4);
    let segments = segments.max(1);
    let inner = Vec3::new(half.x - radius, half.y - radius, half.z - radius);
    // Coordinates along one axis in -1..=1, evenly spaced in angle over the bevels.
    let line = |h: f32| -> Vec<f32> {
        let low: Vec<f32> = (0..=segments)
            .map(|k| {
                let a = (segments - k) as f32 / segments as f32 * PI * 0.25;
                -(h - radius) - radius * a.tan()
            })
            .collect();
        let high: Vec<f32> = low.iter().rev().map(|c| -c).collect();
        low.into_iter().chain(high).map(|c| c / h).collect()
    };
    let v = Vec3::new;
    let (x, y, z) = (v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0), v(0.0, 0.0, 1.0));
    let faces = [
        (x, z * -1.0, y),
        (x * -1.0, z, y),
        (y, x, z * -1.0),
        (y * -1.0, x, z),
        (z, x, y),
        (z * -1.0, x * -1.0, y),
    ];
    let extent = |axis: Vec3| (axis.x * half.x).abs() + (axis.y * half.y).abs() + (axis.z * half.z).abs();
    let mut m = MeshData::default();
    for (n, a, b) in faces {
        let (across, up) = (line(extent(a)), line(extent(b)));
        let mut face = MeshData::default();
        for &t in &up {
            for &s in &across {
                let p = n + a * s + b * t;
                let p = v(p.x * half.x, p.y * half.y, p.z * half.z);
                let core = v(
                    p.x.clamp(-inner.x, inner.x),
                    p.y.clamp(-inner.y, inner.y),
                    p.z.clamp(-inner.z, inner.z),
                );
                let normal = (p - core).normalized();
                face.push(core + normal * radius, normal, [(s + 1.0) * 0.5, (1.0 - t) * 0.5]);
            }
        }
        grid(&mut face, up.len() as u32 - 1, across.len() as u32 - 1, true);
        let first = m.vertices.len() as u32;
        m.vertices.extend(face.vertices);
        m.indices.extend(face.indices.iter().map(|i| first + i));
    }
    m
}

/// Surface of revolution around Y from `(radius, height)` points.
/// Bottom-to-top profiles face outward, top-to-bottom ones face inward.
/// Repeat a point to get a hard edge there.
pub fn lathe(profile: &[(f32, f32)], slices: u32) -> MeshData {
    let slices = slices.max(3);
    let mut m = MeshData::default();
    if profile.len() < 2 {
        return m;
    }
    let normal = |i: usize, j: usize| {
        let (dr, dy) = (profile[j].0 - profile[i].0, profile[j].1 - profile[i].1);
        let length = (dr * dr + dy * dy).sqrt();
        if length > 1e-6 {
            (dy / length, -dr / length)
        } else {
            (0.0, 0.0)
        }
    };
    let last = profile.len() - 1;
    for (i, &(r, y)) in profile.iter().enumerate() {
        let before = if i > 0 { normal(i - 1, i) } else { (0.0, 0.0) };
        let after = if i < last { normal(i, i + 1) } else { (0.0, 0.0) };
        let (nr, ny) = (before.0 + after.0, before.1 + after.1);
        let length = (nr * nr + ny * ny).sqrt().max(1e-6);
        let (nr, ny) = (nr / length, ny / length);
        for j in 0..=slices {
            let u = j as f32 / slices as f32;
            let (s, c) = (u * TAU).sin_cos();
            let v = 0.01 + 0.98 * i as f32 / last as f32;
            m.push(Vec3::new(c * r, y, s * r), Vec3::new(c * nr, ny, s * nr), [u, v]);
        }
    }
    grid(&mut m, last as u32, slices, false);
    m
}

/// Join a `(rows + 1) x (columns + 1)` vertex grid into quads.
fn grid(m: &mut MeshData, rows: u32, columns: u32, flip: bool) {
    for i in 0..rows {
        for j in 0..columns {
            let a = i * (columns + 1) + j;
            let (b, d) = (a + columns + 1, a + 1);
            let c = b + 1;
            if flip {
                m.indices.extend([a, d, c, a, c, b]);
            } else {
                m.indices.extend([a, b, c, a, c, d]);
            }
        }
    }
}

pub fn sphere(radius: f32, stacks: u32, slices: u32) -> MeshData {
    let (stacks, slices) = (stacks.max(3), slices.max(3));
    let mut m = MeshData::default();
    for i in 0..=stacks {
        let v = i as f32 / stacks as f32;
        for j in 0..=slices {
            let u = j as f32 / slices as f32;
            let (st, ct) = (v * PI).sin_cos();
            let (sp, cp) = (u * TAU).sin_cos();
            let n = Vec3::new(st * cp, ct, st * sp);
            m.push(n * radius, n, [u, v]);
        }
    }
    grid(&mut m, stacks, slices, true);
    m
}

/// Ring around Y: `major` to the tube's centre, `minor` the tube radius.
pub fn torus(major: f32, minor: f32, sides: u32, segments: u32) -> MeshData {
    let (sides, segments) = (sides.max(3), segments.max(3));
    let mut m = MeshData::default();
    for i in 0..=sides {
        let v = i as f32 / sides as f32;
        for j in 0..=segments {
            let u = j as f32 / segments as f32;
            let (st, ct) = (v * TAU).sin_cos();
            let (sp, cp) = (u * TAU).sin_cos();
            let n = Vec3::new(ct * cp, st, ct * sp);
            let centre = Vec3::new(cp * major, 0.0, sp * major);
            m.push(centre + n * minor, n, [u, v]);
        }
    }
    grid(&mut m, sides, segments, false);
    m
}

/// Flat-shaded eight-sided cut gem of girdle radius `size`.
pub fn gem(size: f32) -> MeshData {
    let ring = |r: f32, y: f32, k: u32| {
        let (s, c) = (k as f32 / 8.0 * TAU).sin_cos();
        Vec3::new(c * r, y, s * r) * size
    };
    let top = Vec3::new(0.0, 0.45 * size, 0.0);
    let tip = Vec3::new(0.0, -0.8 * size, 0.0);
    let mut m = MeshData::default();
    for k in 0..8 {
        let (g0, g1) = (ring(1.0, 0.0, k), ring(1.0, 0.0, k + 1));
        let (t0, t1) = (ring(0.6, 0.45, k), ring(0.6, 0.45, k + 1));
        for mut t in [[top, t0, t1], [t0, g0, g1], [t0, g1, t1], [g0, tip, g1]] {
            let mut n = cross(t[1] - t[0], t[2] - t[0]).normalized();
            // The gem is convex around the origin, so this fixes the winding.
            if n.dot(t[0] + t[1] + t[2]) < 0.0 {
                t.swap(1, 2);
                n = n * -1.0;
            }
            for (p, uv) in t.into_iter().zip([[0.5, 0.0], [0.0, 1.0], [1.0, 1.0]]) {
                let index = m.push(p, n, uv);
                m.indices.push(index);
            }
        }
    }
    m
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(m: MeshData) {
        assert!(!m.indices.is_empty() && m.indices.len() % 3 == 0);
        let at = |a: [f32; 3]| Vec3::new(a[0], a[1], a[2]);
        for t in m.indices.chunks(3) {
            let v = [0, 1, 2].map(|k| m.vertices[t[k] as usize]);
            let face = cross(
                at(v[1].position) - at(v[0].position),
                at(v[2].position) - at(v[0].position),
            );
            // Triangles at a sphere's poles have no area.
            if face.length() > 1e-6 {
                assert!(v.iter().all(|x| face.dot(at(x.normal)) > 0.0), "inward triangle");
            }
            assert!(v.iter().all(|x| (at(x.normal).length() - 1.0).abs() < 1e-4));
        }
    }

    #[test]
    fn every_mesh_faces_outward() {
        check(cuboid(Vec3::new(1.0, 2.0, 0.5)));
        check(sphere(1.0, 12, 16));
        check(torus(1.0, 0.25, 10, 20));
        check(gem(0.3));
        check(rounded_box(Vec3::new(0.4, 0.3, 0.2), 0.08, 4));
        check(lathe(&[(0.0, 0.0), (1.0, 0.0), (1.0, 0.0), (1.0, 1.0), (1.0, 1.0), (0.0, 1.0)], 16));
    }
}
