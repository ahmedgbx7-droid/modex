//! Continuous collision for fast bodies, and pose getters for rendering.

use crate::{capsule::ray_body, PhysicsWorld, RigidBody, Shape};
use engine_core::{EntityId, Transform};

/// Smallest distance from the centre to the surface.
fn thickness(b: &RigidBody) -> f32 {
    match b.shape {
        Shape::Box { half } => half.x.min(half.y).min(half.z),
        _ => b.radius,
    }
}

/// Shorten this step's travel of any body that would skip through a static one.
/// Velocity is kept, so the solver bounces it on the next step.
/// Only the centre is swept, so a grazing edge hit can still be missed.
pub(crate) fn limit_travel(bodies: &mut [RigidBody], dt: f32) {
    for i in 0..bodies.len() {
        let b = bodies[i];
        bodies[i].travel = 1.0;
        if b.is_static() || b.asleep {
            continue;
        }
        let (distance, r) = (b.velocity.length() * dt, thickness(&b));
        if distance <= r {
            continue;
        }
        let direction = b.velocity.normalized();
        let mut travel = 1.0_f32;
        for other in bodies.iter().filter(|o| o.is_static()) {
            if let Some((hit, _)) = ray_body(other, b.transform.position, direction) {
                travel = travel.min((hit - r * 0.9).max(0.0) / distance);
            }
        }
        bodies[i].travel = travel;
    }
}

impl PhysicsWorld {
    /// Current pose of an entity's body, ready for rendering.
    pub fn transform_of(&self, entity: EntityId) -> Option<Transform> {
        self.bodies.iter().find(|b| b.entity == entity).map(|b| b.transform)
    }

    /// Poses of all bodies except planes. `Transform::rotation` is Euler XYZ;
    /// use `RigidBody::orientation` for the exact quaternion.
    pub fn transforms(&self) -> impl Iterator<Item = (EntityId, Transform)> + '_ {
        self.bodies
            .iter()
            .filter(|b| !matches!(b.shape, Shape::Plane { .. }))
            .map(|b| (b.entity, b.transform))
    }
}

#[cfg(test)]
mod tests {
    use crate::*;
    use engine_core::{EntityId, Transform, Vec3};

    #[test]
    fn fast_ball_does_not_tunnel_through_a_thin_box() {
        let mut w = PhysicsWorld::new(PhysicsConfig::default());
        let mut shelf = RigidBody::dynamic(EntityId(1), Transform::identity(), 0.0, 1.0);
        shelf.set_box(Vec3::new(2.0, 0.02, 2.0));
        w.add_body(shelf);
        let mut t = Transform::identity();
        t.position.y = 4.5;
        let mut ball = RigidBody::dynamic(EntityId(2), t, 1.0, 0.05);
        ball.velocity.y = -100.0;
        w.add_body(ball);
        for _ in 0..30 {
            w.step_fixed();
            assert!(w.bodies[1].transform.position.y > 0.0);
        }
        assert_eq!(w.transform_of(EntityId(2)), Some(w.bodies[1].transform));
        assert_eq!(w.transforms().count(), 2);
    }
}
