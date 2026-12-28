//! C3: sequential impulses with warm starting, and island sleeping.

use crate::pool::pool;
use crate::scratch::Scratch;
use crate::events::{MAX_EVENTS, MAX_SCRAPES, MIN_EVENT_SPEED, MIN_SCRAPE_DURATION, MIN_SCRAPE_SPEED, ROLL_SLIP_RATIO};
use crate::{cross, Contact, ContactEvent, Joint, RigidBody, ScrapeEvent};
use engine_core::Vec3;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Below this many contacts, waking the workers costs more than it saves.
const PARALLEL_ROWS: usize = 256;
/// Small islands are grouped until a chunk has at least this many rows.
const CHUNK_ROWS: usize = 64;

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

/// The part of a body the iterations touch, packed so they stay in cache.
#[derive(Clone, Copy)]
pub(crate) struct Velocity {
    linear: Vec3,
    angular: Vec3,
}

fn load(vel: &mut Vec<Velocity>, bodies: &[RigidBody]) {
    vel.clear();
    vel.extend(bodies.iter().map(|b| Velocity { linear: b.velocity, angular: b.angular_velocity }));
}

fn store(vel: &[Velocity], bodies: &mut [RigidBody]) {
    for (b, v) in bodies.iter_mut().zip(vel) {
        b.velocity = v.linear;
        b.angular_velocity = v.angular;
    }
}

pub(crate) struct Row {
    island: usize,
    /// Position in contact order, kept within an island.
    order: usize,
    a: usize,
    b: usize,
    point: Vec3,
    /// `ra x dir` and `rb x dir`, and the same after inverse inertia.
    arm_a: [Vec3; 3],
    arm_b: [Vec3; 3],
    spin_a: [Vec3; 3],
    spin_b: [Vec3; 3],
    inv_a: f32,
    inv_b: f32,
    /// Normal followed by two tangents.
    dir: [Vec3; 3],
    mass: [f32; 3],
    impulse: [f32; 3],
    target: f32,
    friction: f32,
    /// Closing speed if this pair has just been hit, else zero.
    hit: f32,
    slide: f32,
}

/// Speed of `b` relative to `a` along direction `k`.
///
/// # Safety
/// `vel` must cover both bodies and no other thread may be writing to them.
#[inline]
unsafe fn speed_along(vel: *mut Velocity, r: &Row, k: usize) -> f32 {
    let (a, b) = (*vel.add(r.a), *vel.add(r.b));
    r.dir[k].dot(b.linear - a.linear) + b.angular.dot(r.arm_b[k]) - a.angular.dot(r.arm_a[k])
}

/// Apply an impulse of size `j` along direction `k`. A static side is never
/// written, so islands on different threads may share it.
///
/// # Safety
/// As for `speed_along`.
#[inline]
unsafe fn push(vel: *mut Velocity, r: &Row, k: usize, j: f32) {
    if r.inv_a != 0.0 {
        let a = &mut *vel.add(r.a);
        a.linear += r.dir[k] * (-j * r.inv_a);
        a.angular += r.spin_a[k] * -j;
    }
    if r.inv_b != 0.0 {
        let b = &mut *vel.add(r.b);
        b.linear += r.dir[k] * (j * r.inv_b);
        b.angular += r.spin_b[k] * j;
    }
}

/// One pass of sequential impulses over `rows`.
///
/// # Safety
/// As for `speed_along`, for every row.
unsafe fn iterate(vel: *mut Velocity, rows: &mut [Row]) {
    for r in rows {
        for k in [1, 2, 0] {
            let speed = speed_along(vel, r, k);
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
            push(vel, r, k, delta);
        }
    }
}

/// Cut rows sorted by island into ranges that end on island boundaries.
fn split(rows: &[Row], chunks: &mut Vec<(usize, usize)>) {
    chunks.clear();
    let mut start = 0;
    for end in 1..=rows.len() {
        if end == rows.len() || (end - start >= CHUNK_ROWS && rows[end].island != rows[end - 1].island) {
            chunks.push((start, end));
            start = end;
        }
    }
}

