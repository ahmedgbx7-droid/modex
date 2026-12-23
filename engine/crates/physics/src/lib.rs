mod capsule;
mod ccd;
mod collision;
pub mod demo;
mod joints;
mod math;
mod scratch;
mod solver;

pub use collision::{broadphase, collide, Contact, Shape};

pub use capsule::RayHit;
pub use joints::{Joint, JointKind};
pub use math::{cross, Quat};

use engine_core::{EntityId, Transform, Vec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RigidBody {
    pub entity: EntityId,
    pub transform: Transform,
    pub velocity: Vec3,
    pub acceleration: Vec3,
    pub inverse_mass: f32,
    pub radius: f32,
    pub shape: Shape,
    pub orientation: Quat,
    pub angular_velocity: Vec3,
    /// Diagonal of the inverse inertia tensor in body space.
    pub inverse_inertia: Vec3,
    /// Accumulated for the next fixed step, then cleared.
    pub force: Vec3,
    pub torque: Vec3,
    pub linear_damping: f32,
    pub angular_damping: f32,
    /// 0 = no bounce, 1 = elastic. A pair uses the larger value.
    pub restitution: f32,
    /// Coulomb coefficient. A pair uses the geometric mean.
    pub friction: f32,
    pub asleep: bool,
    pub sleep_time: f32,
    /// Fraction of this step's motion allowed by continuous collision.
    travel: f32,
}

impl RigidBody {
    /// A dynamic solid sphere; `mass <= 0` makes it static.
    pub fn dynamic(entity: EntityId, transform: Transform, mass: f32, radius: f32) -> Self {
        let inverse_mass = if mass > 0.0 { 1.0 / mass } else { 0.0 };
        let i = 0.4 * mass * radius * radius;
        let ii = if i > 0.0 { 1.0 / i } else { 0.0 };
        Self {
            entity,
            transform,
            velocity: Vec3::ZERO,
            acceleration: Vec3::ZERO,
            inverse_mass,
            radius,
            shape: Shape::Sphere,
            orientation: Quat::IDENTITY,
            angular_velocity: Vec3::ZERO,
            inverse_inertia: Vec3::new(ii, ii, ii),
            force: Vec3::ZERO,
            torque: Vec3::ZERO,
            linear_damping: 0.0,
            angular_damping: 0.0,
            restitution: 0.0,
            friction: 0.5,
            asleep: false,
            sleep_time: 0.0,
            travel: 1.0,
        }
    }

    /// A static half-space below `dot(normal, p) == offset`.
    pub fn plane(entity: EntityId, normal: Vec3, offset: f32) -> Self {
        let mut body = Self::dynamic(entity, Transform::identity(), 0.0, 0.0);
        body.shape = Shape::Plane { normal: normal.normalized(), offset };
        body
    }

    /// Turn the body into a box with these half extents.
    pub fn set_box(&mut self, half: Vec3) {
        self.shape = Shape::Box { half };
        self.set_box_inertia(half);
    }

    /// Turn the body into a capsule; inertia is approximated by its bounding box.
    pub fn set_capsule(&mut self, radius: f32, half_height: f32) {
        self.radius = radius;
        self.shape = Shape::Capsule { half_height };
        self.set_box_inertia(Vec3::new(radius, half_height + radius, radius));
    }

    /// Use the inertia of a solid box with these half extents.
    pub fn set_box_inertia(&mut self, half: Vec3) {
        let k = 3.0 * self.inverse_mass;
        let inv = |d: f32| if d > 0.0 { k / d } else { 0.0 };
        self.inverse_inertia = Vec3::new(
            inv(half.y * half.y + half.z * half.z),
            inv(half.x * half.x + half.z * half.z),
            inv(half.x * half.x + half.y * half.y),
        );
    }

    pub fn is_static(&self) -> bool {
        self.inverse_mass == 0.0
    }

    /// World-space inverse inertia applied to `v`.
    pub fn apply_inverse_inertia(&self, v: Vec3) -> Vec3 {
        let l = self.orientation.conjugate().rotate(v);
        let i = self.inverse_inertia;
        self.orientation.rotate(Vec3::new(l.x * i.x, l.y * i.y, l.z * i.z))
    }

    /// Call after moving a sleeping body by hand.
    pub fn wake(&mut self) {
        self.asleep = false;
        self.sleep_time = 0.0;
    }

    pub fn apply_force_at(&mut self, force: Vec3, point: Vec3) {
        self.wake();
        self.force += force;
        self.torque += cross(point - self.transform.position, force);
    }

    pub fn apply_impulse_at(&mut self, impulse: Vec3, point: Vec3) {
        if self.is_static() {
            return;
        }
        self.wake();
        self.velocity += impulse * self.inverse_mass;
        let angular = cross(point - self.transform.position, impulse);
        self.angular_velocity += self.apply_inverse_inertia(angular);
    }

    /// Semi-implicit Euler. The gyroscopic term is ignored.
    fn integrate_velocity(&mut self, gravity: Vec3, dt: f32) {
        if !self.is_static() && !self.asleep {
            let a = gravity + self.acceleration + self.force * self.inverse_mass;
            self.velocity += a * dt;
            self.velocity = self.velocity * (1.0 / (1.0 + self.linear_damping * dt));
            self.angular_velocity += self.apply_inverse_inertia(self.torque) * dt;
            self.angular_velocity =
                self.angular_velocity * (1.0 / (1.0 + self.angular_damping * dt));
        }
        self.force = Vec3::ZERO;
        self.torque = Vec3::ZERO;
    }

    fn integrate_position(&mut self, dt: f32) {
        if !self.is_static() && !self.asleep {
            self.transform.position += self.velocity * (dt * self.travel);
            if self.angular_velocity != Vec3::ZERO {
                self.orientation = self.orientation.integrate(self.angular_velocity, dt);
                self.transform.rotation = self.orientation.to_euler();
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicsConfig {
    pub gravity: Vec3,
    pub fixed_dt: f32,
    /// Cap per `advance` so a long frame cannot stall the game.
    pub max_substeps: u32,
    /// Solver passes per step; more gives stiffer stacks.
    pub iterations: u32,
}

impl Default for PhysicsConfig {
    fn default() -> Self {
        Self {
            gravity: Vec3::new(0.0, -9.81, 0.0),
            fixed_dt: 1.0 / 60.0,
            max_substeps: 8,
            iterations: 12,
        }
    }
}

pub struct PhysicsWorld {
    pub config: PhysicsConfig,
    pub bodies: Vec<RigidBody>,
    /// Constraints between indices of `bodies`.
    pub joints: Vec<Joint>,
    accumulator: f32,
    cache: Vec<solver::Cached>,
    scratch: scratch::Scratch,
}

impl PhysicsWorld {
    pub fn new(config: PhysicsConfig) -> Self {
        Self { config, bodies: Vec::new(), joints: Vec::new(), accumulator: 0.0, cache: Vec::new(), scratch: Default::default() }
    }

    pub fn add_body(&mut self, body: RigidBody) {
        self.bodies.push(body);
    }

    /// Contacts between the bodies at their current poses.
    pub fn contacts(&self) -> Vec<Contact> {
        let mut scratch = scratch::Scratch::default();
        self.find_contacts(&mut scratch);
        scratch.contacts
    }

    fn find_contacts(&self, scratch: &mut scratch::Scratch) {
        collision::broadphase_into(&self.bodies, scratch);
        let scratch::Scratch { pairs, contacts, .. } = scratch;
        contacts.clear();
        for &(i, j) in pairs.iter() {
            // Jointed bodies do not collide with each other.
            let joined = |c: &Joint| (c.a.min(c.b), c.a.max(c.b)) == (i.min(j), i.max(j));
            if !self.joints.iter().any(joined) {
                collide(&self.bodies, i, j, contacts);
            }
        }
    }

    /// Run as many fixed steps as `elapsed` allows and return the count.
    pub fn advance(&mut self, elapsed: f32) -> u32 {
        let dt = self.config.fixed_dt;
        if dt <= 0.0 {
            return 0;
        }
        self.accumulator += elapsed.max(0.0);
        let mut steps = 0;
        while self.accumulator >= dt && steps < self.config.max_substeps {
            self.step_fixed();
            self.accumulator -= dt;
            steps += 1;
        }
        if self.accumulator >= dt {
            self.accumulator = 0.0;
        }
        steps
    }

    pub fn step_fixed(&mut self) {
        let (gravity, dt) = (self.config.gravity, self.config.fixed_dt);
        let mut s = std::mem::take(&mut self.scratch);
        self.find_contacts(&mut s);
        solver::update_sleep(&mut self.bodies, &s.contacts, &self.joints, &mut s.parent, &mut s.awake);
        for body in &mut self.bodies {
            body.integrate_velocity(gravity, dt);
        }
        let (joints, cache) = (&self.joints, &mut self.cache);
        solver::solve(&mut self.bodies, joints, cache, &mut s, dt, self.config.iterations);
        ccd::limit_travel(&mut self.bodies, dt);
        for body in &mut self.bodies {
            body.integrate_position(dt);
        }
        solver::update_timers(&mut self.bodies, dt);
        self.scratch = s;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ball(mass: f32) -> RigidBody {
        RigidBody::dynamic(EntityId(1), Transform::identity(), mass, 1.0)
    }

    #[test]
    fn free_fall_and_static() {
        let mut world = PhysicsWorld::new(PhysicsConfig::default());
        world.add_body(ball(1.0));
        let mut fixed = ball(0.0);
        fixed.transform.position.x = 10.0;
        world.add_body(fixed);
        for _ in 0..60 {
            world.step_fixed();
        }
        assert!((world.bodies[0].velocity.y + 9.81).abs() < 0.01);
        assert_eq!(world.bodies[1].transform.position, Vec3::new(10.0, 0.0, 0.0));
    }

    #[test]
    fn off_centre_impulse_spins() {
        let mut b = ball(1.0);
        b.apply_impulse_at(Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, 0.0, 0.0));
        assert!((b.velocity.y - 1.0).abs() < 1e-5);
        assert!((b.angular_velocity.z - 2.5).abs() < 1e-5);
    }

    #[test]
    fn quaternion_quarter_turn() {
        let q = Quat::IDENTITY.integrate(Vec3::new(0.0, 0.0, core::f32::consts::FRAC_PI_2), 1.0);
        let p = q.rotate(Vec3::new(1.0, 0.0, 0.0));
        assert!((p - Vec3::new(0.0, 1.0, 0.0)).length() < 1e-5);
    }

    #[test]
    fn substeps_are_capped() {
        let mut world = PhysicsWorld::new(PhysicsConfig::default());
        assert_eq!(world.advance(10.0), 8);
        assert_eq!(world.advance(0.0), 0);
    }
}
