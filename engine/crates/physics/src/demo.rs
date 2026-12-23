//! Ready-made physics for the demo scenes. Metres, seconds, kilograms; Y up.
//! Call these, then `PhysicsWorld::step_fixed` (two steps per 30 fps frame).

use crate::{PhysicsWorld, RigidBody};
use engine_core::{EntityId, Transform, Vec3};

const COW_PUNCH: f32 = 32.0;

fn spawn(w: &mut PhysicsWorld, id: u32, at: Vec3, mass: f32, half: Vec3) -> usize {
    let mut t = Transform::identity();
    t.position = at;
    let mut b = RigidBody::dynamic(EntityId(id), t, mass, 0.1);
    b.set_box(half);
    w.add_body(b);
    w.bodies.len() - 1
}

/// A block cow. It sleeps, so it stands perfectly still until it is punched.
#[derive(Clone, Copy, Debug)]
pub struct Cow {
    pub torso: usize,
    pub head: usize,
    pub legs: [usize; 4],
}

impl Cow {
    pub const TORSO_HALF: Vec3 = Vec3::new(0.9, 0.4, 0.42);
    pub const HEAD_HALF: Vec3 = Vec3::new(0.3, 0.3, 0.3);
    pub const LEG_HALF: Vec3 = Vec3::new(0.12, 0.45, 0.12);

    /// Stand a cow on the ground point `at`, facing +X. Uses 6 ids from `id`.
    pub fn spawn(w: &mut PhysicsWorld, id: u32, at: Vec3) -> Self {
        let torso = spawn(w, id, at + Vec3::new(0.0, 1.3, 0.0), 8.0, Self::TORSO_HALF);
        let head = spawn(w, id + 1, at + Vec3::new(1.2, 1.7, 0.0), 2.0, Self::HEAD_HALF);
        let side = Vec3::new(0.0, 0.0, 1.0);
        w.add_hinge(torso, head, at + Vec3::new(0.9, 1.6, 0.0), side);
        let mut legs = [0; 4];
        for (k, (x, z)) in [(0.6, 0.3), (0.6, -0.3), (-0.6, 0.3), (-0.6, -0.3)].into_iter().enumerate() {
            legs[k] = spawn(w, id + 2 + k as u32, at + Vec3::new(x, 0.45, z), 1.0, Self::LEG_HALF);
            w.add_hinge(torso, legs[k], at + Vec3::new(x, 0.9, z), side);
        }
        let cow = Self { torso, head, legs };
        for i in cow.parts() {
            let b = &mut w.bodies[i];
            b.friction = 0.8;
            b.restitution = 0.1;
            b.angular_damping = 0.8;
            b.linear_damping = 0.1;
            b.asleep = true;
            b.sleep_time = 10.0;
        }
        cow
    }

    pub fn parts(&self) -> [usize; 6] {
        let [a, b, c, d] = self.legs;
        [self.torso, self.head, a, b, c, d]
    }

    /// Push the upper flank along `direction`; the cow wobbles and tips over.
    pub fn punch(&self, w: &mut PhysicsWorld, direction: Vec3) {
        for i in self.parts() {
            w.bodies[i].wake();
        }
        let torso = &mut w.bodies[self.torso];
        let d = direction.normalized();
        let point = torso.transform.position + Vec3::new(0.0, 0.3, 0.0) - d * Self::TORSO_HALF.z;
        torso.apply_impulse_at(d * COW_PUNCH, point);
    }
}

/// The player's arm: a kinematic box that jabs along +Z into the cow once.
#[derive(Clone, Copy, Debug)]
pub struct Arm {
    pub body: usize,
    start: Vec3,
    time: f32,
    pub has_hit: bool,
}

impl Arm {
    pub const HALF: Vec3 = Vec3::new(0.12, 0.12, 0.5);
    const REACH: f32 = 1.0;
    /// Seconds to extend; pulling back takes the same.
    const SWING: f32 = 0.25;

    pub fn spawn(w: &mut PhysicsWorld, id: u32, cow: &Cow) -> Self {
        let torso = w.bodies[cow.torso].transform.position;
        let gap = Cow::TORSO_HALF.z + Self::HALF.z + 0.02 + Self::REACH;
        let start = torso + Vec3::new(0.0, 0.3, -gap);
        let body = spawn(w, id, start, 0.0, Self::HALF);
        Self { body, start, time: 0.0, has_hit: false }
    }

    /// Call once before every step after the swing should begin.
    /// Returns true on the step the punch lands (time for the smoke puff).
    pub fn update(&mut self, w: &mut PhysicsWorld, cow: &Cow) -> bool {
        self.time += w.config.fixed_dt;
        let phase = (self.time / Self::SWING).min(2.0);
        let out = if phase < 1.0 { phase * phase } else { 2.0 - phase };
        w.bodies[self.body].transform.position = self.start + Vec3::new(0.0, 0.0, Self::REACH * out);
        // Once the fall is over, damp the leftover jitter so the cow can sleep.
        if self.time > 2.0 {
            for i in cow.parts() {
                let b = &mut w.bodies[i];
                let slow = b.velocity.length() < 0.3 && b.angular_velocity.length() < 0.8;
                b.angular_damping = if slow { 8.0 } else { 0.8 };
                b.linear_damping = if slow { 3.0 } else { 0.1 };
            }
        }
        let lands = phase >= 1.0 && !self.has_hit;
        if lands {
            self.has_hit = true;
            cow.punch(w, Vec3::new(0.0, 0.0, 1.0));
        }
        lands
    }
}

