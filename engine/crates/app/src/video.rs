use std::io::{self, Write};
use std::process::{Child, ChildStdin, Command, Stdio};

#[derive(Clone,Debug,PartialEq,Eq)]
pub struct FfmpegCapture { pub width:u32,pub height:u32,pub fps:u32,pub output:String }
impl FfmpegCapture {
 pub fn command(&self)->String { format!("ffmpeg -f rawvideo -pixel_format rgb24 -video_size {}x{} -framerate {} -i - -c:v libx264 -crf 18 -preset veryfast -pix_fmt yuv420p -movflags +faststart -y {}",self.width,self.height,self.fps,self.output) }
 pub fn start(&self)->io::Result<FfmpegPipe> {
  let mut child=Command::new("ffmpeg").args(["-f","rawvideo","-pixel_format","rgb24","-video_size",&format!("{}x{}",self.width,self.height),"-framerate",&self.fps.to_string(),"-i","-","-c:v","libx264","-crf","18","-preset","veryfast","-pix_fmt","yuv420p","-movflags","+faststart","-y",&self.output]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::inherit()).spawn()?;
  let stdin=child.stdin.take().ok_or_else(||io::Error::new(io::ErrorKind::BrokenPipe,"ffmpeg stdin unavailable"))?; Ok(FfmpegPipe{child,stdin,width:self.width,height:self.height})
 }
}
pub struct FfmpegPipe { child:Child, stdin:ChildStdin, width:u32, height:u32 }
impl FfmpegPipe { pub fn write_rgb_frame(&mut self,rgb:&[u8])->io::Result<()> { let expected=self.width as usize*self.height as usize*3; if rgb.len()!=expected { return Err(io::Error::new(io::ErrorKind::InvalidInput,format!("RGB frame is {}, expected {}",rgb.len(),expected))); } self.stdin.write_all(rgb) } pub fn finish(mut self)->io::Result<()> { self.stdin.flush()?; drop(self.stdin); let status=self.child.wait()?; if status.success(){Ok(())}else{Err(io::Error::new(io::ErrorKind::Other,format!("ffmpeg exited with {}",status)))} } }
