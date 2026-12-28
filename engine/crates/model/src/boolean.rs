//! Union, difference and intersection of closed meshes, by BSP trees. The
//! trees are kept in a vector so deep ones cannot overflow the stack.
use crate::Mesh;
use engine_core::{cross, Vec3};

const EPS: f32 = 1e-5;
const WELD: f32 = 1e-4;
/// Triangles accepted in each operand.
const MAX_TRIANGLES: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boolean {
    Union,
    Difference,
    Intersect,
}

#[derive(Clone, Copy)]
struct Plane {
    n: Vec3,
    w: f32,
}

#[derive(Clone)]
struct Polygon {
    points: Vec<Vec3>,
    plane: Plane,
}

impl Polygon {
    fn flip(&mut self) {
        self.points.reverse();
        self.plane = Plane { n: self.plane.n * -1.0, w: -self.plane.w };
    }
}

#[derive(Default)]
struct Sorted {
    with: Vec<Polygon>,
    against: Vec<Polygon>,
    front: Vec<Polygon>,
    back: Vec<Polygon>,
}

/// Put `polygon`, or its two pieces, on the right sides of `plane`.
fn split(plane: Plane, polygon: Polygon, out: &mut Sorted) {
    let side: Vec<i8> = polygon
        .points
        .iter()
        .map(|&p| {
            let d = plane.n.dot(p) - plane.w;
            if d > EPS { 1 } else if d < -EPS { -1 } else { 0 }
        })
        .collect();
    match (side.contains(&1), side.contains(&-1)) {
        (false, false) if plane.n.dot(polygon.plane.n) > 0.0 => out.with.push(polygon),
        (false, false) => out.against.push(polygon),
        (true, false) => out.front.push(polygon),
        (false, true) => out.back.push(polygon),
        (true, true) => {
            let (mut front, mut back) = (Vec::new(), Vec::new());
            let n = polygon.points.len();
            for i in 0..n {
                let j = (i + 1) % n;
                let (a, b) = (polygon.points[i], polygon.points[j]);
                if side[i] >= 0 {
                    front.push(a);
                }
                if side[i] <= 0 {
                    back.push(a);
                }
                if side[i] * side[j] < 0 {
                    let t = (plane.w - plane.n.dot(a)) / plane.n.dot(b - a);
                    let cut = a + (b - a) * t;
                    front.push(cut);
                    back.push(cut);
                }
            }
            for (points, list) in [(front, &mut out.front), (back, &mut out.back)] {
                if points.len() >= 3 {
                    list.push(Polygon { points, plane: polygon.plane });
                }
            }
        }
    }
}

struct Node {
    plane: Plane,
    polygons: Vec<Polygon>,
    front: Option<usize>,
    back: Option<usize>,
}

#[derive(Default)]
struct Tree {
    nodes: Vec<Node>,
}

impl Tree {
    fn node(&mut self, plane: Plane) -> usize {
        self.nodes.push(Node { plane, polygons: Vec::new(), front: None, back: None });
        self.nodes.len() - 1
    }

    fn add(&mut self, polygons: Vec<Polygon>) {
        let Some(first) = polygons.first() else { return };
        if self.nodes.is_empty() {
            self.node(first.plane);
        }
        let mut work = vec![(0, polygons)];
        while let Some((at, list)) = work.pop() {
            let plane = self.nodes[at].plane;
            let mut s = Sorted::default();
            for p in list {
                split(plane, p, &mut s);
            }
            self.nodes[at].polygons.append(&mut s.with);
            self.nodes[at].polygons.append(&mut s.against);
            if let Some(p) = s.front.first() {
                let child = match self.nodes[at].front {
                    Some(c) => c,
                    None => self.node(p.plane),
                };
                self.nodes[at].front = Some(child);
                work.push((child, s.front));
            }
            if let Some(p) = s.back.first() {
                let child = match self.nodes[at].back {
                    Some(c) => c,
                    None => self.node(p.plane),
                };
                self.nodes[at].back = Some(child);
                work.push((child, s.back));
            }
        }
    }

    /// Swap inside and outside.
    fn invert(&mut self) {
        for node in &mut self.nodes {
            node.polygons.iter_mut().for_each(Polygon::flip);
            node.plane = Plane { n: node.plane.n * -1.0, w: -node.plane.w };
            std::mem::swap(&mut node.front, &mut node.back);
        }
    }