/// Solve each chunk on whichever thread is free. False if it was not done.
fn solve_parallel(vel: &mut [Velocity], rows: &mut [Row], chunks: &[(usize, usize)], iterations: u32) -> bool {
    let next = AtomicUsize::new(0);
    // Addresses, because raw pointers cannot be shared between threads.
    let (vel, rows) = (vel.as_mut_ptr() as usize, rows.as_mut_ptr() as usize);
    pool().try_run(&|| {
        while let Some(&(start, end)) = chunks.get(next.fetch_add(1, Ordering::Relaxed)) {
            // SAFETY: each chunk is taken once, its rows are its own, and no
            // two chunks contain the same dynamic body.
            unsafe {
                let part = std::slice::from_raw_parts_mut((rows as *mut Row).add(start), end - start);
                for _ in 0..iterations {
                    iterate(vel as *mut Velocity, part);
                }
            }
        }
    })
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
    let Scratch { contacts, rows, kept, vel, parent, chunks, .. } = scratch;
    load(vel, bodies);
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
        let arm_a = dir.map(|d| cross(ra, d));
        let arm_b = dir.map(|d| cross(rb, d));
        let spin = |body: &RigidBody, arm: Vec3| {
            if body.is_static() { Vec3::ZERO } else { body.apply_inverse_inertia(arm) }
        };
        let spin_a = arm_a.map(|v| spin(a, v));
        let spin_b = arm_b.map(|v| spin(b, v));
        let mass = [0, 1, 2].map(|i| {
            let k = a.inverse_mass + b.inverse_mass + arm_a[i].dot(spin_a[i]) + arm_b[i].dot(spin_b[i]);
            if k > 0.0 { 1.0 / k } else { 0.0 }
        });
        let impulse = old.map_or([0.0; 3], |o| {
            [o.normal, o.friction.dot(dir[1]), o.friction.dot(dir[2])]
        });
        let mut row = Row {
            island: root(parent, if a.is_static() { c.b } else { c.a }),
            order: rows.len(),
            a: c.a,
            b: c.b,
            point: c.point,
            arm_a,
            arm_b,
            spin_a,
            spin_b,
            inv_a: a.inverse_mass,
            inv_b: b.inverse_mass,
            dir,
            mass,
            impulse,
            target: BETA / dt * (c.depth - SLOP).max(0.0),
            friction: (a.friction * b.friction).max(0.0).sqrt(),
            hit: 0.0,
            slide: 0.0,
        };
        // SAFETY: `vel` covers every body and only this thread is running.
        let speed = unsafe { speed_along(vel.as_mut_ptr(), &row, 0) };
        if speed < -BOUNCE_SPEED {
            row.target = row.target.max(-speed * a.restitution.max(b.restitution));
        }
        // A pair is heard when it starts touching, or is struck hard again.
        let touched = cache.get(start).is_some_and(|o| (o.a, o.b) == (c.a, c.b));
        let loud = if touched { BOUNCE_SPEED } else { MIN_EVENT_SPEED };
        if -speed > loud {
            row.hit = -speed;
            // SAFETY: as above.
            let [u, v] = [1, 2].map(|k| unsafe { speed_along(vel.as_mut_ptr(), &row, k) });
            row.slide = (u * u + v * v).sqrt();
        }
        rows.push(row);
    }
    // Warm start only after every bounce speed has been measured.
    for r in rows.iter() {
        for k in 0..3 {
            // SAFETY: as above.
            unsafe { push(vel.as_mut_ptr(), r, k, r.impulse[k]) };
        }
    }
    // Islands do not affect each other, so grouping their rows changes no result.
    rows.sort_unstable_by_key(|r| (r.island, r.order));
    split(rows, chunks);
    // Joints are not part of the islands' rows, so they keep the solve serial.
    let done = joints.is_empty()
        && rows.len() >= PARALLEL_ROWS
        && chunks.len() > 1
        && solve_parallel(vel, rows, chunks, iterations);
    if !done {
        for _ in 0..iterations {
            // Joints work on the bodies, so hand the velocities over and back.
            if !joints.is_empty() {
                store(vel, bodies);
                for joint in joints {
                    joint.solve(bodies, dt);
                }
                load(vel, bodies);
            }
            // SAFETY: `vel` covers every body and only this thread is running.
            unsafe { iterate(vel.as_mut_ptr(), rows) };
        }
    }
    store(vel, bodies);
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

