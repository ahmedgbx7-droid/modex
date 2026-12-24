//! The two demo videos: physics, scene objects and camera for each frame.
//! Renderer-independent: upload `meshes` and `materials` in order, then
//! `SceneObject::mesh` / `material` index into them.

#[path = "perfume.rs"]
mod perfume;
use engine_assets::gltf;
use engine_assets::mesh::{cuboid, gem, lathe, rounded_box, torus, MeshData};
use engine_assets::scene::{Turntable, GOLD, SILVER};
use engine_assets::texture::{self, TextureData};
use engine_core::{EntityId, Scene, SceneObject, Transform, Vec3};
use engine_physics::demo::{Arm, Cow, Shelf};
use engine_physics::{PhysicsConfig, PhysicsWorld, RigidBody};
use engine_render::{Camera, Renderer};
use std::io;
use std::path::Path;

pub const FPS: u32 = 30;
const STEPS_PER_FRAME: u32 = 2;
/// Physics step on which the arm starts its jab (1.5 s).
const SWING_AT: u32 = 90;
/// The ground has no drawable body, so its object uses an unused id.
const GROUND: u32 = 1000;
const COUNTER_TOP: f32 = 0.9;
const BASE_HEIGHT: f32 = 0.024;

pub struct MaterialData {
    pub texture: TextureData,
    pub normal_map: Option<TextureData>,
    pub albedo: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    /// 0 is opaque, 1 is clear glass.
    pub transmission: f32,
}

pub struct Show {
    pub meshes: Vec<MeshData>,
    pub materials: Vec<MaterialData>,
    pub scene: Scene,
    pub physics: PhysicsWorld,
    pub seconds: u32,
    camera: Turntable,
    camera_start: u32,
    punch: Option<(Cow, Arm)>,
    frame: u32,
    step: u32,
}

impl Show {
    pub fn by_name(name: &str) -> Option<Self> {
        match name {
            "perfume" => Some(Self::perfume()),
            "shop" => Some(Self::shop()),
            "cow" => Some(Self::cow()),
            _ => None,
        }
    }

    fn empty(seconds: u32, camera: Turntable, camera_start: u32) -> Self {
        let mut physics = PhysicsWorld::new(PhysicsConfig::default());
        physics.add_body(RigidBody::plane(EntityId(0), Vec3::new(0.0, 1.0, 0.0), 0.0));
        Self {
            meshes: Vec::new(),
            materials: Vec::new(),
            scene: Scene::default(),
            physics,
            seconds,
            camera,
            camera_start,
            punch: None,
            frame: 0,
            step: 0,
        }
    }

    pub fn perfume() -> Self {
        let camera = Turntable { target: Vec3::new(0.0, 1.35, 0.0), distance: 4.2, height: 1.5, frames_per_turn: 300 };
        let mut show = Self::empty(10, camera, 0);
        perfume::build(&mut show);
        show
    }


    /// Jewels stacked on a wooden shelf and a gold ring dropping onto it.
    pub fn shop() -> Self {
        let at = Vec3::new(0.0, 1.0, 0.0);
        let camera = Turntable { target: Vec3::new(0.0, 1.25, 0.0), distance: 2.3, height: 0.65, frames_per_turn: 1500 };
        // A slow sweep across the front of the shelf.
        let mut show = Self::empty(8, camera, 1420);
        let shelf = Shelf::spawn(&mut show.physics, 1, at);

        let floor = show.material(texture::dirt(128), [1.0; 4], 0.0, 0.9);
        let wood = show.material(texture::wood(256), [1.0; 4], 0.0, 0.6);
        let gold = show.material(texture::gold(128), GOLD.albedo, GOLD.metallic, GOLD.roughness);
        let silver = show.material(texture::metal(128), SILVER.albedo, SILVER.metallic, SILVER.roughness);
        let ruby = show.material(texture::metal(64), [0.75, 0.04, 0.12, 1.0], 0.6, 0.12);

        show.ground(floor);
        let post = Vec3::new(0.05, (at.y - Shelf::BOARD_HALF.y) * 0.5, 0.05);
        let post_mesh = show.mesh(cuboid(post));
        for (id, x) in [(GROUND + 1, -1.1), (GROUND + 2, 1.1)] {
            show.prop(id, post_mesh, wood, Vec3::new(x, post.y, 0.0));
        }
        let board = show.mesh(full_faces(cuboid(Shelf::BOARD_HALF)));
        show.object(&shelf.board, board, wood);
        for ((body, half), material) in shelf.jewels.iter().zip(Shelf::JEWEL_HALF).zip([ruby, silver, gold]) {
            // A gem spans -0.8 to 0.45 of its size: fill the collision box.
            let size = half * 1.6;
            let mut jewel = gem(size);
            for v in &mut jewel.vertices {
                v.position[1] += 0.175 * size;
            }
            let mesh = show.mesh(jewel);
            show.object(body, mesh, material);
        }
        let ring = show.mesh(torus(Shelf::RING_RADIUS, 0.022, 16, 48));
        show.object(&shelf.ring, ring, gold);
        show
    }

