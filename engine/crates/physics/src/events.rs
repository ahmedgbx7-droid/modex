//! Impacts reported to the audio engine.

use crate::PhysicsWorld;
use engine_core::Vec3;
use engine_audio::{Body, Impact, Scrape};

/// Closing speed (m/s) below which a new touch is silent: a body set down or
/// briefly parting gains only about two steps of gravity.
pub(crate) const MIN_EVENT_SPEED: f32 = 0.4;
/// Unread events are dropped past this many.
pub(crate) const MAX_EVENTS: usize = 4096;

/// Two bodies hitting each other. Resting and sliding contact report nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactEvent {
    /// Simulated seconds since the world was created.
    pub time_s: f32,
    /// World point of the hit, averaged over the pair's contact points.
    pub position: Vec3,
    /// Normal impulse delivered in this step, N*s.
    pub impulse: f32,
    /// Closing speed along the normal before solving, m/s.
    pub normal_speed: f32,
    /// Sliding speed across the surface at the hit, m/s.
    pub tangent_speed: f32,
    /// Indices into `PhysicsWorld::bodies`.
    pub body_a: usize,
    pub body_b: usize,
}

impl PhysicsWorld {
    /// Events since the last call, oldest first.
    pub fn take_events(&mut self) -> Vec<ContactEvent> {
        std::mem::take(&mut self.events)
    }

    /// The form `engine_audio::render` takes. Both bodies must still exist.
    pub fn impact(&self, e: &ContactEvent) -> Impact {
        let body = |i: usize| {
            let b = &self.bodies[i];
            Body { material: b.sound, size: b.size() }
        };
        Impact {
            time_s: e.time_s,
            position: [e.position.x, e.position.y, e.position.z],
            normal_speed: e.normal_speed,
            a: body(e.body_a),
            b: body(e.body_b),
        }
    }

    /// Scrapes finished since the last call, oldest first. A touch still
    /// moving at the end of a simulation stays open until `flush_scrapes`.
    pub fn take_scrapes(&mut self) -> Vec<ScrapeEvent> {
        std::mem::take(&mut self.scrapes)
    }

    /// Closes every scrape still in progress, as of the last `step_fixed`. Call
    /// this once after the last step, so a touch still moving is not lost.
    pub fn flush_scrapes(&mut self) {
        let time_s = (self.steps as f64 * self.config.fixed_dt as f64) as f32;
        crate::solver::flush_scrapes(&mut self.scrape_state, time_s, &mut self.scrapes);
    }

    /// The form `engine_audio::add_scrapes` takes. Both bodies must still exist.
    pub fn scrape(&self, e: &ScrapeEvent) -> Scrape {
        let body = |i: usize| {
            let b = &self.bodies[i];
            Body { material: b.sound, size: b.size() }
        };
        Scrape {
            start_s: e.start_s,
            duration_s: e.duration_s,
            position: [e.position.x, e.position.y, e.position.z],
            speed: e.speed,
            rolling: e.rolling,
            a: body(e.body_a),
            b: body(e.body_b),
        }
    }
}

/// Tangential speed (m/s) below which a touch is not a scrape at all.
pub(crate) const MIN_SCRAPE_SPEED: f32 = 0.08;
/// Scrapes shorter than this many seconds are dropped as noise.
pub(crate) const MIN_SCRAPE_DURATION: f32 = 1.0 / 30.0;
/// Slip below this fraction of the surface speed counts as rolling, not sliding.
pub(crate) const ROLL_SLIP_RATIO: f32 = 0.25;
/// Unread scrapes are dropped past this many.
pub(crate) const MAX_SCRAPES: usize = 4096;

/// A stretch of sliding or rolling contact between two bodies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrapeEvent {
    /// Simulated seconds when the touch started moving.
    pub start_s: f32,
    pub duration_s: f32,
    /// World point of the touch, averaged over the pair's contact points and steps.
    pub position: Vec3,
    /// Speed the two surfaces moved across each other, m/s.
    pub speed: f32,
    /// True when the slip was a small fraction of that speed: rolling, not sliding.
    pub rolling: bool,
    pub body_a: usize,
    pub body_b: usize,
}

#[cfg(test)]
mod tests {
    use crate::*;
    use engine_core::{EntityId, Transform, Vec3};

    fn body(y: f32, radius: f32) -> RigidBody {
        let mut t = Transform::identity();
        t.position = Vec3::new(0.0, y, 0.0);
        RigidBody::dynamic(EntityId(0), t, 1.0, radius)
    }

    fn box_on_floor() -> PhysicsWorld {
        let mut w = PhysicsWorld::new(PhysicsConfig::default());
        w.add_body(RigidBody::plane(EntityId(9), Vec3::new(0.0, 1.0, 0.0), 0.0));
        let mut b = body(0.5, 0.5);
        b.set_box(Vec3::new(0.5, 0.5, 0.5));
        b.sound = SoundMaterial::Wood;
        w.add_body(b);
        w
    }

    fn run(w: &mut PhysicsWorld, steps: u32) -> Vec<ContactEvent> {
        for _ in 0..steps {
            w.step_fixed();
        }
        w.take_events()
    }

    #[test]
    fn resting_box_is_silent() {
        assert_eq!(run(&mut box_on_floor(), 300), Vec::new());
    }

    #[test]
    fn ball_dropped_on_a_box_is_heard_once_it_lands() {
        let mut w = box_on_floor();
        let mut ball = body(2.25, 0.25);
        ball.sound = SoundMaterial::Metal;
        w.add_body(ball);
        let events = run(&mut w, 300);
        let first = events[0];
        assert_eq!((first.body_a.min(first.body_b), first.body_a.max(first.body_b)), (1, 2), "{events:?}");
        assert!(first.normal_speed > 3.8 && first.normal_speed < 4.9, "{first:?}");
        assert!(first.time_s > 0.38 && first.time_s < 0.52, "{first:?}");
        assert!(first.impulse > 2.0 && (first.position.y - 1.0).abs() < 0.1, "{first:?}");
        // The landing and at most a few small hops, then quiet.
        assert!(events.len() <= 4 && events.iter().all(|e| e.time_s < 1.5), "{events:?}");
        let hit = w.impact(&first);
        let mut materials = [hit.a.material, hit.b.material];
        materials.sort_by_key(|m| *m as u8);
        assert_eq!(materials, [SoundMaterial::Wood, SoundMaterial::Metal]);
    }
}
