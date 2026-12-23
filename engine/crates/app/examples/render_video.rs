//! `render_video <shop|cow> [out.mp4]`
//! Uses NullRenderer until the GPU renderer can draw, so the picture is a flat
//! colour: this only checks the simulation and the ffmpeg pipe.
use engine_app::{record, FfmpegCapture, Show, FPS};
use engine_render::NullRenderer;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let name = args.next().unwrap_or_else(|| "shop".into());
    let mut show = Show::by_name(&name).ok_or("unknown scene: use shop or cow")?;
    let output = args.next().unwrap_or_else(|| format!("{name}.mp4"));
    let (width, height) = (1280, 720);
    eprintln!("warning: placeholder renderer, frames are a flat colour");
    let mut pipe = FfmpegCapture { width, height, fps: FPS, output }.start()?;
    record(&mut show, &mut NullRenderer::default(), width, height, |rgb| pipe.write_rgb_frame(rgb))?;
    pipe.finish()?;
    Ok(())
}
