//! C4: capsules (segment on local Y plus a radius) and ray casts.

use crate::{collision::box_sphere, scratch::List, PhysicsWorld, RigidBody, Shape};
use engine_core::Vec3;

type Hit = (Vec3, Vec3, f32);
type Hits = List<Hit, 4>;

fn hits(found: impl Iterator<Item = Hit>) -> Hits {
    let mut out = Hits::new();
    found.for_each(|h| out.push(h));
    out
}

pub(crate) fn ends(c: &RigidBody, half: f32) -> [Vec3; 2] {
    let up = c.orientation.rotate(Vec3::new(0.0, half, 0.0));
    [c.transform.position - up, c.transform.position + up]
}

fn closest(p: Vec3, s: [Vec3; 2]) -> Vec3 {
    let d = s[1] - s[0];
    let t = ((p - s[0]).dot(d) / d.dot(d).max(1e-9)).clamp(0.0, 1.0);
    s[0] + d * t
}

/// Contact of two spheres, normal from the first to the second.
fn balls(a: Vec3, ra: f32, b: Vec3, rb: f32) -> Option<Hit> {
    let d = b - a;
    let dist = d.length();
    let depth = ra + rb - dist;
    let n = if dist > 1e-6 { d * (1.0 / dist) } else { Vec3::new(0.0, 1.0, 0.0) };
    (depth > 0.0).then(|| (n, a + n * (ra - depth * 0.5), depth))
}

pub(crate) fn sphere(c: &RigidBody, half: f32, s: &RigidBody) -> Option<Hit> {
    let p = s.transform.position;
    balls(closest(p, ends(c, half)), c.radius, p, s.radius)
}

pub(crate) fn plane(c: &RigidBody, half: f32, normal: Vec3, offset: f32) -> Hits {
    let n = normal.normalized();
    hits(ends(c, half)
        .into_iter()
        .filter_map(|p| {
            let depth = c.radius - (n.dot(p) - offset);
            (depth > 0.0).then(|| (n, p - n * (c.radius - depth * 0.5), depth))
        }))
}

/// Closest points of two segments.
fn segments(a: [Vec3; 2], b: [Vec3; 2]) -> (Vec3, Vec3) {
    let (u, v, r) = (a[1] - a[0], b[1] - b[0], a[0] - b[0]);
    let (uu, vv, uv) = (u.dot(u).max(1e-9), v.dot(v).max(1e-9), u.dot(v));
    let (ur, vr) = (u.dot(r), v.dot(r));
    let den = uu * vv - uv * uv;
    let mut s = if den > 1e-6 { ((uv * vr - ur * vv) / den).clamp(0.0, 1.0) } else { 0.0 };
    let mut t = (uv * s + vr) / vv;
    if !(0.0..=1.0).contains(&t) {
        t = t.clamp(0.0, 1.0);
        s = ((uv * t - ur) / uu).clamp(0.0, 1.0);
    }
    (a[0] + u * s, b[0] + v * t)
}

/// Normal from capsule `a` to capsule `b`; two points when parallel.
pub(crate) fn capsules(a: &RigidBody, ha: f32, b: &RigidBody, hb: f32) -> Hits {
    let (sa, sb) = (ends(a, ha), ends(b, hb));
    let (u, v) = ((sa[1] - sa[0]).normalized(), (sb[1] - sb[0]).normalized());
    let mut pairs: List<(Vec3, Vec3), 4> = List::new();
    if u.dot(v).abs() > 0.999 {
        pairs.push((sa[0], closest(sa[0], sb)));
        pairs.push((sa[1], closest(sa[1], sb)));
        pairs.push((closest(sb[0], sa), sb[0]));
        pairs.push((closest(sb[1], sa), sb[1]));
    } else {
        pairs.push(segments(sa, sb));
    }
    let mut out = Hits::new();
    for (p, q) in pairs {
        if let Some(hit) = balls(p, a.radius, q, b.radius) {
            if out.len() < 2 && out.iter().all(|o| (o.1 - hit.1).length() > 0.05) {
                out.push(hit);
            }
        }
    }
    out
}

