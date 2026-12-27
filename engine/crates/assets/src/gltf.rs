//! glTF 2.0 loader: GLB or .gltf, node transforms baked into the vertices,
//! PNG and JPEG textures, skins and skeletal animation. Sparse accessors and
//! morph targets are not read.

use crate::jpeg;
use crate::json::Json;
use crate::mesh::{MeshData, Vertex};
use crate::png;
use crate::texture::TextureData;
use std::path::Path;

/// Larger textures are halved until they fit, to spare the phone's memory.
const MAX_TEXTURE: u32 = 512;

pub struct Part {
    pub mesh: MeshData,
    pub texture: Option<TextureData>,
    pub normal_map: Option<TextureData>,
    /// Linear colour, as in the file.
    pub albedo: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    /// Linear emitted colour, strength included.
    pub emissive: [f32; 3],
    pub transmission: f32,
    pub ior: f32,
    /// Index into `Model::skins` when the owning node carries a skin.
    pub skin: Option<usize>,
    /// Per-vertex bone indices into that skin's `joints`, and their weights.
    /// Both are empty for an unskinned part.
    pub joints: Vec<[u32; 4]>,
    pub weights: Vec<[f32; 4]>,
}

pub struct Camera {
    pub eye: [f32; 3],
    /// Unit view direction.
    pub forward: [f32; 3],
    /// Vertical field of view in radians.
    pub yfov: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum LightKind {
    /// Intensity is in lux.
    Sun,
    /// Intensity is in candela; spot lights are read as points.
    Point,
}

pub struct Light {
    pub kind: LightKind,
    pub colour: [f32; 3],
    pub intensity: f32,
    pub position: [f32; 3],
    /// Unit direction the light shines along.
    pub direction: [f32; 3],
}

pub struct Node {
    pub name: String,
    pub children: Vec<usize>,
    pub mesh: Option<usize>,
    pub skin: Option<usize>,
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    /// Present when the file gave a matrix instead of TRS.
    pub matrix: Option<[f32; 16]>,
}

pub struct Skin {
    /// Node index for each entry the JOINTS_0 attribute can name.
    pub joints: Vec<usize>,
    /// Column-major inverse bind matrix per joint.
    pub inverse_bind: Vec<[f32; 16]>,
    pub skeleton: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChannelPath {
    Translation,
    Rotation,
    Scale,
}

impl ChannelPath {
    fn components(self) -> usize {
        if self == Self::Rotation { 4 } else { 3 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Interpolation {
    Linear,
    Step,
    CubicSpline,
}

pub struct Sampler {
    pub times: Vec<f32>,
    /// Values flattened for every time key: one value per key, or in-tangent,
    /// value and out-tangent per key for CUBICSPLINE.
    pub values: Vec<f32>,
    pub components: usize,
    pub interpolation: Interpolation,
}

impl Sampler {
    /// Value at `time`, clamped outside the keys. Rotations are slerped.
    fn sample(&self, time: f32, path: ChannelPath) -> [f32; 4] {
        let comps = self.components;
        let keys = self.times.len();
        if comps == 0 || keys == 0 {
            return [0.0; 4];
        }
        let slabs = if self.interpolation == Interpolation::CubicSpline { 3 } else { 1 };
        let read = |key: usize, slot: usize| -> [f32; 4] {
            let base = (key * slabs + slot) * comps;
            let mut out = [0.0f32; 4];
            for i in 0..comps.min(4) {
                out[i] = self.values.get(base + i).copied().unwrap_or(0.0);
            }
            out
        };
        let key = |i: usize| read(i, if slabs == 3 { 1 } else { 0 });
        if time <= self.times[0] {
            return key(0);
        }
        if time >= self.times[keys - 1] {
            return key(keys - 1);
        }
        let mut i = 0usize;
        while i + 1 < keys && time >= self.times[i + 1] {
            i += 1;
        }
        if i + 1 >= keys {
            return key(keys - 1);
        }
        let dt = self.times[i + 1] - self.times[i];
        if !(dt > 0.0) {
            return key(i + 1);
        }
        let s = ((time - self.times[i]) / dt).clamp(0.0, 1.0);
        if self.interpolation == Interpolation::Step {
            return key(i);
        }
        let p0 = key(i);
        let p1 = key(i + 1);
        if self.interpolation == Interpolation::CubicSpline {
            let m0 = read(i, 2);
            let m1 = read(i + 1, 0);
            let (s2, s3) = (s * s, s * s * s);
            let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
            let h10 = s3 - 2.0 * s2 + s;
            let h01 = -2.0 * s3 + 3.0 * s2;
            let h11 = s3 - s2;
            let mut out = [0.0f32; 4];
            for i in 0..comps.min(4) {
                out[i] = h00 * p0[i] + h10 * dt * m0[i] + h01 * p1[i] + h11 * dt * m1[i];
            }
            return if path == ChannelPath::Rotation { normalize4(out) } else { out };
        }
        if path == ChannelPath::Rotation {
            return slerp(p0, p1, s);
        }
        let mut out = [0.0f32; 4];
        for i in 0..comps.min(4) {
            out[i] = p0[i] + (p1[i] - p0[i]) * s;
        }
        out
    }
}

pub struct Channel {
    pub node: usize,
    pub path: ChannelPath,
    pub sampler: usize,
}

pub struct Animation {
    pub name: String,
    pub channels: Vec<Channel>,
    pub samplers: Vec<Sampler>,
}

pub struct Model {
    pub parts: Vec<Part>,
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub cameras: Vec<Camera>,
    pub lights: Vec<Light>,
    /// Scene nodes, in file order; skins and animations reference them.
    pub nodes: Vec<Node>,
    pub skins: Vec<Skin>,
    pub animations: Vec<Animation>,
}

impl Model {
    /// Scale to `height` metres and put the bottom centre on the origin.
    pub fn fit_height(&mut self, height: f32) {
        let span = self.max[1] - self.min[1];
        if span <= 0.0 {
            return;
        }
        let k = height / span;
        let centre = [(self.min[0] + self.max[0]) * 0.5, self.min[1], (self.min[2] + self.max[2]) * 0.5];
        let map = |p: [f32; 3]| [0, 1, 2].map(|i| (p[i] - centre[i]) * k);
        for part in &mut self.parts {
            for v in &mut part.mesh.vertices {
                v.position = map(v.position);
            }
        }
        self.min = map(self.min);
        self.max = map(self.max);
    }

    /// Latest key time over all animations; zero for a static model.
    pub fn animated_seconds(&self) -> f32 {
        self.animations
            .iter()
            .flat_map(|a| a.samplers.iter())
            .filter_map(|s| s.times.last().copied())
            .fold(0.0, f32::max)
    }

    /// Box around the model in poses spread over its animation.
    fn posed_bounds(&self) -> ([f32; 3], [f32; 3]) {
        let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
        let length = self.animated_seconds();
        for step in 0..=8 {
            for part in &self.parts {
                for v in &self.deformed_mesh(part, length * step as f32 / 8.0).vertices {
                    for k in 0..3 {
                        min[k] = min[k].min(v.position[k]);
                        max[k] = max[k].max(v.position[k]);
                    }
                }
            }
        }
        (min, max)
    }

    /// Mesh with skinning applied at `time`; unskinned parts are just cloned.
    pub fn deformed_mesh(&self, part: &Part, time: f32) -> MeshData {
        let Some(skin_index) = part.skin else { return part.mesh.clone() };
        let Some(skin) = self.skins.get(skin_index) else { return part.mesh.clone() };
        let count = part.mesh.vertices.len();
        if part.joints.len() != count || part.weights.len() != count {
            return part.mesh.clone();
        }
        let world = self.node_world(time);
        let mut matrices = Vec::with_capacity(skin.joints.len());
        for (i, &node) in skin.joints.iter().enumerate() {
            let bind = skin.inverse_bind.get(i).copied().unwrap_or_else(identity_matrix);
            let joint = world.get(node).copied().unwrap_or_else(identity_matrix);
            matrices.push(multiply(&joint, &bind));
        }
        let bases: Vec<([f32; 3], [f32; 3], [f32; 3])> = matrices.iter().map(normal_basis).collect();
        let mut mesh = part.mesh.clone();
        for (i, v) in mesh.vertices.iter_mut().enumerate() {
            let joints = part.joints[i];
            let weights = part.weights[i];
            let total = weights[0] + weights[1] + weights[2] + weights[3];
            if !(total > 1e-8) {
                continue;
            }
            let (p, n) = (v.position, v.normal);
            let (mut x, mut y, mut z) = (0.0f32, 0.0f32, 0.0f32);
            let (mut nx, mut ny, mut nz) = (0.0f32, 0.0f32, 0.0f32);
            for k in 0..4 {
                let weight = weights[k] / total;
                if weight <= 0.0 {
                    continue;
                }
                let Some(m) = matrices.get(joints[k] as usize) else { continue };
                x += weight * (m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12]);
                y += weight * (m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13]);
                z += weight * (m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14]);
                let Some((a, b, c)) = bases.get(joints[k] as usize).copied() else { continue };
                nx += weight * (a[0] * n[0] + b[0] * n[1] + c[0] * n[2]);
                ny += weight * (a[1] * n[0] + b[1] * n[1] + c[1] * n[2]);
                nz += weight * (a[2] * n[0] + b[2] * n[1] + c[2] * n[2]);
            }
            v.position = [x, y, z];
            v.normal = unit([nx, ny, nz]);
        }
        mesh
    }

