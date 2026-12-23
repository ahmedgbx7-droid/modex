//! C2: broadphase and narrowphase. Detection only; response is C3.

use crate::scratch::{List, Scratch};
use crate::{capsule, cross, RigidBody};
use engine_core::Vec3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// Uses `RigidBody::radius`.
    Sphere,
    Box { half: Vec3 },
    /// Local Y segment, rounded by `RigidBody::radius`.
    Capsule { half_height: f32 },
    /// Infinite solid below `dot(normal, p) == offset`; always static.
    Plane { normal: Vec3, offset: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    /// Indices into `PhysicsWorld::bodies`.
    pub a: usize,
    pub b: usize,
    /// Unit normal pointing from `a` to `b`.
    pub normal: Vec3,
    pub point: Vec3,
    pub depth: f32,
}

/// Candidate pairs: sweep and prune; planes pair with every dynamic body.
pub fn broadphase(bodies: &[RigidBody]) -> Vec<(usize, usize)> {
    let mut s = Scratch::default();
    broadphase_into(bodies, &mut s);
    s.pairs
}

pub(crate) fn broadphase_into(bodies: &[RigidBody], scratch: &mut Scratch) {
    let Scratch { boxes, planes, pairs, .. } = scratch;
    boxes.clear();
    planes.clear();
    pairs.clear();
    for (i, b) in bodies.iter().enumerate() {
        let c = b.transform.position;
        let e = match b.shape {
            Shape::Sphere => Vec3::new(b.radius, b.radius, b.radius),
            Shape::Box { half } => {
                let u = axes(b);
                let h = [half.x, half.y, half.z];
                let mut e = Vec3::ZERO;
                for k in 0..3 {
                    e += Vec3::new(u[k].x.abs(), u[k].y.abs(), u[k].z.abs()) * h[k];
                }
                e
            }
            Shape::Capsule { half_height } => {
                let [p, q] = capsule::ends(b, half_height);
                let d = (q - p) * 0.5;
                Vec3::new(d.x.abs() + b.radius, d.y.abs() + b.radius, d.z.abs() + b.radius)
            }
            Shape::Plane { .. } => {
                planes.push(i);
                continue;
            }
        };
        boxes.push((i, c - e, c + e));
    }
    // Sweep along the axis where the bodies are most spread out.
    let (mut sum, mut squares) = (Vec3::ZERO, Vec3::ZERO);
    for &(_, min, _) in boxes.iter() {
        sum += min;
        squares += Vec3::new(min.x * min.x, min.y * min.y, min.z * min.z);
    }
    let spread = squares * boxes.len() as f32 - Vec3::new(sum.x * sum.x, sum.y * sum.y, sum.z * sum.z);
    let axis = if spread.x >= spread.y && spread.x >= spread.z {
        0
    } else if spread.y >= spread.z {
        1
    } else {
        2
    };
    let key = |v: Vec3| [v.x, v.y, v.z][axis];
    boxes.sort_unstable_by(|a, b| key(a.1).total_cmp(&key(b.1)).then(a.0.cmp(&b.0)));
    for (n, &(i, min, max)) in boxes.iter().enumerate() {
        for &(j, min2, max2) in &boxes[n + 1..] {
            if key(min2) > key(max) {
                break;
            }
            if bodies[i].is_static() && bodies[j].is_static() {
                continue;
            }
            let x = min.x <= max2.x && min2.x <= max.x;
            if x && min.y <= max2.y && min2.y <= max.y && min.z <= max2.z && min2.z <= max.z {
                pairs.push((i.min(j), i.max(j)));
            }
        }
        if !bodies[i].is_static() {
            pairs.extend(planes.iter().map(|&p| (p, i)));
        }
    }
}

