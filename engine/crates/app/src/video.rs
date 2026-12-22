//! Video capture boundary. The host owns the ffmpeg process and feeds raw RGB frames.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FfmpegCapture { pub width:u32, pub height:u32, pub fps:u32, pub output:String }
impl FfmpegCapture {
    pub fn command(&self) -> String { format!("ffmpeg -f rawvideo -pixel_format rgb24 -video_size {}x{} -framerate {} -i - -pix_fmt yuv420p -y {}", self.width,self.height,self.fps,self.output) }
}
