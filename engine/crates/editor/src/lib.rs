//! Phone-friendly scene editor core. Rendering backends consume the scene and
//! the camera state; this crate owns selection, transforms, touch gestures and
//! serialization only.

use engine_core::{cross, Vec3};
use engine_platform::{TouchEvent, TouchPoint};
use engine_scene::{Channel, Emitter, Kind, Object, Scene};
use std::path::{Path, PathBuf};

/// Vertical field of view of the viewport, shared by drawing and picking.
pub const FOV_Y: f32 = 32.0 * core::f32::consts::PI / 180.0;

/// A finger that travels further than this many pixels is a drag, not a tap.
const TAP_SLOP: f32 = 12.0;
const HISTORY_LIMIT: usize = 50;

/// What dragging the selected object does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Tool {
    #[default]
    Move,
    Rotate,
    Scale,
}

/// A filled rectangle in screen pixels (x, y, width, height; y down) and its colour.
pub type Rect = ([i32; 4], [f32; 3]);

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
    start: TouchPoint,
    /// Cleared once the finger drags or a second one joins.
    tap: bool,
    /// The finger went down alone on the selected object, so dragging moves it.
    grab: bool,
}

#[derive(Clone, Debug)]
struct Snapshot {
    scene: Scene,
    selected: Option<usize>,
}

#[derive(Debug)]
pub struct Editor {
    pub scene: Scene,
    pub camera: OrbitCamera,
    pub selected: Option<usize>,
    pub dirty: bool,
    viewport: (f32, f32),
    pub tool: Tool,
    slots: [Option<TouchSlot>; 2],
    folder: Option<PathBuf>,
    history: Vec<Snapshot>,
    cursor: usize,
    gesture_active: bool,
    gesture_edited: bool,
}

impl Editor {
    pub fn open(text: &str, folder: Option<&Path>) -> Result<Self, String> {
        let scene = Scene::parse_in(text, folder)?;
        let folder = folder.map(Path::to_path_buf);
        let history = vec![Snapshot { scene: scene.clone(), selected: None }];
        Ok(Self {
            scene,
            camera: OrbitCamera::default(),
            selected: None,
            dirty: false,
            viewport: (0.0, 0.0),
            tool: Tool::Move,
            slots: [None, None],
            folder,
            history,
            cursor: 0,
            gesture_active: false,
            gesture_edited: false,
        })
    }

    pub fn save_text(&mut self) -> String {
        self.dirty = false;
        self.scene.to_text()
    }

    pub fn can_undo(&self) -> bool {
        self.cursor > 0
    }

    pub fn can_redo(&self) -> bool {
        self.cursor + 1 < self.history.len()
    }

    pub fn undo(&mut self) -> bool {
        self.finish_gesture_edit();
        if self.cursor == 0 {
            return false;
        }
        self.cursor -= 1;
        let snapshot = self.history[self.cursor].clone();
        self.restore(snapshot);
        true
    }

    pub fn redo(&mut self) -> bool {
        self.finish_gesture_edit();
        if !self.can_redo() {
            return false;
        }
        self.cursor += 1;
        let snapshot = self.history[self.cursor].clone();
        self.restore(snapshot);
        true
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot { scene: self.scene.clone(), selected: self.selected }
    }

    fn restore(&mut self, snapshot: Snapshot) {
        self.scene = snapshot.scene;
        self.selected = snapshot.selected;
        self.dirty = true;
        self.slots = [None, None];
        self.gesture_active = false;
        self.gesture_edited = false;
    }

    fn record_edit(&mut self) {
        self.history.truncate(self.cursor + 1);
        self.history.push(self.snapshot());
        if self.history.len() > HISTORY_LIMIT {
            let excess = self.history.len() - HISTORY_LIMIT;
            self.history.drain(..excess);
        }
        self.cursor = self.history.len() - 1;
    }

    fn finish_gesture_edit(&mut self) {
        if self.gesture_edited {
            self.record_edit();
            self.gesture_edited = false;
        }
    }

