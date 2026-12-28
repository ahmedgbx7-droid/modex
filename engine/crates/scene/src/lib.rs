//! The editable scene shared by the editor and both renderers.
//!
//! Text format, one statement per line, `#` starts a comment:
//!   material NAME diffuse|metal|glass R G B [roughness or ior]
//!   material NAME principled R G B [metallic roughness transmission ior emission]
//!   world R G B R G B       (sky colour at the horizon, then overhead)
//!   sun X Y Z R G B         (direction towards the sun, then its strength)
//!   mesh NAME MATERIAL box HX HY HZ BEVEL | sphere R | torus R TUBE | lathe R Y R Y ...
//!   light NAME R G B        (1x1 panel facing local -Z, sized by scale)
//!   camera NAME FOV APERTURE FOCUS      (looks along local -Z)
//!   empty NAME
//! An optional texture for a material defined earlier (multiplies its colour):
//!   texture MATERIAL checker|wood|planks|grass|dirt|metal|gold [tile U V]
//!   texture MATERIAL png PATH [tile U V]
//! Editable shapes, which also take modifiers (applied in order):
//!   mesh NAME MATERIAL cube HX HY HZ | obj PATH (relative to the scene file)
//!   mesh NAME MATERIAL cylinder R HALF_HEIGHT | spin R Y R Y ...
//!   mirror x|y|z    array COUNT DX DY DZ    subdivide LEVELS    solidify THICKNESS
//! The lines below change the last object:
//!   parent NAME (defined earlier)   at X Y Z   rot X Y Z (degrees)   scale X Y Z
//!   key SECONDS at|rot|scale X Y Z [linear|bezier|constant]
//! A particle fountain at the last object, along its local +Y:
//!   particles MATERIAL COUNT LIFE SPEED SPREAD_DEGREES RADIUS GRAVITY
//! The last word shapes the motion from that key to the next one (default linear).
pub mod export;
use engine_audio::{Body, Impact, Material as Sound, Scrape};

use engine_assets::mesh::{lathe, rounded_box, sphere, torus, MeshData};
use engine_assets::texture::{self, TextureData};
use engine_core::{Quat, Vec3};
use engine_model::{Axis, Mesh, Modifier};
use std::path::{Path, PathBuf};

/// Keeps a modifier stack from exhausting a phone's memory.
const MAX_FACES: usize = 200_000;
/// All emitters together.
const MAX_PARTICLES: usize = 2_000;

/// Particles flow from an object in a steady loop, the same on every run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Emitter {
    pub object: usize,
    pub material: usize,
    pub count: u32,
    /// Seconds each particle lives.
    pub life: f32,
    pub speed: f32,
    /// Half angle of the cone, in degrees.
    pub spread: f32,
    pub radius: f32,
    /// Downward acceleration.
    pub gravity: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    pub position: Vec3,
    pub radius: f32,
    pub material: usize,
}

