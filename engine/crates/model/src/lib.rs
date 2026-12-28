//! Editable polygon meshes: faces are vertex loops, counter-clockwise seen from outside.
use engine_core::{cross, Vec3};
use std::collections::HashMap;

mod bevel;
mod boolean;
mod convert;
mod deform;
mod loopcut;
mod merge;
mod obj;
mod select;
mod shapes;
mod unwrap;
#[cfg(test)]
mod tests;

pub use boolean::Boolean;
pub use select::{Edge, Hit, Selection};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<Vec3>,
    pub faces: Vec<Vec<u32>>,
    /// One UV per face corner, parallel to `faces`, V = 0 at the top of the image.
    /// Empty when the mesh has no UVs. Editing the topology clears them.
    pub uvs: Vec<Vec<[f32; 2]>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Axis {
    X,
    Y,
    Z,
}

/// Non-destructive operation, applied in stack order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Modifier {
    Mirror(Axis),
    Array { count: u32, offset: Vec3 },
    Subdivide { levels: u32 },
    Solidify { thickness: f32 },
    Smooth { factor: f32, iterations: u32 },
    Decimate { ratio: f32 },
    Displace { strength: f32, scale: f32 },
}

/// Vertices closer than this to the mirror plane are welded to it.
const WELD: f32 = 1e-5;

impl Mesh {
    pub fn cube(half: Vec3) -> Self {
        let (x, y, z) = (half.x, half.y, half.z);
        let v = Vec3::new;
        Self {
            vertices: vec![
                v(-x, -y, -z), v(x, -y, -z), v(x, y, -z), v(-x, y, -z),
                v(-x, -y, z), v(x, -y, z), v(x, y, z), v(-x, y, z),
            ],
            // +X, -X, +Y, -Y, +Z, -Z
            faces: vec![
                vec![1, 2, 6, 5], vec![0, 4, 7, 3], vec![3, 7, 6, 2],
                vec![0, 1, 5, 4], vec![4, 5, 6, 7], vec![0, 3, 2, 1],
            ],
            uvs: Vec::new(),
        }
    }

    pub fn has_uvs(&self) -> bool {
        !self.faces.is_empty() && self.uvs.len() == self.faces.len()
    }

    fn position(&self, i: u32) -> Vec3 {
        self.vertices[i as usize]
    }

    /// Newell's method: length is twice the face area.
    fn area_normal(&self, face: &[u32]) -> Vec3 {
        let mut n = Vec3::ZERO;
        for (i, &a) in face.iter().enumerate() {
            n += cross(self.position(a), self.position(face[(i + 1) % face.len()]));
        }
        n
    }

    pub fn face_normal(&self, face: usize) -> Vec3 {
        self.faces.get(face).map_or(Vec3::ZERO, |f| self.area_normal(f).normalized())
    }

    fn face_loop(&self, face: usize) -> Result<Vec<u32>, String> {
        self.faces.get(face).cloned().ok_or_else(|| format!("no face {face}"))
    }

    /// Replace `face` with `points` and join the old loop to the new one with quads.
    fn bridge(&mut self, face: usize, old: &[u32], points: Vec<Vec3>) {
        let first = self.vertices.len() as u32;
        self.vertices.extend(points);
        let n = old.len();
        for i in 0..n {
            let j = (i + 1) % n;
            self.faces.push(vec![old[i], old[j], first + j as u32, first + i as u32]);
        }
        self.faces[face] = (first..first + n as u32).collect();
        self.uvs.clear();
    }

    /// Push a face along its normal. The moved face keeps its index.
    pub fn extrude(&mut self, face: usize, distance: f32) -> Result<(), String> {
        let old = self.face_loop(face)?;
        let offset = self.face_normal(face) * distance;
        let points = old.iter().map(|&i| self.position(i) + offset).collect();
        self.bridge(face, &old, points);
        Ok(())
    }

    /// Shrink a face so that every edge moves inward by `amount`. The inner face keeps its index.
    pub fn inset(&mut self, face: usize, amount: f32) -> Result<(), String> {
        let old = self.face_loop(face)?;
        let normal = self.face_normal(face);
        let n = old.len();
        let inward = |i: usize| {
            cross(normal, self.position(old[(i + 1) % n]) - self.position(old[i])).normalized()
        };
        let mut points = Vec::with_capacity(n);
        for i in 0..n {
            let (a, b) = (inward((i + n - 1) % n), inward(i));
            let d = 1.0 + a.dot(b);
            if d < 1e-4 {
                return Err("face has a folded corner".into());
            }
            points.push(self.position(old[i]) + (a + b) * (amount / d));
        }
        for i in 0..n {
            let j = (i + 1) % n;
            if (points[j] - points[i]).dot(self.position(old[j]) - self.position(old[i])) <= 0.0 {
                return Err("inset is too large for this face".into());
            }
        }
        self.bridge(face, &old, points);
        Ok(())
    }

