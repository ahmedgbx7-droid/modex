//! Triangle BVH with binned surface-area splits.
use engine_core::{cross, Vec3};

pub struct Tri {
    pub a: Vec3,
    pub e1: Vec3,
    pub e2: Vec3,
    pub n: [Vec3; 3],
    pub uv: [[f32; 2]; 3],
    pub material: u32,
}

#[derive(Clone, Copy)]
struct Aabb {
    lo: Vec3,
    hi: Vec3,
}

fn axis(v: Vec3, i: usize) -> f32 {
    [v.x, v.y, v.z][i]
}

impl Aabb {
    const EMPTY: Self = Self {
        lo: Vec3::new(f32::MAX, f32::MAX, f32::MAX),
        hi: Vec3::new(f32::MIN, f32::MIN, f32::MIN),
    };
    fn point(&mut self, p: Vec3) {
        self.lo = Vec3::new(self.lo.x.min(p.x), self.lo.y.min(p.y), self.lo.z.min(p.z));
        self.hi = Vec3::new(self.hi.x.max(p.x), self.hi.y.max(p.y), self.hi.z.max(p.z));
    }
    fn union(&mut self, o: &Aabb) {
        self.point(o.lo);
        self.point(o.hi);
    }
    fn area(&self) -> f32 {
        let d = self.hi - self.lo;
        if d.x < 0.0 {
            0.0
        } else {
            d.x * d.y + d.y * d.z + d.z * d.x
        }
    }
    fn hit(&self, o: Vec3, inv: Vec3, far: f32) -> Option<f32> {
        let (mut t0, mut t1) = (0.0f32, far);
        for i in 0..3 {
            let a = (axis(self.lo, i) - axis(o, i)) * axis(inv, i);
            let b = (axis(self.hi, i) - axis(o, i)) * axis(inv, i);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
        (t0 <= t1 * 1.00001).then_some(t0)
    }
}

struct Node {
    bounds: Aabb,
    /// Leaf: first triangle. Inner: index of the right child (left is next).
    start: u32,
    count: u32,
}

pub struct Bvh {
    tris: Vec<Tri>,
    nodes: Vec<Node>,
}

fn bounds(t: &Tri) -> Aabb {
    let mut b = Aabb::EMPTY;
    b.point(t.a);
    b.point(t.a + t.e1);
    b.point(t.a + t.e2);
    b
}

fn centre(t: &Tri, i: usize) -> f32 {
    axis(t.a, i) + (axis(t.e1, i) + axis(t.e2, i)) / 3.0
}

impl Bvh {
    pub fn new(mut tris: Vec<Tri>) -> Self {
        let mut nodes = Vec::new();
        let len = tris.len();
        build(&mut tris, &mut nodes, 0, len);
        Self { tris, nodes }
    }

    pub fn len(&self) -> usize {
        self.tris.len()
    }

    /// Closest hit: distance, barycentrics and triangle.
    pub fn hit(&self, o: Vec3, d: Vec3, mut far: f32) -> Option<(f32, f32, f32, &Tri)> {
        let inv = Vec3::new(1.0 / d.x, 1.0 / d.y, 1.0 / d.z);
        let mut best = None;
        let mut stack = [0u32; 64];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let index = stack[top] as usize;
            let node = &self.nodes[index];
            if node.bounds.hit(o, inv, far).is_none() {
                continue;
            }
            if node.count > 0 {
                for tri in &self.tris[node.start as usize..(node.start + node.count) as usize] {
                    let p = cross(d, tri.e2);
                    let det = tri.e1.dot(p);
                    if det.abs() < 1e-12 {
                        continue;
                    }
                    let k = 1.0 / det;
                    let s = o - tri.a;
                    let u = s.dot(p) * k;
                    if !(0.0..=1.0).contains(&u) {
                        continue;
                    }
                    let q = cross(s, tri.e1);
                    let v = d.dot(q) * k;
                    if v < 0.0 || u + v > 1.0 {
                        continue;
                    }
                    let t = tri.e2.dot(q) * k;
                    if t > 1e-4 && t < far {
                        far = t;
                        best = Some((t, u, v, tri));
                    }
                }
            } else {
                stack[top] = node.start;
                stack[top + 1] = index as u32 + 1;
                top += 2;
            }
        }
        best
    }
}

fn build(tris: &mut [Tri], nodes: &mut Vec<Node>, from: usize, to: usize) {
    let mut all = Aabb::EMPTY;
    let mut centres = Aabb::EMPTY;
    for t in &tris[from..to] {
        all.union(&bounds(t));
        centres.point(Vec3::new(centre(t, 0), centre(t, 1), centre(t, 2)));
    }
    let index = nodes.len();
    let count = to - from;
    nodes.push(Node { bounds: all, start: from as u32, count: count as u32 });
    // Depth stays below the traversal stack: SAH splits are far shallower.
    if count <= 4 {
        return;
    }
    const BINS: usize = 12;
    let mut best: Option<(f32, usize, f32)> = None;
    for a in 0..3 {
        let lo = axis(centres.lo, a);
        let width = axis(centres.hi, a) - lo;
        if width <= 1e-6 {
            continue;
        }
        let mut bins = [(Aabb::EMPTY, 0usize); BINS];
        for t in &tris[from..to] {
            let b = (((centre(t, a) - lo) / width * BINS as f32) as usize).min(BINS - 1);
            bins[b].0.union(&bounds(t));
            bins[b].1 += 1;
        }
        for split in 1..BINS {
            let mut side = [(Aabb::EMPTY, 0usize); 2];
            for (i, (b, n)) in bins.iter().enumerate() {
                let s = &mut side[(i >= split) as usize];
                if *n > 0 {
                    s.0.union(b);
                    s.1 += n;
                }
            }
            if side[0].1 == 0 || side[1].1 == 0 {
                continue;
            }
            let cost = side[0].0.area() * side[0].1 as f32 + side[1].0.area() * side[1].1 as f32;
            if best.map_or(true, |(c, _, _)| cost < c) {
                best = Some((cost, a, lo + width * split as f32 / BINS as f32));
            }
        }
    }
    let mut mid = from;
    if let Some((_, a, at)) = best {
        for i in from..to {
            if centre(&tris[i], a) < at {
                tris.swap(i, mid);
                mid += 1;
            }
        }
    }
    if mid == from || mid == to {
        mid = from + count / 2;
    }
    nodes[index].count = 0;
    build(tris, nodes, from, mid);
    nodes[index].start = nodes.len() as u32;
    build(tris, nodes, mid, to);
}