/// A repeatable number in 0..1.
fn random(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ 0x5851_F42D;
    x = (x ^ (x >> 16)).wrapping_mul(0x85EB_CA6B);
    x = (x ^ (x >> 13)).wrapping_mul(0xC2B2_AE35);
    ((x ^ (x >> 16)) >> 8) as f32 / 16_777_216.0
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shading {
    Diffuse,
    Metal { roughness: f32 },
    Glass { ior: f32 },
    /// One surface for most materials, after Blender's Principled BSDF.
    Principled { metallic: f32, roughness: f32, transmission: f32, ior: f32, emission: f32 },
}

#[derive(Clone, Debug)]
pub struct Material {
    pub name: String,
    pub colour: Vec3,
    pub shading: Shading,
    pub texture: Option<Texture>,
}

#[derive(Clone, Debug)]
pub struct Texture {
    /// `checker`, a built-in name, or `png PATH`, as written in the file.
    pub source: String,
    /// Repeats across U and V.
    pub tile: [f32; 2],
    pub data: TextureData,
}

#[derive(Clone, Debug)]
pub enum Primitive {
    Box { half: Vec3, bevel: f32 },
    Sphere { radius: f32 },
    Torus { radius: f32, tube: f32 },
    /// (radius, height) pairs, bottom to top.
    Lathe { profile: Vec<(f32, f32)> },
    Cube { half: Vec3 },
    Cylinder { radius: f32, half_height: f32 },
    /// Editable lathe.
    Spin { profile: Vec<(f32, f32)> },
    Obj { path: String, mesh: Mesh },
}

impl Primitive {
    /// The polygon mesh of an editable shape.
    fn editable(&self) -> Option<Mesh> {
        match self {
            Self::Cube { half } => Some(Mesh::cube(*half)),
            Self::Cylinder { radius, half_height } => Some(Mesh::cylinder(*radius, *half_height, 32)),
            Self::Spin { profile } => Some(Mesh::spin(profile, 32)),
            Self::Obj { mesh, .. } => Some(mesh.clone()),
            _ => None,
        }
    }

    fn mesh(&self) -> MeshData {
        match self {
            Self::Box { half, bevel } => rounded_box(*half, *bevel, 6),
            Self::Sphere { radius } => sphere(*radius, 32, 48),
            Self::Torus { radius, tube } => torus(*radius, *tube, 24, 64),
            Self::Lathe { profile } => lathe(profile, 64),
            Self::Cube { half } => Mesh::cube(*half).to_mesh_data(false),
            Self::Obj { mesh, .. } => mesh.to_mesh_data(false),
            Self::Cylinder { radius, half_height } => Mesh::cylinder(*radius, *half_height, 32).to_mesh_data(false),
            Self::Spin { profile } => Mesh::spin(profile, 32).to_mesh_data(false),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Kind {
    Empty,
    Mesh { primitive: Primitive, material: usize },
    Light { emission: Vec3 },
    Camera { fov: f32, aperture: f32, focus: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Channel {
    Position,
    Rotation,
    Scale,
}

/// How a channel moves from one key to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Interpolation {
    #[default]
    Linear,
    /// Smooth, with automatic clamped handles: never overshoots the keys.
    Bezier,
    /// Holds the value until the next key.
    Constant,
}

#[derive(Clone, Copy, Debug)]
pub struct Key {
    pub time: f32,
    pub channel: Channel,
    pub value: Vec3,
    pub interpolation: Interpolation,
}

#[derive(Clone, Debug)]
pub struct Object {
    pub name: String,
    pub kind: Kind,
    /// Always an earlier object, so there are no cycles.
    pub parent: Option<usize>,
    pub position: Vec3,
    /// Euler angles in degrees, applied X then Y then Z.
    pub rotation: Vec3,
    pub scale: Vec3,
    pub keys: Vec<Key>,
    /// Only on cube and obj shapes.
    pub modifiers: Vec<Modifier>,
}

impl Object {
    /// Triangles in local space, modifiers applied. `None` if not a mesh.
    pub fn mesh(&self) -> Option<MeshData> {
        let Kind::Mesh { primitive, .. } = &self.kind else { return None };
        Some(match primitive.editable() {
            Some(base) if !self.modifiers.is_empty() => {
                let smooth = self.modifiers.iter().any(|m| matches!(m, Modifier::Subdivide { .. }));
                base.with_modifiers(&self.modifiers).to_mesh_data(smooth)
            }
            _ => primitive.mesh(),
        })
    }

    /// Like `mesh`, but cube and obj shapes without UVs are unwrapped first.
    pub fn textured_mesh(&self) -> Option<MeshData> {
        let Kind::Mesh { primitive, .. } = &self.kind else { return None };
        match primitive.editable() {
            Some(mut base) if !base.has_uvs() => {
                base.unwrap_uv(66.0, &[]);
                let smooth = self.modifiers.iter().any(|m| matches!(m, Modifier::Subdivide { .. }));
                Some(base.with_modifiers(&self.modifiers).to_mesh_data(smooth))
            }
            _ => self.mesh(),
        }
    }

    /// A channel's value at `time`: interpolated between keys, held outside them.
    pub fn value(&self, channel: Channel, time: f32) -> Vec3 {
        let mut before: Option<Key> = None;
        let mut after: Option<Key> = None;
        for k in self.keys.iter().filter(|k| k.channel == channel) {
            if k.time <= time && before.map_or(true, |b| k.time >= b.time) {
                before = Some(*k);
            }
            if k.time >= time && after.map_or(true, |a| k.time <= a.time) {
                after = Some(*k);
            }
        }
        match (before, after) {
            (Some(a), Some(b)) if b.time > a.time => {
                let span = b.time - a.time;
                let s = (time - a.time) / span;
                match a.interpolation {
                    Interpolation::Constant => a.value,
                    Interpolation::Linear => a.value + (b.value - a.value) * s,
                    Interpolation::Bezier => {
                        let from = self.tangent(a);
                        let to = self.tangent(b);
                        let (s2, s3) = (s * s, s * s * s);
                        a.value * (2.0 * s3 - 3.0 * s2 + 1.0)
                            + from * ((s3 - 2.0 * s2 + s) * span)
                            + b.value * (3.0 * s2 - 2.0 * s3)
                            + to * ((s3 - s2) * span)
                    }
                }
            }
            (Some(k), _) | (_, Some(k)) => k.value,
            _ => match channel {
                Channel::Position => self.position,
                Channel::Rotation => self.rotation,
                Channel::Scale => self.scale,
            },
        }
    }

    /// Slope at a key, per second. Flat at the first and last key and at peaks.
    fn tangent(&self, key: Key) -> Vec3 {
        let mut previous: Option<Key> = None;
        let mut next: Option<Key> = None;
        for k in self.keys.iter().filter(|k| k.channel == key.channel) {
            if k.time < key.time && previous.map_or(true, |p| k.time >= p.time) {
                previous = Some(*k);
            }
            if k.time > key.time && next.map_or(true, |n| k.time < n.time) {
                next = Some(*k);
            }
        }
        let (Some(p), Some(n)) = (previous, next) else { return Vec3::ZERO };
        let slope = |p_value: f32, value: f32, n_value: f32| {
            let left = (value - p_value) / (key.time - p.time);
            let right = (n_value - value) / (n.time - key.time);
            if left * right <= 0.0 {
                return 0.0;
            }
            let limit = 3.0 * left.abs().min(right.abs());
            ((n_value - p_value) / (n.time - p.time)).clamp(-limit, limit)
        };
        Vec3::new(
            slope(p.value.x, key.value.x, n.value.x),
            slope(p.value.y, key.value.y, n.value.y),
            slope(p.value.z, key.value.z, n.value.z),
        )
    }

    fn turn(&self, time: f32, v: Vec3) -> Vec3 {
        let r = self.value(Channel::Rotation, time) * (std::f32::consts::PI / 180.0);
        let v = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), r.x).rotate(v);
        let v = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), r.y).rotate(v);
        Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), r.z).rotate(v)
    }
}

