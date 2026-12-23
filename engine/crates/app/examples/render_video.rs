use engine_app::{Engine,FfmpegCapture};
use engine_core::{EntityId,SceneObject,Transform};
use engine_physics::{PhysicsConfig,PhysicsWorld,RigidBody};
use engine_render::{Camera,NullRenderer,Renderer};

fn main()->Result<(),Box<dyn std::error::Error>> {
 let width=320; let height=180; let fps=30; let frames=fps*10;
 let mut physics=PhysicsWorld::new(PhysicsConfig::default());
 let id=EntityId(1); physics.add_body(RigidBody::dynamic(id,Transform::identity(),1.0,0.5));
 let mut engine=Engine::new(physics,NullRenderer::default());
 engine.scene.objects.push(SceneObject{id,transform:Transform::identity(),mesh:0,material:0});
 let mut pipe=FfmpegCapture{width,height,fps,output:"render.mp4".into()}.start()?;
 let camera=Camera::default(); let mut rgb=vec![0u8;width as usize*height as usize*3];
 for _ in 0..frames { engine.tick(1.0/fps as f32,&camera)?; engine.renderer.read_rgb_frame(width,height,&mut rgb)?; pipe.write_rgb_frame(&rgb)?; }
 pipe.finish()?; Ok(())
}