    /// One level of Catmull-Clark. Open borders follow the cubic B-spline rule.
    pub fn catmull_clark(&self) -> Self {
        self.catmull_clark_with_creases(&[])
    }

    /// One level of Catmull-Clark with undirected edge crease weights.
    /// Zero is smooth and one (or more) is fully sharp.
    pub fn catmull_clark_with_creases(&self, creases: &[(u32, u32, f32)]) -> Self {
        self.crease_step(creases).0
    }

    /// Several levels, the two halves of a creased edge staying creased.
    pub fn subdivide_creased(&self, levels: u32, creases: &[(u32, u32, f32)]) -> Self {
        let start = (self.clone(), creases.to_vec());
        (0..levels).fold(start, |(m, c), _| m.crease_step(&c)).0
    }

    /// One level, with the creases renamed to the new mesh's edges.
    fn crease_step(&self, creases: &[(u32, u32, f32)]) -> (Self, Vec<(u32, u32, f32)>) {
        struct Edge {
            a: u32,
            b: u32,
            faces: u32,
            face_sum: Vec3,
        }
        let crease_for = |a: u32, b: u32| {
            creases
                .iter()
                .find(|&&(x, y, _)| (x == a && y == b) || (x == b && y == a))
                .map_or(0.0, |&(_, _, sharpness)| sharpness.max(0.0))
        };
        let count = self.vertices.len();
        let centres: Vec<Vec3> = self
            .faces
            .iter()
            .map(|f| f.iter().fold(Vec3::ZERO, |s, &i| s + self.position(i)) * (1.0 / f.len() as f32))
            .collect();

        let mut edges: Vec<Edge> = Vec::new();
        let mut index = HashMap::new();
        // Edge number of each face side, in loop order.
        let mut sides = Vec::with_capacity(self.faces.len());
        // Sum and count of the face points around each vertex.
        let mut around = vec![(Vec3::ZERO, 0u32); count];
        for (f, face) in self.faces.iter().enumerate() {
            let mut of_face = Vec::with_capacity(face.len());
            for (i, &a) in face.iter().enumerate() {
                let b = face[(i + 1) % face.len()];
                let e = *index.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    edges.push(Edge { a, b, faces: 0, face_sum: Vec3::ZERO });
                    edges.len() - 1
                });
                edges[e].faces += 1;
                edges[e].face_sum += centres[f];
                of_face.push(e);
                around[a as usize].0 += centres[f];
                around[a as usize].1 += 1;
            }
            sides.push(of_face);
        }

        let mut mid_sum = vec![(Vec3::ZERO, 0u32); count];
        let mut border = vec![(Vec3::ZERO, 0u32); count];
        for e in &edges {
            let mid = (self.position(e.a) + self.position(e.b)) * 0.5;
            for (v, other) in [(e.a, e.b), (e.b, e.a)] {
                let v = v as usize;
                mid_sum[v].0 += mid;
                mid_sum[v].1 += 1;
                if e.faces != 2 {
                    border[v].0 += self.position(other);
                    border[v].1 += 1;
                }
            }
        }

        let mut vertices = Vec::with_capacity(count + centres.len() + edges.len());
        let mut sharp_neighbours = vec![(Vec3::ZERO, 0u32, 0.0f32); count];
        for e in &edges {
            let sharpness = crease_for(e.a, e.b).min(1.0);
            if sharpness == 0.0 {
                continue;
            }
            for (v, other) in [(e.a, e.b), (e.b, e.a)] {
                let entry = &mut sharp_neighbours[v as usize];
                entry.0 += self.position(other);
                entry.1 += 1;
                entry.2 = entry.2.max(sharpness);
            }
        }
        for (i, &p) in self.vertices.iter().enumerate() {
            let n = mid_sum[i].1 as f32;
            let regular = match border[i].1 {
                0 if around[i].1 > 0 => {
                    let f = around[i].0 * (1.0 / around[i].1 as f32);
                    let r = mid_sum[i].0 * (1.0 / n);
                    (f + r * 2.0 + p * (n - 3.0)) * (1.0 / n)
                }
                2 => p * 0.75 + border[i].0 * 0.125,
                _ => p,
            };
            let (sharp_sum, sharp_count, sharpness) = sharp_neighbours[i];
            if sharp_count >= 2 {
                // Two creases make a curve through the vertex, more make a corner.
                let sharp = if sharp_count == 2 { p * 0.75 + sharp_sum * 0.125 } else { p };
                vertices.push(regular * (1.0 - sharpness) + sharp * sharpness);
            } else {
                vertices.push(regular);
            }
        }
        let face_start = count as u32;
        let edge_start = face_start + centres.len() as u32;
        vertices.extend_from_slice(&centres);
        vertices.extend(edges.iter().map(|e| {
            let ends = self.position(e.a) + self.position(e.b);
            let regular = if e.faces == 2 { (ends + e.face_sum) * 0.25 } else { ends * 0.5 };
            let sharpness = crease_for(e.a, e.b).min(1.0);
            regular * (1.0 - sharpness) + ends * (0.5 * sharpness)
        }));

        let mut faces = Vec::new();
        let mut uvs = Vec::new();
        for (f, face) in self.faces.iter().enumerate() {
            let n = face.len();
            for i in 0..n {
                faces.push(vec![
                    face[i],
                    edge_start + sides[f][i] as u32,
                    face_start + f as u32,
                    edge_start + sides[f][(i + n - 1) % n] as u32,
                ]);
            }
            if self.has_uvs() {
                let uv = &self.uvs[f];
                let mix = |a: [f32; 2], b: [f32; 2]| [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
                let sum = uv.iter().fold([0.0, 0.0], |s, c| [s[0] + c[0], s[1] + c[1]]);
                let centre = [sum[0] / n as f32, sum[1] / n as f32];
                for i in 0..n {
                    uvs.push(vec![uv[i], mix(uv[i], uv[(i + 1) % n]), centre, mix(uv[(i + n - 1) % n], uv[i])]);
                }
            }
        }
        let mut children = Vec::new();
        for (i, e) in edges.iter().enumerate() {
            let sharpness = crease_for(e.a, e.b);
            if sharpness > 0.0 {
                let mid = edge_start + i as u32;
                children.push((e.a, mid, sharpness));
                children.push((mid, e.b, sharpness));
            }
        }
        (Self { vertices, faces, uvs }, children)
    }

    pub fn subdivide(&self, levels: u32) -> Self {
        (0..levels).fold(self.clone(), |m, _| m.catmull_clark())
    }

    /// Subdivide once while applying edge crease weights.
    pub fn subdivide_with_creases(&self, creases: &[(u32, u32, f32)]) -> Self {
        self.catmull_clark_with_creases(creases)
    }

    /// Add the reflection through the plane at zero on `axis`, welding the seam.
    /// Faces lying in that plane would end up inside the solid, so they are dropped.
    pub fn mirror(&self, axis: Axis) -> Self {
        let get = |p: Vec3| match axis {
            Axis::X => p.x,
            Axis::Y => p.y,
            Axis::Z => p.z,
        };
        let set = |mut p: Vec3, value: f32| {
            match axis {
                Axis::X => p.x = value,
                Axis::Y => p.y = value,
                Axis::Z => p.z = value,
            }
            p
        };
        let mut vertices = self.vertices.clone();
        let mut image = Vec::with_capacity(vertices.len());
        for (i, &p) in self.vertices.iter().enumerate() {
            if get(p).abs() <= WELD {
                vertices[i] = set(p, 0.0);
                image.push(i as u32);
            } else {
                image.push(vertices.len() as u32);
                vertices.push(set(p, -get(p)));
            }
        }
        let kept: Vec<&Vec<u32>> = self
            .faces
            .iter()
            .filter(|f| !f.iter().all(|&i| get(self.position(i)).abs() <= WELD))
            .collect();
        let mut faces: Vec<Vec<u32>> = kept.iter().map(|f| (*f).clone()).collect();
        faces.extend(kept.iter().map(|f| f.iter().rev().map(|&i| image[i as usize]).collect()));
        let mut uvs: Vec<Vec<[f32; 2]>> = Vec::new();
        if self.has_uvs() {
            uvs = self
                .faces
                .iter()
                .zip(&self.uvs)
                .filter(|(f, _)| !f.iter().all(|&i| get(self.position(i)).abs() <= WELD))
                .map(|(_, uv)| uv.clone())
                .collect();
            let reflected: Vec<Vec<[f32; 2]>> =
                uvs.iter().map(|uv| uv.iter().rev().copied().collect()).collect();
            uvs.extend(reflected);
        }
        Self { vertices, faces, uvs }
    }

    /// `count` copies in total, each moved by `offset` from the one before.
    pub fn array(&self, count: u32, offset: Vec3) -> Self {
        let mut out = Self::default();
        for copy in 0..count.max(1) {
            let first = out.vertices.len() as u32;
            out.vertices.extend(self.vertices.iter().map(|&p| p + offset * copy as f32));
            out.faces.extend(self.faces.iter().map(|f| f.iter().map(|i| i + first).collect()));
            if self.has_uvs() {
                out.uvs.extend(self.uvs.iter().cloned());
            }
        }
        out
    }

    pub fn with_modifiers(&self, stack: &[Modifier]) -> Self {
        stack.iter().fold(self.clone(), |m, modifier| match *modifier {
            Modifier::Mirror(axis) => m.mirror(axis),
            Modifier::Array { count, offset } => m.array(count, offset),
            Modifier::Subdivide { levels } => m.subdivide(levels),
            Modifier::Solidify { thickness } => m.solidify(thickness),
            Modifier::Smooth { factor, iterations } => m.smooth(factor, iterations),
            Modifier::Decimate { ratio } => m.decimate(ratio),
            Modifier::Displace { strength, scale } => m.displace(strength, scale),
        })
    }
}