const SOUNDS: [(&str, Sound); 5] =
    [("wood", Sound::Wood), ("metal", Sound::Metal), ("glass", Sound::Glass), ("rubber", Sound::Rubber), ("stone", Sound::Stone)];

#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub materials: Vec<Material>,
    pub objects: Vec<Object>,
    /// Sky colours at the horizon and overhead; `None` keeps the dim studio.
    pub world: Option<[Vec3; 2]>,
    /// Direction towards the sun and its strength.
    pub sun: Option<(Vec3, Vec3)>,
    pub emitters: Vec<Emitter>,
    /// Collisions to be heard, as `impact` lines.
    pub impacts: Vec<Impact>,
    /// Sliding and rolling to be heard, as `scrape` lines.
    pub scrapes: Vec<Scrape>,
}

impl Scene {
    /// Local point of object `index` in world space.
    pub fn point(&self, index: usize, time: f32, mut p: Vec3) -> Vec3 {
        let mut next = Some(index);
        while let Some(i) = next {
            let o = &self.objects[i];
            let s = o.value(Channel::Scale, time);
            p = o.turn(time, Vec3::new(p.x * s.x, p.y * s.y, p.z * s.z)) + o.value(Channel::Position, time);
            next = o.parent;
        }
        p
    }

    /// Local normal of object `index` in world space.
    pub fn normal(&self, index: usize, time: f32, mut n: Vec3) -> Vec3 {
        let mut next = Some(index);
        while let Some(i) = next {
            let o = &self.objects[i];
            let s = o.value(Channel::Scale, time);
            n = o.turn(time, Vec3::new(n.x / s.x, n.y / s.y, n.z / s.z)).normalized();
            next = o.parent;
        }
        n
    }

    /// Every particle alive at `time`, in world space.
    pub fn particles(&self, time: f32) -> Vec<Particle> {
        let mut out = Vec::new();
        for (number, e) in self.emitters.iter().enumerate() {
            for k in 0..e.count {
                let age = (time - e.life * k as f32 / e.count as f32).rem_euclid(e.life);
                let born = time - age;
                let seed = (number as u32).wrapping_mul(100_003).wrapping_add(k);
                // Uniform over the cap of the cone.
                let cos = 1.0 - random(seed.wrapping_mul(2)) * (1.0 - e.spread.to_radians().cos());
                let sin = (1.0 - cos * cos).max(0.0).sqrt();
                let angle = random(seed.wrapping_mul(2).wrapping_add(1)) * std::f32::consts::TAU;
                let local = Vec3::new(sin * angle.cos(), cos, sin * angle.sin());
                let origin = self.point(e.object, born, Vec3::ZERO);
                let direction = (self.point(e.object, born, local) - origin).normalized();
                let fall = Vec3::new(0.0, -0.5 * e.gravity * age * age, 0.0);
                out.push(Particle {
                    position: origin + direction * (e.speed * age) + fall,
                    radius: e.radius,
                    material: e.material,
                });
            }
        }
        out
    }

    /// Parse a scene that loads no files.
    pub fn parse(text: &str) -> Result<Self, String> {
        Self::parse_in(text, None)
    }

    /// Parse a scene whose `obj` paths are relative to `folder`.
    pub fn parse_in(text: &str, folder: Option<&Path>) -> Result<Self, String> {
        let mut scene = Self::default();
        for (number, line) in text.lines().enumerate() {
            let words: Vec<&str> = line.split('#').next().unwrap_or("").split_whitespace().collect();
            if !words.is_empty() {
                scene.statement(&words, folder).map_err(|e| format!("line {}: {e}", number + 1))?;
            }
        }
        Ok(scene)
    }

