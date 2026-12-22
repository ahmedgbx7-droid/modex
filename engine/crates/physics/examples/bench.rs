//! `cargo run --release -p engine-physics --example bench`
use engine_core::{EntityId, Transform, Vec3};
use engine_physics::{PhysicsConfig, PhysicsWorld, RigidBody};
use std::time::Instant;

fn main() {
    for count in [50_u32, 200, 500, 1000] {
        let mut w = PhysicsWorld::new(PhysicsConfig::default());
        w.add_body(RigidBody::plane(EntityId(0), Vec3::new(0.0, 1.0, 0.0), 0.0));
        let side = (count as f32).sqrt().ceil() as u32;
        for i in 0..count {
            let mut t = Transform::identity();
            // Short columns of three, so bodies touch without one tall tower.
            let column = i / 3;
            t.position = Vec3::new(
                (column % side) as f32 * 1.5,
                0.5 + (i % 3) as f32,
                (column / side) as f32 * 1.5,
            );
            let mut b = RigidBody::dynamic(EntityId(i + 1), t, 1.0, 0.5);
            if i % 2 == 1 {
                b.set_box(Vec3::new(0.5, 0.5, 0.5));
            }
            w.add_body(b);
        }
        let steps = 120;
        let start = Instant::now();
        for _ in 0..steps {
            // Keep everything awake to measure the full cost.
            for b in &mut w.bodies {
                b.wake();
            }
            w.step_fixed();
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0 / steps as f64;
        println!("{count:5} bodies: {ms:.3} ms/step");
    }
}