/// A shelf with a stack of three jewels and a ring that drops onto it.
#[derive(Clone, Copy, Debug)]
pub struct Shelf {
    pub board: usize,
    /// Bottom to top.
    pub jewels: [usize; 3],
    pub ring: usize,
}

impl Shelf {
    pub const BOARD_HALF: Vec3 = Vec3::new(1.2, 0.05, 0.4);
    pub const JEWEL_HALF: [f32; 3] = [0.14, 0.11, 0.08];
    /// The ring collides as a small sphere; draw a torus around it.
    pub const RING_RADIUS: f32 = 0.08;

    /// `at` is the centre of the board. Uses 5 ids from `id`.
    pub fn spawn(w: &mut PhysicsWorld, id: u32, at: Vec3) -> Self {
        let board = spawn(w, id, at, 0.0, Self::BOARD_HALF);
        let mut top = at.y + Self::BOARD_HALF.y;
        let mut jewels = [0; 3];
        for (k, h) in Self::JEWEL_HALF.into_iter().enumerate() {
            let p = Vec3::new(at.x - 0.5, top + h, at.z);
            jewels[k] = spawn(w, id + 1 + k as u32, p, h * 4.0, Vec3::new(h, h, h));
            w.bodies[jewels[k]].friction = 0.8;
            top += 2.0 * h;
        }
        let mut t = Transform::identity();
        t.position = Vec3::new(at.x + 0.4, at.y + 0.9, at.z);
        let mut ring = RigidBody::dynamic(EntityId(id + 4), t, 0.1, Self::RING_RADIUS);
        ring.restitution = 0.7;
        ring.friction = 0.4;
        ring.angular_damping = 1.0;
        w.add_body(ring);
        Self { board, jewels, ring: w.bodies.len() - 1 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PhysicsConfig;

    fn world() -> PhysicsWorld {
        let mut w = PhysicsWorld::new(PhysicsConfig::default());
        w.add_body(RigidBody::plane(EntityId(0), Vec3::new(0.0, 1.0, 0.0), 0.0));
        w
    }

    fn up(w: &PhysicsWorld, i: usize) -> f32 {
        w.bodies[i].orientation.rotate(Vec3::new(0.0, 1.0, 0.0)).y
    }

    #[test]
    fn cow_stands_still_for_five_seconds() {
        let mut w = world();
        Cow::spawn(&mut w, 1, Vec3::ZERO);
        let before = w.bodies.clone();
        for _ in 0..300 {
            w.step_fixed();
        }
        for (a, b) in w.bodies.iter().zip(&before) {
            assert_eq!(a.transform, b.transform);
        }
    }

    #[test]
    fn punch_tips_the_cow_over_and_it_comes_to_rest() {
        let mut w = world();
        let cow = Cow::spawn(&mut w, 1, Vec3::ZERO);
        let mut arm = Arm::spawn(&mut w, 20, &cow);
        let mut hits = 0;
        for step in 0..720 {
            hits += u32::from(arm.update(&mut w, &cow));
            w.step_fixed();
            for i in cow.parts() {
                let b = w.bodies[i];
                let p = b.transform.position;
                assert!(p.y > 0.05 && p.length() < 6.0 && b.velocity.length() < 12.0, "step {step}: {p:?}");
            }
        }
        assert_eq!(hits, 1);
        let t = w.bodies[cow.torso];
        assert!(up(&w, cow.torso) < 0.5 && t.transform.position.y < 0.9, "up {} at {:?}", up(&w, cow.torso), t.transform.position);
        assert!(cow.parts().iter().all(|&i| w.bodies[i].asleep), "still moving");
    }

    #[test]
    fn jewels_stay_stacked_and_the_ring_bounces() {
        let mut w = world();
        let shelf = Shelf::spawn(&mut w, 1, Vec3::new(0.0, 1.0, 0.0));
        let start: Vec<_> = shelf.jewels.iter().map(|&i| w.bodies[i].transform.position).collect();
        let (mut bounces, mut falling) = (0, false);
        for _ in 0..600 {
            w.step_fixed();
            let vy = w.bodies[shelf.ring].velocity.y;
            if falling && vy > 0.3 {
                bounces += 1;
            }
            falling = vy < -0.3 || (falling && vy <= 0.3);
            for (&i, s) in shelf.jewels.iter().zip(&start) {
                assert!((w.bodies[i].transform.position - *s).length() < 0.03, "jewel moved");
            }
        }
        assert!(bounces >= 2, "bounces {bounces}");
        assert!(w.bodies[shelf.ring].asleep && shelf.jewels.iter().all(|&i| w.bodies[i].asleep));
    }
}
