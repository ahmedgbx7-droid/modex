//! Offline CPU path tracer: the engine's "render" mode.
//! Diffuse, glossy metal and nested dielectrics (glass, liquid), area lights,
//! thin-lens camera. No dependencies beyond the engine's mesh and texture types.
mod bridge;
mod bvh;
mod denoise;
mod film;
pub mod import;
pub mod png;

pub use bridge::from_scene;
pub use film::{Film, Tonemap};
use bvh::{Bvh, Tri};
use denoise::{demodulate, luminance, Pixel};
use engine_assets::mesh::MeshData;
use engine_assets::texture::TextureData;
use engine_core::{cross, Vec3};
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

thread_local! {
    /// Rays cast by this thread, for benchmarking.
    static RAYS: Cell<u64> = const { Cell::new(0) };
}

#[derive(Clone, Copy)]
pub enum Surface {
    Diffuse,
    /// `roughness` 0 is a mirror.
    Metal { roughness: f32 },
    /// Where volumes overlap the highest `priority` wins, so a liquid can
    /// sit inside a glass without a gap. `absorb` is per unit of distance.
    Dielectric { ior: f32, priority: u8, absorb: Vec3 },
    /// Picks a metal, glass, coat or diffuse response per ray. `emission` scales
    /// the colour into emitted light; `roughness` also frosts the glass.
    Principled { metallic: f32, roughness: f32, transmission: f32, ior: f32, emission: f32 },
}

pub struct Material {
    /// Linear colour, multiplied by the texture.
    pub colour: Vec3,
    pub texture: Option<TextureData>,
    pub surface: Surface,
}

/// Rectangular softbox, lit on the side of `cross(u, v)`.
pub struct Light {
    pub corner: Vec3,
    pub u: Vec3,
    pub v: Vec3,
    pub emission: Vec3,
}

pub struct Camera {
    pub eye: Vec3,
    pub target: Vec3,
    /// Vertical field of view in degrees.
    pub fov: f32,
    /// Lens radius; 0 keeps everything sharp.
    pub aperture: f32,
}

#[derive(Default)]
pub struct SceneBuilder {
    tris: Vec<Tri>,
    pub materials: Vec<Material>,
    pub lights: Vec<Light>,
    /// Sky colours at the horizon and overhead.
    pub world: Option<[Vec3; 2]>,
    /// Unit direction towards the sun and its strength.
    pub sun: Option<(Vec3, Vec3)>,
}

impl SceneBuilder {
    pub fn material(&mut self, material: Material) -> u32 {
        self.materials.push(material);
        self.materials.len() as u32 - 1
    }

    /// Adds a mesh moved to `at`. Vertex normals must point outwards.
    pub fn add(&mut self, mesh: &MeshData, material: u32, at: Vec3) {
        for i in mesh.indices.chunks_exact(3) {
            let v = [i[0], i[1], i[2]].map(|k| &mesh.vertices[k as usize]);
            let p = v.map(|v| Vec3::new(v.position[0], v.position[1], v.position[2]) + at);
            let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
            if cross(e1, e2).dot(cross(e1, e2)) <= 0.0 {
                continue;
            }
            self.tris.push(Tri {
                a: p[0],
                e1,
                e2,
                n: v.map(|v| Vec3::new(v.normal[0], v.normal[1], v.normal[2])),
                uv: v.map(|v| v.uv),
                material,
            });
        }
    }

    pub fn build(self) -> Scene {
        let bvh = Bvh::new(self.tris);
        // Glowing triangles, picked in proportion to the power they give off.
        let mut emitters = Vec::new();
        let mut total = 0.0;
        for i in 0..bvh.len() as u32 {
            let m = &self.materials[bvh.material(i) as usize];
            let glow = glow(m);
            if glow > 0.0 {
                let t = bvh.tri(i);
                total += glow * cross(t.e1, t.e2).length() * 0.5;
                emitters.push((i, total));
            }
        }
        Scene { denoise: 2, noise: 0.0, tonemap: Tonemap::default(), bvh, emitters, total, materials: self.materials, lights: self.lights, world: self.world, sun: self.sun }
    }
}