    /// World matrix for every node at `time`, walking the parent chain.
    fn node_world(&self, time: f32) -> Vec<[f32; 16]> {
        let count = self.nodes.len();
        let mut translation: Vec<[f32; 3]> = self.nodes.iter().map(|n| n.translation).collect();
        let mut rotation: Vec<[f32; 4]> = self.nodes.iter().map(|n| n.rotation).collect();
        let mut scale: Vec<[f32; 3]> = self.nodes.iter().map(|n| n.scale).collect();
        let mut animated = vec![false; count];
        for animation in &self.animations {
            for channel in &animation.channels {
                if channel.node >= count {
                    continue;
                }
                let Some(sampler) = animation.samplers.get(channel.sampler) else { continue };
                let value = sampler.sample(time, channel.path);
                match channel.path {
                    ChannelPath::Translation => translation[channel.node] = [value[0], value[1], value[2]],
                    ChannelPath::Rotation => rotation[channel.node] = value,
                    ChannelPath::Scale => scale[channel.node] = [value[0], value[1], value[2]],
                }
                animated[channel.node] = true;
            }
        }
        let mut local = Vec::with_capacity(count);
        for (i, n) in self.nodes.iter().enumerate() {
            local.push(match n.matrix {
                Some(m) if !animated[i] => m,
                _ => trs_matrix(translation[i], rotation[i], scale[i]),
            });
        }
        let mut parent = vec![usize::MAX; count];
        for (i, n) in self.nodes.iter().enumerate() {
            for &child in &n.children {
                if child < count && parent[child] == usize::MAX {
                    parent[child] = i;
                }
            }
        }
        let mut world = vec![identity_matrix(); count];
        let mut chain = Vec::with_capacity(count);
        for (i, w) in world.iter_mut().enumerate() {
            chain.clear();
            let mut at = i;
            while at != usize::MAX && at < count && chain.len() <= count {
                chain.push(at);
                at = parent[at];
            }
            let mut m = identity_matrix();
            for &k in chain.iter().rev() {
                m = multiply(&m, &local[k]);
            }
            *w = m;
        }
        world
    }
}

pub fn load(path: &Path) -> Result<Model, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse(&bytes, path.parent()).map_err(|e| format!("{}: {e}", path.display()))
}

fn le32(b: &[u8], at: usize) -> Result<u32, String> {
    let s = b.get(at..at.saturating_add(4)).ok_or("glb: truncated")?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn base64(text: &str) -> Result<Vec<u8>, String> {
    let (mut hold, mut bits, mut out) = (0u32, 0, Vec::new());
    for c in text.bytes().filter(|&c| c != b'=' && !c.is_ascii_whitespace()) {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err("bad base64".into()),
        };
        hold = (hold << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((hold >> bits) as u8);
        }
    }
    Ok(out)
}

pub(crate) fn resolve(uri: &str, dir: Option<&Path>) -> Result<Vec<u8>, String> {
    if let Some(data) = uri.strip_prefix("data:") {
        return base64(data.split_once(',').ok_or("bad data uri")?.1);
    }
    // Only plain files next to the model.
    if uri.contains("..") || uri.starts_with('/') || uri.contains(':') {
        return Err(format!("refusing uri {uri}"));
    }
    let dir = dir.ok_or("external file without a folder")?;
    std::fs::read(dir.join(uri)).map_err(|e| format!("{uri}: {e}"))
}

/// `None` for a format that cannot be decoded.
pub(crate) fn image(bytes: &[u8]) -> Result<Option<TextureData>, String> {
    let mut texture = if bytes.starts_with(b"\x89PNG") {
        png::decode(bytes)?
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        jpeg::decode(bytes)?
    } else {
        return Ok(None);
    };
    while texture.width > MAX_TEXTURE || texture.height > MAX_TEXTURE {
        texture = halve(&texture);
    }
    Ok(Some(texture))
}

struct Document<'a> {
    json: Json,
    buffers: Vec<Vec<u8>>,
    dir: Option<&'a Path>,
}

