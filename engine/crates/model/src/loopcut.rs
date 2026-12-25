//! Loop cut across a ring of quads.
use crate::{Edge, Mesh};
use std::collections::HashMap;

impl Mesh {
    /// Cut the ring of quads crossing `edge`, at `t` of the way from `edge.0` to `edge.1`.
    /// Returns the new edges. UVs are cleared.
    pub fn loop_cut(&mut self, edge: Edge, t: f32) -> Result<Vec<Edge>, String> {
        if !(t > 0.0 && t < 1.0) {
            return Err("cut position must be between 0 and 1".into());
        }
        let mut faces: HashMap<Edge, Vec<usize>> = HashMap::new();
        for (f, face) in self.faces.iter().enumerate() {
            for (i, &a) in face.iter().enumerate() {
                faces.entry(Edge::new(a, face[(i + 1) % face.len()])).or_default().push(f);
            }
        }
        let start = faces.get(&edge).cloned().ok_or("no such edge")?;

        // Edge -> the vertex that splits it.
        let mut split: HashMap<Edge, u32> = HashMap::new();
        // Quad -> the side it is crossed through.
        let mut crossed: HashMap<usize, usize> = HashMap::new();
        let mut cuts = Vec::new();
        let add = |mesh: &mut Mesh, x: u32, y: u32| {
            let (a, b) = (mesh.position(x), mesh.position(y));
            mesh.vertices.push(a + (b - a) * t);
            mesh.vertices.len() as u32 - 1
        };
        let first = add(self, edge.0, edge.1);
        split.insert(edge, first);

        for &side in start.iter().take(2) {
            let (mut face, mut x, mut y, mut from) = (side, edge.0, edge.1, first);
            loop {
                let f = &self.faces[face];
                if f.len() != 4 {
                    break;
                }
                let Some(j) = (0..4).find(|&j| Edge::new(f[j], f[(j + 1) % 4]) == Edge::new(x, y)) else {
                    break;
                };
                let (nx, ny) = if f[j] == x {
                    (f[(j + 3) % 4], f[(j + 2) % 4])
                } else {
                    (f[(j + 2) % 4], f[(j + 3) % 4])
                };
                if let Some(&other) = crossed.get(&face) {
                    if other % 2 != j % 2 {
                        return Err("the loop crosses itself".into());
                    }
                    break;
                }
                crossed.insert(face, j);
                let next = Edge::new(nx, ny);
                let known = split.get(&next).copied();
                let to = known.unwrap_or_else(|| add(self, nx, ny));
                split.insert(next, to);
                cuts.push(Edge::new(from, to));
                if known.is_some() {
                    break;
                }
                let Some(&other) = faces[&next].iter().find(|&&g| g != face) else { break };
                (face, x, y, from) = (other, nx, ny, to);
            }
        }

        let mut out = Vec::with_capacity(self.faces.len() + crossed.len());
        for (f, face) in self.faces.iter().enumerate() {
            if let Some(&j) = crossed.get(&f) {
                let v = |k: usize| face[(j + k) % 4];
                let p = split[&Edge::new(v(0), v(1))];
                let q = split[&Edge::new(v(2), v(3))];
                out.push(vec![v(1), v(2), q, p]);
                out.push(vec![v(3), v(0), p, q]);
            } else {
                // Neighbours of the ring's ends take the new vertex, to stay watertight.
                let mut grown = Vec::with_capacity(face.len());
                for (i, &a) in face.iter().enumerate() {
                    grown.push(a);
                    if let Some(&m) = split.get(&Edge::new(a, face[(i + 1) % face.len()])) {
                        grown.push(m);
                    }
                }
                out.push(grown);
            }
        }
        self.faces = out;
        self.uvs.clear();
        Ok(cuts)
    }
}