/// Brightness a material emits, ignoring its texture.
fn glow(m: &Material) -> f32 {
    match m.surface {
        Surface::Principled { emission, .. } => luminance(m.colour * emission).max(0.0),
        _ => 0.0,
    }
}

/// Power heuristic: the weight of a sample drawn with density `a` against `b`.
fn mis(a: f32, b: f32) -> f32 {
    a * a / (a * a + b * b)
}

pub struct Scene {
    /// Adaptive sampling: a pixel stops once its noise is below this share of
    /// its brightness. 0 takes every sample.
    pub noise: f32,
    pub tonemap: Tonemap,
    /// Denoiser strength, 1 to 3.
    pub denoise: u8,
    bvh: Bvh,
    /// Emissive triangles with the running total of their power.
    emitters: Vec<(u32, f32)>,
    total: f32,
    materials: Vec<Material>,
    lights: Vec<Light>,
    world: Option<[Vec3; 2]>,
    sun: Option<(Vec3, Vec3)>,
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u32 << 24) as f32
    }
    fn unit(&mut self) -> Vec3 {
        let z = self.next() * 2.0 - 1.0;
        let (s, c) = (self.next() * std::f32::consts::TAU).sin_cos();
        let r = (1.0 - z * z).max(0.0).sqrt();
        Vec3::new(r * c, r * s, z)
    }
}

fn mul(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x * b.x, a.y * b.y, a.z * b.z)
}

fn reflect(d: Vec3, n: Vec3) -> Vec3 {
    d - n * (2.0 * d.dot(n))
}

fn linear(c: u8) -> f32 {
    (c as f32 / 255.0).powf(2.2)
}

fn sample(t: &TextureData, u: f32, v: f32) -> Vec3 {
    let x = ((u.rem_euclid(1.0) * t.width as f32) as u32).min(t.width - 1);
    let y = ((v.rem_euclid(1.0) * t.height as f32) as u32).min(t.height - 1);
    let i = ((y * t.width + x) * 4) as usize;
    Vec3::new(linear(t.rgba[i]), linear(t.rgba[i + 1]), linear(t.rgba[i + 2]))
}

impl Light {
    fn hit(&self, o: Vec3, d: Vec3) -> Option<f32> {
        let n = cross(self.u, self.v);
        let facing = d.dot(n);
        if facing >= -1e-6 {
            return None;
        }
        let t = (self.corner - o).dot(n) / facing;
        let p = o + d * t - self.corner;
        let a = p.dot(self.u) / self.u.dot(self.u);
        let b = p.dot(self.v) / self.v.dot(self.v);
        (t > 1e-4 && (0.0..=1.0).contains(&a) && (0.0..=1.0).contains(&b)).then_some(t)
    }
}

impl Scene {
    pub fn triangles(&self) -> usize {
        self.bvh.len()
    }

    /// The surroundings: the scene's world, or a dim studio.
    fn sky(&self, d: Vec3) -> Vec3 {
        let k = (d.y * 0.5 + 0.5).clamp(0.0, 1.0);
        let [low, high] = self.world.unwrap_or([Vec3::new(0.10, 0.09, 0.09), Vec3::new(0.30, 0.32, 0.36)]);
        low * (1.0 - k) + high * k
    }

    /// How much of a light reaches `p`; glass only dims it.
    fn visibility(&self, mut p: Vec3, d: Vec3, mut far: f32) -> f32 {
        let mut through = 1.0;
        for _ in 0..16 {
            RAYS.with(|r| r.set(r.get() + 1));
            let Some((t, _, _, tri)) = self.bvh.hit(p, d, far) else { return through };
            let glass = match self.materials[self.bvh.material(tri) as usize].surface {
                Surface::Dielectric { .. } => true,
                Surface::Principled { metallic, transmission, .. } => metallic < 0.5 && transmission > 0.5,
                _ => false,
            };
            if !glass {
                return 0.0;
            }
            through *= 0.9;
            p += d * (t + 2e-4);
            far -= t + 2e-4;
        }
        through
    }