impl Document<'_> {
    /// The bytes of a buffer view and its stride (0 when tightly packed).
    fn view(&self, index: usize) -> Result<(&[u8], usize), String> {
        let v = self.json.get("bufferViews").at(index);
        let buffer = self.buffers.get(v.get("buffer").index().ok_or("bad view")?).ok_or("bad buffer")?;
        let start = v.get("byteOffset").index().unwrap_or(0);
        let len = v.get("byteLength").index().ok_or("bad view")?;
        let data = buffer.get(start..start.saturating_add(len)).ok_or("view out of range")?;
        Ok((data, v.get("byteStride").index().unwrap_or(0)))
    }

    /// Number of components in an accessor, including the 16 of a matrix.
    fn accessor_width(&self, index: usize) -> Result<usize, String> {
        match self.json.get("accessors").at(index).get("type").text() {
            Some("SCALAR") => Ok(1),
            Some("VEC2") => Ok(2),
            Some("VEC3") => Ok(3),
            Some("VEC4") => Ok(4),
            Some("MAT4") => Ok(16),
            _ => Err("bad accessor type".into()),
        }
    }

    /// Accessor values as floats, normalised integers already scaled.
    fn read(&self, index: usize, width: usize) -> Result<Vec<f64>, String> {
        let a = self.json.get("accessors").at(index);
        let kind = match a.get("type").text() {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            Some("MAT4") => 16,
            _ => return Err("bad accessor type".into()),
        };
        if kind != width || *a.get("sparse") != Json::Null {
            return Err("unsupported accessor".into());
        }
        let component = a.get("componentType").index().ok_or("bad accessor")?;
        let size = match component {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return Err("bad component type".into()),
        };
        let normalised = *a.get("normalized") == Json::Bool(true);
        let count = a.get("count").index().ok_or("bad accessor")?;
        let (data, stride) = self.view(a.get("bufferView").index().ok_or("accessor without data")?)?;
        let stride = if stride == 0 { size * width } else { stride };
        let offset = a.get("byteOffset").index().unwrap_or(0);
        if count > 0 && (count - 1).saturating_mul(stride).saturating_add(offset + size * width) > data.len() {
            return Err("accessor out of range".into());
        }
        let mut out = Vec::with_capacity(count * width);
        for i in 0..count {
            for c in 0..width {
                let at = offset + i * stride + c * size;
                let b = &data[at..at + size];
                let (value, unit) = match component {
                    5120 => (b[0] as i8 as f64, 127.0),
                    5121 => (b[0] as f64, 255.0),
                    5122 => (i16::from_le_bytes([b[0], b[1]]) as f64, 32767.0),
                    5123 => (u16::from_le_bytes([b[0], b[1]]) as f64, 65535.0),
                    5125 => (u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64, 1.0),
                    _ => (f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64, 1.0),
                };
                out.push(if normalised { value / unit } else { value });
            }
        }
        Ok(out)
    }

    /// Every node, whether or not the active scene reaches it.
    fn nodes(&self) -> Vec<Node> {
        self.json
            .get("nodes")
            .list()
            .iter()
            .map(|n| Node {
                name: n.get("name").text().unwrap_or("").to_string(),
                children: n.get("children").list().iter().filter_map(|c| c.index()).collect(),
                mesh: n.get("mesh").index(),
                skin: n.get("skin").index(),
                translation: [0, 1, 2].map(|i| n.get("translation").at(i).number().unwrap_or(0.0) as f32),
                rotation: [0, 1, 2, 3]
                    .map(|i| n.get("rotation").at(i).number().unwrap_or(if i == 3 { 1.0 } else { 0.0 }) as f32),
                scale: [0, 1, 2].map(|i| n.get("scale").at(i).number().unwrap_or(1.0) as f32),
                matrix: (n.get("matrix").list().len() == 16)
                    .then(|| std::array::from_fn(|i| n.get("matrix").at(i).number().unwrap_or(0.0) as f32)),
            })
            .collect()
    }

    fn skins(&self, node_count: usize) -> Result<Vec<Skin>, String> {
        let mut out = Vec::new();
        for s in self.json.get("skins").list() {
            let mut joints = Vec::new();
            for j in s.get("joints").list() {
                let node = j.index().ok_or("skin: bad joint")?;
                if node >= node_count {
                    return Err("skin: joint out of range".into());
                }
                joints.push(node);
            }
            if joints.is_empty() {
                return Err("skin: no joints".into());
            }
            let mut inverse_bind = vec![identity_matrix(); joints.len()];
            if let Some(accessor) = s.get("inverseBindMatrices").index() {
                let values = self.read(accessor, 16)?;
                if values.len() != joints.len() * 16 {
                    return Err("skin: inverse bind count".into());
                }
                for (i, matrix) in inverse_bind.iter_mut().enumerate() {
                    *matrix = std::array::from_fn(|k| values[i * 16 + k] as f32);
                }
            }
            out.push(Skin { joints, inverse_bind, skeleton: s.get("skeleton").index() });
        }
        Ok(out)
    }

    fn animations(&self, node_count: usize) -> Result<Vec<Animation>, String> {
        let mut out = Vec::new();
        for a in self.json.get("animations").list() {
            let mut samplers = Vec::new();
            for s in a.get("samplers").list() {
                let input = s.get("input").index().ok_or("animation: no input")?;
                let output = s.get("output").index().ok_or("animation: no output")?;
                let interpolation = match s.get("interpolation").text().unwrap_or("LINEAR") {
                    "LINEAR" => Interpolation::Linear,
                    "STEP" => Interpolation::Step,
                    "CUBICSPLINE" => Interpolation::CubicSpline,
                    other => return Err(format!("animation: unknown interpolation {other}")),
                };
                let components = self.accessor_width(output)?;
                let times: Vec<f32> = self.read(input, 1)?.into_iter().map(|v| v as f32).collect();
                let values: Vec<f32> = self.read(output, components)?.into_iter().map(|v| v as f32).collect();
                let slabs = if interpolation == Interpolation::CubicSpline { 3 } else { 1 };
                if times.is_empty() || values.len() != times.len() * components * slabs {
                    return Err("animation: key count mismatch".into());
                }
                samplers.push(Sampler { times, values, components, interpolation });
            }
            let mut channels = Vec::new();
            for c in a.get("channels").list() {
                let sampler = c.get("sampler").index().ok_or("animation: no sampler")?;
                if sampler >= samplers.len() {
                    return Err("animation: sampler out of range".into());
                }
                let target = c.get("target");
                let path = match target.get("path").text() {
                    Some("translation") => ChannelPath::Translation,
                    Some("rotation") => ChannelPath::Rotation,
                    Some("scale") => ChannelPath::Scale,
                    Some("weights") => continue,
                    Some(other) => return Err(format!("animation: unknown target {other}")),
                    None => continue,
                };
                let node = target.get("node").index().ok_or("animation: no target node")?;
                if node >= node_count {
                    return Err("animation: target node out of range".into());
                }
                if samplers[sampler].components != path.components() {
                    return Err("animation: sampler width does not match its path".into());
                }
                channels.push(Channel { node, path, sampler });
            }
            out.push(Animation { name: a.get("name").text().unwrap_or("").to_string(), channels, samplers });
        }
        Ok(out)
    }

    /// `None` for a missing texture or one that is not a PNG.
    fn texture(&self, slot: &Json) -> Result<Option<TextureData>, String> {
        let Some(t) = slot.get("index").index() else { return Ok(None) };
        let Some(source) = self.json.get("textures").at(t).get("source").index() else { return Ok(None) };
        let entry = self.json.get("images").at(source);
        let owned;
        let bytes = if let Some(v) = entry.get("bufferView").index() {
            self.view(v)?.0
        } else {
            owned = resolve(entry.get("uri").text().ok_or("image without data")?, self.dir)?;
            &owned[..]
        };
        image(bytes)
    }

    fn part(&self, primitive: &Json, world: &[f32; 16], skin: Option<usize>) -> Result<Part, String> {
        let attributes = primitive.get("attributes");
        let positions = self.read(attributes.get("POSITION").index().ok_or("no positions")?, 3)?;
        let count = positions.len() / 3;
        let optional = |name: &str, width: usize| -> Result<Option<Vec<f64>>, String> {
            match attributes.get(name).index() {
                Some(a) => {
                    let values = self.read(a, width)?;
                    if values.len() != count * width {
                        return Err(format!("{name}: wrong count"));
                    }
                    Ok(Some(values))
                }
                None => Ok(None),
            }
        };
        let normals = optional("NORMAL", 3)?;
        let uvs = optional("TEXCOORD_0", 2)?;
        let (joints, weights) = if skin.is_some() {
            let skin_attribute = |name: &str| -> Result<Vec<f64>, String> {
                let accessor = attributes.get(name).index().ok_or_else(|| format!("skinned mesh is missing {name}"))?;
                let values = self.read(accessor, 4)?;
                if values.len() != count * 4 {
                    return Err(format!("{name}: wrong count"));
                }
                Ok(values)
            };
            let joints: Vec<[u32; 4]> = skin_attribute("JOINTS_0")?
                .chunks_exact(4)
                .map(|c| [c[0] as u32, c[1] as u32, c[2] as u32, c[3] as u32])
                .collect();
            let weights: Vec<[f32; 4]> = skin_attribute("WEIGHTS_0")?
                .chunks_exact(4)
                .map(|c| [c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32])
                .collect();
            (joints, weights)
        } else {
            (Vec::new(), Vec::new())
        };
        let mut indices: Vec<u32> = match primitive.get("indices").index() {
            Some(a) => self.read(a, 1)?.into_iter().map(|i| i as u32).collect(),
            None => (0..count as u32).collect(),
        };
        if indices.len() % 3 != 0 || indices.iter().any(|&i| i as usize >= count) {
            return Err("bad indices".into());
        }
        let m = world;
        let axis = |c: usize| [m[c * 4], m[c * 4 + 1], m[c * 4 + 2]];
        let (x, y, z) = (axis(0), axis(1), axis(2));
        // Cofactors transform normals correctly under non-uniform scale.
        let cofactor = [cross(y, z), cross(z, x), cross(x, y)];
        let mirrored = dot(x, cofactor[0]) < 0.0;
        let sign = if mirrored { -1.0 } else { 1.0 };
        let mut vertices: Vec<Vertex> = (0..count)
            .map(|i| {
                let p = [0, 1, 2].map(|k| positions[i * 3 + k] as f32);
                let position = [0, 1, 2].map(|k| x[k] * p[0] + y[k] * p[1] + z[k] * p[2] + m[12 + k]);
                let n = normals.as_ref().map_or([0.0; 3], |n| [0, 1, 2].map(|k| n[i * 3 + k] as f32));
                let n = [0, 1, 2].map(|k| sign * (cofactor[0][k] * n[0] + cofactor[1][k] * n[1] + cofactor[2][k] * n[2]));
                let uv = uvs.as_ref().map_or([0.0; 2], |t| [t[i * 2] as f32, t[i * 2 + 1] as f32]);
                Vertex { position, normal: unit(n), uv }
            })
            .collect();
        if mirrored {
            for t in indices.chunks_mut(3) {
                t.swap(1, 2);
            }
        }
        if normals.is_none() {
            smooth_normals(&mut vertices, &indices);
        }

        let material = match primitive.get("material").index() {
            Some(i) => self.json.get("materials").at(i),
            None => &Json::Null,
        };
        let pbr = material.get("pbrMetallicRoughness");
        let factor = |j: &Json| j.number().unwrap_or(1.0) as f32;
        let albedo = [0, 1, 2, 3].map(|i| factor(pbr.get("baseColorFactor").at(i)));
        let mut metallic = factor(pbr.get("metallicFactor"));
        let mut roughness = factor(pbr.get("roughnessFactor"));
        // The specification's defaults make a bare mesh a mirror.
        if *material == Json::Null {
            metallic = 0.0;
            roughness = 0.5;
        }
        let extensions = material.get("extensions");
        let extra = |name: &str, key: &str, default: f64| extensions.get(name).get(key).number().unwrap_or(default) as f32;
        let strength = extra("KHR_materials_emissive_strength", "emissiveStrength", 1.0);
        let emissive = [0, 1, 2].map(|i| material.get("emissiveFactor").at(i).number().unwrap_or(0.0) as f32 * strength);
        // The renderer has no metal/rough map yet: use the map's average.
        let mut texture = self.texture(pbr.get("baseColorTexture"))?;
        if let Some(map) = self.texture(pbr.get("metallicRoughnessTexture"))? {
            // Occlusion packed in the red channel is baked into the colour: free at run time.
            if material.get("occlusionTexture").get("index") == pbr.get("metallicRoughnessTexture").get("index") {
                if let Some(base) = texture.as_mut().filter(|b| (b.width, b.height) == (map.width, map.height)) {
                    for (p, o) in base.rgba.chunks_mut(4).zip(map.rgba.chunks(4)) {
                        for c in &mut p[..3] {
                            *c = (*c as u32 * (128 + o[0] as u32 / 2) / 255) as u8;
                        }
                    }
                }
            }
            let pixels = (map.width * map.height) as f32 * 255.0;
            let average = |c: usize| map.rgba.chunks(4).map(|p| p[c] as f32).sum::<f32>() / pixels;
            roughness *= average(1);
            metallic *= average(2);
        }
        Ok(Part {
            mesh: MeshData { vertices, indices },
            texture,
            normal_map: self.texture(material.get("normalTexture"))?,
            albedo,
            metallic,
            roughness,
            emissive,
            transmission: extra("KHR_materials_transmission", "transmissionFactor", 0.0),
            ior: extra("KHR_materials_ior", "ior", 1.5),
            skin,
            joints,
            weights,
        })
    }

    /// The camera or light a node carries, placed by its world matrix.
    fn extras(&self, node: &Json, world: &[f32; 16], model: &mut Model) {
        let position = [world[12], world[13], world[14]];
        // Cameras and lights look along their local -Z.
        let forward = unit([-world[8], -world[9], -world[10]]);
        if let Some(c) = node.get("camera").index() {
            if let Some(yfov) = self.json.get("cameras").at(c).get("perspective").get("yfov").number() {
                model.cameras.push(Camera { eye: position, forward, yfov: yfov as f32 });
            }
        }
        if let Some(l) = node.get("extensions").get("KHR_lights_punctual").get("light").index() {
            let light = self.json.get("extensions").get("KHR_lights_punctual").get("lights").at(l);
            let kind = if light.get("type").text() == Some("directional") { LightKind::Sun } else { LightKind::Point };
            model.lights.push(Light {
                kind,
                colour: [0, 1, 2].map(|i| light.get("color").at(i).number().unwrap_or(1.0) as f32),
                intensity: light.get("intensity").number().unwrap_or(1.0) as f32,
                position,
                direction: forward,
            });
        }
    }

    fn visit(&self, node: usize, parent: &[f32; 16], depth: u32, model: &mut Model) -> Result<(), String> {
        if depth > 32 || model.parts.len() > 512 || model.cameras.len() + model.lights.len() > 256 {
            return Err("node tree too large".into());
        }
        let n = self.json.get("nodes").at(node);
        let skin = n.get("skin").index();
        let world = multiply(parent, &local_matrix(n));
        self.extras(n, &world, model);
        if let Some(mesh) = n.get("mesh").index() {
            let local = identity_matrix();
            for primitive in self.json.get("meshes").at(mesh).get("primitives").list() {
                // A skinned mesh ignores its node transform: the joint matrices
                // already place it in the world.
                let placed = if skin.is_some() { &local } else { &world };
                // Triangle lists only.
                if primitive.get("mode").index().unwrap_or(4) == 4 {
                    model.parts.push(self.part(primitive, placed, skin)?);
                }
            }
        }
        for child in n.get("children").list() {
            self.visit(child.index().ok_or("bad child")?, &world, depth + 1, model)?;
        }
        Ok(())
    }
}

