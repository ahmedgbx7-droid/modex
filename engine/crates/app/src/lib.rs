#![allow(clippy::all)]
mod game;
mod scenes;
mod video;

#[cfg(target_os = "android")]
mod android_main;

pub use scenes::{record, MaterialData, Show, FPS};
pub use game::{DemoGame, Game, GameInput};
pub use video::{FfmpegCapture, FfmpegPipe};

use engine_core::{FrameInfo, Scene};
use engine_physics::PhysicsWorld;
use engine_render::{Camera, Renderer};

pub struct Engine<R> {
    pub scene: Scene,
    pub physics: PhysicsWorld,
    pub renderer: R,
    frame: u64,
    time: f64,
}

impl<R: Renderer> Engine<R> {
    pub fn new(physics: PhysicsWorld, renderer: R) -> Self {
        Self {
            scene: Scene::default(),
            physics,
            renderer,
            frame: 0,
            time: 0.0,
        }
    }

    pub fn sync_scene_from_physics(&mut self) {
        for body in &self.physics.bodies {
            if let Some(object) = self.scene.objects.iter_mut().find(|object| object.id == body.entity) {
                object.transform = body.transform;
            }
        }
    }

    pub fn tick(&mut self, elapsed: f32, camera: &Camera) -> Result<FrameInfo, R::Error> {
        self.physics.advance(elapsed);
        self.sync_scene_from_physics();
        self.renderer.begin_frame(camera)?;
        self.renderer.submit_scene(&self.scene)?;
        self.renderer.end_frame()?;
        self.frame += 1;
        self.time += elapsed.max(0.0) as f64;
        Ok(FrameInfo::new(self.frame, self.time, elapsed))
    }
}

#[no_mangle]
pub extern "C" fn engine_version() -> u32 {
    1
}