/// Normal from the box to the capsule.
pub(crate) fn boxed(b: &RigidBody, h: Vec3, c: &RigidBody, half: f32) -> Hits {
    let s = ends(c, half);
    let at = |t: f32| s[0] + (s[1] - s[0]) * t;
    // Signed distance to a box is convex along a segment: ternary search.
    let distance = |p: Vec3| {
        let l = b.orientation.conjugate().rotate(p - b.transform.position);
        let q = Vec3::new(l.x.abs() - h.x, l.y.abs() - h.y, l.z.abs() - h.z);
        let outside = Vec3::new(q.x.max(0.0), q.y.max(0.0), q.z.max(0.0)).length();
        outside + q.x.max(q.y).max(q.z).min(0.0)
    };
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..32 {
        let third = (hi - lo) / 3.0;
        if distance(at(lo + third)) < distance(at(hi - third)) {
            hi -= third;
        } else {
            lo += third;
        }
    }
    let mut ts: List<f32, 3> = List::new();
    ts.push(0.0);
    ts.push(1.0);
    if distance(at(lo)) < distance(at(0.0)).min(distance(at(1.0))) - 1e-3 {
        ts.push(lo);
    }
    hits(ts.into_iter().filter_map(|t| {
        let mut probe = *c;
        probe.transform.position = at(t);
        box_sphere(b, h, &probe)
    }))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RayHit {
    pub body: usize,
    pub distance: f32,
    pub point: Vec3,
    pub normal: Vec3,
}

/// First entry of a unit ray into a sphere; none when starting inside.
fn ray_sphere(o: Vec3, d: Vec3, c: Vec3, r: f32) -> Option<f32> {
    let m = o - c;
    let (b, k) = (m.dot(d), m.dot(m) - r * r);
    let disc = b * b - k;
    (k > 0.0 && b < 0.0 && disc >= 0.0).then(|| -b - disc.sqrt())
}

pub(crate) fn ray_body(body: &RigidBody, o: Vec3, d: Vec3) -> Option<(f32, Vec3)> {
    let c = body.transform.position;
    match body.shape {
        Shape::Sphere => {
            let t = ray_sphere(o, d, c, body.radius)?;
            Some((t, (o + d * t - c).normalized()))
        }
        Shape::Plane { normal, offset } => {
            let n = normal.normalized();
            let (height, speed) = (n.dot(o) - offset, n.dot(d));
            (height >= 0.0 && speed < 0.0).then(|| (-height / speed, n))
        }
        Shape::Box { half } => {
            let q = body.orientation.conjugate();
            let (p, v) = (q.rotate(o - c), q.rotate(d));
            let (p, v, h) = ([p.x, p.y, p.z], [v.x, v.y, v.z], [half.x, half.y, half.z]);
            let (mut near, mut far, mut n) = (f32::NEG_INFINITY, f32::INFINITY, [0.0; 3]);
            for k in 0..3 {
                if v[k].abs() < 1e-8 {
                    if p[k].abs() > h[k] {
                        return None;
                    }
                    continue;
                }
                let side = v[k].signum() * h[k];
                let (enter, exit) = ((-side - p[k]) / v[k], (side - p[k]) / v[k]);
                if enter > near {
                    near = enter;
                    n = [0.0; 3];
                    n[k] = -v[k].signum();
                }
                far = far.min(exit);
            }
            let n = body.orientation.rotate(Vec3::new(n[0], n[1], n[2]));
            (near >= 0.0 && near <= far).then_some((near, n))
        }
        Shape::Capsule { half_height } => {
            let s = ends(body, half_height);
            if (o - closest(o, s)).length() <= body.radius {
                return None;
            }
            let axis = (s[1] - s[0]).normalized();
            let m = o - s[0];
            let (mp, dp) = (m - axis * m.dot(axis), d - axis * d.dot(axis));
            let (a, b) = (dp.dot(dp), mp.dot(dp));
            let disc = b * b - a * (mp.dot(mp) - body.radius * body.radius);
            let side = (a > 1e-8 && disc >= 0.0)
                .then(|| (-b - disc.sqrt()) / a)
                .filter(|&t| {
                    let along = (m + d * t).dot(axis);
                    t >= 0.0 && along >= 0.0 && along <= 2.0 * half_height
                });
            let caps = s.iter().filter_map(|&e| ray_sphere(o, d, e, body.radius));
            let t = side.into_iter().chain(caps).min_by(|a, b| a.total_cmp(b))?;
            let p = o + d * t;
            Some((t, (p - closest(p, s)).normalized()))
        }
    }
}

impl PhysicsWorld {
    /// Nearest body hit within `max` units. Bodies containing `origin` are skipped.
    pub fn raycast(&self, origin: Vec3, direction: Vec3, max: f32) -> Option<RayHit> {
        let d = direction.normalized();
        if d == Vec3::ZERO {
            return None;
        }
        self.bodies
            .iter()
            .enumerate()
            .filter_map(|(body, b)| {
                let (distance, normal) = ray_body(b, origin, d)?;
                let point = origin + d * distance;
                (distance <= max).then_some(RayHit { body, distance, point, normal })
            })
            .min_by(|a, b| a.distance.total_cmp(&b.distance))
    }
}

#[cfg(test)]
mod tests {
    use crate::*;
    use engine_core::{EntityId, Transform, Vec3};

    fn body(x: f32, y: f32) -> RigidBody {
        let mut t = Transform::identity();
        t.position = Vec3::new(x, y, 0.0);
        RigidBody::dynamic(EntityId(0), t, 1.0, 0.5)
    }

    fn capsule(x: f32, y: f32) -> RigidBody {
        let mut b = body(x, y);
        b.set_capsule(0.5, 1.0);
        b
    }

    fn cube(x: f32, y: f32) -> RigidBody {
        let mut b = body(x, y);
        b.set_box(Vec3::new(1.0, 1.0, 1.0));
        b
    }

    fn count(a: RigidBody, b: RigidBody) -> usize {
        let mut out = Vec::new();
        collide(&[a, b], 0, 1, &mut out);
        out.len()
    }

    #[test]
    fn capsule_contacts() {
        assert_eq!(count(capsule(0.0, 0.0), body(0.8, 0.5)), 1);
        assert_eq!(count(body(1.2, 0.5), capsule(0.0, 0.0)), 0);
        assert_eq!(count(capsule(0.0, 0.0), capsule(0.8, 0.0)), 2);
        assert_eq!(count(cube(0.0, 0.0), capsule(0.0, 2.4)), 1);
        assert_eq!(count(capsule(1.4, 0.0), cube(0.0, 0.0)), 2);
    }

    #[test]
    fn lying_capsule_rests() {
        let mut w = PhysicsWorld::new(PhysicsConfig::default());
        w.add_body(RigidBody::plane(EntityId(9), Vec3::new(0.0, 1.0, 0.0), 0.0));
        let mut c = capsule(0.0, 0.5);
        c.orientation = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), core::f32::consts::FRAC_PI_2);
        w.add_body(c);
        for _ in 0..120 {
            w.step_fixed();
        }
        assert!((w.bodies[1].transform.position.y - 0.5).abs() < 0.05);
        assert!(w.bodies[1].asleep);
    }

    #[test]
    fn rays() {
        let x = Vec3::new(1.0, 0.0, 0.0);
        for shape in [body(5.0, 0.0), cube(5.0, 0.0), capsule(5.0, 0.0)] {
            let near = if matches!(shape.shape, Shape::Box { .. }) { 4.0 } else { 4.5 };
            let mut w = PhysicsWorld::new(PhysicsConfig::default());
            w.add_body(shape);
            let hit = w.raycast(Vec3::ZERO, x, 100.0).unwrap();
            assert!((hit.distance - near).abs() < 1e-4 && hit.normal.x < -0.99);
            assert!(w.raycast(Vec3::ZERO, x, 3.0).is_none());
            assert!(w.raycast(Vec3::ZERO, x * -1.0, 100.0).is_none());
        }
    }
}
