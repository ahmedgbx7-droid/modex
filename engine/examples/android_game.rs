//! Minimal host-side example; an Android JNI/NativeActivity supplies the window and GLES renderer.
use engine_app::{DemoGame, GameInput};
fn main() {
    let mut game = DemoGame::new();
    game.update_input(GameInput { dt: 1.0 / 60.0, move_x: 1.0, move_z: 0.0 });
    println!("demo player: {:?}", game.position);
}