    /// Size of the drawing surface in the same pixels as touch points.
    pub fn set_viewport(&mut self, width: f32, height: f32) {
        self.viewport = (width, height);
    }

    /// The nearest mesh under a screen point, tested triangle by triangle.
    pub fn pick_screen(&self, x: f32, y: f32) -> Option<usize> {
        let (w, h) = self.viewport;
        if w <= 0.0 || h <= 0.0 {
            return None;
        }
        let origin = self.camera.position();
        let forward = (self.camera.target - origin).normalized();
        let right = cross(forward, Vec3::new(0.0, 1.0, 0.0)).normalized();
        let up = cross(right, forward);
        let t = (FOV_Y * 0.5).tan();
        let ray = (forward + right * ((x / w * 2.0 - 1.0) * (w / h) * t) + up * ((1.0 - y / h * 2.0) * t)).normalized();

        let mut best: Option<(f32, usize)> = None;
        for (index, object) in self.scene.objects.iter().enumerate() {
            let Some(mesh) = object.mesh() else { continue };
            let points: Vec<Vec3> = mesh
                .vertices
                .iter()
                .map(|v| self.scene.point(index, 0.0, Vec3::new(v.position[0], v.position[1], v.position[2])))
                .collect();
            for tri in mesh.indices.chunks_exact(3) {
                let a = points[tri[0] as usize];
                if let Some(d) = hit(origin, ray, a, points[tri[1] as usize], points[tri[2] as usize]) {
                    if best.map_or(true, |(nearest, _)| d < nearest) {
                        best = Some((d, index));
                    }
                }
            }
        }
        best.map(|(_, index)| index)
    }

    /// Side of a toolbar button; the three sit along the bottom left.
    fn button_size(&self) -> f32 {
        self.viewport.0.min(self.viewport.1) / 6.0
    }

    /// The tool whose button is under a screen point.
    pub fn tool_at(&self, x: f32, y: f32) -> Option<Tool> {
        let size = self.button_size();
        if size <= 0.0 || x < 0.0 || y < self.viewport.1 - size {
            return None;
        }
        [Tool::Move, Tool::Rotate, Tool::Scale].get((x / size) as usize).copied()
    }