    fn statement(&mut self, w: &[&str], folder: Option<&Path>) -> Result<(), String> {
        let word = |i: usize| w.get(i).copied().ok_or_else(|| "missing value".to_string());
        let num = |i: usize| -> Result<f32, String> {
            let s = word(i)?;
            s.parse::<f32>().ok().filter(|v| v.is_finite()).ok_or_else(|| format!("bad number {s}"))
        };
        let vec = |i: usize| -> Result<Vec3, String> { Ok(Vec3::new(num(i)?, num(i + 1)?, num(i + 2)?)) };
        match w[0] {
            "material" => {
                let shading = match word(2)? {
                    "diffuse" => Shading::Diffuse,
                    "metal" => Shading::Metal { roughness: if w.len() > 6 { num(6)? } else { 0.2 } },
                    "glass" => Shading::Glass { ior: if w.len() > 6 { num(6)? } else { 1.5 } },
                    "principled" => {
                        let or = |i: usize, d: f32| if w.len() > i { num(i) } else { Ok(d) };
                        Shading::Principled {
                            metallic: or(6, 0.0)?.clamp(0.0, 1.0),
                            roughness: or(7, 0.5)?.clamp(0.0, 1.0),
                            transmission: or(8, 0.0)?.clamp(0.0, 1.0),
                            ior: or(9, 1.5)?.max(1.0),
                            emission: or(10, 0.0)?.max(0.0),
                        }
                    }
                    other => return Err(format!("unknown shading {other}")),
                };
                self.materials.push(Material { name: word(1)?.into(), colour: vec(3)?, shading, texture: None });
            }
            "world" => self.world = Some([vec(1)?, vec(4)?]),
            "sun" => {
                let direction = vec(1)?;
                if direction.length() < 1e-6 {
                    return Err("the sun needs a direction".into());
                }
                self.sun = Some((direction, vec(4)?));
            }
            "texture" => {
                let name = word(1)?;
                let index = self
                    .materials
                    .iter()
                    .position(|m| m.name == name)
                    .ok_or_else(|| format!("unknown material {name}"))?;
                let kind = word(2)?;
                let (source, data, next) = match kind {
                    "png" => {
                        let path = word(3)?;
                        let bytes = std::fs::read(local_file(path, folder)?).map_err(|e| format!("{path}: {e}"))?;
                        let data = engine_assets::png::decode(&bytes).map_err(|e| format!("{path}: {e}"))?;
                        (format!("png {path}"), data, 4)
                    }
                    _ => {
                        let data = match kind {
                            "checker" => checker(),
                            "wood" => texture::wood(256),
                            "planks" => texture::planks(256),
                            "grass" => texture::grass(256),
                            "dirt" => texture::dirt(256),
                            "metal" => texture::metal(256),
                            "gold" => texture::gold(256),
                            other => return Err(format!("unknown texture {other}")),
                        };
                        (kind.to_string(), data, 3)
                    }
                };
                let tile = match w.get(next) {
                    None => [1.0, 1.0],
                    Some(&"tile") => [num(next + 1)?, num(next + 2)?],
                    Some(other) => return Err(format!("unknown texture option {other}")),
                };
                self.materials[index].texture = Some(Texture { source, tile, data });
            }
            "mesh" => {
                let name = word(2)?;
                let material = self
                    .materials
                    .iter()
                    .position(|m| m.name == name)
                    .ok_or_else(|| format!("unknown material {name}"))?;
                let primitive = match word(3)? {
                    "box" => Primitive::Box { half: vec(4)?, bevel: num(7)? },
                    "sphere" => Primitive::Sphere { radius: num(4)? },
                    "torus" => Primitive::Torus { radius: num(4)?, tube: num(5)? },
                    "lathe" => {
                        let mut profile = Vec::new();
                        for i in (4..w.len()).step_by(2) {
                            profile.push((num(i)?, num(i + 1)?));
                        }
                        if profile.len() < 2 {
                            return Err("lathe needs two points".into());
                        }
                        Primitive::Lathe { profile }
                    }
                    "cube" => Primitive::Cube { half: vec(4)? },
                    "cylinder" => Primitive::Cylinder { radius: num(4)?, half_height: num(5)? },
                    "spin" => {
                        let mut profile = Vec::new();
                        for i in (4..w.len()).step_by(2) {
                            profile.push((num(i)?, num(i + 1)?));
                        }
                        if profile.len() < 2 {
                            return Err("spin needs two points".into());
                        }
                        Primitive::Spin { profile }
                    }
                    "obj" => {
                        let path = word(4)?;
                        let file = local_file(path, folder)?;
                        let source = std::fs::read_to_string(&file).map_err(|e| format!("{path}: {e}"))?;
                        Primitive::Obj { path: path.into(), mesh: Mesh::from_obj(&source)? }
                    }
                    other => return Err(format!("unknown primitive {other}")),
                };
                self.object(word(1)?, Kind::Mesh { primitive, material });
            }
            "light" => {
                let kind = Kind::Light { emission: vec(2)? };
                self.object(word(1)?, kind);
            }
            "camera" => {
                let kind = Kind::Camera { fov: num(2)?, aperture: num(3)?, focus: num(4)? };
                self.object(word(1)?, kind);
            }
            "empty" => {
                let name = word(1)?;
                self.object(name, Kind::Empty);
            }
            "parent" => {
                let name = word(1)?;
                let index = self.objects.len().checked_sub(1).ok_or("no object")?;
                let parent = self.objects[..index]
                    .iter()
                    .position(|o| o.name == name)
                    .ok_or_else(|| format!("unknown parent {name}"))?;
                self.objects[index].parent = Some(parent);
            }
            "at" | "rot" | "scale" => {
                let value = vec(1)?;
                let o = self.objects.last_mut().ok_or("no object")?;
                match w[0] {
                    "at" => o.position = value,
                    "rot" => o.rotation = value,
                    _ => o.scale = value,
                }
            }
            "mirror" => {
                let axis = match word(1)? {
                    "x" => Axis::X,
                    "y" => Axis::Y,
                    "z" => Axis::Z,
                    other => return Err(format!("unknown axis {other}")),
                };
                self.modifier(Modifier::Mirror(axis))?;
            }
            "array" => {
                let count = word(1)?.parse().map_err(|_| "bad count".to_string())?;
                self.modifier(Modifier::Array { count, offset: vec(2)? })?;
            }
            "subdivide" => {
                let levels = word(1)?.parse().map_err(|_| "bad level".to_string())?;
                self.modifier(Modifier::Subdivide { levels })?;
            }
            "solidify" => {
                self.modifier(Modifier::Solidify { thickness: num(1)? })?;
            }
            "smooth" => {
                let iterations = word(2)?.parse().map_err(|_| "bad iterations".to_string())?;
                self.modifier(Modifier::Smooth { factor: num(1)?, iterations })?;
            }
            "decimate" => {
                self.modifier(Modifier::Decimate { ratio: num(1)? })?;
            }
            "displace" => {
                self.modifier(Modifier::Displace { strength: num(1)?, scale: num(2)? })?;
            }
            "key" => {
                let channel = match word(2)? {
                    "at" => Channel::Position,
                    "rot" => Channel::Rotation,
                    "scale" => Channel::Scale,
                    other => return Err(format!("unknown channel {other}")),
                };
                let interpolation = match w.get(6) {
                    None | Some(&"linear") => Interpolation::Linear,
                    Some(&"bezier") => Interpolation::Bezier,
                    Some(&"constant") => Interpolation::Constant,
                    Some(other) => return Err(format!("unknown interpolation {other}")),
                };
                let key = Key { time: num(1)?, channel, value: vec(3)?, interpolation };
                self.objects.last_mut().ok_or("no object")?.keys.push(key);
            }
            "particles" => {
                let name = word(1)?;
                let material = self
                    .materials
                    .iter()
                    .position(|m| m.name == name)
                    .ok_or_else(|| format!("unknown material {name}"))?;
                let object = self.objects.len().checked_sub(1).ok_or("no object")?;
                let count: u32 = word(2)?.parse().map_err(|_| "bad count".to_string())?;
                let total = self.emitters.iter().map(|e| e.count as usize).sum::<usize>();
                if count as usize > MAX_PARTICLES - total {
                    return Err("too many particles".into());
                }
                let (life, speed, spread, radius, gravity) = (num(3)?, num(4)?, num(5)?, num(6)?, num(7)?);
                if life <= 0.0 || radius <= 0.0 {
                    return Err("particles need a positive life and radius".into());
                }
                let spread = spread.clamp(0.0, 180.0);
                self.emitters.push(Emitter { object, material, count, life, speed, spread, radius, gravity });
            }
            // impact time x y z speed material size material size
            "impact" => {
                let body = |i: usize| -> Result<Body, String> {
                    let name = word(i)?;
                    let material = SOUNDS.iter().find(|s| s.0 == name).ok_or_else(|| format!("unknown sound {name}"))?.1;
                    Ok(Body { material, size: num(i + 1)? })
                };
                let p = vec(2)?;
                let (a, b) = (body(6)?, body(8)?);
                self.impacts.push(Impact { time_s: num(1)?, position: [p.x, p.y, p.z], normal_speed: num(5)?, a, b });
            }
            // scrape start duration x y z speed rolling material size material size
            "scrape" => {
                let body = |i: usize| -> Result<Body, String> {
                    let name = word(i)?;
                    let material = SOUNDS.iter().find(|s| s.0 == name).ok_or_else(|| format!("unknown sound {name}"))?.1;
                    Ok(Body { material, size: num(i + 1)? })
                };
                let p = vec(3)?;
                let rolling = match word(7)? {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("bad rolling flag {other}")),
                };
                let (a, b) = (body(8)?, body(10)?);
                self.scrapes.push(Scrape {
                    start_s: num(1)?,
                    duration_s: num(2)?,
                    position: [p.x, p.y, p.z],
                    speed: num(6)?,
                    rolling,
                    a,
                    b,
                });
            }
            other => return Err(format!("unknown statement {other}")),
        }
        Ok(())
    }

    /// Append a modifier to the last object, within the face limit.
    fn modifier(&mut self, modifier: Modifier) -> Result<(), String> {
        let o = self.objects.last_mut().ok_or("no object")?;
        let Kind::Mesh { primitive, .. } = &o.kind else { return Err("modifiers need a mesh".into()) };
        let base = primitive.editable().ok_or("modifiers need an editable shape")?;
        let mut faces = base.faces.iter().map(|f| f.len()).sum::<usize>();
        for m in o.modifiers.iter().chain([&modifier]) {
            // Upper estimates, counted in face corners.
            let factor = match *m {
                Modifier::Mirror(_) => 2,
                Modifier::Array { count, .. } => (count as usize).max(1),
                Modifier::Subdivide { levels } => 4usize.saturating_pow(levels),
                Modifier::Solidify { .. } => 6,
                // Decimating splits faces into triangles first.
                Modifier::Decimate { .. } => 2,
                Modifier::Smooth { .. } | Modifier::Displace { .. } => 1,
            };
            faces = faces.saturating_mul(factor);
        }
        if faces > MAX_FACES {
            return Err("modifier stack makes too many faces".into());
        }
        o.modifiers.push(modifier);
        Ok(())
    }

    fn object(&mut self, name: &str, kind: Kind) {
        self.objects.push(Object {
            name: name.into(),
            kind,
            parent: None,
            position: Vec3::ZERO,
            rotation: Vec3::ZERO,
            scale: Vec3::new(1.0, 1.0, 1.0),
            keys: Vec::new(),
            modifiers: Vec::new(),
        });
    }

    /// Write the text format back.
    pub fn to_text(&self) -> String {
        let v = |v: Vec3| format!("{} {} {}", v.x, v.y, v.z);
        let mut out = String::new();
        let body = |b: Body| format!("{} {}", SOUNDS.iter().find(|s| s.1 == b.material).map_or("wood", |s| s.0), b.size);
        for i in &self.impacts {
            let [x, y, z] = i.position;
            out += &format!("impact {} {x} {y} {z} {} {} {}\n", i.time_s, i.normal_speed, body(i.a), body(i.b));
        }
        for s in &self.scrapes {
            let [x, y, z] = s.position;
            out += &format!(
                "scrape {} {} {x} {y} {z} {} {} {} {}\n",
                s.start_s, s.duration_s, s.speed, s.rolling as u8, body(s.a), body(s.b)
            );
        }
        if let Some([horizon, zenith]) = self.world {
            out += &format!("world {} {}\n", v(horizon), v(zenith));
        }
        if let Some((direction, strength)) = self.sun {
            out += &format!("sun {} {}\n", v(direction), v(strength));
        }
        for m in &self.materials {
            let (kind, extra) = match m.shading {
                Shading::Diffuse => ("diffuse", String::new()),
                Shading::Metal { roughness } => ("metal", format!(" {roughness}")),
                Shading::Glass { ior } => ("glass", format!(" {ior}")),
                Shading::Principled { metallic, roughness, transmission, ior, emission } => {
                    ("principled", format!(" {metallic} {roughness} {transmission} {ior} {emission}"))
                }
            };
            out += &format!("material {} {kind} {}{extra}\n", m.name, v(m.colour));
            if let Some(t) = &m.texture {
                out += &format!("texture {} {} tile {} {}\n", m.name, t.source, t.tile[0], t.tile[1]);
            }
        }
        for (index, o) in self.objects.iter().enumerate() {
            let name = &o.name;
            out += &match &o.kind {
                Kind::Empty => format!("empty {name}\n"),
                Kind::Light { emission } => format!("light {name} {}\n", v(*emission)),
                Kind::Camera { fov, aperture, focus } => format!("camera {name} {fov} {aperture} {focus}\n"),
                Kind::Mesh { primitive, material } => {
                    let shape = match primitive {
                        Primitive::Box { half, bevel } => format!("box {} {bevel}", v(*half)),
                        Primitive::Sphere { radius } => format!("sphere {radius}"),
                        Primitive::Torus { radius, tube } => format!("torus {radius} {tube}"),
                        Primitive::Lathe { profile } => {
                            profile.iter().fold("lathe".to_string(), |s, (r, y)| format!("{s} {r} {y}"))
                        }
                        Primitive::Cube { half } => format!("cube {}", v(*half)),
                        Primitive::Obj { path, .. } => format!("obj {path}"),
                        Primitive::Cylinder { radius, half_height } => format!("cylinder {radius} {half_height}"),
                        Primitive::Spin { profile } => {
                            profile.iter().fold("spin".to_string(), |s, (r, y)| format!("{s} {r} {y}"))
                        }
                    };
                    format!("mesh {name} {} {shape}\n", self.materials[*material].name)
                }
            };
            if let Some(p) = o.parent {
                out += &format!("parent {}\n", self.objects[p].name);
            }
            out += &format!("at {}\nrot {}\nscale {}\n", v(o.position), v(o.rotation), v(o.scale));
            for m in &o.modifiers {
                out += &match *m {
                    Modifier::Mirror(Axis::X) => "mirror x\n".to_string(),
                    Modifier::Mirror(Axis::Y) => "mirror y\n".to_string(),
                    Modifier::Mirror(Axis::Z) => "mirror z\n".to_string(),
                    Modifier::Array { count, offset } => format!("array {count} {}\n", v(offset)),
                    Modifier::Subdivide { levels } => format!("subdivide {levels}\n"),
                    Modifier::Solidify { thickness } => format!("solidify {thickness}\n"),
                    Modifier::Smooth { factor, iterations } => format!("smooth {factor} {iterations}\n"),
                    Modifier::Decimate { ratio } => format!("decimate {ratio}\n"),
                    Modifier::Displace { strength, scale } => format!("displace {strength} {scale}\n"),
                };
            }
            for k in &o.keys {
                let channel = match k.channel {
                    Channel::Position => "at",
                    Channel::Rotation => "rot",
                    Channel::Scale => "scale",
                };
                let shape = match k.interpolation {
                    Interpolation::Linear => "",
                    Interpolation::Bezier => " bezier",
                    Interpolation::Constant => " constant",
                };
                out += &format!("key {} {channel} {}{shape}\n", k.time, v(k.value));
            }
            for e in self.emitters.iter().filter(|e| e.object == index) {
                out += &format!(
                    "particles {} {} {} {} {} {} {}\n",
                    self.materials[e.material].name, e.count, e.life, e.speed, e.spread, e.radius, e.gravity
                );
            }
        }
        out
    }
}

