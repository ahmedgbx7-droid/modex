//! The smooth, displace and decimate modifiers.
use crate::Mesh;
use engine_core::{cross, Vec3};
use std::collections::{BTreeMap, BTreeSet};

/// Repeatable value in -1..1 for a lattice point.
fn lattice(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(0x8da6_b343)
        .wrapping_add((y as u32).wrapping_mul(0xd816_3841))
        .wrapping_add((z as u32).wrapping_mul(0xcb1a_b31f));
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h >> 8) as f32 / 8_388_607.5 - 1.0
}

/// Smooth value noise in -1..1.
fn noise(p: Vec3) -> f32 {
    let (x, y, z) = (p.x.floor(), p.y.floor(), p.z.floor());
    let fade = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v, w) = (fade(p.x - x), fade(p.y - y), fade(p.z - z));
    let (x, y, z) = (x as i32, y as i32, z as i32);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let row = |dy: i32, dz: i32| mix(lattice(x, y + dy, z + dz), lattice(x + 1, y + dy, z + dz), u);
    mix(mix(row(0, 0), row(1, 0), v), mix(row(0, 1), row(1, 1), v), w)
}

impl Mesh {
    /// Move each vertex `factor` of the way to the average of its neighbours,
    /// `iterations` times. Open borders only follow the border.
    pub fn smooth(&self, factor: f32, iterations: u32) -> Self {
        let mut uses: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        for face in &self.faces {
            for (i, &a) in face.iter().enumerate() {
                let b = face[(i + 1) % face.len()];
                *uses.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        let mut near = vec![(Vec::new(), Vec::new()); self.vertices.len()];
        for (&(a, b), &n) in &uses {
            for (v, other) in [(a, b), (b, a)] {
                let (all, border) = &mut near[v as usize];
                all.push(other);
                if n == 1 {
                    border.push(other);
                }
            }
        }
        let mut out = self.clone();
        for _ in 0..iterations.min(100) {
            let old = out.vertices.clone();
            for (p, (all, border)) in out.vertices.iter_mut().zip(&near) {
                let ring = if border.is_empty() { all } else { border };
                if ring.is_empty() {
                    continue;
                }
                let sum = ring.iter().fold(Vec3::ZERO, |s, &i| s + old[i as usize]);
                *p = *p + (sum * (1.0 / ring.len() as f32) - *p) * factor;
            }
        }
        out
    }

    /// Push vertices along their normals by up to `strength`, following noise
    /// of frequency `scale`. A `scale` of zero moves them all by `strength`.
    pub fn displace(&self, strength: f32, scale: f32) -> Self {
        let mut normals = vec![Vec3::ZERO; self.vertices.len()];
        for face in &self.faces {
            let n = self.area_normal(face);
            for &i in face {
                normals[i as usize] += n;
            }
        }
        let mut out = self.clone();
        for (p, n) in out.vertices.iter_mut().zip(normals) {
            let height = if scale == 0.0 { 1.0 } else { noise(*p * scale) };
            *p = *p + n.normalized() * (strength * height);
        }
        out
    }

    /// Collapse short edges until about `ratio` of the triangles are left. The
    /// result is triangles without UVs. Open borders are not moved.
    pub fn decimate(&self, ratio: f32) -> Self {
        if ratio >= 1.0 {
            return self.clone();
        }
        let mut vertices = self.vertices.clone();
        let mut tris: Vec<[u32; 3]> = self
            .faces
            .iter()
            .flat_map(|f| self.triangles(f).into_iter().map(move |t| t.map(|c| f[c])))
            .collect();
        let target = (tris.len() as f32 * ratio.max(0.0)).ceil() as usize;
        while tris.len() > target {
            let mut uses: BTreeMap<(u32, u32), u32> = BTreeMap::new();
            let mut around = vec![Vec::new(); vertices.len()];
            let mut near = vec![BTreeSet::new(); vertices.len()];
            for (t, tri) in tris.iter().enumerate() {
                for i in 0..3 {
                    let (a, b) = (tri[i], tri[(i + 1) % 3]);
                    *uses.entry((a.min(b), a.max(b))).or_default() += 1;
                    around[a as usize].push(t);
                    near[a as usize].insert(b);
                    near[b as usize].insert(a);
                }
            }
            let mut fixed = vec![false; vertices.len()];
            for (&(a, b), &n) in &uses {
                if n != 2 {
                    fixed[a as usize] = true;
                    fixed[b as usize] = true;
                }
            }
            let length = |e: &(u32, u32)| (vertices[e.0 as usize] - vertices[e.1 as usize]).length();
            let mut edges: Vec<(u32, u32)> = uses.keys().copied().collect();
            edges.sort_by(|x, y| length(x).total_cmp(&length(y)).then(x.cmp(y)));
            let mut dead = vec![false; tris.len()];
            let mut left = tris.len();
            for (a, b) in edges {
                let (i, j) = (a as usize, b as usize);
                if left <= target || fixed[i] || fixed[j] {
                    continue;
                }
                // Keeps the surface manifold: only the two wings are shared.
                let common: Vec<u32> = near[i].intersection(&near[j]).copied().collect();
                if common.len() != 2 || common.iter().any(|&c| near[c as usize].len() <= 3) {
                    continue;
                }
                let middle = (vertices[i] + vertices[j]) * 0.5;
                let flips = around[i].iter().chain(&around[j]).any(|&t| {
                    let tri = tris[t];
                    if tri.contains(&a) && tri.contains(&b) {
                        return false;
                    }
                    let normal = |p: [Vec3; 3]| cross(p[1] - p[0], p[2] - p[0]);
                    let old = tri.map(|v| vertices[v as usize]);
                    let new = tri.map(|v| if v == a || v == b { middle } else { vertices[v as usize] });
                    normal(old).dot(normal(new)) <= 0.0
                });
                if flips {
                    continue;
                }
                vertices[i] = middle;
                for &t in &around[j] {
                    if tris[t].contains(&a) {
                        dead[t] = true;
                        left -= 1;
                    } else {
                        tris[t] = tris[t].map(|v| if v == b { a } else { v });
                    }
                }
                // Leave this neighbourhood alone until the next pass.
                for v in near[i].iter().chain(&near[j]) {
                    fixed[*v as usize] = true;
                }
            }
            if left == tris.len() {
                break;
            }
            let mut index = 0;
            tris.retain(|_| {
                index += 1;
                !dead[index - 1]
            });
        }
        let faces = tris.iter().map(|t| t.to_vec()).collect();
        let mut out = Self { vertices, faces, uvs: Vec::new() };
        // Drops the vertices no triangle uses any more.
        out.merge_by_distance(0.0);
        out
    }
}
