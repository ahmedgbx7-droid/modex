use engine_core::{EntityId, Transform, Vec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RigidBody { pub entity: EntityId, pub transform: Transform, pub velocity: Vec3, pub acceleration: Vec3, pub inverse_mass: f32, pub radius: f32 }
impl RigidBody { pub fn dynamic(entity:EntityId,transform:Transform,mass:f32,radius:f32)->Self { Self { entity,transform,velocity:Vec3::ZERO,acceleration:Vec3::ZERO,inverse_mass:if mass>0.0 {1.0/mass} else {0.0},radius } } pub fn is_static(&self)->bool { self.inverse_mass==0.0 } }
#[derive(Clone, Copy, Debug, PartialEq)] pub struct PhysicsConfig { pub gravity: Vec3, pub fixed_dt: f32 }
impl Default for PhysicsConfig { fn default()->Self { Self { gravity:Vec3::new(0.0,-9.81,0.0), fixed_dt:1.0/60.0 } } }
pub struct PhysicsWorld { pub config:PhysicsConfig, pub bodies:Vec<RigidBody>, accumulator:f32 }
impl PhysicsWorld {
 pub fn new(config:PhysicsConfig)->Self { Self { config,bodies:Vec::new(),accumulator:0.0 } }
 pub fn add_body(&mut self,b:RigidBody) { self.bodies.push(b); }
 pub fn advance(&mut self,elapsed:f32)->u32 { self.accumulator+=elapsed.max(0.0); let mut n=0; while self.accumulator>=self.config.fixed_dt { self.step_fixed(); self.accumulator-=self.config.fixed_dt; n+=1; } n }
 pub fn step_fixed(&mut self) { let dt=self.config.fixed_dt; for b in &mut self.bodies { if !b.is_static() { b.velocity+=(self.config.gravity+b.acceleration)*dt; b.transform.position+=b.velocity*dt; } } }
}
