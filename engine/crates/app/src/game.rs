use engine_core::Vec3;

/// Game code only depends on this small lifecycle, keeping Android glue outside the engine.
pub trait Game { fn update(&mut self, dt:f32); fn player_position(&self)->Vec3; }

#[repr(C)] pub struct GameInput { pub dt:f32, pub move_x:f32, pub move_z:f32 }
#[repr(C)] pub struct DemoGame { pub position:Vec3 }
impl DemoGame { pub fn new()->Self { Self { position:Vec3::ZERO } } pub fn update_input(&mut self,input:GameInput) { self.position += Vec3::new(input.move_x,0.0,input.move_z)*input.dt; } }
#[no_mangle] pub extern "C" fn demo_game_create()->*mut DemoGame { Box::into_raw(Box::new(DemoGame::new())) }
#[no_mangle] pub unsafe extern "C" fn demo_game_destroy(game:*mut DemoGame) { if !game.is_null() { drop(Box::from_raw(game)); } }
