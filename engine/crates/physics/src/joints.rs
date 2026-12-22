//! C5: ball, distance and hinge joints, solved with the contacts.

use crate::{cross, PhysicsWorld, RigidBody};
use engine_core::Vec3;

const BETA: f32 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JointKind {
    /// Both anchors stay together.
    Ball,
    /// Anchors stay `length` apart, like a rod.
    Distance { length: f32 },
    /// A ball joint that only turns about an axis, stored in each body's space.
    Hinge { axis_a: Vec3, axis_b: Vec3 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Joint {
    pub a: usize,
    pub b: usize,
    /// Anchor in the space of `a`.
    pub anchor_a: Vec3,
    /// Anchor in the space of `b`.
    pub anchor_b: Vec3,
    pub kind: JointKind,
}

fn local(b: &RigidBody, point: Vec3) -> Vec3 {
    b.orientation.conjugate().rotate(point - b.transform.position)
}

/// Velocity change of `b`'s anchor minus `a`'s per unit impulse `j`.
fn response(a: &RigidBody, ra: Vec3, b: &RigidBody, rb: Vec3, j: Vec3) -> Vec3 {
    j * (a.inverse_mass + b.inverse_mass)
        + cross(a.apply_inverse_inertia(cross(ra, j)), ra)
        + cross(b.apply_inverse_inertia(cross(rb, j)), rb)
}

fn impulse(body: &mut RigidBody, linear: Vec3, angular: Vec3) {
    if !body.is_static() {
        body.velocity += linear * body.inverse_mass;
        let spin = body.apply_inverse_inertia(angular);
        body.angular_velocity += spin;
    }
}

impl Joint {
    pub(crate) fn solve(&self, bodies: &mut [RigidBody], dt: f32) {
        let (a, b) = (bodies[self.a], bodies[self.b]);
        let active = |x: &RigidBody| !x.is_static() && !x.asleep;
        if !active(&a) && !active(&b) {
            return;
        }
        let ra = a.orientation.rotate(self.anchor_a);
        let rb = b.orientation.rotate(self.anchor_b);
        let gap = b.transform.position + rb - a.transform.position - ra;
        let speed = b.velocity + cross(b.angular_velocity, rb)
            - a.velocity
            - cross(a.angular_velocity, ra);
        let j = match self.kind {
            JointKind::Distance { length } => {
                let dist = gap.length();
                if dist < 1e-6 {
                    return;
                }
                let n = gap * (1.0 / dist);
                let k = n.dot(response(&a, ra, &b, rb, n));
                if k <= 0.0 {
                    return;
                }
                n * (-(speed.dot(n) + BETA / dt * (dist - length)) / k)
            }
            _ => {
                // Solve the 3x3 system exactly (Cramer's rule).
                let rhs = (speed + gap * (BETA / dt)) * -1.0;
                let k = |e: Vec3| response(&a, ra, &b, rb, e);
                let c0 = k(Vec3::new(1.0, 0.0, 0.0));
                let c1 = k(Vec3::new(0.0, 1.0, 0.0));
                let c2 = k(Vec3::new(0.0, 0.0, 1.0));
                let det = c0.dot(cross(c1, c2));
                if det.abs() < 1e-12 {
                    return;
                }
                Vec3::new(
                    rhs.dot(cross(c1, c2)),
                    c0.dot(cross(rhs, c2)),
                    c0.dot(cross(c1, rhs)),
                ) * (1.0 / det)
            }
        };
        impulse(&mut bodies[self.a], j * -1.0, cross(ra, j) * -1.0);
        impulse(&mut bodies[self.b], j, cross(rb, j));

        if let JointKind::Hinge { axis_a, axis_b } = self.kind {
            let n = a.orientation.rotate(axis_a);
            let error = cross(n, b.orientation.rotate(axis_b));
            let side = if n.x.abs() < 0.7 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 1.0, 0.0) };
            let t = cross(n, side).normalized();
            for d in [t, cross(n, t)] {
                let (a, b) = (&bodies[self.a], &bodies[self.b]);
                let k = d.dot(a.apply_inverse_inertia(d)) + d.dot(b.apply_inverse_inertia(d));
                if k <= 0.0 {
                    continue;
                }
                let w = (b.angular_velocity - a.angular_velocity).dot(d);
                let turn = d * (-(w + BETA / dt * error.dot(d)) / k);
                impulse(&mut bodies[self.a], Vec3::ZERO, turn * -1.0);
                impulse(&mut bodies[self.b], Vec3::ZERO, turn);
            }
        }
    }
}

