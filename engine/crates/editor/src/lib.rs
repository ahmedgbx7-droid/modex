//! Phone-friendly scene editor core. Rendering backends consume the scene and
//! the camera state; this crate owns selection, transforms, touch gestures and
//! serialization only.

use engine_core::Vec3;
use engine_platform::{TouchEvent, TouchPoint};
use engine_scene::{Channel, Kind, Scene};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitCamera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self { target: Vec3::ZERO, yaw: 0.0, pitch: 0.25, distance: 6.0 }
    }
}

impl OrbitCamera {
    pub fn position(self) -> Vec3 {
        let cp = self.pitch.cos();
        self.target + Vec3::new(
            self.distance * cp * self.yaw.sin(),
            self.distance * self.pitch.sin(),
            self.distance * cp * self.yaw.cos(),
        )
    }

    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw += dx * 0.01;
        self.pitch = (self.pitch + dy * 0.01).clamp(-1.5, 1.5);
    }

    pub fn pan(&mut self, dx: f32, dy: f32) {
        let right = Vec3::new(self.yaw.cos(), 0.0, -self.yaw.sin());
        self.target = self.target + right * (-dx * self.distance * 0.002);
        self.target.y += dy * self.distance * 0.002;
    }

    pub fn zoom(&mut self, delta: f32) {
        self.distance = (self.distance * (1.0 - delta * 0.01)).clamp(0.25, 500.0);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct TouchSlot {
    point: TouchPoint,
    previous: TouchPoint,
}

#[derive(Debug)]
pub struct Editor {
    pub scene: Scene,
    pub camera: OrbitCamera,
    pub selected: Option<usize>,
    pub dirty: bool,
    slots: [Option<TouchSlot>; 2],
}

impl Editor {
    pub fn open(text: &str, folder: Option<&Path>) -> Result<Self, String> {
        Ok(Self { scene: Scene::parse_in(text, folder)?, camera: OrbitCamera::default(), selected: None, dirty: false, slots: [None, None] })
    }

    pub fn save_text(&mut self) -> String {
        self.dirty = false;
        self.scene.to_text()
    }

    pub fn select(&mut self, index: Option<usize>) -> bool {
        if let Some(i) = index {
            if i >= self.scene.objects.len() || matches!(self.scene.objects[i].kind, Kind::Camera { .. } | Kind::Light { .. }) {
                return false;
            }
        }
        self.selected = index;
        true
    }

    pub fn select_named(&mut self, name: &str) -> bool {
        let index = self.scene.objects.iter().position(|o| o.name == name);
        self.select(index)
    }

    pub fn move_selected(&mut self, delta: Vec3) -> bool {
        self.edit_selected(|o| o.position = o.position + delta)
    }

    pub fn rotate_selected(&mut self, delta_degrees: Vec3) -> bool {
        self.edit_selected(|o| o.rotation = o.rotation + delta_degrees)
    }

    pub fn scale_selected(&mut self, factor: Vec3) -> bool {
        self.edit_selected(|o| {
            o.scale = Vec3::new((o.scale.x * factor.x).max(0.001), (o.scale.y * factor.y).max(0.001), (o.scale.z * factor.z).max(0.001));
        })
    }

    fn edit_selected(&mut self, edit: impl FnOnce(&mut engine_scene::Object)) -> bool {
        let Some(index) = self.selected else { return false };
        let Some(object) = self.scene.objects.get_mut(index) else { return false };
        if matches!(object.kind, Kind::Camera { .. } | Kind::Light { .. }) { return false }
        edit(object);
        self.dirty = true;
        true
    }

    pub fn touch(&mut self, event: TouchEvent) {
        match event {
            TouchEvent::Down(point) => self.put(point),
            TouchEvent::Move(point) => {
                if !self.slots.iter().flatten().any(|s| s.point.id == point.id) {
                    return;
                }
                // Only the finger that moved may contribute a delta.
                for slot in self.slots.iter_mut().flatten() {
                    slot.previous = slot.point;
                    if slot.point.id == point.id {
                        slot.point = point;
                    }
                }
                self.apply_gesture();
            }
            TouchEvent::Up(point) => {
                self.slots.iter_mut().for_each(|slot| if slot.map_or(false, |s| s.point.id == point.id) { *slot = None });
            }
            TouchEvent::Cancel => self.slots = [None, None],
        }
    }

    fn put(&mut self, point: TouchPoint) {
        if let Some(slot) = self.slots.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(TouchSlot { point, previous: point });
        }
    }

    fn apply_gesture(&mut self) {
        let active: Vec<TouchSlot> = self.slots.iter().flatten().copied().collect();
        match active.as_slice() {
            [one] => self.camera.orbit(one.point.x - one.previous.x, one.point.y - one.previous.y),
            [a, b] => {
                let old_dx = a.previous.x - b.previous.x;
                let old_dy = a.previous.y - b.previous.y;
                let new_dx = a.point.x - b.point.x;
                let new_dy = a.point.y - b.point.y;
                let old_distance = (old_dx * old_dx + old_dy * old_dy).sqrt().max(1.0);
                let new_distance = (new_dx * new_dx + new_dy * new_dy).sqrt();
                self.camera.zoom((new_distance - old_distance) * 0.5);
                let old_center = Vec3::new((a.previous.x + b.previous.x) * 0.5, (a.previous.y + b.previous.y) * 0.5, 0.0);
                let new_center = Vec3::new((a.point.x + b.point.x) * 0.5, (a.point.y + b.point.y) * 0.5, 0.0);
                self.camera.pan(new_center.x - old_center.x, new_center.y - old_center.y);
            }
            _ => {}
        }
    }

    pub fn selected_position(&self) -> Option<Vec3> {
        self.selected.map(|i| self.scene.objects[i].value(Channel::Position, 0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STUDIO: &str = include_str!("../../../examples/scenes/studio.scene");

    #[test]
    fn opens_edits_and_round_trips_studio() {
        let mut editor = Editor::open(STUDIO, None).unwrap();
        assert!(editor.select_named("ball"));
        assert!(editor.move_selected(Vec3::new(1.0, 0.0, 0.0)));
        assert!(editor.dirty);
        let saved = editor.save_text();
        assert!(saved.contains("mesh ball glass sphere"));
        assert!(Scene::parse(&saved).is_ok());
    }

    #[test]
    fn touch_orbits_and_pinch_zoom_changes_camera() {
        let mut editor = Editor::open(STUDIO, None).unwrap();
        let start = editor.camera;
        editor.touch(TouchEvent::Down(TouchPoint { id: 1, x: 10.0, y: 10.0 }));
        editor.touch(TouchEvent::Move(TouchPoint { id: 1, x: 30.0, y: 20.0 }));
        assert_ne!(editor.camera.yaw, start.yaw);
        let distance = editor.camera.distance;
        editor.touch(TouchEvent::Down(TouchPoint { id: 2, x: 100.0, y: 0.0 }));
        editor.touch(TouchEvent::Move(TouchPoint { id: 2, x: 150.0, y: 0.0 }));
        assert_ne!(editor.camera.distance, distance);
    }

    #[test]
    fn still_finger_is_not_applied_twice() {
        let mut editor = Editor::open(STUDIO, None).unwrap();
        assert!(editor.camera.position().y > editor.camera.target.y);
        editor.touch(TouchEvent::Down(TouchPoint { id: 1, x: 0.0, y: 0.0 }));
        editor.touch(TouchEvent::Down(TouchPoint { id: 2, x: 100.0, y: 0.0 }));
        editor.touch(TouchEvent::Move(TouchPoint { id: 1, x: 0.0, y: 40.0 }));
        let camera = editor.camera;
        editor.touch(TouchEvent::Move(TouchPoint { id: 2, x: 100.0, y: 0.0 }));
        assert_eq!(editor.camera, camera);
    }
}