    /// A shop with real glTF products, read from `models`
    /// (see `crates/assets/fetch_models.sh`).
    pub fn store(models: &Path) -> Result<Self, String> {
        let mut show = Self::room();
        // (file, height in metres, position)
        let products: [(&str, f32, [f32; 3]); 7] = [
            ("Lantern", 2.3, [-2.1, 0.0, -0.5]),
            ("Corset", 0.55, [-0.72, COUNTER_TOP, 0.0]),
            ("WaterBottle", 0.42, [-0.22, COUNTER_TOP, 0.12]),
            ("Avocado", 0.2, [0.18, COUNTER_TOP, 0.2]),
            ("BoomBox", 0.42, [0.72, COUNTER_TOP, 0.0]),
            ("BoomBox", 0.34, [-0.8, 1.52, -1.55]),
            ("WaterBottle", 0.34, [0.8, 1.52, -1.55]),
        ];
        let slate = show.material(texture::atlas([[38, 34, 32]; 6]), [1.0; 4], 0.0, 0.3);
        // Each model is uploaded once, however often it stands in the shop.
        let mut loaded: Vec<(&str, f32, Vec<(u32, u32)>)> = Vec::new();
        for (number, (name, height, at)) in products.into_iter().enumerate() {
            let (base, parts) = match loaded.iter().find(|(n, _, _)| *n == name) {
                Some((_, base, parts)) => (*base, parts.clone()),
                None => {
                    let mut model = gltf::load(&models.join(format!("{name}.glb")))?;
                    model.fit_height(height);
                    let parts: Vec<(u32, u32)> = model
                        .parts
                        .into_iter()
                        .map(|p| {
                            let texture = p.texture.unwrap_or_else(|| texture::atlas([[255; 3]; 6]));
                            let material = show.material(texture, p.albedo, p.metallic, p.roughness);
                            show.materials[material as usize].normal_map = p.normal_map;
                            (show.mesh(p.mesh), material)
                        })
                        .collect();
                    loaded.push((name, height, parts.clone()));
                    (height, parts)
                }
            };
            // Footprint of this copy, for a display base that grounds it.
            let k = height / base;
            let (mut wide, mut deep) = (0.0f32, 0.0f32);
            for (mesh, _) in &parts {
                for v in &show.meshes[*mesh as usize].vertices {
                    wide = wide.max(v.position[0].abs() * k);
                    deep = deep.max(v.position[2].abs() * k);
                }
            }
            let half = Vec3::new(wide + 0.025, BASE_HEIGHT * 0.5, (deep + 0.025).min(0.19));
            let plinth = show.mesh(rounded_box(half, 0.009, 2));
            show.prop(GROUND + 40 + number as u32, plinth, slate, Vec3::new(at[0], at[1] + half.y, at[2]));
            for (part, (mesh, material)) in parts.into_iter().enumerate() {
                let id = GROUND + 100 + (number * 16 + part) as u32;
                show.prop(id, mesh, material, Vec3::new(at[0], at[1] + BASE_HEIGHT, at[2]));
                if let Some(object) = show.scene.objects.last_mut() {
                    object.transform.scale = Vec3::new(k, k, k);
                }
            }
        }
        Ok(show)
    }

