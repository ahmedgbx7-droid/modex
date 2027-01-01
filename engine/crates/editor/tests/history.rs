use engine_core::Vec3;
use engine_editor::Editor;
use engine_platform::{TouchEvent, TouchPoint};
use engine_scene::{Kind, Object, Primitive, Scene};

const STUDIO: &str = include_str!("../../../examples/scenes/studio.scene");
const PARTICLES: &str = r#"material m diffuse 1 1 1
mesh a m sphere 1
particles m 2 1 1 10 0.1 0
mesh b m sphere 1
particles m 3 1 1 10 0.1 0
mesh c m sphere 1
"#;

fn ball_index(editor: &Editor) -> usize {
    editor.scene.objects.iter().position(|object| object.name == "ball").unwrap()
}

fn group_index(editor: &Editor) -> usize {
    editor.scene.objects.iter().position(|object| object.name == "group").unwrap()
}

fn cube_object(name: &str, material: usize) -> Object {
    Object {
        name: name.into(),
        kind: Kind::Mesh { primitive: Primitive::Cube { half: Vec3::new(1.0, 1.0, 1.0) }, material },
        parent: None,
        position: Vec3::ZERO,
        rotation: Vec3::ZERO,
        scale: Vec3::new(1.0, 1.0, 1.0),
        keys: Vec::new(),
        modifiers: Vec::new(),
    }
}

fn assert_round_trip(editor: &mut Editor) -> String {
    let text = editor.save_text();
    let parsed = Scene::parse(&text).unwrap();
    assert_eq!(parsed.to_text(), text);
    text
}

#[test]
fn undo_and_redo_on_empty_history_are_no_ops() {
    let mut editor = Editor::open(STUDIO, None).unwrap();
    let before = editor.scene.to_text();
    assert!(!editor.can_undo());
    assert!(!editor.can_redo());
    assert!(!editor.undo());
    assert!(!editor.redo());
    assert!(!editor.delete_selected());
    assert!(!editor.dirty);
    assert_eq!(editor.scene.to_text(), before);
}

#[test]
fn add_object_can_be_undone_and_redone() {
    let mut editor = Editor::open(STUDIO, None).unwrap();
    let before = editor.scene.to_text();
    let count = editor.scene.objects.len();
    let mut object = editor.scene.objects[ball_index(&editor)].clone();
    object.name = "added_ball".into();
    object.parent = None;
    let added = editor.add_object(object).unwrap();
    assert_eq!(editor.scene.objects.len(), count + 1);
    assert_eq!(editor.selected, Some(added));
    assert!(editor.dirty);
    let after = assert_round_trip(&mut editor);
    assert!(editor.undo());
    assert_eq!(editor.scene.to_text(), before);
    assert_eq!(editor.selected, None);
    assert!(editor.redo());
    assert_eq!(editor.scene.to_text(), after);
    assert_eq!(editor.selected, Some(added));
}

#[test]
fn delete_selected_can_be_undone_and_redone() {
    let mut editor = Editor::open(STUDIO, None).unwrap();
    let index = ball_index(&editor);
    assert!(editor.select(Some(index)));
    let before = editor.scene.to_text();
    let count = editor.scene.objects.len();
    assert!(editor.delete_selected());
    assert_eq!(editor.scene.objects.len(), count - 1);
    assert!(editor.scene.objects.iter().all(|object| object.name != "ball"));
    assert_eq!(editor.selected, None);
    let after = assert_round_trip(&mut editor);
    assert!(editor.undo());
    assert_eq!(editor.scene.to_text(), before);
    assert_eq!(editor.selected, Some(index));
    assert!(editor.redo());
    assert_eq!(editor.scene.to_text(), after);
    assert_eq!(editor.scene.objects.len(), count - 1);
}

#[test]
fn duplicate_selected_can_be_undone_and_redone() {
    let mut editor = Editor::open(STUDIO, None).unwrap();
    let index = ball_index(&editor);
    assert!(editor.select(Some(index)));
    let before = editor.scene.to_text();
    let count = editor.scene.objects.len();
    let duplicate = editor.duplicate_selected().unwrap();
    assert_eq!(editor.scene.objects[duplicate].name, "ball_copy");
    assert_eq!(editor.scene.objects.len(), count + 1);
    assert_eq!(editor.selected, Some(duplicate));
    let after = assert_round_trip(&mut editor);
    assert!(editor.undo());
    assert_eq!(editor.scene.to_text(), before);
    assert_eq!(editor.selected, Some(index));
    assert!(editor.redo());
    assert_eq!(editor.scene.to_text(), after);
    assert_eq!(editor.scene.objects.len(), count + 1);
}