/// One event for each pair that was hit in the solved step.
pub(crate) fn report(rows: &[Row], time_s: f32, events: &mut Vec<ContactEvent>) {
    for pair in rows.chunk_by(|x, y| (x.a, x.b) == (y.a, y.b)) {
        let Some(hard) = pair.iter().max_by(|x, y| x.hit.total_cmp(&y.hit)) else { continue };
        if hard.hit <= 0.0 || events.len() >= MAX_EVENTS {
            continue;
        }
        let sum = pair.iter().fold(Vec3::ZERO, |sum, r| sum + r.point);
        events.push(ContactEvent {
            time_s,
            position: sum * (1.0 / pair.len() as f32),
            impulse: pair.iter().map(|r| r.impulse[0]).sum(),
            normal_speed: hard.hit,
            tangent_speed: hard.slide,
            body_a: hard.a,
            body_b: hard.b,
        });
    }
}

/// A pair of bodies currently sliding or rolling together.
struct ActiveScrape {
    a: usize,
    b: usize,
    start_s: f32,
    pos_sum: Vec3,
    speed_sum: f32,
    rolling_steps: u32,
    steps: u32,
    /// Still touching and moving in the current step.
    seen: bool,
}

/// Tracks moving contacts between calls to `report_scrapes`.
pub(crate) struct ScrapeState {
    active: Vec<ActiveScrape>,
}

/// Room for the moving pairs of a sizeable scene, taken once rather than mid-step.
impl Default for ScrapeState {
    fn default() -> Self {
        Self { active: Vec::with_capacity(1024) }
    }
}

fn close_scrape(s: &ActiveScrape, end_s: f32, out: &mut Vec<ScrapeEvent>) {
    let duration = end_s - s.start_s;
    if duration < MIN_SCRAPE_DURATION || s.steps == 0 || out.len() >= MAX_SCRAPES {
        return;
    }
    out.push(ScrapeEvent {
        start_s: s.start_s,
        duration_s: duration,
        position: s.pos_sum * (1.0 / s.steps as f32),
        speed: s.speed_sum / s.steps as f32,
        rolling: s.rolling_steps * 2 >= s.steps,
        body_a: s.a,
        body_b: s.b,
    });
}

/// Slip at the contact point: the part of the relative velocity friction has
/// not cancelled, using the velocities `solve` already wrote back to `bodies`.
fn slip_speed(r: &Row, bodies: &[RigidBody]) -> f32 {
    let (a, b) = (&bodies[r.a], &bodies[r.b]);
    let rel = b.velocity - a.velocity;
    let u = r.dir[1].dot(rel) + b.angular_velocity.dot(r.arm_b[1]) - a.angular_velocity.dot(r.arm_a[1]);
    let v = r.dir[2].dot(rel) + b.angular_velocity.dot(r.arm_b[2]) - a.angular_velocity.dot(r.arm_a[2]);
    (u * u + v * v).sqrt()
}

/// How fast the two bodies move across the surface by translation alone: stays
/// large through a no-slip roll, where `slip_speed` falls to near zero.
fn surface_speed(r: &Row, bodies: &[RigidBody]) -> f32 {
    let rel = bodies[r.b].velocity - bodies[r.a].velocity;
    (r.dir[1].dot(rel).powi(2) + r.dir[2].dot(rel).powi(2)).sqrt()
}