/// A file named by a scene, which must stay inside the scene's folder.
fn local_file(path: &str, folder: Option<&Path>) -> Result<PathBuf, String> {
    let inside = Path::new(path)
        .components()
        .all(|c| matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir));
    if !inside {
        return Err(format!("path {path} leaves the scene folder"));
    }
    Ok(folder.ok_or("this scene cannot load files")?.join(path))
}

/// Eight by eight light and dark squares.
fn checker() -> TextureData {
    let size = 64u32;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let c = if (x / 8 + y / 8) % 2 == 0 { 235 } else { 40 };
            rgba.extend_from_slice(&[c, c, c, 255]);
        }
    }
    TextureData { width: size, height: size, rgba }
}

#[cfg(test)]
mod tests {
    #[test]
    fn deform_modifiers_survive_a_round_trip() {
        let text = "material m diffuse 1 1 1\nmesh a m cube 1 1 1\nsmooth 0.5 2\ndecimate 0.5\ndisplace 0.1 3\n";
        let scene = super::Scene::parse(text).unwrap();
        let written = scene.to_text();
        assert!(written.contains("smooth 0.5 2\ndecimate 0.5\ndisplace 0.1 3\n"), "{written}");
    }

    #[test]
    fn impacts_survive_a_round_trip() {
        let text = "impact 0.5 1 2 3 4 metal 0.5 stone 5\n";
        let scene = super::Scene::parse(text).unwrap();
        assert_eq!(scene.impacts.len(), 1);
        assert!(scene.to_text().starts_with(text));
        assert!(super::Scene::parse("impact 0 0 0 0 1 lava 1 wood 1").is_err());
    }