pub fn parse(bytes: &[u8], dir: Option<&Path>) -> Result<Model, String> {
    let (text, mut binary) = if bytes.starts_with(b"glTF") {
        let json_len = le32(bytes, 12)? as usize;
        let json = bytes.get(20..20usize.saturating_add(json_len)).ok_or("glb: truncated")?;
        let at = 20 + json_len;
        let binary = if at + 8 <= bytes.len() {
            let len = le32(bytes, at)? as usize;
            Some(bytes.get(at + 8..(at + 8).saturating_add(len)).ok_or("glb: truncated")?.to_vec())
        } else {
            None
        };
        (json, binary)
    } else {
        (bytes, None)
    };
    let json = Json::parse(std::str::from_utf8(text).map_err(|_| "json: bad utf-8")?.trim_end_matches('\0'))?;
    let mut buffers = Vec::new();
    for buffer in json.get("buffers").list() {
        buffers.push(match buffer.get("uri").text() {
            Some(uri) => resolve(uri, dir)?,
            None => binary.take().ok_or("missing binary chunk")?,
        });
    }
    let document = Document { json, buffers, dir };
    let scene = document.json.get("scene").index().unwrap_or(0);
    let nodes = document.nodes();
    let skins = document.skins(nodes.len())?;
    let animations = document.animations(nodes.len())?;
    let identity = identity_matrix();
    let mut model = Model {
        parts: Vec::new(),
        min: [0.0; 3],
        max: [0.0; 3],
        cameras: Vec::new(),
        lights: Vec::new(),
        nodes,
        skins,
        animations,
    };
    for root in document.json.get("scenes").at(scene).get("nodes").list() {
        document.visit(root.index().ok_or("bad node")?, &identity, 0, &mut model)?;
    }
    for part in &model.parts {
        if let Some(skin_index) = part.skin {
            let skin = model.skins.get(skin_index).ok_or("mesh uses a missing skin")?;
            if part.joints.len() != part.mesh.vertices.len() || part.weights.len() != part.mesh.vertices.len() {
                return Err("skin: vertex count mismatch".into());
            }
            if part.joints.iter().flatten().any(|&j| j as usize >= skin.joints.len()) {
                return Err("skin: vertex joint out of range".into());
            }
        }
    }
    (model.min, model.max) = bounds(&model.parts).ok_or("no triangles")?;
    if model.parts.iter().any(|p| p.skin.is_some()) {
        (model.min, model.max) = model.posed_bounds();
    }
    Ok(model)
}