#[test]
fn duplicate_twice_generates_unique_parseable_names() {
    let mut editor = Editor::open(STUDIO, None).unwrap();
    let index = ball_index(&editor);
    assert!(editor.select(Some(index)));
    let first = editor.duplicate_selected().unwrap();
    assert_eq!(editor.scene.objects[first].name, "ball_copy");
    assert!(editor.select(Some(index)));
    let second = editor.duplicate_selected().unwrap();
    assert_eq!(editor.scene.objects[second].name, "ball_copy2");
    assert_round_trip(&mut editor);
}

#[test]
fn transform_edit_can_be_undone_and_redone() {
    let mut editor = Editor::open(STUDIO, None).unwrap();
    let index = ball_index(&editor);
    assert!(editor.select(Some(index)));
    let before = editor.scene.objects[index].position;
    assert!(editor.move_selected(Vec3::new(1.0, 0.0, 0.0)));
    let after = editor.scene.objects[index].position;
    assert_ne!(before, after);
    assert_round_trip(&mut editor);
    assert!(editor.undo());
    assert_eq!(editor.scene.objects[index].position, before);
    assert!(editor.redo());
    assert_eq!(editor.scene.objects[index].position, after);
}

#[test]
fn a_no_op_edit_preserves_redo_and_dirty_state() {
    let mut editor = Editor::open(STUDIO, None).unwrap();
    let index = ball_index(&editor);
    assert!(editor.select(Some(index)));
    assert!(editor.move_selected(Vec3::new(1.0, 0.0, 0.0)));
    assert!(editor.undo());
    editor.save_text();
    assert!(!editor.dirty);
    assert!(editor.can_redo());
    assert!(!editor.move_selected(Vec3::ZERO));
    assert!(editor.can_redo());
    assert!(!editor.dirty);
}

#[test]
fn dragging_the_selected_object_is_one_undo_step() {
    let mut editor = Editor::open(STUDIO, None).unwrap();
    editor.set_viewport(1280.0, 720.0);
    let index = ball_index(&editor);
    assert!(editor.select(Some(index)));
    editor.camera.target = editor.scene.point(index, 0.0, Vec3::ZERO);
    let before = editor.scene.objects[index].position;
    let before_text = editor.scene.to_text();
    let down = TouchPoint { id: 1, x: 640.0, y: 360.0 };
    editor.touch(TouchEvent::Down(down));
    editor.touch(TouchEvent::Move(TouchPoint { id: 1, x: 740.0, y: 360.0 }));
    editor.touch(TouchEvent::Move(TouchPoint { id: 1, x: 780.0, y: 360.0 }));
    editor.touch(TouchEvent::Up(TouchPoint { id: 1, x: 780.0, y: 360.0 }));
    assert_ne!(editor.scene.objects[index].position, before);
    assert!(editor.undo());
    assert_eq!(editor.scene.objects[index].position, before);
    assert_eq!(editor.scene.to_text(), before_text);
}

#[test]
fn add_during_a_drag_is_a_separate_undo_step() {
    let mut editor = Editor::open(STUDIO, None).unwrap();
    editor.set_viewport(1280.0, 720.0);
    let index = ball_index(&editor);
    assert!(editor.select(Some(index)));
    editor.camera.target = editor.scene.point(index, 0.0, Vec3::ZERO);
    let before = editor.scene.objects[index].position;
    let before_text = editor.scene.to_text();
    editor.touch(TouchEvent::Down(TouchPoint { id: 1, x: 640.0, y: 360.0 }));
    editor.touch(TouchEvent::Move(TouchPoint { id: 1, x: 740.0, y: 360.0 }));
    assert_ne!(editor.scene.objects[index].position, before);
    assert!(!editor.can_undo());
    let mut object = editor.scene.objects[index].clone();
    object.name = "added_during_drag".into();
    object.parent = None;
    editor.add_object(object).unwrap();
    editor.touch(TouchEvent::Up(TouchPoint { id: 1, x: 740.0, y: 360.0 }));
    assert!(editor.undo());
    assert!(editor.scene.objects.iter().all(|object| object.name != "added_during_drag"));
    assert_ne!(editor.scene.objects[index].position, before);
    assert!(editor.undo());
    assert_eq!(editor.scene.to_text(), before_text);
}

