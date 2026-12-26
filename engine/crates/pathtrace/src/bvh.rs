//! Triangle BVH with binned surface-area splits.
use engine_core::{cross, Vec3};

#[derive(Clone, Copy)]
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
    #[inline]
    fn hit(&self, o: Vec3, inv: Vec3, far: f32) -> Option<f32> {
        let (ax, bx) = ((self.lo.x - o.x) * inv.x, (self.hi.x - o.x) * inv.x);
        let (ay, by) = ((self.lo.y - o.y) * inv.y, (self.hi.y - o.y) * inv.y);
        let (az, bz) = ((self.lo.z - o.z) * inv.z, (self.hi.z - o.z) * inv.z);
        let t0 = 0.0f32.max(ax.min(bx)).max(ay.min(by)).max(az.min(bz));
        let t1 = far.min(ax.max(bx)).min(ay.max(by)).min(az.max(bz));
        (t0 <= t1 * 1.00001).then_some(t0)
    }
}

struct Node {
    bounds: Aabb,
    /// Leaf: first triangle. Inner: index of the right child (left is next).
    start: u32,
    count: u32,
}

/// What intersection needs, kept apart so traversal stays in the cache.
struct Edges {
    a: Vec3,
    e1: Vec3,
    e2: Vec3,
}

/// What only the closest hit needs. Normals are octahedral, 16 bits a side.
struct Shade {
    n: [u32; 3],
    uv: [[f32; 2]; 3],
    material: u32,
}

fn sign(v: f32) -> f32 {
    if v < 0.0 {
        -1.0
    } else {
        1.0
    }
}

fn pack(n: Vec3) -> u32 {
    let k = 1.0 / (n.x.abs() + n.y.abs() + n.z.abs()).max(1e-12);
    let (mut x, mut y) = (n.x * k, n.y * k);
    if n.z < 0.0 {
        (x, y) = ((1.0 - y.abs()) * sign(x), (1.0 - x.abs()) * sign(y));
    }
    let q = |v: f32| (v.clamp(-1.0, 1.0) * 32767.0).round() as i16 as u16 as u32;
    q(x) | (q(y) << 16)
}

fn unpack(p: u32) -> Vec3 {
    let d = |v: u32| v as u16 as i16 as f32 / 32767.0;
    let (mut x, mut y) = (d(p), d(p >> 16));
    let z = 1.0 - x.abs() - y.abs();
    if z < 0.0 {
        (x, y) = ((1.0 - y.abs()) * sign(x), (1.0 - x.abs()) * sign(y));
    }
    Vec3::new(x, y, z).normalized()
}

pub struct Bvh {
    edges: Vec<Edges>,
    shade: Vec<Shade>,
    nodes: Vec<Node>,
}

/// A triangle as the builder sees it.
#[derive(Clone, Copy)]
struct Item {
    bounds: Aabb,
    centre: Vec3,
    tri: u32,
}

impl Bvh {
    pub fn new(tris: Vec<Tri>) -> Self {
        let mut items: Vec<Item> = tris
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let mut bounds = Aabb::EMPTY;
                bounds.point(t.a);
                bounds.point(t.a + t.e1);
                bounds.point(t.a + t.e2);
                Item { bounds, centre: t.a + (t.e1 + t.e2) * (1.0 / 3.0), tri: i as u32 }
            })
            .collect();
        let mut nodes = Vec::new();
        build(&mut items, &mut nodes, 0, 0);
        nodes.shrink_to_fit();
        let ordered = || items.iter().map(|i| &tris[i.tri as usize]);
        let edges = ordered().map(|t| Edges { a: t.a, e1: t.e1, e2: t.e2 }).collect();
        let shade = ordered().map(|t| Shade { n: t.n.map(pack), uv: t.uv, material: t.material }).collect();
        Self { edges, shade, nodes }
    }

    pub fn len(&self) -> usize {
        self.edges.len()
    }

    pub fn material(&self, i: u32) -> u32 {
        self.shade[i as usize].material
    }

    pub fn tri(&self, i: u32) -> Tri {
        let (e, s) = (&self.edges[i as usize], &self.shade[i as usize]);
        Tri { a: e.a, e1: e.e1, e2: e.e2, n: s.n.map(unpack), uv: s.uv, material: s.material }
    }

    /// Closest hit: distance, barycentrics and triangle index.
    pub fn hit(&self, o: Vec3, d: Vec3, mut far: f32) -> Option<(f32, f32, f32, u32)> {
        let inv = Vec3::new(1.0 / d.x, 1.0 / d.y, 1.0 / d.z);
        if self.edges.is_empty() {
            return None;
        }
        let mut best = None;
        // Far children wait here with their entry distance.
        let mut stack = [(0u32, 0.0f32); 64];
        let mut top = 0;
        let mut index = 0usize;
        self.nodes[0].bounds.hit(o, inv, far)?;
        loop {
            let node = &self.nodes[index];
            if node.count > 0 {
                let first = node.start as usize;
                for (k, tri) in self.edges[first..first + node.count as usize].iter().enumerate() {
                    let p = cross(d, tri.e2);
                    let det = tri.e1.dot(p);
                    if det.abs() < 1e-12 {
                        continue;
                    }
                    let inverse = 1.0 / det;
                    let s = o - tri.a;
                    let u = s.dot(p) * inverse;
                    if !(0.0..=1.0).contains(&u) {
                        continue;
                    }
                    let q = cross(s, tri.e1);
                    let v = d.dot(q) * inverse;
                    if v < 0.0 || u + v > 1.0 {
                        continue;
                    }
                    let t = tri.e2.dot(q) * inverse;
                    if t > 1e-4 && t < far {
                        far = t;
                        best = Some((t, u, v, (first + k) as u32));
                    }
                }
            } else {
                let (left, right) = (index + 1, node.start as usize);
                let a = self.nodes[left].bounds.hit(o, inv, far);
                let b = self.nodes[right].bounds.hit(o, inv, far);
                match (a, b) {
                    (Some(a), Some(b)) => {
                        let (near, later, entry) = if a <= b { (left, right, b) } else { (right, left, a) };
                        stack[top] = (later as u32, entry);
                        top += 1;
                        index = near;
                        continue;
                    }
                    (Some(_), None) => {
                        index = left;
                        continue;
                    }
                    (None, Some(_)) => {
                        index = right;
                        continue;
                    }
                    (None, None) => {}
                }
            }
            loop {
                if top == 0 {
                    return best;
                }
                top -= 1;
                if stack[top].1 < far {
                    index = stack[top].0 as usize;
                    break;
                }
            }
        }
    }
}

