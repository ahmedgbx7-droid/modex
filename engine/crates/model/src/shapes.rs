//! Editable primitives, spin (lathe) and solidify.
use crate::Mesh;
use engine_core::Vec3;
use std::collections::HashSet;
use std::f32::consts::{PI, TAU};

/// Radii at or below this collapse to a single pole vertex.
const POLE: f32 = 1e-6;

impl Mesh {
    /// Revolve `(radius, height)` points around Y. Bottom-to-top profiles face outward.
    /// A point with zero radius becomes one pole, so a profile from axis to axis is closed.
    pub fn spin(profile: &[(f32, f32)], slices: u32) -> Self {
        let slices = slices.max(3);
        let mut out = Self::default();
        let rings: Vec<Vec<u32>> = profile
            .iter()
            .map(|&(r, y)| {
                let first = out.vertices.len() as u32;
                if r.abs() <= POLE {
                    out.vertices.push(Vec3::new(0.0, y, 0.0));
                    return vec![first; slices as usize];
                }
                for j in 0..slices {
                    let (s, c) = (j as f32 / slices as f32 * TAU).sin_cos();
                    out.vertices.push(Vec3::new(c * r, y, s * r));
                }
                (first..first + slices).collect()
            })
            .collect();
        for pair in rings.windows(2) {
            let (low, high) = (&pair[0], &pair[1]);
            for j in 0..slices as usize {
                let k = (j + 1) % slices as usize;
                let mut face = vec![low[j], high[j], high[k], low[k]];
                face.dedup();
                if face.first() == face.last() {
                    face.pop();
                }
                if face.len() >= 3 {
                    out.faces.push(face);
                }
            }
        }
        out
    }

    pub fn cylinder(radius: f32, half_height: f32, slices: u32) -> Self {
        let h = half_height;
        let mut m = Self::spin(&[(radius, -h), (radius, h)], slices);
        let n = m.vertices.len() as u32 / 2;
        m.faces.push((0..n).collect());
        m.faces.push((n..2 * n).rev().collect());
        m
    }

    pub fn uv_sphere(radius: f32, stacks: u32, slices: u32) -> Self {
        let stacks = stacks.max(2);
        let profile: Vec<(f32, f32)> = (0..=stacks)
            .map(|i| {
                if i == 0 || i == stacks {
                    return (0.0, if i == 0 { -radius } else { radius });
                }
                let (s, c) = (i as f32 / stacks as f32 * PI).sin_cos();
                (radius * s, -radius * c)
            })
            .collect();
        Self::spin(&profile, slices)
    }

    /// Ring around Y: `major` to the tube's centre, `minor` the tube radius.
    pub fn torus(major: f32, minor: f32, sides: u32, segments: u32) -> Self {
        let (sides, segments) = (sides.max(3), segments.max(3));
        let mut out = Self::default();
        for i in 0..sides {
            let (st, ct) = (i as f32 / sides as f32 * TAU).sin_cos();
            for j in 0..segments {
                let (s, c) = (j as f32 / segments as f32 * TAU).sin_cos();
                let r = major + minor * ct;
                out.vertices.push(Vec3::new(c * r, minor * st, s * r));
            }
        }
        for i in 0..sides {
            for j in 0..segments {
                let (a, b) = (i * segments, (i + 1) % sides * segments);
                let k = (j + 1) % segments;
                out.faces.push(vec![a + j, b + j, b + k, a + k]);
            }
        }
        out
    }

    /// Give a surface thickness: an inner copy along vertex normals, plus walls on open borders.
    /// Sharp corners get slightly thinner than `thickness`.
    pub fn solidify(&self, thickness: f32) -> Self {
        let mut normals = vec![Vec3::ZERO; self.vertices.len()];
        for face in &self.faces {
            let n = self.area_normal(face).normalized();
            for &i in face {
                normals[i as usize] += n;
            }
        }
        let count = self.vertices.len() as u32;
        let mut out = self.clone();
        out.uvs.clear();
        out.vertices.extend(
            self.vertices.iter().zip(&normals).map(|(&p, n)| p - n.normalized() * thickness),
        );
        out.faces.extend(self.faces.iter().map(|f| f.iter().rev().map(|i| i + count).collect()));
        let directed: HashSet<(u32, u32)> = self
            .faces
            .iter()
            .flat_map(|f| (0..f.len()).map(move |i| (f[i], f[(i + 1) % f.len()])))
            .collect();
        for face in &self.faces {
            for (i, &a) in face.iter().enumerate() {
                let b = face[(i + 1) % face.len()];
                if !directed.contains(&(b, a)) {
                    out.faces.push(vec![b, a, a + count, b + count]);
                }
            }
        }
        out
    }
}