/// Append the contacts between bodies `i` and `j`.
pub fn collide(bodies: &[RigidBody], i: usize, j: usize, out: &mut Vec<Contact>) {
    use Shape::{Box as B, Capsule as C, Plane as P, Sphere as S};
    let (x, y) = (&bodies[i], &bodies[j]);
    let mut add = |a: usize, b: usize, normal: Vec3, point: Vec3, depth: f32| {
        out.push(Contact { a, b, normal, point, depth })
    };
    let (cx, cy) = (x.transform.position, y.transform.position);
    match (x.shape, y.shape) {
        (S, S) => {
            let d = cy - cx;
            let dist = d.length();
            let depth = x.radius + y.radius - dist;
            if depth > 0.0 {
                let n = if dist > 1e-6 { d * (1.0 / dist) } else { Vec3::new(0.0, 1.0, 0.0) };
                add(i, j, n, cx + n * (x.radius - depth * 0.5), depth);
            }
        }
        (P { normal, offset }, S) => {
            let n = normal.normalized();
            let depth = y.radius - (n.dot(cy) - offset);
            if depth > 0.0 {
                add(i, j, n, cy - n * (y.radius - depth * 0.5), depth);
            }
        }
        (P { normal, offset }, B { half }) => {
            let n = normal.normalized();
            for v in vertices(y, half) {
                let depth = offset - n.dot(v);
                if depth > 0.0 {
                    add(i, j, n, v + n * (depth * 0.5), depth);
                }
            }
        }
        (B { half }, S) => {
            if let Some((n, point, depth)) = box_sphere(x, half, y) {
                add(i, j, n, point, depth);
            }
        }
        (B { half: hx }, B { half: hy }) => {
            for (n, point, depth) in box_box(x, hx, y, hy) {
                add(i, j, n, point, depth);
            }
        }
        (C { half_height }, S) => {
            if let Some((n, point, depth)) = capsule::sphere(x, half_height, y) {
                add(i, j, n, point, depth);
            }
        }
        (C { half_height: a }, C { half_height: b }) => {
            for (n, point, depth) in capsule::capsules(x, a, y, b) {
                add(i, j, n, point, depth);
            }
        }
        (P { normal, offset }, C { half_height }) => {
            for (n, point, depth) in capsule::plane(y, half_height, normal, offset) {
                add(i, j, n, point, depth);
            }
        }
        (B { half }, C { half_height }) => {
            for (n, point, depth) in capsule::boxed(x, half, y, half_height) {
                add(i, j, n, point, depth);
            }
        }
        (S, P { .. }) | (B { .. }, P { .. }) | (S, B { .. }) => collide(bodies, j, i, out),
        (C { .. }, P { .. }) | (C { .. }, B { .. }) | (S, C { .. }) => collide(bodies, j, i, out),
        (P { .. }, P { .. }) => {}
    }
}

fn axes(b: &RigidBody) -> [Vec3; 3] {
    let q = b.orientation;
    [
        q.rotate(Vec3::new(1.0, 0.0, 0.0)),
        q.rotate(Vec3::new(0.0, 1.0, 0.0)),
        q.rotate(Vec3::new(0.0, 0.0, 1.0)),
    ]
}

fn vertices(b: &RigidBody, h: Vec3) -> [Vec3; 8] {
    let mut v = [Vec3::ZERO; 8];
    for (k, out) in v.iter_mut().enumerate() {
        let s = |bit: usize, e: f32| if k & bit == 0 { -e } else { e };
        let local = Vec3::new(s(1, h.x), s(2, h.y), s(4, h.z));
        *out = b.transform.position + b.orientation.rotate(local);
    }
    v
}

pub(crate) fn box_sphere(b: &RigidBody, h: Vec3, s: &RigidBody) -> Option<(Vec3, Vec3, f32)> {
    let c = b.transform.position;
    let p = b.orientation.conjugate().rotate(s.transform.position - c);
    let q = Vec3::new(p.x.clamp(-h.x, h.x), p.y.clamp(-h.y, h.y), p.z.clamp(-h.z, h.z));
    let d = p - q;
    let dist = d.length();
    let (n, surface, depth) = if dist > 1e-6 {
        (d * (1.0 / dist), q, s.radius - dist)
    } else {
        // Centre inside the box: push out through the nearest face.
        let gaps = [h.x - p.x.abs(), h.y - p.y.abs(), h.z - p.z.abs()];
        let k = (0..3).min_by(|&a, &b| gaps[a].total_cmp(&gaps[b])).unwrap_or(1);
        let mut n = [0.0; 3];
        n[k] = [p.x, p.y, p.z][k].signum();
        let n = Vec3::new(n[0], n[1], n[2]);
        (n, p + n * gaps[k], s.radius + gaps[k])
    };
    (depth > 0.0).then(|| (b.orientation.rotate(n), c + b.orientation.rotate(surface), depth))
}

