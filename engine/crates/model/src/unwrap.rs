//! UV unwrap: flatten charts of similar facing and pack them into the unit square.
use crate::{Edge, Mesh};
use engine_core::{cross, Vec3};
use std::collections::{HashMap, HashSet};

impl Mesh {
    /// Fill `uvs`. A chart takes neighbours within `angle` degrees of its first face and
    /// never crosses a seam. Texel density is the same everywhere. Returns the chart count.
    pub fn unwrap_uv(&mut self, angle: f32, seams: &[Edge]) -> usize {
        let limit = angle.clamp(0.0, 89.0).to_radians().cos() - 1e-5;
        let seams: HashSet<Edge> = seams.iter().copied().collect();
        let normals: Vec<Vec3> = (0..self.faces.len()).map(|f| self.face_normal(f)).collect();
        let mut neighbours: HashMap<Edge, Vec<usize>> = HashMap::new();
        for (f, face) in self.faces.iter().enumerate() {
            for (i, &a) in face.iter().enumerate() {
                neighbours.entry(Edge::new(a, face[(i + 1) % face.len()])).or_default().push(f);
            }
        }

        struct Chart {
            faces: Vec<usize>,
            size: (f32, f32),
        }
        let mut uvs: Vec<Vec<[f32; 2]>> = vec![Vec::new(); self.faces.len()];
        let mut taken = vec![false; self.faces.len()];
        let mut charts = Vec::new();
        for seed in 0..self.faces.len() {
            if taken[seed] {
                continue;
            }
            taken[seed] = true;
            let normal = normals[seed];
            let mut faces = vec![seed];
            let mut next = 0;
            while next < faces.len() {
                let face = &self.faces[faces[next]];
                next += 1;
                for (i, &a) in face.iter().enumerate() {
                    let edge = Edge::new(a, face[(i + 1) % face.len()]);
                    if seams.contains(&edge) {
                        continue;
                    }
                    for &g in &neighbours[&edge] {
                        if !taken[g] && normals[g].dot(normal) >= limit {
                            taken[g] = true;
                            faces.push(g);
                        }
                    }
                }
            }
            // Image axes on the chart plane; V grows downwards.
            let up = if normal.y.abs() > 0.99 { Vec3::new(0.0, 0.0, -1.0) } else { Vec3::new(0.0, 1.0, 0.0) };
            let right = cross(up, normal).normalized();
            let up = cross(normal, right);
            let (mut low, mut high) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
            for &f in &faces {
                uvs[f] = self.faces[f]
                    .iter()
                    .map(|&i| {
                        let p = self.position(i);
                        let (u, v) = (p.dot(right), -p.dot(up));
                        low = (low.0.min(u), low.1.min(v));
                        high = (high.0.max(u), high.1.max(v));
                        [u, v]
                    })
                    .collect();
            }
            for &f in &faces {
                for uv in &mut uvs[f] {
                    *uv = [uv[0] - low.0, uv[1] - low.1];
                }
            }
            charts.push(Chart { faces, size: (high.0 - low.0, high.1 - low.1) });
        }

        // Shelf packing, tallest first.
        let margin = 0.02 * charts.iter().map(|c| c.size.0 * c.size.1).sum::<f32>().sqrt();
        let cell = |c: &Chart| (c.size.0 + 2.0 * margin, c.size.1 + 2.0 * margin);
        let area: f32 = charts.iter().map(|c| cell(c).0 * cell(c).1).sum();
        let row = charts.iter().map(|c| cell(c).0).fold(area.sqrt() * 1.1, f32::max);
        let mut order: Vec<usize> = (0..charts.len()).collect();
        order.sort_by(|&a, &b| charts[b].size.1.total_cmp(&charts[a].size.1));
        let (mut x, mut y, mut shelf, mut widest) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let mut origin = vec![(0.0, 0.0); charts.len()];
        for c in order {
            let (w, h) = cell(&charts[c]);
            if x > 0.0 && x + w > row {
                y += shelf;
                x = 0.0;
                shelf = 0.0;
            }
            origin[c] = (x + margin, y + margin);
            x += w;
            shelf = shelf.max(h);
            widest = widest.max(x);
        }
        let extent = widest.max(y + shelf).max(1e-12);
        for (chart, &(ox, oy)) in charts.iter().zip(&origin) {
            for &f in &chart.faces {
                for uv in &mut uvs[f] {
                    *uv = [(uv[0] + ox) / extent, (uv[1] + oy) / extent];
                }
            }
        }
        self.uvs = uvs;
        charts.len()
    }
}