    /// The toolbar as rectangles: a cross moves, a ring rotates, nested squares scale.
    /// The active button is orange.
    pub fn toolbar(&self) -> Vec<Rect> {
        let size = self.button_size() as i32;
        let top = self.viewport.1 as i32 - size;
        let mut out = Vec::new();
        for (i, tool) in [Tool::Move, Tool::Rotate, Tool::Scale].into_iter().enumerate() {
            let left = i as i32 * size;
            let back = if tool == self.tool { [1.0, 0.45, 0.05] } else { [0.16, 0.16, 0.18] };
            // Icon coordinates are tenths of a button.
            let mut rect = |x: i32, y: i32, w: i32, h: i32, colour: [f32; 3]| {
                out.push(([left + x * size / 10, top + y * size / 10, w * size / 10, h * size / 10], colour));
            };
            let white = [0.95, 0.95, 0.95];
            rect(0, 0, 10, 10, back);
            match tool {
                Tool::Move => {
                    rect(2, 4, 6, 2, white);
                    rect(4, 2, 2, 6, white);
                }
                Tool::Rotate => {
                    rect(2, 2, 6, 6, white);
                    rect(3, 3, 4, 4, back);
                    rect(6, 4, 3, 2, back);
                }
                Tool::Scale => {
                    rect(2, 2, 6, 6, white);
                    rect(3, 3, 4, 4, back);
                    rect(2, 5, 3, 3, white);
                }
            }
        }
        out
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

    fn edit_selected(&mut self, edit: impl FnOnce(&mut Object)) -> bool {
        let Some(index) = self.selected else { return false };
        let Some(object) = self.scene.objects.get(index) else { return false };
        if matches!(&object.kind, Kind::Camera { .. } | Kind::Light { .. }) { return false; }
        let before = (object.position, object.rotation, object.scale);
        let Some(object) = self.scene.objects.get_mut(index) else { return false };
        edit(object);
        let object = &self.scene.objects[index];
        if before == (object.position, object.rotation, object.scale) {
            return false;
        }
        if self.gesture_active {
            self.gesture_edited = true;
        } else {
            self.record_edit();
        }
        self.dirty = true;
        true
    }

    pub fn add_object(&mut self, object: Object) -> Result<usize, String> {
        self.insert_object(object, Vec::new())
    }

    fn insert_object(&mut self, object: Object, emitters: Vec<Emitter>) -> Result<usize, String> {
        let index = self.scene.objects.len();
        self.validate_new_object(&object, index)?;
        self.finish_gesture_edit();
        self.scene.objects.push(object);
        for mut emitter in emitters {
            emitter.object = index;
            self.scene.emitters.push(emitter);
        }
        self.selected = None;
        self.select(Some(index));
        self.record_edit();
        self.dirty = true;
        Ok(index)
    }

    fn validate_new_object(&self, object: &Object, index: usize) -> Result<(), String> {
        if object.name.is_empty() || object.name.chars().any(|c| c.is_whitespace() || c == '#') {
            return Err("object name must be non-empty and contain no whitespace or #".into());
        }
        if self.scene.objects.iter().any(|existing| existing.name.as_str() == object.name.as_str()) {
            return Err("duplicate object name".into());
        }
        if object.parent.map_or(false, |parent| parent >= index) {
            return Err("parent must refer to an earlier object".into());
        }
        if let Kind::Mesh { material, .. } = &object.kind {
            if *material >= self.scene.materials.len() {
                return Err("material index out of range".into());
            }
        }
        let mut object = object.clone();
        object.parent = None;
        let mut scene = Scene::default();
        scene.materials = self
            .scene
            .materials
            .iter()
            .map(|material| engine_scene::Material {
                name: material.name.clone(),
                colour: Vec3::ZERO,
                shading: engine_scene::Shading::Diffuse,
                texture: None,
            })
            .collect();
        scene.objects.push(object);
        let text = scene.to_text();
        Scene::parse_in(&text, self.folder.as_deref())
            .map(|_| ())
            .map_err(|error| format!("invalid object: {error}"))
    }

    /// Delete the selected object and its descendants. Emitters on removed
    /// objects are removed, and remaining object and emitter indices are adjusted.
    pub fn delete_selected(&mut self) -> bool {
        let Some(index) = self.selected else { return false };
        if index >= self.scene.objects.len()
            || matches!(&self.scene.objects[index].kind, Kind::Camera { .. } | Kind::Light { .. })
        {
            return false;
        }
        self.finish_gesture_edit();
        let mut removed = vec![false; self.scene.objects.len()];
        removed[index] = true;
        for (i, object) in self.scene.objects.iter().enumerate() {
            if object.parent.map_or(false, |parent| removed[parent]) {
                removed[i] = true;
            }
        }
        let mut index_map = vec![None; self.scene.objects.len()];
        let mut objects = Vec::new();
        for (old_index, mut object) in self.scene.objects.drain(..).enumerate() {
            if removed[old_index] {
                continue;
            }
            object.parent = object.parent.and_then(|parent| index_map[parent]);
            index_map[old_index] = Some(objects.len());
            objects.push(object);
        }
        self.scene.objects = objects;
        let mut emitters = Vec::new();
        for emitter in self.scene.emitters.drain(..) {
            if let Some(new_index) = index_map[emitter.object] {
                let mut emitter = emitter;
                emitter.object = new_index;
                emitters.push(emitter);
            }
        }
        self.scene.emitters = emitters;
        self.selected = None;
        self.record_edit();
        self.dirty = true;
        true
    }

    /// Duplicate the selected object and its emitters with a unique valid name.
    pub fn duplicate_selected(&mut self) -> Option<usize> {
        let index = self.selected?;
        let mut object = self.scene.objects.get(index)?.clone();
        if matches!(&object.kind, Kind::Camera { .. } | Kind::Light { .. }) {
            return None;
        }
        let emitters = self.scene.emitters.iter().filter(|emitter| emitter.object == index).copied().collect();
        object.name = self.unique_name(&format!("{}_copy", &object.name));
        self.insert_object(object, emitters).ok()
    }

    fn unique_name(&self, base: &str) -> String {
        let mut candidate = base.to_string();
        let mut suffix = 2;
        while self.scene.objects.iter().any(|object| object.name.as_str() == candidate.as_str()) {
            candidate = format!("{base}{suffix}");
            suffix += 1;
        }
        candidate
    }

    pub fn touch(&mut self, event: TouchEvent) {
        match event {
            // A finger on the toolbar only picks the tool.
            TouchEvent::Down(point) => {
                if self.slots.iter().all(Option::is_none) {
                    self.gesture_active = true;
                    self.gesture_edited = false;
                }
                match self.tool_at(point.x, point.y) {
                    Some(tool) => self.tool = tool,
                    None => self.put(point),
                }
            }
            TouchEvent::Move(point) => {
                if !self.slots.iter().flatten().any(|s| s.point.id == point.id) {
                    return;
                }
                // Only the finger that moved may contribute a delta.
                for slot in self.slots.iter_mut().flatten() {
                    slot.previous = slot.point;
                    if slot.point.id == point.id {
                        slot.point = point;
                        let (dx, dy) = (point.x - slot.start.x, point.y - slot.start.y);
                        slot.tap &= dx * dx + dy * dy <= TAP_SLOP * TAP_SLOP;
                    }
                }
                self.apply_gesture();
            }
            TouchEvent::Up(point) => {
                if self.slots.iter().flatten().any(|s| s.point.id == point.id && s.tap) {
                    let picked = self.pick_screen(point.x, point.y);
                    self.select(picked);
                }
                self.slots.iter_mut().for_each(|slot| if slot.map_or(false, |s| s.point.id == point.id) { *slot = None });
                if self.slots.iter().all(Option::is_none) {
                    self.finish_gesture_edit();
                    self.gesture_active = false;
                    self.gesture_edited = false;
                }
            }
            TouchEvent::Cancel => {
                self.finish_gesture_edit();
                self.slots = [None, None];
                self.gesture_active = false;
                self.gesture_edited = false;
            }
        }
    }

    fn put(&mut self, point: TouchPoint) {
        let alone = self.slots.iter().all(Option::is_none);
        let grab = alone && self.selected.is_some() && self.pick_screen(point.x, point.y) == self.selected;
        self.slots.iter_mut().flatten().for_each(|s| (s.tap, s.grab) = (false, false));
        if let Some(slot) = self.slots.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(TouchSlot { point, previous: point, start: point, tap: alone, grab });
        }
    }