/// SAT over 15 axes, then face clipping or closest edge points.
fn box_box(a: &RigidBody, ha: Vec3, b: &RigidBody, hb: Vec3) -> List<(Vec3, Vec3, f32), 8> {
    let mut out = List::new();
    let (ua, ub) = (axes(a), axes(b));
    let (ea, eb) = ([ha.x, ha.y, ha.z], [hb.x, hb.y, hb.z]);
    let (ca, cb) = (a.transform.position, b.transform.position);
    let d = cb - ca;
    let radius = |u: &[Vec3; 3], e: &[f32; 3], n: Vec3| -> f32 {
        (0..3).map(|k| u[k].dot(n).abs() * e[k]).sum()
    };
    // (score, depth, normal from a to b, feature)
    let mut best: Option<(f32, f32, Vec3, usize)> = None;
    for feature in 0..15 {
        let raw = match feature {
            0..=2 => ua[feature],
            3..=5 => ub[feature - 3],
            _ => cross(ua[(feature - 6) / 3], ub[(feature - 6) % 3]),
        };
        if raw.length() < 1e-4 {
            continue;
        }
        let mut n = raw.normalized();
        if n.dot(d) < 0.0 {
            n = n * -1.0;
        }
        let depth = radius(&ua, &ea, n) + radius(&ub, &eb, n) - n.dot(d);
        if depth <= 0.0 {
            return out;
        }
        // Prefer faces: they give stable multi-point manifolds.
        let score = if feature < 6 { depth } else { depth * 1.05 + 0.001 };
        if !matches!(best, Some((s, ..)) if score >= s - 1e-5) {
            best = Some((score, depth, n, feature));
        }
    }
    let Some((_, depth, n, feature)) = best else { return out };

    if feature >= 6 {
        let (i, j) = ((feature - 6) / 3, (feature - 6) % 3);
        let edge = |mut p: Vec3, u: &[Vec3; 3], e: &[f32; 3], skip: usize, dir: Vec3| {
            for k in (0..3).filter(|&k| k != skip) {
                p += u[k] * (e[k] * dir.dot(u[k]).signum());
            }
            p
        };
        let p1 = edge(ca, &ua, &ea, i, n);
        let p2 = edge(cb, &ub, &eb, j, n * -1.0);
        let (u, v, r) = (ua[i], ub[j], p1 - p2);
        let (k, c, f) = (u.dot(v), u.dot(r), v.dot(r));
        let s = ((k * f - c) / (1.0 - k * k).max(1e-6)).clamp(-ea[i], ea[i]);
        let t = (k * s + f).clamp(-eb[j], eb[j]);
        out.push((n, (p1 + u * s + p2 + v * t) * 0.5, depth));
        return out;
    }

    // Reference face belongs to the box that supplied the axis.
    let a_is_ref = feature < 3;
    let k = feature % 3;
    let (cr, ur, er, ci, ui, ei, rn) = if a_is_ref {
        (ca, ua, ea, cb, ub, eb, n)
    } else {
        (cb, ub, eb, ca, ua, ea, n * -1.0)
    };
    let m = (0..3)
        .max_by(|&x, &y| ui[x].dot(rn).abs().total_cmp(&ui[y].dot(rn).abs()))
        .unwrap_or(0);
    let face = ci - ui[m] * (ei[m] * ui[m].dot(rn).signum());
    let (p, q) = ((m + 1) % 3, (m + 2) % 3);
    let (s, t) = (ui[p] * ei[p], ui[q] * ei[q]);
    let mut poly: List<Vec3, 8> = List::new();
    for v in [face + s + t, face - s + t, face - s - t, face + s - t] {
        poly.push(v);
    }
    for side in [(k + 1) % 3, (k + 2) % 3] {
        for sign in [1.0, -1.0] {
            let pn = ur[side] * sign;
            poly = clip(&poly, pn, pn.dot(cr) + er[side]);
        }
    }
    let plane = rn.dot(cr) + er[k];
    for v in poly {
        let sep = rn.dot(v) - plane;
        if sep <= 0.0 {
            out.push((n, v - rn * (sep * 0.5), -sep));
        }
    }
    out
}