/// The box around all vertices, `None` when there are none.
pub(crate) fn bounds(parts: &[Part]) -> Option<([f32; 3], [f32; 3])> {
    let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
    for v in parts.iter().flat_map(|p| &p.mesh.vertices) {
        for i in 0..3 {
            min[i] = min[i].min(v.position[i]);
            max[i] = max[i].max(v.position[i]);
        }
    }
    (min[0] <= max[0]).then_some((min, max))
}

pub(crate) fn face_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    unit(cross([0, 1, 2].map(|k| b[k] - a[k]), [0, 1, 2].map(|k| c[k] - a[k])))
}

/// Column-major local matrix from `matrix` or translation/rotation/scale.
fn local_matrix(node: &Json) -> [f32; 16] {
    let value = |name: &str, i: usize, default: f64| node.get(name).at(i).number().unwrap_or(default) as f32;
    if node.get("matrix").list().len() == 16 {
        return std::array::from_fn(|i| value("matrix", i, 0.0));
    }
    let [x, y, z, w] = [0, 1, 2, 3].map(|i| value("rotation", i, if i == 3 { 1.0 } else { 0.0 }));
    let s = [0, 1, 2].map(|i| value("scale", i, 1.0));
    let t = [0, 1, 2].map(|i| value("translation", i, 0.0));
    [
        (1.0 - 2.0 * (y * y + z * z)) * s[0], 2.0 * (x * y + z * w) * s[0], 2.0 * (x * z - y * w) * s[0], 0.0,
        2.0 * (x * y - z * w) * s[1], (1.0 - 2.0 * (x * x + z * z)) * s[1], 2.0 * (y * z + x * w) * s[1], 0.0,
        2.0 * (x * z + y * w) * s[2], 2.0 * (y * z - x * w) * s[2], (1.0 - 2.0 * (x * x + y * y)) * s[2], 0.0,
        t[0], t[1], t[2], 1.0,
    ]
}

