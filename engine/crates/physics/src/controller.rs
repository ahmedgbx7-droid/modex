//! Character controller for games: a capsule player that walks, jumps and
//! climbs stairs, plus a scene raycast helper for aiming and interaction.
//!
//! The controller is kinematic: every update it writes a velocity into the
//! player's [RigidBody] and lets the world solver resolve contacts, then it
//! probes the ground with a downward raycast. Stairs are climbed by lifting
//! the capsule over the step when horizontal motion is blocked near the feet.

use crate::{PhysicsWorld, RayHit, RigidBody, Shape};
use engine_core::Vec3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharacterConfig {
    /// Horizontal speed in units per second.
    pub speed: f32,
    /// Instant upward velocity applied on jump.
    pub jump_speed: f32,
    /// Highest ledge the controller will step onto while walking.
    pub step_height: f32,
    /// Ground distance (from the capsule's lowest point) that counts as grounded.
    pub ground_skin: f32,
    /// Surfaces with slope (normal.y) below this are walls, not floors.
    pub max_slope: f32,
}

impl Default for CharacterConfig {
    fn default() -> Self {
        Self { speed: 5.0, jump_speed: 5.0, step_height: 0.35, ground_skin: 0.15, max_slope: 0.7 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharacterController {
    /// Index of the player's capsule in the world's body list.
    pub body: usize,
    pub config: CharacterConfig,
    pub grounded: bool,
    pub ground_normal: Vec3,
}

impl CharacterController {
    pub fn new(body: usize) -> Self {
        Self { body, config: CharacterConfig::default(), grounded: false, ground_normal: Vec3::ZERO }
    }

    /// Half height of the capsule segment, 0 when the body is not a capsule.
    fn half(&self, w: &PhysicsWorld) -> f32 {
        match w.bodies[self.body].shape {
            Shape::Capsule { half_height } => half_height,
            _ => 0.0,
        }
    }

    /// Downward scene raycast from the capsule's centre; skips the player itself.
    pub fn ground_probe(&self, w: &PhysicsWorld) -> Option<RayHit> {
        let b = &w.bodies[self.body];
        let reach = self.half(w) + b.radius + self.config.ground_skin + 0.05;
        w.raycast(b.transform.position, Vec3::new(0.0, -1.0, 0.0), reach)
            .filter(|h| h.body != self.body)
    }

    /// Move the player for one frame. "wish_dir" is the intended direction in
    /// the horizontal plane (flattened and normalized), "jump" requests a jump,
    /// "dt" is the frame time in seconds.
    pub fn update(&mut self, w: &mut PhysicsWorld, wish_dir: Vec3, jump: bool, dt: f32) {
        let hit = self.ground_probe(w);
        let rising = w.bodies[self.body].velocity.y > 0.1;
        self.grounded = hit.is_some() && !rising;
        self.ground_normal = hit.map(|h| h.normal).unwrap_or(Vec3::new(0.0, 1.0, 0.0));

        // Flatten the wish direction onto the horizontal plane.
        let mut dir = Vec3::new(wish_dir.x, 0.0, wish_dir.z);
        if dir.length() > 1e-6 {
            dir = dir.normalized();
        } else {
            dir = Vec3::ZERO;
        }

        let before = w.bodies[self.body].transform.position;
        let mut velocity = dir * self.config.speed;
        if self.grounded && jump {
            velocity = velocity + Vec3::new(0.0, self.config.jump_speed, 0.0);
            self.grounded = false;
        }
        if !self.grounded {
            // In air: keep whatever vertical speed the world gave us.
            velocity = velocity + Vec3::new(0.0, w.bodies[self.body].velocity.y, 0.0);
        }
        w.bodies[self.body].velocity = velocity;
        w.advance(dt);

        // Blocked horizontally with free headroom? Lift the capsule over the step.
        let after = w.bodies[self.body].transform.position;
        let moved = Vec3::new(after.x - before.x, 0.0, after.z - before.z);
        let wanted = dir * (self.config.speed * dt);
        let blocked = dir != Vec3::ZERO && moved.dot(dir) < wanted.length() * 0.4;
        if blocked {
            self.try_step(w, dir, before);
        }
        self.grounded = self.ground_probe(w).is_some();
    }

    /// Lift the capsule and redo the frame's motion; keep the lift only if the
    /// player ends up past where it was stuck (it cleared the step).
    fn try_step(&mut self, w: &mut PhysicsWorld, dir: Vec3, before: Vec3) {
        let start = w.bodies[self.body].transform.position;
        let step = self.config.step_height;
        for lift in [step, step * 0.5, step * 0.25] {
            w.bodies[self.body].transform.position = start + Vec3::new(0.0, lift, 0.0);
            w.bodies[self.body].velocity = dir * self.config.speed;
            w.advance(1.0 / 60.0);
            let now = w.bodies[self.body].transform.position;
            if now.x - before.x > 1e-3 || now.z - before.z > 1e-3 {
                return;
            }
            w.bodies[self.body].transform.position = start;
        }
    }

    /// Raycast against the whole scene, ignoring the player's own capsule.
    pub fn cast_scene(&self, w: &PhysicsWorld, origin: Vec3, direction: Vec3, max: f32) -> Option<RayHit> {
        w.raycast(origin, direction, max).filter(|h| h.body != self.body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PhysicsConfig;
    use engine_core::{EntityId, Transform};

    fn player(x: f32, y: f32) -> RigidBody {
        let mut t = Transform::identity();
        t.position = Vec3::new(x, y, 0.0);
        let mut b = RigidBody::dynamic(EntityId(1), t, 70.0, 0.4);
        b.set_capsule(0.4, 0.6);
        b
    }

    fn world() -> PhysicsWorld {
        PhysicsWorld::new(PhysicsConfig::default())
    }

    #[test]
    fn walks_forward_on_flat_ground() {
        let mut w = world();
        w.add_body(RigidBody::plane(EntityId(9), Vec3::new(0.0, 1.0, 0.0), 0.0));
        w.add_body(player(0.0, 1.05));
        let mut cc = CharacterController::new(1);
        let start = w.bodies[1].transform.position;
        for _ in 0..30 {
            cc.update(&mut w, Vec3::new(1.0, 0.0, 0.0), false, 1.0 / 60.0);
        }
        let now = w.bodies[1].transform.position;
        assert!(now.x - start.x > 1.5, "walked {}", now.x - start.x);
        assert!(now.y < 1.5 && now.y > 0.8, "stayed near the floor, y={}", now.y);
        assert!(cc.grounded);
    }

    #[test]
    fn idles_without_input() {
        let mut w = world();
        w.add_body(RigidBody::plane(EntityId(9), Vec3::new(0.0, 1.0, 0.0), 0.0));
        w.add_body(player(0.0, 1.05));
        let mut cc = CharacterController::new(1);
        for _ in 0..30 {
            cc.update(&mut w, Vec3::ZERO, false, 1.0 / 60.0);
        }
        let rest = w.bodies[1].transform.position;
        assert!(rest.x.abs() < 0.2 && rest.z.abs() < 0.2, "no drift, {:?}", rest);
        assert!((rest.y - 1.0).abs() < 0.15, "rests on the floor, y={}", rest.y);
        assert!(cc.grounded);
    }

    #[test]
    fn jumps_and_lands() {
        let mut w = world();
        w.add_body(RigidBody::plane(EntityId(9), Vec3::new(0.0, 1.0, 0.0), 0.0));
        w.add_body(player(0.0, 1.05));
        let mut cc = CharacterController::new(1);
        let mut peak: f32 = 1.05;
        for i in 0..180 {
            cc.update(&mut w, Vec3::ZERO, i == 0, 1.0 / 60.0);
            peak = peak.max(w.bodies[1].transform.position.y);
        }
        assert!(peak > 1.2, "reached a peak, {}", peak);
        assert!(cc.grounded, "landed again");
        assert!(w.bodies[1].transform.position.y < 1.5, "back near the floor");
    }

    #[test]
    fn walls_stop_the_player() {
        let mut w = world();
        // Static planes go first: the solver handles plane-vs-dynamic pairs in
        // that order, and static-static pairs are skipped by the broadphase.
        w.add_body(RigidBody::plane(EntityId(10), Vec3::new(-1.0, 0.0, 0.0), -2.0));
        w.add_body(RigidBody::plane(EntityId(9), Vec3::new(0.0, 1.0, 0.0), 0.0));
        w.add_body(player(0.0, 1.05));
        let mut cc = CharacterController::new(2);
        for _ in 0..60 {
            cc.update(&mut w, Vec3::new(1.0, 0.0, 0.0), false, 1.0 / 60.0);
        }
        assert!(w.bodies[2].transform.position.x < 2.6, "stopped at the wall, x={}", w.bodies[2].transform.position.x);
    }

    #[test]
    fn climbs_stairs() {
        let mut w = world();
        w.add_body(RigidBody::plane(EntityId(9), Vec3::new(0.0, 1.0, 0.0), 0.0));
        w.add_body(player(0.0, 1.05));
        // One step, 0.3 high: the controller should walk onto it.
        let mut step = RigidBody::dynamic(EntityId(11), Transform::identity(), 0.0, 0.0);
        step.set_box(Vec3::new(0.5, 0.15, 2.0));
        step.transform.position = Vec3::new(1.5, 0.15, 0.0);
        w.add_body(step);
        let mut cc = CharacterController::new(1);
        cc.config.step_height = 0.35;
        for _ in 0..120 {
            cc.update(&mut w, Vec3::new(1.0, 0.0, 0.0), false, 1.0 / 60.0);
        }
        let now = w.bodies[1].transform.position;
        assert!(now.x > 2.0, "passed the step, x={}", now.x);
        assert!(now.y > 0.55, "ended on top of the step, y={}", now.y);
    }

    #[test]
    fn scene_raycast_skips_the_player() {
        let mut w = world();
        w.add_body(RigidBody::plane(EntityId(9), Vec3::new(0.0, 1.0, 0.0), 0.0));
        w.add_body(player(0.0, 1.05));
        let mut crate_body = RigidBody::dynamic(EntityId(12), Transform::identity(), 1.0, 0.5);
        crate_body.set_box(Vec3::new(0.5, 0.5, 0.5));
        crate_body.transform.position = Vec3::new(3.0, 0.5, 0.0);
        w.add_body(crate_body);
        let cc = CharacterController::new(1);
        // Straight ahead through the crate position: must hit the crate, not the player.
        let hit = cc.cast_scene(&w, Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.0, 0.0), 100.0).unwrap();
        assert_eq!(hit.body, 2);
        assert!((hit.point.x - 2.5).abs() < 0.05);
        // Down from above the player's head: hits the floor.
        let down = cc.cast_scene(&w, Vec3::new(0.0, 2.0, 0.0), Vec3::new(0.0, -1.0, 0.0), 100.0).unwrap();
        assert_eq!(down.body, 0);
        assert!(down.point.y.abs() < 1e-4);
    }
}