/// Keep the part of a polygon where `dot(n, p) <= limit`.
fn clip(poly: &[Vec3], n: Vec3, limit: f32) -> List<Vec3, 8> {
    let mut out = List::new();
    for (i, &p) in poly.iter().enumerate() {
        let q = poly[(i + 1) % poly.len()];
        let (dp, dq) = (n.dot(p) - limit, n.dot(q) - limit);
        if dp <= 0.0 {
            out.push(p);
        }
        if dp * dq < 0.0 {
            out.push(p + (q - p) * (dp / (dp - dq)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Quat;
    use engine_core::{EntityId, Transform};

    fn sphere(x: f32, y: f32, mass: f32) -> RigidBody {
        let mut t = Transform::identity();
        t.position = Vec3::new(x, y, 0.0);
        RigidBody::dynamic(EntityId(0), t, mass, 1.0)
    }

    fn cube(x: f32, y: f32) -> RigidBody {
        let mut b = sphere(x, y, 1.0);
        b.set_box(Vec3::new(1.0, 1.0, 1.0));
        b
    }

    fn floor() -> RigidBody {
        RigidBody::plane(EntityId(9), Vec3::new(0.0, 1.0, 0.0), 0.0)
    }

    fn run(a: RigidBody, b: RigidBody) -> Vec<Contact> {
        let bodies = [a, b];
        let mut out = Vec::new();
        collide(&bodies, 0, 1, &mut out);
        out
    }

    #[test]
    fn spheres() {
        let c = run(sphere(0.0, 0.0, 1.0), sphere(1.5, 0.0, 1.0));
        assert_eq!(c.len(), 1);
        assert!((c[0].depth - 0.5).abs() < 1e-5 && c[0].normal.x > 0.99);
        assert!(run(sphere(0.0, 0.0, 1.0), sphere(2.5, 0.0, 1.0)).is_empty());
    }

    #[test]
    fn on_a_plane() {
        let s = run(sphere(0.0, 0.9, 1.0), floor());
        assert_eq!((s.len(), s[0].a), (1, 1));
        let c = run(floor(), cube(0.0, 0.9));
        assert_eq!(c.len(), 4);
        assert!(c.iter().all(|c| (c.depth - 0.1).abs() < 1e-5));
    }

    #[test]
    fn sphere_on_box() {
        let c = run(cube(0.0, 0.0), sphere(0.0, 1.8, 1.0));
        assert_eq!(c.len(), 1);
        assert!((c[0].depth - 0.2).abs() < 1e-5 && c[0].normal.y > 0.99);
    }

    #[test]
    fn stacked_boxes_give_four_points() {
        let c = run(cube(0.0, 0.0), cube(0.5, 1.9));
        assert_eq!(c.len(), 4);
        assert!(c.iter().all(|c| c.normal.y > 0.99 && (c.depth - 0.1).abs() < 1e-4));
        assert!(run(cube(0.0, 0.0), cube(0.0, 2.1)).is_empty());
    }

    #[test]
    fn rotated_box_touches() {
        let mut b = cube(0.0, 2.3);
        b.orientation = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), 0.785);
        let c = run(cube(0.0, 0.0), b);
        assert!(!c.is_empty() && c.iter().all(|c| c.normal.y > 0.99));
    }

    #[test]
    fn broadphase_skips_far_and_static_pairs() {
        let bodies = [floor(), sphere(0.0, 1.0, 1.0), sphere(1.0, 1.0, 1.0), sphere(50.0, 1.0, 0.0)];
        let mut p = broadphase(&bodies);
        p.sort();
        assert_eq!(p, vec![(0, 1), (0, 2), (1, 2)]);
    }
}
