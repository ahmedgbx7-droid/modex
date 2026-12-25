use engine_core::Vec3;
use engine_editor::Editor;
use engine_platform::{TouchEvent, TouchPoint};

const STUDIO: &str = include_str!("../../../examples/scenes/studio.scene");

#[test]
fn tap_selects_a_mesh() {
    let mut editor = Editor::open(STUDIO, None).unwrap();
    editor.set_viewport(1280.0, 720.0);
    editor.touch(TouchEvent::Down(TouchPoint { id: 1, x: 640.0, y: 360.0 }));
    editor.touch(TouchEvent::Up(TouchPoint { id: 1, x: 640.0, y: 360.0 }));
    assert!(editor.selected.is_some());
}

#[test]
fn transform_tools_edit_the_selected_mesh() {
    let mut editor = Editor::open(STUDIO, None).unwrap();
    assert!(editor.select_named("ball"));
    assert!(editor.move_selected(Vec3::new(1.0, 0.0, 0.0)));
    assert!(editor.rotate_selected(Vec3::new(5.0, 0.0, 0.0)));
    assert!(editor.scale_selected(Vec3::new(1.1, 1.1, 1.1)));
    assert!(editor.dirty);
}
