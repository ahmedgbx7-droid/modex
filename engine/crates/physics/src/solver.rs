//! C3: sequential impulses with warm starting, and island sleeping.

use crate::scratch::Scratch;
use crate::{cross, Contact, Joint, RigidBody};
use engine_core::Vec3;

/// Seconds a body must stay slow before its island may sleep.
const SLEEP_TIME: f32 = 0.5;
/// Squared linear and angular speed that counts as slow.
const SLEEP_SPEED2: f32 = 0.01;
const BETA: f32 = 0.2;
const SLOP: f32 = 0.005;
/// Impacts slower than this do not bounce.
const BOUNCE_SPEED: f32 = 1.0;

/// Impulse remembered from the previous step.
#[derive(Clone, Copy)]
pub(crate) struct Cached {
    a: usize,
    b: usize,
    point: Vec3,
    normal: f32,
    friction: Vec3,
}

fn restless(b: &RigidBody) -> bool {
    b.sleep_time < SLEEP_TIME
        || b.velocity.dot(b.velocity) > SLEEP_SPEED2
        || b.angular_velocity.dot(b.angular_velocity) > SLEEP_SPEED2
        || b.force != Vec3::ZERO
        || b.acceleration != Vec3::ZERO
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// An island of touching dynamic bodies sleeps or wakes as a whole.
pub(crate) fn update_sleep(bodies: &mut [RigidBody], contacts: &[Contact], joints: &[Joint], parent: &mut Vec<usize>, awake: &mut Vec<bool>) {
    parent.clear();
    parent.extend(0..bodies.len());
    let touching = contacts.iter().map(|c| (c.a, c.b));
    for (i, j) in touching.chain(joints.iter().map(|j| (j.a, j.b))) {
        if !bodies[i].is_static() && !bodies[j].is_static() {
            let (a, b) = (root(parent, i), root(parent, j));
            parent[a] = b;
        }
    }
    awake.clear();
    awake.resize(bodies.len(), false);
    for i in 0..bodies.len() {
        if restless(&bodies[i]) {
            awake[root(parent, i)] = true;
        }
    }
    for i in 0..bodies.len() {
        let asleep = !awake[root(parent, i)];
        let b = &mut bodies[i];
        if b.is_static() {
            continue;
        }
        if b.asleep && !asleep {
            b.sleep_time = 0.0;
        }
        b.asleep = asleep;
        if asleep {
            b.velocity = Vec3::ZERO;
            b.angular_velocity = Vec3::ZERO;
        }
    }
}

pub(crate) fn update_timers(bodies: &mut [RigidBody], dt: f32) {
    for b in bodies.iter_mut().filter(|b| !b.is_static() && !b.asleep) {
        let slow = b.velocity.dot(b.velocity) <= SLEEP_SPEED2
            && b.angular_velocity.dot(b.angular_velocity) <= SLEEP_SPEED2;
        b.sleep_time = if slow { b.sleep_time + dt } else { 0.0 };
    }
}

pub(crate) struct Row {
    a: usize,
    b: usize,
    point: Vec3,
    ra: Vec3,
    rb: Vec3,
    /// Normal followed by two tangents.
    dir: [Vec3; 3],
    mass: [f32; 3],
    impulse: [f32; 3],
    target: f32,
    friction: f32,
}

fn relative_velocity(bodies: &[RigidBody], r: &Row) -> Vec3 {
    let (a, b) = (&bodies[r.a], &bodies[r.b]);
    b.velocity + cross(b.angular_velocity, r.rb) - a.velocity - cross(a.angular_velocity, r.ra)
}

fn push(bodies: &mut [RigidBody], r: &Row, impulse: Vec3) {
    for (i, arm, j) in [(r.a, r.ra, impulse * -1.0), (r.b, r.rb, impulse)] {
        let body = &mut bodies[i];
        if !body.is_static() {
            body.velocity += j * body.inverse_mass;
            let spin = body.apply_inverse_inertia(cross(arm, j));
            body.angular_velocity += spin;
        }
    }
}

pub(crate) fn solve(
    bodies: &mut [RigidBody],
    joints: &[Joint],
    cache: &mut Vec<Cached>,
    scratch: &mut Scratch,
    dt: f32,
    iterations: u32,
) {
    let active = |b: &RigidBody| !b.is_static() && !b.asleep;
    let Scratch { contacts, rows, kept, .. } = scratch;
    rows.clear();
    kept.clear();
    for c in contacts.iter() {
        let (a, b) = (&bodies[c.a], &bodies[c.b]);
        // The cache is sorted by pair, so look only at this pair's entries.
        let start = cache.partition_point(|o| (o.a, o.b) < (c.a, c.b));
        let old = cache[start..]
            .iter()
            .take_while(|o| (o.a, o.b) == (c.a, c.b))
            .find(|o| (o.point - c.point).length() < 0.05);
        if !active(a) && !active(b) {
            // Keep sleeping impulses so a woken stack starts warm.
            kept.extend(old.copied());
            continue;
        }
        let n = c.normal;
        let axis = if n.x.abs() < 0.7 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 1.0, 0.0) };
        let t = cross(n, axis).normalized();
        let dir = [n, t, cross(n, t)];
        let (ra, rb) = (c.point - a.transform.position, c.point - b.transform.position);
        let mass = dir.map(|d| {
            let turn = |body: &RigidBody, r: Vec3| {
                d.dot(cross(body.apply_inverse_inertia(cross(r, d)), r))
            };
            let k = a.inverse_mass + b.inverse_mass + turn(a, ra) + turn(b, rb);
            if k > 0.0 { 1.0 / k } else { 0.0 }
        });
        let impulse = old.map_or([0.0; 3], |o| {
            [o.normal, o.friction.dot(dir[1]), o.friction.dot(dir[2])]
        });
        let mut row = Row {
            a: c.a,
            b: c.b,
            point: c.point,
            ra,
            rb,
            dir,
            mass,
            impulse,
            target: BETA / dt * (c.depth - SLOP).max(0.0),
            friction: (a.friction * b.friction).max(0.0).sqrt(),
        };
        let speed = relative_velocity(bodies, &row).dot(n);
        if speed < -BOUNCE_SPEED {
            row.target = row.target.max(-speed * a.restitution.max(b.restitution));
        }
        rows.push(row);
    }
    // Warm start only after every bounce speed has been measured.
    for r in rows.iter() {
        let j = r.dir[0] * r.impulse[0] + r.dir[1] * r.impulse[1] + r.dir[2] * r.impulse[2];
        push(bodies, r, j);
    }
    for _ in 0..iterations {
        for joint in joints {
            joint.solve(bodies, dt);
        }
        for r in rows.iter_mut() {
            for k in [1, 2, 0] {
                let speed = relative_velocity(bodies, r).dot(r.dir[k]);
                let target = if k == 0 { r.target } else { 0.0 };
                let mut total = r.impulse[k] + (target - speed) * r.mass[k];
                total = if k == 0 {
                    total.max(0.0)
                } else {
                    let limit = r.friction * r.impulse[0];
                    total.clamp(-limit, limit)
                };
                let delta = total - r.impulse[k];
                r.impulse[k] = total;
                push(bodies, r, r.dir[k] * delta);
            }
        }
    }
    kept.extend(rows.iter().map(|r| Cached {
        a: r.a,
        b: r.b,
        point: r.point,
        normal: r.impulse[0],
        friction: r.dir[1] * r.impulse[1] + r.dir[2] * r.impulse[2],
    }));
    kept.sort_unstable_by_key(|o| (o.a, o.b));
    std::mem::swap(cache, kept);
}

