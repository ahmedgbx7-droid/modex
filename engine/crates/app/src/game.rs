use engine_core::Vec3;

pub trait Game { fn update(&mut self,dt:f32); fn player_position(&self)->Vec3; }
#[repr(C)] #[derive(Clone,Copy)] pub struct GameInput { pub dt:f32,pub move_x:f32,pub move_z:f32 }
#[repr(C)] pub struct DemoGame { pub position:Vec3,pub velocity:Vec3 }
impl DemoGame { pub fn new()->Self { Self{position:Vec3::ZERO,velocity:Vec3::ZERO} } pub fn update_input(&mut self,input:GameInput) { self.velocity=Vec3::new(input.move_x,0.0,input.move_z); self.update(input.dt); } }
impl Game for DemoGame { fn update(&mut self,dt:f32){self.position+=self.velocity*dt;} fn player_position(&self)->Vec3{self.position} }
#[no_mangle] pub extern "C" fn demo_game_create()->*mut DemoGame { Box::into_raw(Box::new(DemoGame::new())) }
#[no_mangle] pub unsafe extern "C" fn demo_game_update(game:*mut DemoGame,input:GameInput) { if let Some(game)=game.as_mut(){game.update_input(input);} }
#[no_mangle] pub extern "C" fn demo_game_render(game:*const DemoGame)->Vec3 { if game.is_null(){Vec3::ZERO}else{unsafe{(*game).player_position()}} }
#[no_mangle] pub unsafe extern "C" fn demo_game_destroy(game:*mut DemoGame) { if !game.is_null(){drop(Box::from_raw(game));} }