    /// Next-event estimation for a diffuse point.
    fn direct(&self, p: Vec3, n: Vec3, rng: &mut Rng) -> Vec3 {
        let mut sum = Vec3::ZERO;
        for l in &self.lights {
            let q = l.corner + l.u * rng.next() + l.v * rng.next();
            let to = q - p;
            let distance = to.length();
            let d = to * (1.0 / distance);
            let ln = cross(l.u, l.v);
            let area = ln.length();
            let cos_light = -d.dot(ln) / area;
            let cos = d.dot(n);
            if cos <= 0.0 || cos_light <= 0.0 {
                continue;
            }
            let bounce = cos / std::f32::consts::PI;
            let light = distance * distance / (cos_light * area);
            sum += l.emission * (bounce / light * mis(light, bounce) * self.visibility(p, d, distance - 1e-3));
        }
        if !self.emitters.is_empty() {
            let at = rng.next() * self.total;
            let k = self.emitters.partition_point(|e| e.1 <= at).min(self.emitters.len() - 1);
            let tri = self.bvh.tri(self.emitters[k].0);
            let root = rng.next().sqrt();
            let (u, v) = (1.0 - root, rng.next() * root);
            let to = tri.a + tri.e1 * u + tri.e2 * v - p;
            let distance = to.length();
            let d = to * (1.0 / distance);
            let cos_light = d.dot(cross(tri.e1, tri.e2).normalized()).abs();
            let cos = d.dot(n);
            if cos > 0.0 && cos_light > 1e-4 {
                let material = &self.materials[tri.material as usize];
                let mut colour = material.colour;
                if let Some(texture) = &material.texture {
                    let w = 1.0 - u - v;
                    let uv = [0, 1].map(|i| tri.uv[0][i] * w + tri.uv[1][i] * u + tri.uv[2][i] * v);
                    colour = mul(colour, sample(texture, uv[0], uv[1]));
                }
                if let Surface::Principled { emission, .. } = material.surface {
                    let bounce = cos / std::f32::consts::PI;
                    let light = glow(material) / self.total * distance * distance / cos_light;
                    let reach = distance * (1.0 - 1e-4) - 1e-3;
                    sum += colour * (emission * bounce / light * mis(light, bounce) * self.visibility(p, d, reach));
                }
            }
        }
        // The sun is not visible to bounce rays, so it needs no weighting.
        if let Some((direction, strength)) = self.sun {
            // A little spread softens the shadow edge.
            let d = (direction + rng.unit() * 0.01).normalized();
            let cos = d.dot(n);
            if cos > 0.0 {
                sum += strength * (cos * self.visibility(p, d, f32::MAX));
            }
        }
        sum
    }