fn identity_matrix() -> [f32; 16] {
    std::array::from_fn(|i| if i % 5 == 0 { 1.0 } else { 0.0 })
}

fn normalize4(q: [f32; 4]) -> [f32; 4] {
    let length = q.iter().map(|c| c * c).sum::<f32>().sqrt();
    if length > 1e-12 {
        q.map(|c| c / length)
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

/// Shortest-arc interpolation between two quaternions.
fn slerp(a: [f32; 4], b: [f32; 4], s: f32) -> [f32; 4] {
    let (a, mut b) = (normalize4(a), normalize4(b));
    let mut cos: f32 = (0..4).map(|i| a[i] * b[i]).sum();
    if cos < 0.0 {
        b = b.map(|c| -c);
        cos = -cos;
    }
    if cos > 0.9995 {
        return normalize4(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * s));
    }
    let angle = cos.min(1.0).acos();
    let (from, to) = (((1.0 - s) * angle).sin(), (s * angle).sin());
    normalize4(std::array::from_fn(|i| a[i] * from + b[i] * to))
}

/// Column-major translation * rotation * scale.
fn trs_matrix(t: [f32; 3], q: [f32; 4], s: [f32; 3]) -> [f32; 16] {
    let [x, y, z, w] = normalize4(q);
    [
        (1.0 - 2.0 * (y * y + z * z)) * s[0], 2.0 * (x * y + z * w) * s[0], 2.0 * (x * z - y * w) * s[0], 0.0,
        2.0 * (x * y - z * w) * s[1], (1.0 - 2.0 * (x * x + z * z)) * s[1], 2.0 * (y * z + x * w) * s[1], 0.0,
        2.0 * (x * z + y * w) * s[2], 2.0 * (y * z - x * w) * s[2], (1.0 - 2.0 * (x * x + y * y)) * s[2], 0.0,
        t[0], t[1], t[2], 1.0,
    ]
}

/// Columns of the cofactor matrix, which carries normals through any scale.
fn normal_basis(m: &[f32; 16]) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let (x, y, z) = ([m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]);
    let a = cross(y, z);
    let sign = if dot(x, a) < 0.0 { -1.0 } else { 1.0 };
    (a.map(|c| c * sign), cross(z, x).map(|c| c * sign), cross(x, y).map(|c| c * sign))
}

