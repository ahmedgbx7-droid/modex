//! Triangulation into the renderers' `MeshData`.
use crate::Mesh;
use engine_assets::mesh::{MeshData, Vertex};
use engine_core::{cross, Vec3};

impl Mesh {
    /// Ear clipping, so concave faces work too. Returns corner positions within `face`.
    pub(crate) fn triangles(&self, face: &[u32]) -> Vec<[usize; 3]> {
        let normal = self.area_normal(face);
        let turn = |a: u32, b: u32, p: Vec3| {
            cross(self.position(b) - self.position(a), p - self.position(a)).dot(normal)
        };
        let at = |corner: usize| self.position(face[corner]);
        let mut left: Vec<usize> = (0..face.len()).collect();
        let mut out = Vec::new();
        while left.len() > 3 {
            let n = left.len();
            let ear = (0..n).find(|&i| {
                let (a, b, c) = (left[(i + n - 1) % n], left[i], left[(i + 1) % n]);
                let (x, y, z) = (face[a], face[b], face[c]);
                turn(x, y, at(c)) > 0.0
                    && left.iter().all(|&p| {
                        let q = at(p);
                        p == a || p == b || p == c
                            || turn(x, y, q) < 0.0
                            || turn(y, z, q) < 0.0
                            || turn(z, x, q) < 0.0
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
        let textured = self.has_uvs();
        // Smooth shading shares a vertex between faces unless their UVs differ.
        let mut shared = std::collections::HashMap::new();
        for (f, face) in self.faces.iter().enumerate() {
            let flat = self.area_normal(face).normalized();
            let mut own = vec![None; face.len()];
            for triangle in self.triangles(face) {
                for corner in triangle {
                    let i = face[corner];
                    let uv = if textured { self.uvs[f][corner] } else { [0.0, 0.0] };
                    let key = (i, uv.map(f32::to_bits));
                    let known = if smooth { shared.get(&key).copied() } else { own[corner] };
                    let index = known.unwrap_or_else(|| {
                        let p = self.position(i);
                        let n = if smooth { normals[i as usize].normalized() } else { flat };
                        let index = data.vertices.len() as u32;
                        data.vertices.push(Vertex {
                            position: [p.x, p.y, p.z],
                            normal: [n.x, n.y, n.z],
                            uv,
                        });
                        shared.insert(key, index);
                        own[corner] = Some(index);
                        index
                    });
                    data.indices.push(index);
                }
            }
        }
        data
    }
}