    /// `guide` receives the albedo and normal of the first diffuse surface.
    fn trace(&self, mut o: Vec3, mut d: Vec3, rng: &mut Rng, guide: &mut Option<(Vec3, Vec3)>) -> Vec3 {
        let mut light = Vec3::ZERO;
        let mut through = Vec3::new(1.0, 1.0, 1.0);
        // Materials of the dielectric volumes the ray is inside.
        let mut inside = [0u32; 8];
        let mut depth = 0;
        // Set after a diffuse bounce, where lights were also sampled directly:
        // that point and the density of the bounced direction. Zero means the
        // ray went through glass since, and direct light already counted it.
        let mut previous: Option<(Vec3, f32)> = None;
        let dielectric = |m: u32| match self.materials[m as usize].surface {
            Surface::Dielectric { ior, priority, absorb } => (priority, ior, absorb),
            Surface::Principled { ior, .. } => (1, ior, Vec3::ZERO),
            _ => (0, 1.0, Vec3::ZERO),
        };
        let top = |list: &[u32]| {
            list.iter()
                .map(|&m| dielectric(m))
                .max_by_key(|m| m.0)
                .unwrap_or((0, 1.0, Vec3::ZERO))
        };
        for bounce in 0..24 {
            RAYS.with(|r| r.set(r.get() + 1));
            let hit = self.bvh.hit(o, d, f32::MAX);
            let far = hit.as_ref().map_or(f32::MAX, |h| h.0);
            let lamp = self
                .lights
                .iter()
                .filter_map(|l| l.hit(o, d).map(|t| (t, l.emission)))
                .filter(|h| h.0 < far)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let travel = lamp.map_or(far, |l| l.0);
            let a = top(&inside[..depth]).2;
            if travel < f32::MAX {
                through = mul(through, Vec3::new((-a.x * travel).exp(), (-a.y * travel).exp(), (-a.z * travel).exp()));
            }
            if let Some((at, emission)) = lamp {
                let weight = match previous {
                    None => 1.0,
                    Some((_, density)) if density <= 0.0 => 0.0,
                    Some((from, density)) => {
                        // Sum over the lamps at this spot; one in practice.
                        let l = self.lights.iter().find(|l| l.hit(o, d) == Some(at));
                        l.map_or(1.0, |l| {
                            let cos_area = -d.dot(cross(l.u, l.v));
                            let to = o + d * at - from;
                            mis(density, to.dot(to) / cos_area)
                        })
                    }
                };
                light += mul(through, emission * weight);
                break;
            }
            let Some((t, u, v, tri)) = hit else {
                light += mul(through, self.sky(d));
                break;
            };
            let tri = self.bvh.tri(tri);
            let w = 1.0 - u - v;
            let smooth = (tri.n[0] * w + tri.n[1] * u + tri.n[2] * v).normalized();
            let mut geometric = cross(tri.e1, tri.e2).normalized();
            if geometric.dot(smooth) < 0.0 {
                geometric = geometric * -1.0;
            }
            let entering = d.dot(geometric) < 0.0;
            let side = if entering { 1.0 } else { -1.0 };
            let normal = geometric * side;
            let mut shading = smooth * side;
            if shading.dot(d) >= 0.0 {
                shading = normal;
            }
            let p = o + d * t;
            let material = &self.materials[tri.material as usize];
            let mut colour = material.colour;
            if let Some(texture) = &material.texture {
                let uv = [0, 1].map(|i| tri.uv[0][i] * w + tri.uv[1][i] * u + tri.uv[2][i] * v);
                colour = mul(colour, sample(texture, uv[0], uv[1]));
            }
            let mut surface = material.surface;
            let mut frost = 0.0;
            if let Surface::Principled { metallic, roughness, transmission, ior, emission } = surface {
                let glow = glow(material);
                let weight = match previous {
                    _ if self.emitters.is_empty() || glow <= 0.0 => 1.0,
                    None => 1.0,
                    Some((_, density)) if density <= 0.0 => 0.0,
                    Some((from, density)) => {
                        let to = p - from;
                        let cos = d.dot(geometric).abs().max(1e-4);
                        mis(density, glow / self.total * to.dot(to) / cos)
                    }
                };
                light += mul(through, colour * (emission * weight));
                // A ray already inside this volume must leave through glass.
                let within = inside[..depth].contains(&tri.material);
                surface = if !within && rng.next() < metallic {
                    Surface::Metal { roughness }
                } else if within || rng.next() < transmission {
                    frost = roughness * roughness;
                    Surface::Dielectric { ior, priority: 1, absorb: Vec3::ZERO }
                } else {
                    let r0 = ((ior - 1.0) / (ior + 1.0)).powi(2);
                    let cos = (-d.dot(shading)).clamp(0.0, 1.0);
                    if rng.next() < r0 + (1.0 - r0) * (1.0 - cos).powi(5) {
                        // The clear coat reflects without tint.
                        colour = Vec3::new(1.0, 1.0, 1.0);
                        Surface::Metal { roughness }
                    } else {
                        Surface::Diffuse
                    }
                };
            }
            match surface {
                // Resolved to one of the others above.
                Surface::Principled { .. } => break,
                Surface::Diffuse => {
                    o = p + normal * 2e-4;
                    through = mul(through, colour);
                    guide.get_or_insert((Vec3::new(through.x.min(1.0), through.y.min(1.0), through.z.min(1.0)), shading));
                    light += mul(through, self.direct(o, shading, rng));
                    d = (shading + rng.unit()).normalized();
                    if d.dot(normal) <= 0.0 {
                        break;
                    }
                    previous = Some((o, d.dot(shading).max(0.0) / std::f32::consts::PI));
                }
                Surface::Metal { roughness } => {
                    d = (reflect(d, shading) + rng.unit() * roughness).normalized();
                    if d.dot(normal) <= 0.0 {
                        break;
                    }
                    o = p + normal * 2e-4;
                    through = mul(through, colour);
                    previous = None;
                }
                Surface::Dielectric { ior, priority, .. } => {
                    let mut after = inside;
                    let mut count = depth;
                    if entering {
                        if count < after.len() {
                            after[count] = tri.material;
                            count += 1;
                        }
                    } else if let Some(i) = after[..count].iter().rposition(|&m| m == tri.material) {
                        after.copy_within(i + 1..count, i);
                        count -= 1;
                    }
                    // A surface buried in a stronger (or the same) volume is not there.
                    let other = if entering { top(&inside[..depth]) } else { top(&after[..count]) };
                    if depth > 0 && other.0 >= priority {
                        inside = after;
                        depth = count;
                        o = p - normal * 2e-4;
                        continue;
                    }
                    let (from, to) = if entering { (other.1, ior) } else { (ior, other.1) };
                    let eta = from / to;
                    let cos = (-d.dot(shading)).clamp(0.0, 1.0);
                    let sin2 = eta * eta * (1.0 - cos * cos);
                    let r0 = ((from - to) / (from + to)).powi(2);
                    let grazing = if from > to { (1.0 - sin2).max(0.0).sqrt() } else { cos };
                    let fresnel = if sin2 >= 1.0 { 1.0 } else { r0 + (1.0 - r0) * (1.0 - grazing).powi(5) };
                    if rng.next() < fresnel {
                        d = reflect(d, shading).normalized();
                        o = p + normal * 2e-4;
                    } else {
                        d = (d * eta + shading * (eta * cos - (1.0 - sin2).sqrt())).normalized();
                        o = p - normal * 2e-4;
                        through = mul(through, colour);
                        inside = after;
                        depth = count;
                    }
                    if let Some(point) = &mut previous {
                        point.1 = 0.0;
                    }
                    if frost > 0.0 {
                        d = (d + rng.unit() * frost).normalized();
                    }
                }
            }
            if bounce > 4 {
                let keep = through.x.max(through.y).max(through.z).min(0.95);
                if rng.next() >= keep {
                    break;
                }
                through = through * (1.0 / keep);
            }
        }
        light
    }