/// Closes every scrape still in progress, as of `time_s`.
pub(crate) fn flush_scrapes(state: &mut ScrapeState, time_s: f32, out: &mut Vec<ScrapeEvent>) {
    for s in state.active.drain(..) {
        close_scrape(&s, time_s, out);
    }
}

/// Moving contact (sliding or rolling) for every pair still touching, using
/// the velocities `solve` has already written back to `bodies` this step.
pub(crate) fn report_scrapes(rows: &[Row], bodies: &[RigidBody], time_s: f32, state: &mut ScrapeState, out: &mut Vec<ScrapeEvent>) {
    // A flag per scrape, not a list per step: a warm step must not allocate.
    state.active.iter_mut().for_each(|s| s.seen = false);
    for pair in rows.chunk_by(|x, y| (x.a, x.b) == (y.a, y.b)) {
        let (a, b) = (pair[0].a, pair[0].b);
        let mut position = Vec3::ZERO;
        let (mut slip, mut speed) = (0.0f32, 0.0f32);
        for r in pair {
            position = position + r.point;
            slip = slip.max(slip_speed(r, bodies));
            speed = speed.max(surface_speed(r, bodies));
        }
        let speed = speed.max(slip);
        if speed < MIN_SCRAPE_SPEED {
            continue;
        }
        position = position * (1.0 / pair.len() as f32);
        let rolling = slip < ROLL_SLIP_RATIO * speed;
        match state.active.iter_mut().find(|s| (s.a, s.b) == (a, b)) {
            Some(s) => {
                s.pos_sum = s.pos_sum + position;
                s.speed_sum += speed;
                s.rolling_steps += rolling as u32;
                s.steps += 1;
                s.seen = true;
            }
            None => state.active.push(ActiveScrape {
                a,
                b,
                start_s: time_s,
                pos_sum: position,
                speed_sum: speed,
                rolling_steps: rolling as u32,
                steps: 1,
                seen: true,
            }),
        }
    }
    state.active.retain(|s| {
        if s.seen {
            true
        } else {
            close_scrape(s, time_s, out);
            false
        }
    });
}

#[cfg(test)]
mod tests {
    use crate::*;
    use engine_core::{EntityId, Transform, Vec3};

    fn run_scrapes(w: &mut PhysicsWorld, steps: u32) -> Vec<ScrapeEvent> {
        for _ in 0..steps {
            w.step_fixed();
        }
        w.flush_scrapes();
        w.take_scrapes()
    }

    #[test]
    fn a_sliding_box_scrapes_without_rolling() {
        let mut w = world();
        let mut b = cube(0.0, 1.0);
        b.velocity.x = 3.0;
        w.add_body(b);
        let scrapes = run_scrapes(&mut w, 180);
        assert!(scrapes.iter().any(|s| !s.rolling && s.speed > 0.2), "{scrapes:?}");
    }

    #[test]
    fn a_rolling_ball_scrapes_marked_rolling() {
        let mut w = world();
        let mut ball = body(0.0, 1.0, 1.0);
        ball.velocity.x = 2.0;
        w.add_body(ball);
        let scrapes = run_scrapes(&mut w, 240);
        assert!(scrapes.iter().any(|s| s.rolling && s.speed > 0.2), "{scrapes:?}");
    }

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
    fn parallel_islands_match_one_thread() {
        let build = || {
            let mut w = world();
            for i in 0..300 {
                let mut b = cube((i / 3 % 10) as f32 * 3.0, 1.0 + (i % 3) as f32 * 1.99);
                b.transform.position.z = (i / 30) as f32 * 3.0;
                w.add_body(b);
            }
            w
        };
        let mut many = build();
        run(&mut many, 60);
        let mut one = build();
        let guard = crate::pool::pool().caller.lock().unwrap();
        run(&mut one, 60);
        drop(guard);
        assert!(many.bodies == one.bodies);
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
