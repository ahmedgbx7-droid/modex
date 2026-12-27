//! Wavefront OBJ with its MTL materials, one part per material.

use crate::gltf::{self, Model, Part};
use crate::mesh::{MeshData, Vertex};
use crate::texture::TextureData;
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone)]
struct Mtl {
    albedo: [f32; 4],
    emissive: [f32; 3],
    metallic: f32,
    roughness: f32,
    transmission: f32,
    ior: f32,
    texture: Option<TextureData>,
}

impl Default for Mtl {
    fn default() -> Self {
        Mtl { albedo: [0.8, 0.8, 0.8, 1.0], emissive: [0.0; 3], metallic: 0.0, roughness: 0.5, transmission: 0.0, ior: 1.45, texture: None }
    }
}

fn numbers<const N: usize>(words: &[&str]) -> Result<[f32; N], String> {
    let mut out = [0.0; N];
    for (i, v) in out.iter_mut().enumerate() {
        *v = words.get(i).and_then(|w| w.parse().ok()).filter(|v: &f32| v.is_finite()).ok_or("bad number")?;
    }
    Ok(out)
}

fn materials(text: &str, dir: Option<&Path>, out: &mut HashMap<String, Mtl>) -> Result<(), String> {
    let mut name: Option<String> = None;
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some((&key, rest)) = words.split_first() else { continue };
        if key == "newmtl" {
            name = Some(rest.join(" "));
            out.insert(rest.join(" "), Mtl::default());
            continue;
        }
        let Some(m) = name.as_ref().and_then(|n| out.get_mut(n)) else { continue };
        match key {
            "Kd" => m.albedo[..3].copy_from_slice(&numbers::<3>(rest)?),
            "Ke" => m.emissive = numbers(rest)?,
            "d" => m.transmission = 1.0 - numbers::<1>(rest)?[0].clamp(0.0, 1.0),
            "Pm" => m.metallic = numbers::<1>(rest)?[0],
            "Pr" => m.roughness = numbers::<1>(rest)?[0],
            // Blender writes Ns = (1 - roughness)^2 * 1000.
            "Ns" => m.roughness = 1.0 - (numbers::<1>(rest)?[0] / 1000.0).clamp(0.0, 1.0).sqrt(),
            "Ni" => m.ior = numbers::<1>(rest)?[0],
            // Options such as -s come before the file name.
            "map_Kd" => {
                if let Some(file) = rest.last() {
                    m.texture = gltf::image(&gltf::resolve(file, dir)?)?;
                    // The map replaces the colour.
                    if m.texture.is_some() {
                        m.albedo = [1.0; 4];
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// A 1-based index, negative ones counting back from the end.
fn index(word: &str, len: usize) -> Result<usize, String> {
    let i: i64 = word.parse().map_err(|_| "bad face index")?;
    let at = if i < 0 { len as i64 + i } else { i - 1 };
    usize::try_from(at).ok().filter(|&a| a < len).ok_or_else(|| "face index out of range".into())
}

pub fn load(path: &Path) -> Result<Model, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse(&text, path.parent()).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn parse(text: &str, dir: Option<&Path>) -> Result<Model, String> {
    let (mut positions, mut uvs, mut normals) = (Vec::new(), Vec::new(), Vec::new());
    let mut library: HashMap<String, Mtl> = HashMap::new();
    // Faces grouped by material: each corner is a new vertex.
    let mut groups: Vec<(String, MeshData, Vec<bool>)> = Vec::new();
    let mut current = String::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some((&key, rest)) = words.split_first() else { continue };
        match key {
            "v" => positions.push(numbers::<3>(rest)?),
            "vt" => uvs.push(numbers::<2>(rest)?),
            "vn" => normals.push(numbers::<3>(rest)?),
            "usemtl" => current = rest.join(" "),
            "mtllib" => {
                // A missing library only loses the colours.
                if let Ok(bytes) = gltf::resolve(&rest.join(" "), dir) {
                    materials(&String::from_utf8_lossy(&bytes), dir, &mut library)?;
                }
            }
            "f" => {
                if rest.len() < 3 {
                    continue;
                }
                let at = match groups.iter().position(|g| g.0 == current) {
                    Some(at) => at,
                    None => {
                        groups.push((current.clone(), MeshData { vertices: Vec::new(), indices: Vec::new() }, Vec::new()));
                        groups.len() - 1
                    }
                };
                let (_, mesh, flat) = &mut groups[at];
                let first = mesh.vertices.len() as u32;
                for corner in rest {
                    let mut ids = corner.split('/');
                    let position = positions[index(ids.next().unwrap_or(""), positions.len())?];
                    let uv = match ids.next().filter(|w| !w.is_empty()) {
                        Some(w) => {
                            let [u, v] = uvs[index(w, uvs.len())?];
                            [u, 1.0 - v]
                        }
                        None => [0.0; 2],
                    };
                    let normal = match ids.next().filter(|w| !w.is_empty()) {
                        Some(w) => Some(normals[index(w, normals.len())?]),
                        None => None,
                    };
                    flat.push(normal.is_none());
                    mesh.vertices.push(Vertex { position, normal: normal.unwrap_or([0.0, 1.0, 0.0]), uv });
                }
                for k in 1..rest.len() as u32 - 1 {
                    mesh.indices.extend([first, first + k, first + k + 1]);
                }
            }
            _ => {}
        }
    }
    let mut parts = Vec::new();
    for (name, mut mesh, flat) in groups {
        for t in mesh.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|k| mesh.vertices[t[k] as usize].position);
            let n = gltf::face_normal(a, b, c);
            for &i in t {
                if flat[i as usize] {
                    mesh.vertices[i as usize].normal = n;
                }
            }
        }
        let m = library.get(&name).cloned().unwrap_or_default();
        parts.push(Part {
            skin: None,
            joints: Vec::new(),
            weights: Vec::new(),
            mesh,
            texture: m.texture,
            normal_map: None,
            albedo: m.albedo,
            metallic: m.metallic,
            roughness: m.roughness,
            emissive: m.emissive,
            transmission: m.transmission,
            ior: m.ior,
        });
    }
    let (min, max) = gltf::bounds(&parts).ok_or("no triangles")?;
    Ok(Model { parts, min, max, cameras: Vec::new(), lights: Vec::new(), nodes: Vec::new(), skins: Vec::new(), animations: Vec::new() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quad_becomes_two_triangles() {
        let m = parse("v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nvt 0 0\nf 1/1 2/1 3/1 -1/1\n", None).unwrap();
        assert_eq!(m.parts[0].mesh.indices, [0, 1, 2, 0, 2, 3]);
        assert_eq!(m.parts[0].mesh.vertices[0].normal, [0.0, 0.0, 1.0]);
        assert_eq!(m.parts[0].mesh.vertices[0].uv, [0.0, 1.0]);
    }

    #[test]
    fn mtl_values_are_read() {
        let mut library = HashMap::new();
        materials("newmtl a\nKd 1 0 0\nNs 1000\nPm 1\nKe 2 2 2\n", None, &mut library).unwrap();
        let m = &library["a"];
        assert_eq!((m.albedo, m.roughness, m.metallic, m.emissive), ([1.0, 0.0, 0.0, 1.0], 0.0, 1.0, [2.0; 3]));
    }

    #[test]
    fn bad_indices_are_errors() {
        assert!(parse("v 0 0 0\nf 1 2 3\n", None).is_err());
        assert!(parse("v 0 0 0\n", None).is_err());
    }
}
