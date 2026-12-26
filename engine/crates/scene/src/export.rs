//! Writes a scene as GLB or OBJ+MTL, both of which Blender opens.
//! Modifiers are baked into the triangles. The sky, and a camera's aperture
//! and focus, have no place in either format.

use crate::{Channel, Interpolation, Kind, Material, Object, Scene, Shading};
use engine_assets::mesh::{MeshData, Vertex};
use engine_assets::png;
use engine_assets::texture::TextureData;
use engine_core::Vec3;
use std::fmt::Write;

/// Lumens per watt, the constant Blender's glTF exporter converts with.
const EFFICACY: f32 = 683.0;
/// Keys per second when a curve has to be baked.
const RATE: f32 = 30.0;
const PI: f32 = std::f32::consts::PI;

/// What both formats need to know about a material.
struct Look {
    name: String,
    colour: [f32; 3],
    metallic: f32,
    roughness: f32,
    transmission: f32,
    ior: f32,
    emissive: [f32; 3],
    texture: Option<TextureData>,
}

impl Look {
    fn of(m: &Material) -> Self {
        let colour = [m.colour.x, m.colour.y, m.colour.z];
        let (metallic, roughness, transmission, ior, emission) = match m.shading {
            Shading::Diffuse => (0.0, 1.0, 0.0, 1.0, 0.0),
            Shading::Metal { roughness } => (1.0, roughness, 0.0, 1.5, 0.0),
            Shading::Glass { ior } => (0.0, 0.0, 1.0, ior, 0.0),
            Shading::Principled { metallic, roughness, transmission, ior, emission } => (metallic, roughness, transmission, ior, emission),
        };
        Look {
            name: m.name.clone(),
            colour,
            metallic,
            roughness,
            transmission,
            ior,
            emissive: colour.map(|c| c * emission),
            texture: m.texture.as_ref().map(|t| t.data.clone()),
        }
    }

    /// A light panel is a glowing black surface.
    fn panel(name: &str, emission: Vec3) -> Self {
        Look {
            name: format!("light {name}"),
            colour: [0.0; 3],
            metallic: 0.0,
            roughness: 1.0,
            transmission: 0.0,
            ior: 1.5,
            emissive: [emission.x, emission.y, emission.z],
            texture: None,
        }
    }
}

/// The 1x1 quad of a light, lit on its local -Z side.
fn panel() -> MeshData {
    let corner = |x: f32, y: f32| Vertex { position: [x, y, 0.0], normal: [0.0, 0.0, -1.0], uv: [0.0; 2] };
    MeshData {
        vertices: vec![corner(-0.5, -0.5), corner(-0.5, 0.5), corner(0.5, 0.5), corner(0.5, -0.5)],
        indices: vec![0, 1, 2, 0, 2, 3],
    }
}