    /// The parts of `polygons` outside this solid.
    fn outside(&self, polygons: Vec<Polygon>) -> Vec<Polygon> {
        let mut out = Vec::new();
        let mut work = vec![(0, polygons)];
        while let Some((at, list)) = work.pop() {
            let node = &self.nodes[at];
            let mut s = Sorted::default();
            for p in list {
                split(node.plane, p, &mut s);
            }
            s.front.append(&mut s.with);
            s.back.append(&mut s.against);
            match node.front {
                Some(c) => work.push((c, s.front)),
                None => out.append(&mut s.front),
            }
            // Behind a leaf is inside the solid, so those pieces go.
            if let Some(c) = node.back {
                work.push((c, s.back));
            }
        }
        out
    }

    fn clip_to(&mut self, other: &Tree) {
        for node in &mut self.nodes {
            node.polygons = other.outside(std::mem::take(&mut node.polygons));
        }
    }

    fn polygons(&self) -> Vec<Polygon> {
        self.nodes.iter().flat_map(|n| n.polygons.iter().cloned()).collect()
    }
}

impl Mesh {
    fn tree(&self) -> Result<Tree, String> {
        let mut polygons = Vec::new();
        for face in &self.faces {
            for t in self.triangles(face) {
                let points = t.map(|c| self.position(face[c]));
                let n = cross(points[1] - points[0], points[2] - points[0]);
                let length = n.length();
                if length > 1e-12 {
                    let n = n * (1.0 / length);
                    let plane = Plane { n, w: n.dot(points[0]) };
                    polygons.push(Polygon { points: points.to_vec(), plane });
                }
            }
        }
        if polygons.len() > MAX_TRIANGLES {
            return Err("mesh has too many faces for a boolean".into());
        }
        let mut tree = Tree::default();
        tree.add(polygons);
        Ok(tree)
    }

    /// Combine two closed meshes. The result has no UVs.
    pub fn boolean(&self, other: &Mesh, operation: Boolean) -> Result<Mesh, String> {
        let (mut a, mut b) = (self.tree()?, other.tree()?);
        if a.nodes.is_empty() || b.nodes.is_empty() {
            return Err("boolean needs two solid meshes".into());
        }
        if operation == Boolean::Union {
            a.clip_to(&b);
            b.clip_to(&a);
            b.invert();
            b.clip_to(&a);
            b.invert();
            a.add(b.polygons());
        } else if operation == Boolean::Difference {
            a.invert();
            a.clip_to(&b);
            b.clip_to(&a);
            b.invert();
            b.clip_to(&a);
            b.invert();
            a.add(b.polygons());
            a.invert();
        } else {
            a.invert();
            b.clip_to(&a);
            b.invert();
            a.clip_to(&b);
            b.clip_to(&a);
            a.add(b.polygons());
            a.invert();
        }
        Ok(stitch(a.polygons()))
    }
}

/// Weld the pieces and close the T-junctions the splitting leaves.
fn stitch(polygons: Vec<Polygon>) -> Mesh {
    let mut m = Mesh::default();
    for p in polygons {
        let first = m.vertices.len() as u32;
        m.faces.push((first..first + p.points.len() as u32).collect());
        m.vertices.extend(p.points);
    }
    m.merge_by_distance(WELD);
    for f in 0..m.faces.len() {
        let face = m.faces[f].clone();
        let mut ring = Vec::new();
        for (i, &a) in face.iter().enumerate() {
            let b = face[(i + 1) % face.len()];
            let (start, edge) = (m.position(a), m.position(b) - m.position(a));
            let mut on: Vec<(f32, u32)> = m
                .vertices
                .iter()
                .enumerate()
                .filter_map(|(v, &p)| {
                    let t = (p - start).dot(edge) / edge.dot(edge);
                    let near = t > 0.0 && t < 1.0 && (p - start - edge * t).length() <= WELD;
                    (near && v as u32 != a && v as u32 != b).then_some((t, v as u32))
                })
                .collect();
            on.sort_by(|x, y| x.0.total_cmp(&y.0));
            ring.push(a);
            ring.extend(on.into_iter().map(|(_, v)| v));
        }
        if ring.len() == face.len() {
            continue;
        }
        // Points along an edge: fan from the centre so no triangle is flat.
        let sum = face.iter().fold(Vec3::ZERO, |s, &i| s + m.position(i));
        let centre = m.vertices.len() as u32;
        m.vertices.push(sum * (1.0 / face.len() as f32));
        for i in 0..ring.len() {
            let fan = vec![ring[i], ring[(i + 1) % ring.len()], centre];
            if i == 0 {
                m.faces[f] = fan;
            } else {
                m.faces.push(fan);
            }
        }
    }
    m
}
