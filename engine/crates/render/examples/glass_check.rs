//! Fails if an object behind glass is not visible: `glass_check file.scene out.ppm`.
//! The scene must put a red object behind a glass one at the image centre.
use engine_render::*;
use engine_scene::Scene;
use std::io::Write;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let input = args.next().ok_or("usage: glass_check file.scene out.ppm")?;
    let output = args.next().ok_or("usage: glass_check file.scene out.ppm")?;
    let (width, height) = (640u32, 360u32);
    let scene = Scene::parse(&std::fs::read_to_string(input)?)?;
    let mut r = GlesRenderer::with_pbuffer(width, height)?;
    let world = r.upload_editable_scene(&scene);
    let camera = r.apply_editable_view(&scene, 0.0).ok_or("the scene has no camera")?;
    r.begin_frame(&camera)?;
    r.submit_scene(&world)?;
    r.end_frame()?;
    let mut rgb = vec![0; (width * height * 3) as usize];
    r.read_rgb_frame(width, height, &mut rgb)?;
    let mut file = std::fs::File::create(output)?;
    write!(file, "P6\n{width} {height}\n255\n")?;
    file.write_all(&rgb)?;
    let centre = ((height / 2 * width + width / 2) * 3) as usize;
    let [red, green, blue] = [rgb[centre], rgb[centre + 1], rgb[centre + 2]];
    println!("centre pixel: {red} {green} {blue}");
    if u32::from(red) * 2 < u32::from(green) * 3 || u32::from(red) * 2 < u32::from(blue) * 3 {
        return Err("the red cube is not visible through the glass ball".into());
    }
    Ok(())
}
