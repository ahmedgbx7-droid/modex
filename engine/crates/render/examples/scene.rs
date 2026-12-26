//! Render a `.scene` file offscreen: `scene file.scene [out.ppm] [width] [height]`.
use engine_render::*;
use engine_scene::Scene;
use std::io::Write;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let input = args.next().ok_or("usage: scene file.scene [out.ppm] [width] [height]")?;
    let output = args.next().unwrap_or_else(|| "scene.ppm".into());
    let width: u32 = args.next().map_or(Ok(640), |s| s.parse())?;
    let height: u32 = args.next().map_or(Ok(360), |s| s.parse())?;
    let text = std::fs::read_to_string(&input)?;
    let scene = Scene::parse_in(&text, Path::new(&input).parent())?;
    let mut r = GlesRenderer::with_pbuffer(width, height)?;
    let world = r.upload_editable_scene(&scene);
    let camera = r.apply_editable_view(&scene, 0.0).ok_or("the scene has no camera")?;
    r.begin_frame(&camera)?;
    r.submit_scene(&world)?;
    r.end_frame()?;
    let mut rgb = vec![0; (width * height * 3) as usize];
    r.read_rgb_frame(width, height, &mut rgb)?;
    let mut file = std::fs::File::create(&output)?;
    write!(file, "P6\n{width} {height}\n255\n")?;
    file.write_all(&rgb)?;
    println!("wrote {output}");
    Ok(())
}