    /// Move the selected object in the view plane so it stays under the finger.
    /// Assumes its parents are not rotated or scaled.
    fn drag_selected(&mut self, dx: f32, dy: f32) {
        let (Some(index), h) = (self.selected, self.viewport.1) else { return };
        let origin = self.camera.position();
        let forward = (self.camera.target - origin).normalized();
        let right = cross(forward, Vec3::new(0.0, 1.0, 0.0)).normalized();
        let up = cross(right, forward);
        let depth = (self.scene.point(index, 0.0, Vec3::ZERO) - origin).dot(forward);
        let per_pixel = 2.0 * depth * (FOV_Y * 0.5).tan() / h.max(1.0);
        self.move_selected(right * (dx * per_pixel) + up * (-dy * per_pixel));
    }

    fn apply_gesture(&mut self) {
        let active: Vec<TouchSlot> = self.slots.iter().flatten().copied().collect();
        match active.as_slice() {
            [one] if one.grab => {
                if !one.tap {
                    let (dx, dy) = (one.point.x - one.previous.x, one.point.y - one.previous.y);
                    match self.tool {
                        Tool::Move => self.drag_selected(dx, dy),
                        Tool::Rotate => {
                            self.rotate_selected(Vec3::new(dy * 0.5, dx * 0.5, 0.0));
                        }
                        Tool::Scale => {
                            let factor = ((dx - dy) * 0.005).exp();
                            self.scale_selected(Vec3::new(factor, factor, factor));
                        }
                    }
                }
            }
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

/// Distance along the ray to a triangle, from either side (Moller-Trumbore).
fn hit(origin: Vec3, ray: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let (ab, ac) = (b - a, c - a);
    let p = cross(ray, ac);
    let det = ab.dot(p);
    if det.abs() < 1e-9 {
        return None;
    }
    let s = origin - a;
    let u = s.dot(p) / det;
    let q = cross(s, ab);
    let v = ray.dot(q) / det;
    if u < 0.0 || v < 0.0 || u + v > 1.0 {
        return None;
    }
    let distance = ac.dot(q) / det;
    (distance > 1e-4).then_some(distance)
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
    fn tap_picks_the_mesh_under_the_finger() {
        let mut editor = Editor::open(STUDIO, None).unwrap();
        editor.set_viewport(1280.0, 720.0);
        let ball = editor.scene.objects.iter().position(|o| o.name == "ball").unwrap();
        editor.camera.target = editor.scene.point(ball, 0.0, Vec3::ZERO);
        let centre = TouchPoint { id: 1, x: 640.0, y: 360.0 };
        editor.touch(TouchEvent::Down(centre));
        editor.touch(TouchEvent::Up(centre));
        assert_eq!(editor.selected, Some(ball));
        assert_eq!(editor.pick_screen(640.0, 0.0), None);
    }

    #[test]
    fn dragging_the_selected_object_moves_it_not_the_camera() {
        let mut editor = Editor::open(STUDIO, None).unwrap();
        editor.set_viewport(1280.0, 720.0);
        assert!(editor.select_named("ball"));
        let ball = editor.selected.unwrap();
        editor.camera.target = editor.scene.point(ball, 0.0, Vec3::ZERO);
        let (camera, before) = (editor.camera, editor.scene.objects[ball].position);
        editor.touch(TouchEvent::Down(TouchPoint { id: 1, x: 640.0, y: 360.0 }));
        editor.touch(TouchEvent::Move(TouchPoint { id: 1, x: 740.0, y: 360.0 }));
        editor.touch(TouchEvent::Up(TouchPoint { id: 1, x: 740.0, y: 360.0 }));
        assert_eq!(editor.camera, camera);
        assert!(editor.scene.objects[ball].position.x > before.x);
        assert_eq!(editor.selected, Some(ball));
    }

    #[test]
    fn toolbar_picks_the_tool_and_dragging_uses_it() {
        let mut editor = Editor::open(STUDIO, None).unwrap();
        editor.set_viewport(1280.0, 720.0);
        assert!(editor.select_named("ball"));
        let ball = editor.selected.unwrap();
        editor.camera.target = editor.scene.point(ball, 0.0, Vec3::ZERO);
        let camera = editor.camera;
        let drag = |editor: &mut Editor| {
            editor.touch(TouchEvent::Down(TouchPoint { id: 1, x: 640.0, y: 360.0 }));
            editor.touch(TouchEvent::Move(TouchPoint { id: 1, x: 740.0, y: 360.0 }));
            editor.touch(TouchEvent::Up(TouchPoint { id: 1, x: 740.0, y: 360.0 }));
        };
        for (x, tool) in [(180.0, Tool::Rotate), (300.0, Tool::Scale)] {
            editor.touch(TouchEvent::Down(TouchPoint { id: 1, x, y: 700.0 }));
            editor.touch(TouchEvent::Up(TouchPoint { id: 1, x, y: 700.0 }));
            assert_eq!(editor.tool, tool);
            drag(&mut editor);
        }
        let object = &editor.scene.objects[ball];
        assert!(object.rotation.y > 0.0 && object.scale.x > 1.0);
        assert_eq!(editor.camera, camera);
        assert_eq!(editor.selected, Some(ball));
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