    /// The empty shop: floor, walls, counter and a wall shelf.
    fn room() -> Self {
        let camera = Turntable { target: Vec3::new(0.0, 1.15, -0.3), distance: 3.0, height: 0.55, frames_per_turn: 900 };
        let mut show = Self::empty(10, camera, 750);
        let floor = show.material(texture::planks(512), [0.8, 0.76, 0.72, 1.0], 0.0, 0.42);
        let wall = show.material(texture::atlas([[206, 196, 180]; 6]), [1.0; 4], 0.0, 0.95);
        let wood = show.material(texture::wood(512), [0.62, 0.5, 0.44, 1.0], 0.0, 0.4);
        let top = show.material(texture::metal(256), [0.85, 0.85, 0.87, 1.0], 0.1, 0.25);
        let brass = show.material(texture::gold(128), GOLD.albedo, GOLD.metallic, GOLD.roughness);
        show.ground(floor);
        // Repeat the planks instead of stretching one tile over 24 m.
        if let Some(mesh) = show.meshes.last_mut() {
            for v in &mut mesh.vertices {
                v.uv = [v.position[0] * 0.5, v.position[2] * 0.5];
            }
        }
        let boxes = [
            ([3.4, 1.6, 0.08], [0.0, 1.6, -1.85], wall),
            ([0.08, 1.6, 1.8], [-3.45, 1.6, -0.1], wall),
            ([0.08, 1.6, 1.8], [3.45, 1.6, -0.1], wall),
            ([1.1, 0.42, 0.38], [0.0, 0.42, 0.0], wood),
            ([1.16, 0.03, 0.43], [0.0, COUNTER_TOP - 0.03, 0.0], top),
            ([1.12, 0.012, 0.005], [0.0, 0.66, 0.385], brass),
            ([1.3, 0.025, 0.2], [0.0, 1.495, -1.57], wood),
            ([1.3, 0.025, 0.2], [0.0, 2.1, -1.57], wood),
        ];
        for (number, (half, at, material)) in boxes.into_iter().enumerate() {
            let mesh = show.mesh(full_faces_flat(cuboid(Vec3::new(half[0], half[1], half[2])), material == wall));
            show.prop(GROUND + 10 + number as u32, mesh, material, Vec3::new(at[0], at[1], at[2]));
        }
        show
    }

    /// Minecraft-style: the player's arm punches a block cow, which tips over.
    pub fn cow() -> Self {
        let camera = Turntable { target: Vec3::new(0.2, 0.9, 0.0), distance: 5.0, height: 1.4, frames_per_turn: 1200 };
        // Behind the arm (-Z), so the punch is in the foreground.
        let mut show = Self::empty(7, camera, 540);
        let cow = Cow::spawn(&mut show.physics, 1, Vec3::ZERO);
        let arm = Arm::spawn(&mut show.physics, 20, &cow);

        let grass = show.material(texture::grass(256), [1.0; 4], 0.0, 0.95);
        let hide = show.material(texture::cow(256), [1.0; 4], 0.0, 0.85);
        let skin = show.material(texture::atlas([[196, 140, 108]; 6]), [1.0; 4], 0.0, 0.8);

        show.ground(grass);
        let torso = show.mesh(full_faces(cuboid(Cow::TORSO_HALF)));
        let head = show.mesh(full_faces(cuboid(Cow::HEAD_HALF)));
        let leg = show.mesh(full_faces(cuboid(Cow::LEG_HALF)));
        let fist = show.mesh(cuboid(Arm::HALF));
        show.object(&cow.torso, torso, hide);
        show.object(&cow.head, head, hide);
        for body in &cow.legs {
            show.object(body, leg, hide);
        }
        show.object(&arm.body, fist, skin);
        show.punch = Some((cow, arm));
        show
    }

    pub fn frames(&self) -> u32 {
        self.seconds * FPS
    }

    /// Advance one video frame and return its camera.
    pub fn advance(&mut self) -> Camera {
        for _ in 0..STEPS_PER_FRAME {
            if let Some((cow, arm)) = &mut self.punch {
                if self.step >= SWING_AT {
                    arm.update(&mut self.physics, cow);
                }
            }
            self.physics.step_fixed();
            self.step += 1;
        }
        self.sync();
        // Once the arm has pulled back, take it out of the picture.
        if let Some((_, arm)) = &self.punch {
            if self.step >= SWING_AT + 45 {
                let id = self.physics.bodies[arm.body].entity;
                self.scene.objects.retain(|o| o.id != id);
            }
        }
        let view = self.camera.frame(self.camera_start + self.frame);
        self.frame += 1;
        Camera { position: view.position, forward: view.forward, fov_y_radians: 0.8, near: 0.05, far: 100.0 }
    }

    fn sync(&mut self) {
        for body in &self.physics.bodies {
            if let Some(object) = self.scene.objects.iter_mut().find(|o| o.id == body.entity) {
                object.transform = body.transform;
            }
        }
    }

    fn mesh(&mut self, mesh: MeshData) -> u32 {
        self.meshes.push(mesh);
        self.meshes.len() as u32 - 1
    }