fn multiply(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    std::array::from_fn(|i| {
        let (column, row) = (i / 4, i % 4);
        (0..4).map(|k| a[k * 4 + row] * b[column * 4 + k]).sum()
    })
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = dot(v, v).sqrt();
    if length > 1e-12 {
        v.map(|c| c / length)
    } else {
        [0.0, 1.0, 0.0]
    }
}

fn smooth_normals(vertices: &mut [Vertex], indices: &[u32]) {
    let mut sum = vec![[0.0f32; 3]; vertices.len()];
    for t in indices.chunks(3) {
        let [a, b, c] = [0, 1, 2].map(|k| vertices[t[k] as usize].position);
        let n = cross([0, 1, 2].map(|k| b[k] - a[k]), [0, 1, 2].map(|k| c[k] - a[k]));
        for &i in t {
            for k in 0..3 {
                sum[i as usize][k] += n[k];
            }
        }
    }
    for (v, n) in vertices.iter_mut().zip(sum) {
        v.normal = unit(n);
    }
}

/// Box-filter to half size.
fn halve(t: &TextureData) -> TextureData {
    let (width, height) = ((t.width / 2).max(1), (t.height / 2).max(1));
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            for c in 0..4 {
                let at = |dx: u32, dy: u32| {
                    let (sx, sy) = ((x * 2 + dx).min(t.width - 1), (y * 2 + dy).min(t.height - 1));
                    t.rgba[((sy * t.width + sx) * 4 + c) as usize] as u32
                };
                rgba.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
            }
        }
    }
    TextureData { width, height, rgba }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glb(json: &str, binary: &[u8]) -> Vec<u8> {
        let mut json = json.as_bytes().to_vec();
        while json.len() % 4 != 0 {
            json.push(b' ');
        }
        let mut out = b"glTF".to_vec();
        for n in [2, 28 + json.len() + binary.len(), json.len()] {
            out.extend((n as u32).to_le_bytes());
        }
        out.extend(b"JSON");
        out.extend(&json);
        out.extend((binary.len() as u32).to_le_bytes());
        out.extend(b"BIN\0");
        out.extend(binary);
        out
    }

    fn triangle(node: &str) -> Vec<u8> {
        let binary: Vec<u8> = [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0].iter().flat_map(|f| f.to_le_bytes()).collect();
        let json = format!(
            r#"{{"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0{node}}}],
            "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}}],
            "bufferViews":[{{"buffer":0,"byteLength":36}}],"buffers":[{{"byteLength":36}}]}}"#
        );
        glb(&json, &binary)
    }

    #[test]
    fn loads_a_transformed_triangle() {
        let m = parse(&triangle(r#","translation":[0,2,0],"scale":[2,2,2]"#), None).unwrap();
        assert_eq!((m.min, m.max), ([0.0, 2.0, 0.0], [2.0, 4.0, 0.0]));
        assert_eq!(m.parts[0].mesh.vertices[0].normal, [0.0, 0.0, 1.0]);
    }

    #[test]
    fn a_mirrored_node_keeps_faces_outward() {
        let m = parse(&triangle(r#","scale":[-1,1,1]"#), None).unwrap();
        assert_eq!(m.parts[0].mesh.indices, [0, 2, 1]);
        assert_eq!(m.parts[0].mesh.vertices[0].normal, [0.0, 0.0, 1.0]);
    }

    #[test]
    fn fit_height_stands_the_model_on_the_ground() {
        let mut m = parse(&triangle(r#","translation":[5,5,5]"#), None).unwrap();
        m.fit_height(3.0);
        assert_eq!((m.min, m.max), ([-1.5, 0.0, 0.0], [1.5, 3.0, 0.0]));
    }

    #[test]
    fn reads_the_camera_lights_and_extensions() {
        let binary: Vec<u8> = [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0].iter().flat_map(|f| f.to_le_bytes()).collect();
        let json = r#"{"scenes":[{"nodes":[0,1,2]}],
            "nodes":[{"mesh":0},{"camera":0,"translation":[0,1,5]},{"extensions":{"KHR_lights_punctual":{"light":0}}}],
            "cameras":[{"type":"perspective","perspective":{"yfov":0.5}}],
            "extensions":{"KHR_lights_punctual":{"lights":[{"type":"directional","intensity":683}]}},
            "materials":[{"emissiveFactor":[1,0,0],"extensions":{"KHR_materials_emissive_strength":{"emissiveStrength":4},
                "KHR_materials_transmission":{"transmissionFactor":1},"KHR_materials_ior":{"ior":1.33}}}],
            "meshes":[{"primitives":[{"attributes":{"POSITION":0},"material":0}]}],
            "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}],
            "bufferViews":[{"buffer":0,"byteLength":36}],"buffers":[{"byteLength":36}]}"#;
        let m = parse(&glb(json, &binary), None).unwrap();
        assert_eq!((m.cameras[0].eye, m.cameras[0].forward, m.cameras[0].yfov), ([0.0, 1.0, 5.0], [0.0, 0.0, -1.0], 0.5));
        assert_eq!((m.lights[0].kind, m.lights[0].intensity), (LightKind::Sun, 683.0));
        assert_eq!((m.parts[0].emissive, m.parts[0].transmission, m.parts[0].ior), ([4.0, 0.0, 0.0], 1.0, 1.33));
    }

    #[test]
    fn a_skinned_arm_bends_over_time() {
        let text = include_str!("../../../examples/models/arm.gltf");
        let m = parse(text.as_bytes(), None).unwrap();
        assert_eq!((m.skins.len(), m.animations.len()), (1, 1));
        assert_eq!(m.animated_seconds(), 2.0);
        let top = |time: f32| {
            let mesh = m.deformed_mesh(&m.parts[0], time);
            let last = mesh.vertices.iter().max_by(|a, b| a.position[1].total_cmp(&b.position[1])).unwrap();
            (mesh.vertices.iter().map(|v| v.position[0]).fold(f32::MIN, f32::max), last.position[1])
        };
        let (straight_x, straight_y) = top(0.0);
        let (bent_x, bent_y) = top(1.0);
        assert!((straight_y - 2.0).abs() < 1e-4 && (straight_x - 0.2).abs() < 1e-4);
        assert!(bent_x > straight_x + 0.5 && bent_y < straight_y - 0.1, "{bent_x} {bent_y}");
        assert!((top(2.0).1 - straight_y).abs() < 1e-4);
    }

    #[test]
    fn broken_files_are_errors() {
        let file = triangle("");
        assert!(parse(&file[..40], None).is_err());
        assert!(parse(b"{}", None).is_err());
        assert!(resolve("../secret", Some(Path::new("."))).is_err());
    }
}
