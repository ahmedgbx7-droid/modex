//! Wavefront OBJ: positions, UVs and faces. OBJ counts V from the bottom, so it is flipped.
use crate::Mesh;
use engine_core::Vec3;

impl Mesh {
    pub fn from_obj(text: &str) -> Result<Self, String> {
        let mut mesh = Self::default();
        let mut coords: Vec<[f32; 2]> = Vec::new();
        let mut complete = true;
        for (number, line) in text.lines().enumerate() {
            let fail = |what: &str| format!("line {}: {what}", number + 1);
            let mut words = line.split('#').next().unwrap_or("").split_whitespace();
            match words.next() {
                Some("v") => {
                    let mut next = || {
                        words
                            .next()
                            .and_then(|w| w.parse::<f32>().ok())
                            .filter(|v| v.is_finite())
                            .ok_or_else(|| fail("bad vertex"))
                    };
                    let (x, y, z) = (next()?, next()?, next()?);
                    mesh.vertices.push(Vec3::new(x, y, z));
                }
                Some("vt") => {
                    let mut next = || {
                        words
                            .next()
                            .and_then(|w| w.parse::<f32>().ok())
                            .filter(|v| v.is_finite())
                            .ok_or_else(|| fail("bad texture coordinate"))
                    };
                    let (u, v) = (next()?, next()?);
                    coords.push([u, 1.0 - v]);
                }
                Some("f") => {
                    let mut uv = Vec::new();
                    let count = mesh.vertices.len() as i64;
                    let mut face = Vec::new();
                    for word in words {
                        let mut parts = word.split('/');
                        let i: i64 = parts
                            .next()
                            .and_then(|w| w.parse().ok())
                            .ok_or_else(|| fail("bad face index"))?;
                        // 1-based; negative counts back from the last vertex.
                        let i = if i < 0 { count + i } else { i - 1 };
                        if i < 0 || i >= count {
                            return Err(fail("face index out of range"));
                        }
                        face.push(i as u32);
                        match parts.next().filter(|t| !t.is_empty() && !coords.is_empty()) {
                            Some(t) => {
                                let t: i64 = t.parse().map_err(|_| fail("bad texture index"))?;
                                let t = if t < 0 { coords.len() as i64 + t } else { t - 1 };
                                let c = usize::try_from(t).ok().and_then(|t| coords.get(t));
                                uv.push(*c.ok_or_else(|| fail("texture index out of range"))?);
                            }
                            None => complete = false,
                        }
                    }
                    if face.len() < 3 {
                        return Err(fail("face needs three vertices"));
                    }
                    mesh.faces.push(face);
                    mesh.uvs.push(uv);
                }
                _ => {}
            }
        }
        if !complete {
            mesh.uvs.clear();
        }
        Ok(mesh)
    }

    pub fn to_obj(&self) -> String {
        let mut out = String::new();
        for v in &self.vertices {
            out += &format!("v {} {} {}\n", v.x, v.y, v.z);
        }
        let textured = self.has_uvs();
        if textured {
            for uv in self.uvs.iter().flatten() {
                out += &format!("vt {} {}\n", uv[0], 1.0 - uv[1]);
            }
        }
        let mut corner = 0;
        for face in &self.faces {
            out.push('f');
            for i in face {
                corner += 1;
                out += &format!(" {}", i + 1);
                if textured {
                    out += &format!("/{corner}");
                }
            }
            out.push('\n');
        }
        out
    }
}
