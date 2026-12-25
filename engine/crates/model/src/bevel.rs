//! One-segment (chamfer) bevel of selected edges on a closed mesh.
use crate::{Edge, Mesh};
use engine_core::{cross, Vec3};
use std::collections::{BTreeSet, HashMap, HashSet};

impl Mesh {
    /// Replace each selected edge with a flat strip about `width` in from it on both sides.
    /// The mesh must be watertight. On error it is unchanged. UVs are cleared.
    pub fn bevel(&mut self, edges: &[Edge], width: f32) -> Result<(), String> {
        if !(width > 0.0 && width.is_finite()) {
            return Err("bevel width must be positive".into());
        }
        // Directed side -> (face, corner).
        let mut at = HashMap::new();
        for (f, face) in self.faces.iter().enumerate() {
            for (i, &a) in face.iter().enumerate() {
                if at.insert((a, face[(i + 1) % face.len()]), (f, i)).is_some() {
                    return Err("bevel needs a manifold mesh".into());
                }
            }
        }
        if at.keys().any(|&(a, b)| !at.contains_key(&(b, a))) {
            return Err("bevel needs a closed mesh".into());
        }
        let selected: BTreeSet<Edge> = edges.iter().copied().collect();
        if selected.iter().any(|e| !at.contains_key(&(e.0, e.1))) {
            return Err("no such edge".into());
        }
        let ends: HashSet<u32> = selected.iter().flat_map(|e| [e.0, e.1]).collect();
        let towards = |a: u32, b: u32| (self.position(b) - self.position(a)).normalized();

        // How far each point slides from a beveled vertex along an unselected side.
        let mut wanted: HashMap<(u32, u32), (f32, u32)> = HashMap::new();
        for face in &self.faces {
            let n = face.len();
            for i in 0..n {
                let (p, v, q) = (face[(i + n - 1) % n], face[i], face[(i + 1) % n]);
                let (into, out) = (selected.contains(&Edge::new(p, v)), selected.contains(&Edge::new(v, q)));
                if into != out {
                    let (kept, other) = if into { (q, p) } else { (p, q) };
                    let sine = cross(towards(v, kept), towards(v, other)).length();
                    if sine < 1e-3 {
                        return Err("cannot bevel between edges in a straight line".into());
                    }
                    let slot = wanted.entry((v, kept)).or_insert((0.0, 0));
                    slot.0 += width / sine;
                    slot.1 += 1;
                }
            }
        }
        let distance = |v: u32, u: u32| wanted.get(&(v, u)).map_or(width, |s| s.0 / s.1 as f32);
        for &(a, b) in at.keys() {
            if selected.contains(&Edge::new(a, b)) {
                continue;
            }
            let mut used = 0.0;
            if ends.contains(&a) {
                used += distance(a, b);
            }
            if ends.contains(&b) {
                used += distance(b, a);
            }
            if used > 0.0 && used >= (self.position(b) - self.position(a)).length() {
                return Err("bevel is too wide".into());
            }
        }

        let mut points = self.vertices.clone();
        let mut slid: HashMap<(u32, u32), u32> = HashMap::new();
        let mut slide = |points: &mut Vec<Vec3>, v: u32, u: u32| {
            *slid.entry((v, u)).or_insert_with(|| {
                points.push(self.position(v) + towards(v, u) * distance(v, u));
                points.len() as u32 - 1
            })
        };
        // The vertices that replace each corner of each face.
        let mut corners: Vec<Vec<Vec<u32>>> = Vec::with_capacity(self.faces.len());
        for face in &self.faces {
            let n = face.len();
            let normal = self.area_normal(face).normalized();
            let mut of_face = Vec::with_capacity(n);
            for i in 0..n {
                let (p, v, q) = (face[(i + n - 1) % n], face[i], face[(i + 1) % n]);
                let (into, out) = (selected.contains(&Edge::new(p, v)), selected.contains(&Edge::new(v, q)));
                of_face.push(if !ends.contains(&v) {
                    vec![v]
                } else if into && out {
                    let a = cross(normal, towards(p, v)).normalized();
                    let b = cross(normal, towards(v, q)).normalized();
                    let d = 1.0 + a.dot(b);
                    if d < 1e-4 {
                        return Err("face has a folded corner".into());
                    }
                    points.push(self.position(v) + (a + b) * (width / d));
                    vec![points.len() as u32 - 1]
                } else if into {
                    vec![slide(&mut points, v, q)]
                } else if out {
                    vec![slide(&mut points, v, p)]
                } else {
                    vec![slide(&mut points, v, p), slide(&mut points, v, q)]
                });
            }
            corners.push(of_face);
        }

        // Where each side of each face now starts and ends.
        let span = |f: usize, i: usize| {
            let n = corners[f].len();
            let start = corners[f][i][corners[f][i].len() - 1];
            (start, corners[f][(i + 1) % n][0])
        };
        for (&(a, b), &(f, i)) in &at {
            let (s, e) = span(f, i);
            let new = points[e as usize] - points[s as usize];
            if new.dot(self.position(b) - self.position(a)) <= 0.0 {
                return Err("bevel is too wide".into());
            }
        }
        let mut faces: Vec<Vec<u32>> = corners.iter().map(|f| f.concat()).collect();
        for &Edge(a, b) in &selected {
            let ((f, i), (g, j)) = (at[&(a, b)], at[&(b, a)]);
            let ((fa, fb), (gb, ga)) = (span(f, i), span(g, j));
            let mut quad = vec![fb, fa, ga, gb];
            quad.dedup();
            faces.push(quad);
        }

        // Fill the holes left where three or more strips meet.
        let mut drawn = HashSet::new();
        for face in &faces {
            for (i, &a) in face.iter().enumerate() {
                drawn.insert((a, face[(i + 1) % face.len()]));
            }
        }
        let mut next = HashMap::new();
        for &(a, b) in &drawn {
            if !drawn.contains(&(b, a)) && next.insert(b, a).is_some() {
                return Err("cannot bevel this corner".into());
            }
        }
        let mut starts: Vec<u32> = next.keys().copied().collect();
        starts.sort_unstable();
        for start in starts {
            let mut ring = Vec::new();
            let mut v = start;
            while let Some(to) = next.remove(&v) {
                ring.push(v);
                v = to;
            }
            if ring.is_empty() {
                continue;
            }
            if v != start || ring.len() < 3 {
                return Err("cannot bevel this corner".into());
            }
            faces.push(ring);
        }

        // Drop the replaced vertices.
        let mut kept = vec![None; points.len()];
        let mut vertices = Vec::new();
        for i in faces.iter_mut().flatten() {
            let old = *i as usize;
            *i = *kept[old].get_or_insert_with(|| {
                vertices.push(points[old]);
                vertices.len() as u32 - 1
            });
        }
        self.vertices = vertices;
        self.faces = faces;
        self.uvs.clear();
        Ok(())
    }
}