const BINS: usize = 16;

fn build(items: &mut [Item], nodes: &mut Vec<Node>, first: usize, depth: usize) {
    let mut all = Aabb::EMPTY;
    let mut centres = Aabb::EMPTY;
    for i in items.iter() {
        all.union(&i.bounds);
        centres.point(i.centre);
    }
    let index = nodes.len();
    let count = items.len();
    nodes.push(Node { bounds: all, start: first as u32, count: count as u32 });
    // The traversal stack holds one entry per level.
    if count <= 2 || depth >= 62 {
        return;
    }
    let mut best: Option<(f32, usize, f32)> = None;
    for a in 0..3 {
        let lo = axis(centres.lo, a);
        let width = axis(centres.hi, a) - lo;
        if width <= 1e-6 {
            continue;
        }
        let mut bins = [(Aabb::EMPTY, 0usize); BINS];
        for i in items.iter() {
            let b = (((axis(i.centre, a) - lo) / width * BINS as f32) as usize).min(BINS - 1);
            bins[b].0.union(&i.bounds);
            bins[b].1 += 1;
        }
        // Sweep from the right once, then from the left.
        let mut right = [(0.0f32, 0usize); BINS];
        let (mut bounds, mut n) = (Aabb::EMPTY, 0);
        for k in (1..BINS).rev() {
            if bins[k].1 > 0 {
                bounds.union(&bins[k].0);
                n += bins[k].1;
            }
            right[k] = (bounds.area(), n);
        }
        let (mut bounds, mut n) = (Aabb::EMPTY, 0);
        for split in 1..BINS {
            if bins[split - 1].1 > 0 {
                bounds.union(&bins[split - 1].0);
                n += bins[split - 1].1;
            }
            if n == 0 || right[split].1 == 0 {
                continue;
            }
            let cost = bounds.area() * n as f32 + right[split].0 * right[split].1 as f32;
            if best.map_or(true, |(c, _, _)| cost < c) {
                best = Some((cost, a, lo + width * split as f32 / BINS as f32));
            }
        }
    }
    // A small leaf is cheaper than a split that does not pay for its node.
    if count <= 8 && best.map_or(true, |(c, _, _)| c + all.area() >= all.area() * count as f32) {
        return;
    }
    let mut mid = 0;
    if let Some((_, a, at)) = best {
        for i in 0..count {
            if axis(items[i].centre, a) < at {
                items.swap(i, mid);
                mid += 1;
            }
        }
    }
    if mid == 0 || mid == count {
        mid = count / 2;
    }
    nodes[index].count = 0;
    let (left, right) = items.split_at_mut(mid);
    build(left, nodes, first, depth + 1);
    nodes[index].start = nodes.len() as u32;
    build(right, nodes, first + mid, depth + 1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_normals_survive() {
        for n in [(1.0, 0.0, 0.0), (0.0, -1.0, 0.0), (0.0, 0.0, -1.0), (0.3, -0.5, -0.8), (-0.6, 0.6, 0.5)] {
            let n = Vec3::new(n.0, n.1, n.2).normalized();
            assert!(unpack(pack(n)).dot(n) > 0.99999);
        }
    }

    #[test]
    fn traversal_matches_testing_every_triangle() {
        let mut seed = 7u32;
        let mut rand = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
        };
        let tris: Vec<Tri> = (0..600)
            .map(|i| Tri {
                a: Vec3::new(rand() * 3.0, rand() * 3.0, rand() * 3.0),
                e1: Vec3::new(rand(), rand(), rand()),
                e2: Vec3::new(rand(), rand(), rand()),
                n: [Vec3::new(0.0, 1.0, 0.0); 3],
                uv: [[0.0; 2]; 3],
                material: i,
            })
            .collect();
        let tree = Bvh::new(tris.clone());
        let lone: Vec<Bvh> = tris.iter().map(|&t| Bvh::new(vec![t])).collect();
        for _ in 0..500 {
            let o = Vec3::new(rand() * 5.0, rand() * 5.0, rand() * 5.0);
            let d = Vec3::new(rand(), rand(), rand()).normalized();
            let slow = lone.iter().filter_map(|b| b.hit(o, d, f32::MAX).map(|h| h.0)).min_by(|a, b| a.total_cmp(b));
            assert_eq!(tree.hit(o, d, f32::MAX).map(|h| h.0), slow);
        }
    }
}