#[cfg(test)]
mod tests {
    use crate::*;
    use engine_core::{EntityId, Transform, Vec3};

    fn body(x: f32, y: f32, mass: f32) -> RigidBody {
        let mut t = Transform::identity();
        t.position = Vec3::new(x, y, 0.0);
        RigidBody::dynamic(EntityId(0), t, mass, 1.0)
    }

    fn cube(x: f32, y: f32) -> RigidBody {
        let mut b = body(x, y, 1.0);
        b.set_box(Vec3::new(1.0, 1.0, 1.0));
        b
    }

    fn world() -> PhysicsWorld {
        let mut w = PhysicsWorld::new(PhysicsConfig::default());
        w.add_body(RigidBody::plane(EntityId(9), Vec3::new(0.0, 1.0, 0.0), 0.0));
        w
    }

    fn run(w: &mut PhysicsWorld, steps: u32) {
        for _ in 0..steps {
            w.step_fixed();
        }
    }

    #[test]
    fn ball_bounces() {
        let mut w = world();
        let mut ball = body(0.0, 3.0, 1.0);
        ball.restitution = 0.8;
        w.add_body(ball);
        let mut peak = 0.0_f32;
        let mut bounced = false;
        for _ in 0..100 {
            w.step_fixed();
            bounced |= w.bodies[1].velocity.y > 0.0;
            if bounced {
                peak = peak.max(w.bodies[1].transform.position.y);
            }
        }
        assert!(peak > 1.8 && peak < 2.6, "peak {peak}");
    }

    #[test]
    fn stack_stays_and_sleeps() {
        let mut w = world();
        for y in [1.0, 3.0, 5.0] {
            w.add_body(cube(0.0, y));
        }
        run(&mut w, 300);
        for (b, y) in w.bodies[1..].iter().zip([1.0, 3.0, 5.0]) {
            let p = b.transform.position;
            assert!((p.y - y).abs() < 0.1 && p.x.abs() < 0.1 && p.z.abs() < 0.1, "{p:?}");
            assert!(b.asleep);
        }
    }

    #[test]
    fn friction_stops_a_sliding_box() {
        let mut w = world();
        let mut b = cube(0.0, 1.0);
        b.velocity.x = 3.0;
        w.add_body(b);
        run(&mut w, 180);
        let x = w.bodies[1].transform.position.x;
        assert!(x > 0.5 && x < 1.4, "x {x}");
        assert!(w.bodies[1].velocity.length() < 0.05);
    }

    #[test]
    fn impact_wakes_a_sleeper() {
        let mut w = world();
        w.add_body(body(0.0, 1.0, 1.0));
        run(&mut w, 120);
        assert!(w.bodies[1].asleep);
        let mut hitter = body(-4.0, 1.0, 1.0);
        hitter.velocity.x = 8.0;
        w.add_body(hitter);
        run(&mut w, 40);
        assert!(!w.bodies[1].asleep && w.bodies[1].transform.position.x > 0.1);
    }
}
