//! CPU-side RGBA8 textures.
#[derive(Clone, Debug)]
pub struct Texture { pub width:u32, pub height:u32, pub rgba:Vec<u8> }
impl Texture {
    pub fn solid(width:u32,height:u32,r:u8,g:u8,b:u8,a:u8)->Self {
        let n=(width*height) as usize; let mut rgba=Vec::with_capacity(n*4);
        for _ in 0..n { rgba.extend_from_slice(&[r,g,b,a]); }
        Self{width,height,rgba}
    }
    pub fn checker(width:u32,height:u32,cell:u32)->Self {
        let cell=cell.max(1); let mut rgba=Vec::with_capacity((width*height*4) as usize);
        for y in 0..height { for x in 0..width {
            let on=((x/cell)+(y/cell))%2==0; let c=if on {220} else {40};
            rgba.extend_from_slice(&[c,c,c,255]);
        }}
        Self{width,height,rgba}
    }
}
#[cfg(test)] mod tests { use super::*; #[test] fn solid(){ assert_eq!(Texture::solid(4,4,255,0,0,255).rgba.len(),64);} }
