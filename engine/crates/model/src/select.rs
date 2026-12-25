//! Vertex, edge and face selection, and ray picking.
use crate::Mesh;
use engine_core::{cross, Vec3};
use std::collections::{BTreeSet, HashMap};

/// Undirected edge, smaller vertex first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Edge(pub u32, pub u32);

impl Edge {
    pub fn new(a: u32, b: u32) -> Self {
        Self(a.min(b), a.max(b))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selection {
    pub vertices: BTreeSet<u32>,
    pub edges: BTreeSet<Edge>,
    pub faces: BTreeSet<usize>,
}

/// What a ray touched: the face, and its vertex and edge closest to the hit point.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub face: usize,
    pub vertex: u32,
    pub edge: Edge,
    pub point: Vec3,
    pub distance: f32,
}

fn sides(face: &[u32]) -> impl Iterator<Item = Edge> + '_ {
    (0..face.len()).map(move |i| Edge::new(face[i], face[(i + 1) % face.len()]))
}

impl Mesh {
    pub fn edges(&self) -> Vec<Edge> {
        let set: BTreeSet<Edge> = self.faces.iter().flat_map(|f| sides(f)).collect();
        set.into_iter().collect()
    }

    fn edge_faces(&self) -> HashMap<Edge, Vec<usize>> {
        let mut map: HashMap<Edge, Vec<usize>> = HashMap::new();
        for (f, face) in self.faces.iter().enumerate() {
            for e in sides(face) {
                map.entry(e).or_default().push(f);
            }
        }
        map
    }

    /// Selected vertices bring the edges and faces they fully cover.
    pub fn select_vertices(&self, vertices: &[u32]) -> Selection {
        let vertices: BTreeSet<u32> =
            vertices.iter().copied().filter(|&v| (v as usize) < self.vertices.len()).collect();
        let edges = self
            .edges()
            .into_iter()
            .filter(|e| vertices.contains(&e.0) && vertices.contains(&e.1))
            .collect();
        let faces = (0..self.faces.len())
            .filter(|&f| self.faces[f].iter().all(|v| vertices.contains(v)))
            .collect();
        Selection { vertices, edges, faces }
    }

    /// Selected edges bring their ends and the faces they surround.
    pub fn select_edges(&self, edges: &[Edge]) -> Selection {
        let known: BTreeSet<Edge> = self.edges().into_iter().collect();
        let edges: BTreeSet<Edge> = edges.iter().copied().filter(|e| known.contains(e)).collect();
        let vertices = edges.iter().flat_map(|e| [e.0, e.1]).collect();
        let faces = (0..self.faces.len())
            .filter(|&f| sides(&self.faces[f]).all(|e| edges.contains(&e)))
            .collect();
        Selection { vertices, edges, faces }
    }

    pub fn select_faces(&self, faces: &[usize]) -> Selection {
        let faces: BTreeSet<usize> = faces.iter().copied().filter(|&f| f < self.faces.len()).collect();
        let vertices = faces.iter().flat_map(|&f| self.faces[f].iter().copied()).collect();
        let edges = faces.iter().flat_map(|&f| sides(&self.faces[f])).collect();
        Selection { vertices, edges, faces }
    }

    /// Add every face that touches the selection.
    pub fn grow(&self, selection: &Selection) -> Selection {
        let faces: Vec<usize> = (0..self.faces.len())
            .filter(|&f| self.faces[f].iter().any(|v| selection.vertices.contains(v)))
            .collect();
        self.select_faces(&faces)
    }

    /// Edges continuing straight through vertices where four edges meet.
    pub fn edge_loop(&self, start: Edge) -> Vec<Edge> {
        let faces = self.edge_faces();
        if !faces.contains_key(&start) {
            return Vec::new();
        }
        let mut found = BTreeSet::from([start]);
        for mut v in [start.0, start.1] {
            let mut edge = start;
            loop {
                let around: Vec<Edge> = faces.keys().copied().filter(|e| e.0 == v || e.1 == v).collect();
                if around.len() != 4 {
                    break;
                }
                let next = around
                    .into_iter()
                    .find(|e| *e != edge && faces[e].iter().all(|f| !faces[&edge].contains(f)));
                let Some(next) = next else { break };
                if !found.insert(next) {
                    break;
                }
                v = if next.0 == v { next.1 } else { next.0 };
                edge = next;
            }
        }
        found.into_iter().collect()
    }

    /// Nearest face hit by a ray, for touch selection.
    pub fn pick(&self, origin: Vec3, direction: Vec3) -> Option<Hit> {
        let direction = direction.normalized();
        let mut best: Option<(usize, f32)> = None;
        for (f, face) in self.faces.iter().enumerate() {
            for corners in self.triangles(face) {
                let [a, b, c] = corners.map(|i| self.position(face[i]));
                let (e1, e2) = (b - a, c - a);
                let p = cross(direction, e2);
                let det = e1.dot(p);
                if det.abs() < 1e-8 {
                    continue;
                }
                let s = origin - a;
                let u = s.dot(p) / det;
                let q = cross(s, e1);
                let v = direction.dot(q) / det;
                let t = e2.dot(q) / det;
                if u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 0.0 && best.map_or(true, |b| t < b.1) {
                    best = Some((f, t));
                }
            }
        }
        let (face, distance) = best?;
        let point = origin + direction * distance;
        let loop_ = &self.faces[face];
        let vertex = loop_.iter().copied().min_by(|&a, &b| {
            (self.position(a) - point).length().total_cmp(&(self.position(b) - point).length())
        })?;
        let gap = |e: &Edge| {
            let (a, ab) = (self.position(e.0), self.position(e.1) - self.position(e.0));
            let t = ((point - a).dot(ab) / ab.dot(ab).max(1e-12)).clamp(0.0, 1.0);
            (a + ab * t - point).length()
        };
        let edge = sides(loop_).min_by(|a, b| gap(a).total_cmp(&gap(b)))?;
        Some(Hit { face, vertex, edge, point, distance })
    }
}