impl PhysicsWorld {
    fn joint(&mut self, a: usize, b: usize, pa: Vec3, pb: Vec3, kind: JointKind) {
        assert!(a != b, "a joint needs two different bodies");
        let (x, y) = (&mut self.bodies[a], pa);
        x.wake();
        let anchor_a = local(x, y);
        let x = &mut self.bodies[b];
        x.wake();
        let anchor_b = local(x, pb);
        self.joints.push(Joint { a, b, anchor_a, anchor_b, kind });
    }

    /// Pin two bodies together at a world-space point.
    pub fn add_ball_joint(&mut self, a: usize, b: usize, point: Vec3) {
        self.joint(a, b, point, point, JointKind::Ball);
    }

    /// Hold two world-space points at their current distance.
    pub fn add_distance_joint(&mut self, a: usize, b: usize, pa: Vec3, pb: Vec3) {
        let length = (pb - pa).length();
        self.joint(a, b, pa, pb, JointKind::Distance { length });
    }

    /// Door-like joint about a world-space axis through `point`.
    pub fn add_hinge(&mut self, a: usize, b: usize, point: Vec3, axis: Vec3) {
        let n = axis.normalized();
        let axis_a = self.bodies[a].orientation.conjugate().rotate(n);
        let axis_b = self.bodies[b].orientation.conjugate().rotate(n);
        self.joint(a, b, point, point, JointKind::Hinge { axis_a, axis_b });
    }
}

#[cfg(test)]
mod tests {
    use crate::*;
    use engine_core::{EntityId, Transform, Vec3};

    fn body(x: f32, y: f32, mass: f32) -> RigidBody {
        let mut t = Transform::identity();
        t.position = Vec3::new(x, y, 0.0);
        RigidBody::dynamic(EntityId(0), t, mass, 0.5)
    }

    fn pendulum() -> PhysicsWorld {
        let mut w = PhysicsWorld::new(PhysicsConfig::default());
        w.add_body(body(0.0, 5.0, 0.0));
        w.add_body(body(2.0, 5.0, 1.0));
        w
    }

    #[test]
    fn ball_joint_swings_and_holds() {
        let mut w = pendulum();
        let pivot = Vec3::new(0.0, 5.0, 0.0);
        w.add_ball_joint(0, 1, pivot);
        let mut lowest = 5.0_f32;
        for _ in 0..240 {
            w.step_fixed();
            let b = w.bodies[1];
            lowest = lowest.min(b.transform.position.y);
            let anchor = b.transform.position + b.orientation.rotate(w.joints[0].anchor_b);
            assert!((anchor - pivot).length() < 0.15, "{anchor:?}");
        }
        assert!(lowest < 3.5, "lowest {lowest}");
    }

    #[test]
    fn distance_joint_keeps_length() {
        let mut w = pendulum();
        w.add_distance_joint(0, 1, Vec3::new(0.0, 5.0, 0.0), Vec3::new(2.0, 5.0, 0.0));
        for _ in 0..240 {
            w.step_fixed();
            let d = (w.bodies[1].transform.position - w.bodies[0].transform.position).length();
            assert!((d - 2.0).abs() < 0.1, "length {d}");
        }
    }

    #[test]
    fn hinge_turns_only_about_its_axis() {
        let mut w = PhysicsWorld::new(PhysicsConfig::default());
        w.add_body(body(0.0, 0.0, 0.0));
        let mut door = body(1.0, 0.0, 1.0);
        door.set_box(Vec3::new(1.0, 1.0, 0.1));
        door.angular_velocity.y = 2.0;
        door.velocity.z = -2.0;
        w.add_body(door);
        let up = Vec3::new(0.0, 1.0, 0.0);
        w.add_hinge(0, 1, Vec3::ZERO, up);
        for _ in 0..60 {
            w.step_fixed();
        }
        let d = w.bodies[1];
        assert!(d.orientation.rotate(up).y > 0.99);
        assert!(d.transform.position.y.abs() < 0.1 && d.transform.position.z < -0.5);
    }
}