/// Local triangles and material of an object that has a surface.
fn surface(scene: &Scene, object: &Object) -> Option<(MeshData, Look)> {
    match &object.kind {
        Kind::Mesh { material, .. } => {
            let source = &scene.materials[*material];
            let tile = source.texture.as_ref().map(|t| t.tile);
            let mut mesh = if tile.is_some() { object.textured_mesh() } else { object.mesh() }?;
            if let Some([u, v]) = tile {
                for vertex in &mut mesh.vertices {
                    vertex.uv = [vertex.uv[0] * u, vertex.uv[1] * v];
                }
            }
            (!mesh.indices.is_empty()).then(|| (mesh, Look::of(source)))
        }
        Kind::Light { emission } => Some((panel(), Look::panel(&object.name, *emission))),
        _ => None,
    }
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 32 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn list(values: &[f32]) -> String {
    let parts: Vec<String> = values.iter().map(|v| if v.is_finite() { v.to_string() } else { "0".into() }).collect();
    format!("[{}]", parts.join(","))
}

/// The quaternion (x, y, z, w) of Euler degrees applied X then Y then Z.
fn quaternion(degrees: Vec3) -> [f32; 4] {
    let half = degrees * (PI / 360.0);
    let ((sx, cx), (sy, cy), (sz, cz)) = (half.x.sin_cos(), half.y.sin_cos(), half.z.sin_cos());
    [
        sx * cy * cz - cx * sy * sz,
        cx * sy * cz + sx * cy * sz,
        cx * cy * sz - sx * sy * cz,
        cx * cy * cz + sx * sy * sz,
    ]
}

/// The binary chunk and the lists that point into it.
#[derive(Default)]
struct Buffer {
    data: Vec<u8>,
    views: Vec<String>,
    accessors: Vec<String>,
}

impl Buffer {
    fn view(&mut self, bytes: &[u8]) -> usize {
        self.views.push(format!(r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#, self.data.len(), bytes.len()));
        self.data.extend_from_slice(bytes);
        while self.data.len() % 4 != 0 {
            self.data.push(0);
        }
        self.views.len() - 1
    }

    /// Floats, `width` to an element, with the bounds glTF asks for.
    fn floats(&mut self, values: &[f32], width: usize) -> usize {
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        let view = self.view(&bytes);
        let kind = ["SCALAR", "VEC2", "VEC3", "VEC4"][width - 1];
        let bound = |pick: fn(f32, f32) -> f32, start: f32| {
            list(&(0..width).map(|c| values.iter().skip(c).step_by(width).fold(start, |a, &b| pick(a, b))).collect::<Vec<_>>())
        };
        self.accessors.push(format!(
            r#"{{"bufferView":{view},"componentType":5126,"count":{},"type":"{kind}","min":{},"max":{}}}"#,
            values.len() / width,
            bound(f32::min, f32::MAX),
            bound(f32::max, f32::MIN),
        ));
        self.accessors.len() - 1
    }

    fn indices(&mut self, values: &[u32]) -> usize {
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        let view = self.view(&bytes);
        self.accessors.push(format!(r#"{{"bufferView":{view},"componentType":5125,"count":{},"type":"SCALAR"}}"#, values.len()));
        self.accessors.len() - 1
    }
}

/// Times and values of one channel, and how glTF should join them. Curves that
/// glTF cannot express are sampled.
fn track(object: &Object, channel: Channel) -> Option<(Vec<f32>, Vec<f32>, &'static str)> {
    let mut keys: Vec<_> = object.keys.iter().filter(|k| k.channel == channel).collect();
    keys.sort_by(|a, b| a.time.total_cmp(&b.time));
    let (first, last) = (keys.first()?.time, keys.last()?.time);
    let mut times: Vec<f32> = keys.iter().map(|k| k.time).collect();
    let step = keys.iter().all(|k| k.interpolation == Interpolation::Constant);
    let linear = channel != Channel::Rotation && keys.iter().all(|k| k.interpolation == Interpolation::Linear);
    if !step && !linear {
        let frames = ((last - first) * RATE).ceil().min(100_000.0) as u32;
        times.extend((1..frames).map(|i| first + i as f32 / RATE));
        times.sort_by(f32::total_cmp);
    }
    // glTF requires strictly rising times.
    times.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    let mut values = Vec::new();
    for &t in &times {
        let v = object.value(channel, t);
        if channel == Channel::Rotation {
            values.extend(quaternion(v));
        } else {
            values.extend([v.x, v.y, v.z]);
        }
    }
    Some((times, values, if step { "STEP" } else { "LINEAR" }))
}

pub fn to_glb(scene: &Scene) -> Vec<u8> {
    let mut buffer = Buffer::default();
    let (mut nodes, mut meshes, mut materials, mut textures, mut images) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut cameras, mut samplers, mut channels) = (Vec::new(), Vec::new(), Vec::new());
    for (i, object) in scene.objects.iter().enumerate() {
        let position = object.value(Channel::Position, 0.0);
        let scale = object.value(Channel::Scale, 0.0);
        let mut node = format!(
            r#"{{"name":{},"translation":{},"rotation":{},"scale":{}"#,
            quoted(&object.name),
            list(&[position.x, position.y, position.z]),
            list(&quaternion(object.value(Channel::Rotation, 0.0))),
            list(&[scale.x, scale.y, scale.z]),
        );
        let children: Vec<String> =
            scene.objects.iter().enumerate().filter(|(_, o)| o.parent == Some(i)).map(|(c, _)| c.to_string()).collect();
        if !children.is_empty() {
            let _ = write!(node, r#","children":[{}]"#, children.join(","));
        }
        if let Kind::Camera { fov, .. } = object.kind {
            let _ = write!(node, r#","camera":{}"#, cameras.len());
            cameras.push(format!(r#"{{"type":"perspective","perspective":{{"yfov":{},"znear":0.05}}}}"#, fov.to_radians()));
        }
        if let Some((mesh, look)) = surface(scene, object) {
            let positions: Vec<f32> = mesh.vertices.iter().flat_map(|v| v.position).collect();
            let normals: Vec<f32> = mesh.vertices.iter().flat_map(|v| v.normal).collect();
            let uvs: Vec<f32> = mesh.vertices.iter().flat_map(|v| v.uv).collect();
            let (p, n, t) = (buffer.floats(&positions, 3), buffer.floats(&normals, 3), buffer.floats(&uvs, 2));
            let indices = buffer.indices(&mesh.indices);
            let _ = write!(node, r#","mesh":{}"#, meshes.len());
            meshes.push(format!(
                r#"{{"primitives":[{{"attributes":{{"POSITION":{p},"NORMAL":{n},"TEXCOORD_0":{t}}},"indices":{indices},"material":{}}}]}}"#,
                materials.len()
            ));
            let [r, g, b] = look.colour;
            let mut pbr = format!(
                r#""baseColorFactor":{},"metallicFactor":{},"roughnessFactor":{}"#,
                list(&[r, g, b, 1.0]),
                look.metallic,
                look.roughness
            );
            if let Some(data) = &look.texture {
                let view = buffer.view(&png::encode(data));
                let _ = write!(pbr, r#","baseColorTexture":{{"index":{}}}"#, textures.len());
                textures.push(format!(r#"{{"source":{}}}"#, images.len()));
                images.push(format!(r#"{{"bufferView":{view},"mimeType":"image/png"}}"#));
            }
            // glTF keeps the factor within 1 and the brightness in an extension.
            let strength = look.emissive.iter().fold(1.0f32, |a, &b| a.max(b));
            materials.push(format!(
                r#"{{"name":{},"pbrMetallicRoughness":{{{pbr}}},"emissiveFactor":{},"extensions":{{"KHR_materials_emissive_strength":{{"emissiveStrength":{strength}}},"KHR_materials_transmission":{{"transmissionFactor":{}}},"KHR_materials_ior":{{"ior":{}}}}}}}"#,
                quoted(&look.name),
                list(&look.emissive.map(|c| c / strength)),
                look.transmission,
                look.ior,
            ));
        }
        for (channel, path) in [(Channel::Position, "translation"), (Channel::Rotation, "rotation"), (Channel::Scale, "scale")] {
            let Some((times, values, how)) = track(object, channel) else { continue };
            let input = buffer.floats(&times, 1);
            let output = buffer.floats(&values, if channel == Channel::Rotation { 4 } else { 3 });
            channels.push(format!(r#"{{"sampler":{},"target":{{"node":{i},"path":"{path}"}}}}"#, samplers.len()));
            samplers.push(format!(r#"{{"input":{input},"output":{output},"interpolation":"{how}"}}"#));
        }
        node.push('}');
        nodes.push(node);
    }
    let mut roots: Vec<String> =
        scene.objects.iter().enumerate().filter(|(_, o)| o.parent.is_none()).map(|(i, _)| i.to_string()).collect();
    let mut lights = String::new();
    if let Some((direction, strength)) = scene.sun {
        let d = direction.normalized();
        // Turns +Z onto the sun, so the light's -Z points away from it.
        let q = if d.z < -0.9999 {
            [1.0, 0.0, 0.0, 0.0]
        } else {
            let q = [-d.y, d.x, 0.0, 1.0 + d.z];
            let length = q.iter().map(|v| v * v).sum::<f32>().sqrt();
            q.map(|v| v / length)
        };
        let peak = strength.x.max(strength.y).max(strength.z).max(1e-6);
        let colour = [strength.x / peak, strength.y / peak, strength.z / peak];
        roots.push(nodes.len().to_string());
        nodes.push(format!(r#"{{"name":"Sun","rotation":{},"extensions":{{"KHR_lights_punctual":{{"light":0}}}}}}"#, list(&q)));
        lights = format!(
            r#"{{"type":"directional","color":{},"intensity":{}}}"#,
            list(&colour),
            peak * PI * EFFICACY
        );
    }

    let mut used = vec![];
    if !materials.is_empty() {
        used.extend(["KHR_materials_emissive_strength", "KHR_materials_transmission", "KHR_materials_ior"]);
    }
    let mut json = format!(r#"{{"asset":{{"version":"2.0","generator":"Forplit"}},"scene":0,"scenes":[{{"nodes":[{}]}}]"#, roots.join(","));
    // glTF forbids empty arrays.
    let animations = if channels.is_empty() {
        vec![]
    } else {
        vec![format!(r#"{{"channels":[{}],"samplers":[{}]}}"#, channels.join(","), samplers.join(","))]
    };
    for (name, items) in [
        ("nodes", &nodes),
        ("meshes", &meshes),
        ("materials", &materials),
        ("textures", &textures),
        ("images", &images),
        ("cameras", &cameras),
        ("animations", &animations),
        ("accessors", &buffer.accessors),
        ("bufferViews", &buffer.views),
    ] {
        if !items.is_empty() {
            let _ = write!(json, r#","{name}":[{}]"#, items.join(","));
        }
    }
    if !lights.is_empty() {
        used.push("KHR_lights_punctual");
        let _ = write!(json, r#","extensions":{{"KHR_lights_punctual":{{"lights":[{lights}]}}}}"#);
    }
    if !used.is_empty() {
        let names: Vec<String> = used.iter().map(|n| quoted(n)).collect();
        let _ = write!(json, r#","extensionsUsed":[{}]"#, names.join(","));
    }
    if !buffer.data.is_empty() {
        let _ = write!(json, r#","buffers":[{{"byteLength":{}}}]"#, buffer.data.len());
    }
    json.push('}');

    let mut json = json.into_bytes();
    while json.len() % 4 != 0 {
        json.push(b' ');
    }
    let binary = if buffer.data.is_empty() { 0 } else { 8 + buffer.data.len() };
    let mut out = b"glTF".to_vec();
    for n in [2, 20 + json.len() + binary, json.len()] {
        out.extend((n as u32).to_le_bytes());
    }
    out.extend(b"JSON");
    out.extend(&json);
    if binary > 0 {
        out.extend((buffer.data.len() as u32).to_le_bytes());
        out.extend(b"BIN\0");
        out.extend(&buffer.data);
    }
    out
}

pub struct Obj {
    pub obj: String,
    pub mtl: String,
    /// Texture files to write beside them.
    pub images: Vec<(String, Vec<u8>)>,
}

/// The scene at time 0. `stem` names the files. OBJ has no cameras or lamps,
/// so light panels are written as glowing quads.
pub fn to_obj(scene: &Scene, stem: &str) -> Obj {
    // Spaces would split the file names inside the files.
    let stem = stem.replace(char::is_whitespace, "_");
    let mut out = Obj { obj: format!("mtllib {stem}.mtl\n"), mtl: String::new(), images: Vec::new() };
    let mut first = 1;
    for (i, object) in scene.objects.iter().enumerate() {
        let Some((mesh, look)) = surface(scene, object) else { continue };
        let material = format!("m{i}_{}", look.name.replace(char::is_whitespace, "_"));
        let [r, g, b] = look.colour;
        let [er, eg, eb] = look.emissive;
        let _ = write!(
            out.mtl,
            "newmtl {material}\nKd {r} {g} {b}\nKe {er} {eg} {eb}\nPm {}\nPr {}\nNi {}\nd {}\n",
            look.metallic,
            look.roughness,
            look.ior,
            1.0 - look.transmission
        );
        if let Some(mut data) = look.texture {
            // A map replaces Kd, so the tint goes into the pixels.
            for pixel in data.rgba.chunks_mut(4) {
                for (value, tint) in pixel.iter_mut().zip(look.colour) {
                    *value = (*value as f32 * tint.clamp(0.0, 1.0).powf(1.0 / 2.2) + 0.5) as u8;
                }
            }
            let file = format!("{stem}_{i}.png");
            let _ = writeln!(out.mtl, "map_Kd {file}");
            out.images.push((file, png::encode(&data)));
        }
        let _ = write!(out.obj, "o {}\nusemtl {material}\n", object.name.replace(char::is_whitespace, "_"));
        // A mirroring scale turns the faces inside out.
        let mut sign = 1.0;
        let mut next = Some(i);
        while let Some(at) = next {
            let s = scene.objects[at].value(Channel::Scale, 0.0);
            sign *= (s.x * s.y * s.z).signum();
            next = scene.objects[at].parent;
        }
        for v in &mesh.vertices {
            let p = scene.point(i, 0.0, Vec3::new(v.position[0], v.position[1], v.position[2]));
            let n = scene.normal(i, 0.0, Vec3::new(v.normal[0], v.normal[1], v.normal[2]));
            let _ = write!(out.obj, "v {} {} {}\nvt {} {}\nvn {} {} {}\n", p.x, p.y, p.z, v.uv[0], 1.0 - v.uv[1], n.x, n.y, n.z);
        }
        for t in mesh.indices.chunks(3) {
            let order = if sign < 0.0 { [0, 2, 1] } else { [0, 1, 2] };
            let [a, b, c] = order.map(|k| first + t[k] as usize);
            let _ = writeln!(out.obj, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}");
        }
        first += mesh.vertices.len();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_assets::gltf::{self, LightKind};
    use engine_assets::json::Json;

    const TEXT: &str = "material red principled 0.8 0.1 0.1 0.2 0.4 0 1.5 0\n\
        material wood diffuse 1 1 1\ntexture wood checker\n\
        sun 0 1 1 2 2 2\n\
        camera cam 40 0 5\nat 0 1 5\n\
        mesh a red cube 0.5 0.5 0.5\nat 1 0 0\nrot 30 40 50\n\
        mesh b wood cube 0.5 0.5 0.5\nparent a\nat 0 2 0\nkey 0 at 0 2 0 bezier\nkey 1 at 0 3 0\n";

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3)
    }

    /// The box around the scene's meshes in world space.
    fn extent(scene: &Scene) -> ([f32; 3], [f32; 3]) {
        let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
        for (i, object) in scene.objects.iter().enumerate() {
            for v in object.mesh().map(|m| m.vertices).unwrap_or_default() {
                let p = scene.point(i, 0.0, Vec3::new(v.position[0], v.position[1], v.position[2]));
                for (k, c) in [p.x, p.y, p.z].into_iter().enumerate() {
                    min[k] = min[k].min(c);
                    max[k] = max[k].max(c);
                }
            }
        }
        (min, max)
    }

    #[test]
    fn glb_comes_back_as_the_same_scene() {
        let scene = Scene::parse(TEXT).unwrap();
        let file = to_glb(&scene);
        let model = gltf::parse(&file, None).unwrap();
        let (min, max) = extent(&scene);
        assert!(close(model.min, min) && close(model.max, max), "{:?} {min:?}", model.min);
        assert_eq!(model.parts.len(), 2);
        assert!(model.parts.iter().any(|p| p.albedo == [0.8, 0.1, 0.1, 1.0] && p.metallic == 0.2 && p.roughness == 0.4));
        assert!(model.parts.iter().any(|p| p.texture.is_some()));
        assert!(close(model.cameras[0].eye, [0.0, 1.0, 5.0]) && close(model.cameras[0].forward, [0.0, 0.0, -1.0]));
        let sun = &model.lights[0];
        let h = std::f32::consts::FRAC_1_SQRT_2;
        assert!(sun.kind == LightKind::Sun && close(sun.direction, [0.0, -h, -h]), "{:?}", sun.direction);
        assert!((sun.intensity - 2.0 * PI * EFFICACY).abs() < 0.1);

        let length = u32::from_le_bytes(file[12..16].try_into().unwrap()) as usize;
        let json = Json::parse(std::str::from_utf8(&file[20..20 + length]).unwrap().trim_end()).unwrap();
        let animation = json.get("animations").at(0);
        assert_eq!(animation.get("channels").list().len(), 1);
        let times = animation.get("samplers").at(0).get("input").index().unwrap();
        assert_eq!(json.get("accessors").at(times).get("count").index(), Some(31));
    }

    #[test]
    fn obj_comes_back_as_the_same_shapes() {
        let scene = Scene::parse(TEXT).unwrap();
        let out = to_obj(&scene, "my scene");
        assert_eq!(out.images[0].0, "my_scene_2.png");
        let model = engine_assets::obj::parse(&out.obj, None).unwrap();
        let (min, max) = extent(&scene);
        assert!(close(model.min, min) && close(model.max, max), "{:?} {min:?}", model.min);
        assert_eq!(model.parts.len(), 2);
    }

    #[test]
    fn an_empty_scene_is_still_a_file() {
        assert!(to_glb(&Scene::default()).starts_with(b"glTF"));
    }
}