    fn material(&mut self, texture: TextureData, albedo: [f32; 4], metallic: f32, roughness: f32) -> u32 {
        self.materials.push(MaterialData { texture, normal_map: None, albedo, metallic, roughness, transmission: 0.0 });
        self.materials.len() as u32 - 1
    }

    fn object(&mut self, body: &usize, mesh: u32, material: u32) {
        let body = &self.physics.bodies[*body];
        self.scene.objects.push(SceneObject { id: body.entity, transform: body.transform, mesh, material });
    }

    fn ground(&mut self, material: u32) {
        let half = Vec3::new(12.0, 0.1, 12.0);
        let mesh = self.mesh(cuboid(half));
        self.prop(GROUND, mesh, material, Vec3::new(0.0, -half.y, 0.0));
    }

    /// Scenery with no physics body.
    fn prop(&mut self, id: u32, mesh: u32, material: u32, position: Vec3) {
        let mut transform = Transform::identity();
        transform.position = position;
        self.scene.objects.push(SceneObject { id: EntityId(id), transform, mesh, material });
    }
}

/// `cuboid` gives each face a sixth of the texture; stretch it back to all of it.
fn full_faces(mut mesh: MeshData) -> MeshData {
    for v in &mut mesh.vertices {
        v.uv[0] = (v.uv[0] * 6.0).fract();
    }
    mesh
}

/// Textured boxes show the whole texture per face; flat ones keep the atlas.
fn full_faces_flat(mesh: MeshData, flat: bool) -> MeshData {
    if flat {
        mesh
    } else {
        full_faces(mesh)
    }
}

/// Simulate the whole show, handing every rendered RGB frame to `write`.
/// Fails if the renderer cannot read pixels back.
pub fn record<R: Renderer>(
    show: &mut Show,
    renderer: &mut R,
    width: u32,
    height: u32,
    mut write: impl FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<()>
where
    R::Error: std::fmt::Debug,
{
    let fail = |e: R::Error| io::Error::new(io::ErrorKind::Other, format!("renderer: {e:?}"));
    let mut rgb = vec![0u8; width as usize * height as usize * 3];
    for _ in 0..show.frames() {
        let camera = show.advance();
        renderer.begin_frame(&camera).map_err(fail)?;
        renderer.submit_scene(&show.scene).map_err(fail)?;
        renderer.end_frame().map_err(fail)?;
        if !renderer.read_rgb_frame(width, height, &mut rgb).map_err(fail)? {
            return Err(io::Error::new(io::ErrorKind::Unsupported, "renderer has no frame readback"));
        }
        write(&rgb)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render::NullRenderer;

    fn run(mut show: Show) -> Show {
        for _ in 0..show.frames() {
            show.advance();
        }
        show
    }

    #[test]
    fn every_object_has_its_mesh_and_material() {
        for name in ["shop", "cow", "perfume"] {
            let show = Show::by_name(name).unwrap();
            for o in &show.scene.objects {
                assert!((o.mesh as usize) < show.meshes.len() && (o.material as usize) < show.materials.len());
                assert!(o.id.0 >= GROUND || show.physics.bodies.iter().any(|b| b.entity == o.id));
            }
        }
    }

    #[test]
    fn the_shop_room_is_complete_and_missing_models_are_reported() {
        let show = Show::room();
        for o in &show.scene.objects {
            assert!((o.mesh as usize) < show.meshes.len() && (o.material as usize) < show.materials.len());
        }
        let error = Show::store(Path::new("no-such-folder")).err().unwrap();
        assert!(error.contains("Lantern"), "{error}");
    }

    #[test]
    fn cow_is_down_by_the_end_of_the_video() {
        let show = run(Show::cow());
        let (cow, arm) = show.punch.unwrap();
        assert!(arm.has_hit);
        assert!(show.physics.bodies[cow.torso].transform.position.y < 0.9);
    }

    #[test]
    fn shows_are_repeatable() {
        for name in ["shop", "cow", "perfume"] {
            let a = run(Show::by_name(name).unwrap());
            let b = run(Show::by_name(name).unwrap());
            assert_eq!(a.scene, b.scene);
        }
    }

    #[test]
    fn records_one_full_frame_per_video_frame() {
        let mut show = Show::shop();
        let mut frames = 0;
        record(&mut show, &mut NullRenderer::default(), 8, 4, |rgb| {
            assert_eq!(rgb.len(), 96);
            frames += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(frames, show.frames());
    }
}
