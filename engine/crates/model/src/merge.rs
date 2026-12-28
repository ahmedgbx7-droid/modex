//! Welding vertices that sit on top of each other.
use crate::Mesh;

impl Mesh {
    /// Weld vertices within `distance` of an earlier one. Faces left with fewer
    /// than three corners and unused vertices are dropped. Returns how many
    /// vertices went.
    pub fn merge_by_distance(&mut self, distance: f32) -> usize {
        let before = self.vertices.len();
        // Sweep along X, so only nearby vertices are compared.
        let mut order: Vec<usize> = (0..before).collect();
        order.sort_by(|&a, &b| self.vertices[a].x.total_cmp(&self.vertices[b].x).then(a.cmp(&b)));
        let mut target: Vec<usize> = (0..before).collect();
        let mut kept: Vec<usize> = Vec::new();
        let mut first = 0;
        for &i in &order {
            let p = self.vertices[i];
            while first < kept.len() && p.x - self.vertices[kept[first]].x > distance {
                first += 1;
            }
            match kept[first..].iter().find(|&&k| (self.vertices[k] - p).length() <= distance) {
                Some(&k) => target[i] = k,
                None => kept.push(i),
            }
        }
        let textured = self.has_uvs();
        let mut used = vec![false; before];
        let mut faces: Vec<Vec<u32>> = Vec::new();
        let mut uvs = Vec::new();
        for (f, face) in self.faces.iter().enumerate() {
            let mut corners: Vec<(usize, usize)> = Vec::new();
            for (c, &v) in face.iter().enumerate() {
                let v = target[v as usize];
                if corners.last().is_none_or(|&(last, _)| last != v) {
                    corners.push((v, c));
                }
            }
            while corners.len() > 1 && corners[0].0 == corners[corners.len() - 1].0 {
                corners.pop();
            }
            if corners.len() < 3 {
                continue;
            }
            corners.iter().for_each(|&(v, _)| used[v] = true);
            faces.push(corners.iter().map(|&(v, _)| v as u32).collect());
            if textured {
                uvs.push(corners.iter().map(|&(_, c)| self.uvs[f][c]).collect());
            }
        }
        // The survivors keep their order.
        let mut renamed = vec![0; before];
        let mut vertices = Vec::new();
        for v in 0..before {
            if used[v] {
                renamed[v] = vertices.len() as u32;
                vertices.push(self.vertices[v]);
            }
        }
        faces.iter_mut().flatten().for_each(|v| *v = renamed[*v as usize]);
        *self = Self { vertices, faces, uvs };
        before - self.vertices.len()
    }
}
