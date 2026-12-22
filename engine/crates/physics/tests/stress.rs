use engine_core::{EntityId, Transform, Vec3};
use engine_physics::{PhysicsConfig, PhysicsWorld, RigidBody, Shape};

/// A floor with a loose grid of spheres, boxes and capsules above it.
fn pile(count: u32) -> PhysicsWorld {
    let mut w = PhysicsWorld::new(PhysicsConfig::default());
    w.add_body(RigidBody::plane(EntityId(0), Vec3::new(0.0, 1.0, 0.0), 0.0));
    for i in 0..count {
        let mut t = Transform::identity();
        t.position = Vec3::new(
            (i % 5) as f32 * 1.3 + (i % 3) as f32 * 0.05,
            1.0 + (i / 25) as f32 * 1.6,
            (i / 5 % 5) as f32 * 1.3,
        );
        let mut b = RigidBody::dynamic(EntityId(i + 1), t, 1.0, 0.5);
        match i % 3 {
            1 => b.set_box(Vec3::new(0.5, 0.5, 0.5)),
            2 => b.set_capsule(0.4, 0.3),
            _ => {}
        }
        w.add_body(b);
    }
    w
}

#[test]
fn pile_stays_finite_and_above_the_floor() {
    let mut w = pile(100);
    for _ in 0..600 {
        w.step_fixed();
    }
    for b in w.bodies.iter().filter(|b| !matches!(b.shape, Shape::Plane { .. })) {
        let p = b.transform.position;
        assert!(p.length().is_finite() && b.velocity.length().is_finite());
        assert!(p.y > 0.25, "sank: {p:?}");
        assert!(b.velocity.length() < 20.0, "exploded: {:?}", b.velocity);
    }
}

#[test]
fn same_input_gives_same_result() {
    let (mut a, mut b) = (pile(30), pile(30));
    for _ in 0..200 {
        a.step_fixed();
        b.step_fixed();
    }
    assert_eq!(a.bodies, b.bodies);
}
