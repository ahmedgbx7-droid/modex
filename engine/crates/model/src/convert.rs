//! Triangulation into the renderers' `MeshData`.
use crate::Mesh;
use engine_assets::mesh::{MeshData, Vertex};
use engine_core::{cross, Vec3};

impl Mesh {
    /// Ear clipping, so concave faces work too. Returns corners as vertex numbers.
    fn triangles(&self, face: &[u32]) -> Vec<[u32; 3]> {
        let normal = self.area_normal(face);
        let turn = |a: u32, b: u32, p: Vec3| {
            cross(self.position(b) - self.position(a), p - self.position(a)).dot(normal)
        };
        let mut left = face.to_vec();
        let mut out = Vec::new();
        while left.len() > 3 {
            let n = left.len();
            let ear = (0..n).find(|&i| {
                let (a, b, c) = (left[(i + n - 1) % n], left[i], left[(i + 1) % n]);
                turn(a, b, self.position(c)) > 0.0
                    && left.iter().all(|&p| {
                        let q = self.position(p);
                        p == a || p == b || p == c
                            || turn(a, b, q) < 0.0
                            || turn(b, c, q) < 0.0
                            || turn(c, a, q) < 0.0
                    })
            });
            // A degenerate face has no ear; clip anywhere so this still ends.
            let i = ear.unwrap_or(0);
            out.push([left[(i + n - 1) % n], left[i], left[(i + 1) % n]]);
            left.remove(i);
        }
        if left.len() == 3 {
            out.push([left[0], left[1], left[2]]);
        }
        out
    }

    /// `smooth` averages normals at shared vertices, otherwise each face is flat.
    pub fn to_mesh_data(&self, smooth: bool) -> MeshData {
        let mut normals = vec![Vec3::ZERO; self.vertices.len()];
        if smooth {
            for face in &self.faces {
                let n = self.area_normal(face);
                for &i in face {
                    normals[i as usize] += n;
                }
            }
        }
        let mut data = MeshData::default();
        let mut shared = vec![None; self.vertices.len()];
        for face in &self.faces {
            let flat = self.area_normal(face).normalized();
            let mut own = std::collections::HashMap::new();
            for triangle in self.triangles(face) {
                for i in triangle {
                    let known = if smooth { shared[i as usize] } else { own.get(&i).copied() };
                    let index = known.unwrap_or_else(|| {
                        let p = self.position(i);
                        let n = if smooth { normals[i as usize].normalized() } else { flat };
                        let index = data.vertices.len() as u32;
                        data.vertices.push(Vertex {
                            position: [p.x, p.y, p.z],
                            normal: [n.x, n.y, n.z],
                            uv: [0.0, 0.0],
                        });
                        shared[i as usize] = Some(index);
                        own.insert(i, index);
                        index
                    });
                    data.indices.push(index);
                }
            }
        }
        data
    }
}