    #[test]
    fn scrapes_survive_a_round_trip() {
        let text = "scrape 0.5 0.2 1 2 3 1.4 1 metal 0.5 stone 5\n";
        let scene = super::Scene::parse(text).unwrap();
        assert_eq!(scene.scrapes.len(), 1);
        let s = scene.scrapes[0];
        assert_eq!((s.start_s, s.duration_s, s.speed, s.rolling), (0.5, 0.2, 1.4, true));
        assert!(scene.to_text().contains(text));
        assert!(super::Scene::parse("scrape 0 0.1 0 0 0 1 2 metal 1 wood 1").is_err());
        assert!(super::Scene::parse("scrape 0 0.1 0 0 0 1 0 lava 1 wood 1").is_err());
    }

    use super::*;

    const TEXT: &str = "material m metal 1 0.5 0 0.3\nempty root\nat 1 0 0\nmesh ball m sphere 1\nparent root\nkey 0 at 0 0 0\nkey 2 at 0 4 0\n";

    #[test]
    fn parents_and_keys_move_points() {
        let s = Scene::parse(TEXT).unwrap();
        let p = s.point(1, 1.0, Vec3::ZERO);
        assert!((p - Vec3::new(1.0, 2.0, 0.0)).length() < 1e-5);
    }

    #[test]
    fn text_round_trips() {
        let s = Scene::parse(TEXT).unwrap();
        assert_eq!(Scene::parse(&s.to_text()).unwrap().to_text(), s.to_text());
    }

