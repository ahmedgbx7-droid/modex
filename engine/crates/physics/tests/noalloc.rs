use engine_core::{EntityId, Transform, Vec3};
use engine_physics::{PhysicsConfig, PhysicsWorld, RigidBody};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Counting;
static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::SeqCst);
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        System.dealloc(p, l)
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Only one test lives here, so nothing else allocates while counting.
#[test]
fn a_warm_world_steps_without_allocating() {
    let mut w = PhysicsWorld::new(PhysicsConfig::default());
    w.add_body(RigidBody::plane(EntityId(0), Vec3::new(0.0, 1.0, 0.0), 0.0));
    for i in 0..30_u32 {
        let mut t = Transform::identity();
        t.position = Vec3::new((i / 3) as f32 * 1.5, 0.5 + (i % 3) as f32, 0.0);
        let mut b = RigidBody::dynamic(EntityId(i + 1), t, 1.0, 0.5);
        match i % 3 {
            0 => b.set_box(Vec3::new(0.5, 0.5, 0.5)),
            1 => b.set_capsule(0.5, 0.001),
            _ => {}
        }
        w.add_body(b);
    }
    let step = |w: &mut PhysicsWorld| {
        w.bodies.iter_mut().for_each(RigidBody::wake);
        w.step_fixed();
    };
    for _ in 0..120 {
        step(&mut w);
    }
    let before = ALLOCATIONS.load(Ordering::SeqCst);
    for _ in 0..60 {
        step(&mut w);
    }
    assert_eq!(ALLOCATIONS.load(Ordering::SeqCst), before);
}
