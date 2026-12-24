//! Wavefront OBJ, positions and faces only.
use crate::Mesh;
use engine_core::Vec3;

impl Mesh {
    pub fn from_obj(text: &str) -> Result<Self, String> {
        let mut mesh = Self::default();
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
                Some("f") => {
                    let count = mesh.vertices.len() as i64;
                    let mut face = Vec::new();
                    for word in words {
                        let i: i64 = word
                            .split('/')
                            .next()
                            .and_then(|w| w.parse().ok())
                            .ok_or_else(|| fail("bad face index"))?;
                        // 1-based; negative counts back from the last vertex.
                        let i = if i < 0 { count + i } else { i - 1 };
                        if i < 0 || i >= count {
                            return Err(fail("face index out of range"));
                        }
                        face.push(i as u32);
                    }
                    if face.len() < 3 {
                        return Err(fail("face needs three vertices"));
                    }
                    mesh.faces.push(face);
                }
                _ => {}
            }
        }
        Ok(mesh)
    }

    pub fn to_obj(&self) -> String {
        let mut out = String::new();
        for v in &self.vertices {
            out += &format!("v {} {} {}\n", v.x, v.y, v.z);
        }
        for face in &self.faces {
            out.push('f');
            for i in face {
                out += &format!(" {}", i + 1);
            }
            out.push('\n');
        }
        out
    }
}