    /// Renders on all cores and returns gamma-encoded RGB8, top row first.
    pub fn render(&self, camera: &Camera, width: u32, height: u32, samples: u32) -> Vec<u8> {
        self.render_film(camera, width, height, samples).to_rgb8(self.tonemap)
    }

    /// Like `render`, but keeps linear HDR values and counts the work done.
    pub fn render_film(&self, camera: &Camera, width: u32, height: u32, samples: u32) -> Film {
        self.film(camera, width, height, samples, true)
    }

    #[cfg(test)]
    fn image(&self, camera: &Camera, width: u32, height: u32, samples: u32, denoised: bool) -> (Vec<u8>, u64) {
        let film = self.film(camera, width, height, samples, denoised);
        (film.to_rgb8(self.tonemap), film.rays)
    }

    fn film(&self, camera: &Camera, width: u32, height: u32, samples: u32, denoised: bool) -> Film {
        let forward = (camera.target - camera.eye).normalized();
        let right = cross(forward, Vec3::new(0.0, 1.0, 0.0)).normalized();
        let up = cross(right, forward);
        let focus = (camera.target - camera.eye).length();
        let half = (camera.fov.to_radians() * 0.5).tan();
        let aspect = width as f32 / height as f32;
        let blank = Pixel { colour: Vec3::ZERO, albedo: Vec3::ZERO, normal: Vec3::ZERO, variance: 0.0 };
        let mut pixels = vec![blank; (width * height) as usize];
        let rows = Mutex::new(pixels.chunks_mut(width as usize));
        let done = AtomicUsize::new(0);
        let rays = AtomicU64::new(0);
        let taken = AtomicU64::new(0);
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| loop {
                    rays.fetch_add(RAYS.with(|r| r.replace(0)), Ordering::Relaxed);
                    let next = {
                        let mut rows = rows.lock().unwrap();
                        let y = done.fetch_add(1, Ordering::Relaxed);
                        rows.next().map(|row| (y as u32, row))
                    };
                    let Some((y, row)) = next else { break };
                    for x in 0..width {
                        let mut rng = Rng((((y as u64) << 32) | x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
                        let mut sum = Vec3::ZERO;
                        let (mut albedo, mut normal) = (Vec3::ZERO, Vec3::ZERO);
                        let (mut mean, mut m2) = (0.0f32, 0.0f32);
                        let mut used = 0;
                        for n in 0..samples {
                            let sx = ((x as f32 + rng.next()) / width as f32 * 2.0 - 1.0) * half * aspect;
                            let sy = (1.0 - (y as f32 + rng.next()) / height as f32 * 2.0) * half;
                            let aim = camera.eye + (forward + right * sx + up * sy) * focus;
                            let r = rng.next().sqrt() * camera.aperture;
                            let (s, c) = (rng.next() * std::f32::consts::TAU).sin_cos();
                            let eye = camera.eye + right * (r * c) + up * (r * s);
                            let mut guide = None;
                            let colour = self.trace(eye, (aim - eye).normalized(), &mut rng, &mut guide);
                            // Clamp fireflies.
                            let colour = Vec3::new(colour.x.min(12.0), colour.y.min(12.0), colour.z.min(12.0));
                            sum += colour;
                            let (a, n_hit) = guide.unwrap_or((Vec3::new(1.0, 1.0, 1.0), Vec3::ZERO));
                            albedo += a;
                            normal += n_hit;
                            let l = luminance(demodulate(colour, a));
                            let delta = l - mean;
                            mean += delta / (n + 1) as f32;
                            m2 += delta * (l - mean);
                            used = n + 1;
                            if self.noise > 0.0 && used >= 16 && used % 8 == 0 {
                                let error = (m2 / (used - 1) as f32 / used as f32).sqrt();
                                if error < self.noise * (mean + 0.05) {
                                    break;
                                }
                            }
                        }
                        taken.fetch_add(used as u64, Ordering::Relaxed);
                        let k = 1.0 / used.max(1) as f32;
                        row[x as usize] = Pixel {
                            colour: sum * k,
                            albedo: albedo * k,
                            normal: normal * k,
                            variance: m2 * k / (used.max(2) - 1) as f32,
                        };
                    }
                });
            }
        });
        drop(rows);
        if denoised {
            denoise::denoise(&mut pixels, width as usize, threads, self.denoise);
        }
        Film {
            width,
            height,
            pixels: pixels.into_iter().map(|p| p.colour).collect(),
            rays: rays.into_inner(),
            samples: taken.into_inner(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_assets::mesh::sphere;

    fn camera() -> Camera {
        Camera { eye: Vec3::new(0.0, 0.0, 4.0), target: Vec3::ZERO, fov: 40.0, aperture: 0.0 }
    }

    fn ball(surface: Surface, colour: Vec3) -> Scene {
        let mut b = SceneBuilder::default();
        let m = b.material(Material { colour, texture: None, surface });
        b.add(&sphere(1.0, 32, 48), m, Vec3::ZERO);
        b.build()
    }

    #[test]
    fn black_ball_hides_the_sky() {
        let image = ball(Surface::Diffuse, Vec3::ZERO).render(&camera(), 9, 9, 4);
        assert!(image[(4 * 9 + 4) * 3] < 5);
        assert!(image[0] > 40);
    }

    #[test]
    fn clear_glass_lets_the_sky_through() {
        let glass = Surface::Dielectric { ior: 1.5, priority: 1, absorb: Vec3::ZERO };
        let image = ball(glass, Vec3::new(1.0, 1.0, 1.0)).render(&camera(), 9, 9, 32);
        assert!(image[(4 * 9 + 4) * 3] > 40);
    }

    #[test]
    fn denoising_brings_a_noisy_render_closer_to_the_reference() {
        let mut b = SceneBuilder::default();
        let m = b.material(Material { colour: Vec3::new(0.6, 0.6, 0.6), texture: None, surface: Surface::Diffuse });
        b.add(&sphere(1.0, 32, 48), m, Vec3::ZERO);
        b.lights.push(Light { corner: Vec3::new(-0.5, 2.5, 1.0), u: Vec3::new(1.0, 0.0, 0.0), v: Vec3::new(0.0, 0.0, 1.0), emission: Vec3::new(8.0, 8.0, 8.0) });
        let scene = b.build();
        let reference = scene.image(&camera(), 48, 48, 512, false).0;
        let error = |image: Vec<u8>| image.iter().zip(&reference).map(|(&a, &b)| (a as f64 - b as f64).powi(2)).sum::<f64>();
        let noisy = error(scene.image(&camera(), 48, 48, 8, false).0);
        let clean = error(scene.image(&camera(), 48, 48, 8, true).0);
        assert!(clean < noisy * 0.7, "{clean} vs {noisy}");
    }

    #[test]
    fn emission_world_and_sun_light_the_scene() {
        let centre = |scene: &Scene| scene.render(&camera(), 9, 9, 32)[(4 * 9 + 4) * 3];
        let principled = |emission| Surface::Principled { metallic: 0.0, roughness: 0.5, transmission: 0.0, ior: 1.5, emission };
        let grey = Vec3::new(0.5, 0.5, 0.5);
        let dark = centre(&ball(principled(0.0), grey));
        assert!(centre(&ball(principled(4.0), grey)) > dark + 60);
        let mut sunny = ball(principled(0.0), grey);
        sunny.sun = Some((Vec3::new(0.0, 0.0, 1.0), Vec3::new(3.0, 3.0, 3.0)));
        assert!(centre(&sunny) > dark + 60);
        let mut black = ball(Surface::Diffuse, grey);
        black.world = Some([Vec3::ZERO, Vec3::ZERO]);
        assert!(centre(&black) < 5);
    }

    #[test]
    fn sampling_glowing_meshes_keeps_the_brightness_and_cuts_noise() {
        let mut b = SceneBuilder::default();
        let grey = b.material(Material { colour: Vec3::new(0.6, 0.6, 0.6), texture: None, surface: Surface::Diffuse });
        let surface = Surface::Principled { metallic: 0.0, roughness: 0.5, transmission: 0.0, ior: 1.5, emission: 10.0 };
        let lamp = b.material(Material { colour: Vec3::new(1.0, 1.0, 1.0), texture: None, surface });
        b.add(&sphere(1.0, 32, 48), grey, Vec3::ZERO);
        b.add(&sphere(0.5, 16, 24), lamp, Vec3::new(0.0, 2.2, 1.0));
        b.world = Some([Vec3::ZERO, Vec3::ZERO]);
        let mut scene = b.build();
        let render = |scene: &Scene, samples| scene.image(&camera(), 24, 24, samples, false).0;
        let error = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(&a, &b)| (a as f64 - b as f64).powi(2)).sum::<f64>();
        let reference = render(&scene, 1024);
        let sampled = error(&render(&scene, 8), &reference);
        scene.emitters.clear();
        let brute = render(&scene, 1024);
        let blind = error(&render(&scene, 8), &reference);
        let mean = |i: &[u8]| i.iter().map(|&v| v as f64).sum::<f64>() / i.len() as f64;
        let (a, c) = (mean(&reference), mean(&brute));
        assert!((a - c).abs() < a * 0.06, "{a} vs {c}");
        assert!(sampled < blind * 0.5, "{sampled} vs {blind}");
    }

    #[test]
    fn adaptive_sampling_stops_early_on_smooth_pixels() {
        let mut scene = ball(Surface::Diffuse, Vec3::new(0.5, 0.5, 0.5));
        let full = scene.render_film(&camera(), 16, 16, 128);
        scene.noise = 0.02;
        let adaptive = scene.render_film(&camera(), 16, 16, 128);
        assert_eq!(full.samples, 16 * 16 * 128);
        assert!(adaptive.samples < full.samples / 2, "{}", adaptive.samples);
        let mean = |f: &Film| f.pixels.iter().map(|p| p.x as f64).sum::<f64>() / f.pixels.len() as f64;
        assert!((mean(&full) - mean(&adaptive)).abs() < mean(&full) * 0.03);
    }

    #[test]
    fn png_has_signature_and_end() {
        let file = png::encode(2, 1, &[0; 6]);
        assert_eq!(&file[1..4], b"PNG");
        assert_eq!(&file[file.len() - 8..file.len() - 4], b"IEND");
    }
}
