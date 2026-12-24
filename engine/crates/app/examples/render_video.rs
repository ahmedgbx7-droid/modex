//! `render_video <store|shop|cow> [out.mp4] [width] [height]`
//! `store` reads glTF models from `$ENGINE_MODELS` (default `models`).
//! Renders offscreen on the GPU and pipes the frames straight into ffmpeg.
use engine_app::{record, FfmpegCapture, Show, FPS};
use engine_assets::scene::soft_sun;
use engine_core::Vec3;
use engine_render::{AmbientLight, DirectionalLight, GlesRenderer, Material, Mesh, Texture, Vertex};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let name = args.next().unwrap_or_else(|| "shop".into());
    let mut show = if name == "store" {
        let models = std::env::var_os("ENGINE_MODELS").unwrap_or_else(|| "models".into());
        Show::store(std::path::Path::new(&models))?
    } else {
        Show::by_name(&name).ok_or("unknown scene: use store, shop or cow")?
    };
    let output = args.next().unwrap_or_else(|| format!("{name}.mp4"));
    let width: u32 = args.next().map_or(Ok(1280), |s| s.parse())?;
    let height: u32 = args.next().map_or(Ok(720), |s| s.parse())?;

    let mut renderer = GlesRenderer::with_pbuffer(width, height)?;
    upload(&mut renderer, &show);
    let mut pipe = FfmpegCapture { width, height, fps: FPS, output }.start()?;
    record(&mut show, &mut renderer, width, height, |rgb| pipe.write_rgb_frame(rgb))?;
    pipe.finish()?;
    Ok(())
}

/// Ids are the indices the scene objects use.
fn upload(renderer: &mut GlesRenderer, show: &Show) {
    for (id, mesh) in show.meshes.iter().enumerate() {
        let vertices = mesh.vertices.iter().map(|v| Vertex { position: v.position, normal: v.normal, uv: v.uv }).collect();
        renderer.set_mesh(id as u32, Mesh { vertices, indices: mesh.indices.clone(), radius: 0.0 });
    }
    for (id, m) in show.materials.iter().enumerate() {
        let id = id as u32;
        let t = &m.texture;
        renderer.set_texture(id, Texture { width: t.width, height: t.height, rgba: t.rgba.clone() });
        renderer.set_material(id, Material { albedo: m.albedo, metallic: m.metallic, roughness: m.roughness, albedo_texture: id });
    }
    let sun = soft_sun();
    let [r, g, b] = sun.colour;
    renderer.set_light(DirectionalLight { direction: sun.direction * -1.0, color: Vec3::new(r, g, b), intensity: sun.intensity });
    let [r, g, b] = sun.ambient;
    renderer.set_ambient(AmbientLight { color: Vec3::new(r, g, b), intensity: 1.0 });
}