    #[test]
    fn modifiers_apply_and_round_trip() {
        let text = "material m diffuse 1 1 1\nmesh c m cube 1 1 1\nsubdivide 2\narray 3 3 0 0\n";
        let s = Scene::parse(text).unwrap();
        assert!(s.objects[0].mesh().unwrap().indices.len() > 36 * 3);
        assert_eq!(Scene::parse(&s.to_text()).unwrap().to_text(), s.to_text());
        assert!(Scene::parse("material m diffuse 1 1 1\nmesh c m cube 1 1 1\nsubdivide 30").is_err());
        assert!(Scene::parse("material m diffuse 1 1 1\nmesh c m obj ../x.obj").is_err());
    }

    #[test]
    fn cylinder_and_spin_parse_and_round_trip() {
        let text = "material m diffuse 1 1 1\nmesh c m cylinder 1 2\nsubdivide 1\nmesh v m spin 0 0 1 0 0.5 2\nsolidify 0.1\n";
        let s = Scene::parse(text).unwrap();
        assert!(s.objects.iter().all(|o| !o.mesh().unwrap().indices.is_empty()));
        assert_eq!(Scene::parse(&s.to_text()).unwrap().to_text(), s.to_text());
    }

    #[test]
    fn textures_parse_and_round_trip() {
        let text = "material m diffuse 1 1 1\ntexture m checker tile 4 2\nmesh c m cube 1 1 1\n";
        let s = Scene::parse(text).unwrap();
        assert_eq!(s.materials[0].texture.as_ref().unwrap().tile, [4.0, 2.0]);
        assert_eq!(Scene::parse(&s.to_text()).unwrap().to_text(), s.to_text());
        let mesh = s.objects[0].textured_mesh().unwrap();
        assert!(mesh.vertices.iter().any(|v| v.uv != [0.0, 0.0]));
        assert!(Scene::parse("texture m checker").is_err());
        assert!(Scene::parse("material m diffuse 1 1 1\ntexture m marble").is_err());
        assert!(Scene::parse("material m diffuse 1 1 1\ntexture m png ../x.png").is_err());
    }