#[test]
fn a_new_edit_clears_the_redo_history() {
    let mut editor = Editor::open(STUDIO, None).unwrap();
    let index = ball_index(&editor);
    assert!(editor.select(Some(index)));
    assert!(editor.move_selected(Vec3::new(1.0, 0.0, 0.0)));
    assert!(editor.undo());
    assert!(editor.can_redo());
    assert!(editor.select(Some(index)));
    assert!(editor.move_selected(Vec3::new(0.0, 1.0, 0.0)));
    assert!(!editor.can_redo());
    assert!(!editor.redo());
}

#[test]
fn add_object_rejects_invalid_input_without_changing_history() {
    let mut editor = Editor::open(STUDIO, None).unwrap();
    let before = editor.scene.to_text();
    assert!(editor.add_object(cube_object("bad name", 0)).is_err());
    assert!(editor.add_object(cube_object("bad#name", 0)).is_err());
    assert!(editor.add_object(cube_object("ball", 0)).is_err());
    let mut bad_material = cube_object("bad_material", 0);
    if let Kind::Mesh { material, .. } = &mut bad_material.kind {
        *material = usize::MAX;
    }
    assert!(editor.add_object(bad_material).is_err());
    let heavy_scene = r#"material m diffuse 1 1 1
mesh heavy m cube 1 1 1
subdivide 6
"#;
    let mut heavy_editor = Editor::open(heavy_scene, None).unwrap();
    let mut heavy = heavy_editor.scene.objects[0].clone();
    heavy.name = "heavy_copy".into();
    let modifiers = heavy.modifiers.clone();
    heavy.modifiers.extend(modifiers);
    assert!(editor.add_object(heavy).is_err());
    assert_eq!(editor.scene.to_text(), before);
    assert!(!editor.can_undo());
    assert!(!editor.dirty);
}

#[test]
fn duplicate_copies_the_objects_emitters() {
    let mut editor = Editor::open(PARTICLES, None).unwrap();
    assert!(editor.select(Some(0)));
    let count = editor.scene.emitters.len();
    let duplicate = editor.duplicate_selected().unwrap();
    assert_eq!(editor.scene.emitters.len(), count + 1);
    assert!(editor.scene.emitters.iter().any(|emitter| emitter.object == duplicate));
    assert_round_trip(&mut editor);
}

#[test]
fn deleting_a_parent_removes_its_descendants_and_restores_on_undo() {
    let mut editor = Editor::open(STUDIO, None).unwrap();
    let index = group_index(&editor);
    assert!(editor.select(Some(index)));
    let before = editor.scene.to_text();
    let count = editor.scene.objects.len();
    assert!(editor.delete_selected());
    assert_eq!(editor.scene.objects.len(), count - 3);
    assert!(editor.scene.objects.iter().all(|object| !matches!(object.name.as_str(), "group" | "ball" | "ring")));
    assert_round_trip(&mut editor);
    assert!(editor.undo());
    assert_eq!(editor.scene.to_text(), before);
    assert_eq!(editor.selected, Some(index));
}

#[test]
fn deleting_an_object_removes_and_adjusts_emitters() {
    let mut editor = Editor::open(PARTICLES, None).unwrap();
    assert_eq!(editor.scene.emitters.len(), 2);
    assert!(editor.select(Some(0)));
    let before = editor.scene.to_text();
    assert!(editor.delete_selected());
    assert_eq!(editor.scene.objects.len(), 2);
    assert_eq!(editor.scene.objects[0].name, "b");
    assert_eq!(editor.scene.objects[1].name, "c");
    assert_eq!(editor.scene.emitters.len(), 1);
    assert_eq!(editor.scene.emitters[0].object, 0);
    assert_round_trip(&mut editor);
    assert!(editor.undo());
    assert_eq!(editor.scene.to_text(), before);
    assert_eq!(editor.scene.emitters.len(), 2);
    assert_eq!(editor.selected, Some(0));
}