    fn height(keys: &str, time: f32) -> f32 {
        let s = Scene::parse(&format!("empty a\n{keys}")).unwrap();
        s.objects[0].value(Channel::Position, time).y
    }

    #[test]
    fn interpolation_modes() {
        let keys = |mode: &str| format!("key 0 at 0 0 0 {mode}\nkey 2 at 0 4 0\n");
        assert_eq!(height(&keys(""), 0.5), 1.0);
        assert_eq!(height(&keys("linear"), 0.5), 1.0);
        assert_eq!(height(&keys("constant"), 1.9), 0.0);
        assert_eq!(height(&keys("constant"), 2.0), 4.0);
        // Ease in and out: 4 * (3 s^2 - 2 s^3) at s = 0.25.
        assert!((height(&keys("bezier"), 0.5) - 0.625).abs() < 1e-5);
        assert_eq!(height(&keys("bezier"), 3.0), 4.0);
    }

    #[test]
    fn bezier_is_smooth_and_does_not_overshoot() {
        let keys = "key 2 at 0 10 0 bezier\nkey 0 at 0 0 0 bezier\nkey 1 at 0 1 0 bezier\nkey 3 at 0 10 0\n";
        let mut last = 0.0;
        for i in 0..=300 {
            let y = height(keys, i as f32 * 0.01);
            assert!(y >= last - 1e-4 && y <= 10.0 + 1e-4, "{y} at step {i}");
            last = y;
        }
        let before = (height(keys, 1.0) - height(keys, 0.999)) / 0.001;
        let after = (height(keys, 1.001) - height(keys, 1.0)) / 0.001;
        assert!((before - after).abs() < 0.1, "{before} {after}");
    }

    #[test]
    fn interpolation_round_trips() {
        let text = "empty a\nkey 0 at 0 0 0 bezier\nkey 1 rot 0 90 0 constant\nkey 2 scale 1 1 1\n";
        let s = Scene::parse(text).unwrap();
        let again = Scene::parse(&s.to_text()).unwrap();
        let modes: Vec<_> = again.objects[0].keys.iter().map(|k| k.interpolation).collect();
        assert_eq!(modes, [Interpolation::Bezier, Interpolation::Constant, Interpolation::Linear]);
        assert!(Scene::parse("empty a\nkey 0 at 0 0 0 cubic").is_err());
    }

    #[test]
    fn particles_loop_rise_and_round_trip() {
        let text = "material m diffuse 1 1 1\nempty e\nat 0 1 0\nparticles m 50 2 3 20 0.05 1\n";
        let s = Scene::parse(text).unwrap();
        let now = s.particles(0.7);
        assert_eq!(now.len(), 50);
        assert_eq!(now, s.particles(0.7));
        for (a, b) in now.iter().zip(s.particles(2.7)) {
            assert!((a.position - b.position).length() < 1e-3);
        }
        assert!(now.iter().any(|p| p.position.y > 2.0));
        assert_eq!(Scene::parse(&s.to_text()).unwrap().to_text(), s.to_text());
        assert!(Scene::parse("material m diffuse 1 1 1\nparticles m 5 1 1 0 0.1 0").is_err());
        assert!(Scene::parse("material m diffuse 1 1 1\nempty e\nparticles m 9999 1 1 0 0.1 0").is_err());
    }

    #[test]
    fn errors_name_the_line() {
        assert!(Scene::parse("empty a\nmesh b nope sphere 1").unwrap_err().starts_with("line 2"));
    }

    #[test]
    fn principled_world_and_sun_survive_a_round_trip() {
        let text = "world 1 0 0 0 0 1\nsun 0 1 0 2 2 2\nmaterial p principled 1 1 1 0.5 0.2 0.1 1.4 3\n";
        let scene = Scene::parse(&Scene::parse(text).unwrap().to_text()).unwrap();
        assert_eq!(scene.world.unwrap()[1], Vec3::new(0.0, 0.0, 1.0));
        assert!(scene.sun.is_some());
        let expected = Shading::Principled { metallic: 0.5, roughness: 0.2, transmission: 0.1, ior: 1.4, emission: 3.0 };
        assert_eq!(scene.materials[0].shading, expected);
        assert!(Scene::parse("sun 0 0 0 1 1 1").is_err());
    }
}
