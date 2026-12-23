//! Runtime GLES3 symbol loading. Android does not require a link-time GLES dependency.
#[cfg(target_os="android")]
mod imp {
 use std::{ffi::{c_char,CString},mem,os::raw::{c_int,c_void}};
 type U=u32; type I=i32; type S=i32;
 const RTLD_NOW:c_int=2; const VERTEX:U=0x8B31; const FRAGMENT:U=0x8B30; const COMPILE:U=0x8B81; const LINK:U=0x8B82;
 #[link(name="dl")] extern "C" { fn dlopen(name:*const c_char,flags:c_int)->*mut c_void; fn dlsym(handle:*mut c_void,name:*const c_char)->*mut c_void; }
 type Shader=unsafe extern "C" fn(U)->U; type Source=unsafe extern "C" fn(U,S,*const *const c_char,*const I); type Compile=unsafe extern "C" fn(U); type Get=unsafe extern "C" fn(U,U,*mut I); type Program=unsafe extern "C" fn()->U; type Attach=unsafe extern "C" fn(U,U); type Link=unsafe extern "C" fn(U); type View=unsafe extern "C" fn(I,I,S,S); type ClearColor=unsafe extern "C" fn(f32,f32,f32,f32); type Clear=unsafe extern "C" fn(U); type Read=unsafe extern "C" fn(I,I,S,S,U,U,*mut c_void);
 pub struct GlApi { shader:Shader,source:Source,compile:Compile,get:Get,program:Program,attach:Attach,link:Link,view:View,clear_color:ClearColor,clear:Clear,read:Read }
 impl GlApi {
  unsafe fn sym<T:Copy>(h:*mut c_void,n:&str)->Result<T,String>{let n=CString::new(n).unwrap();let p=dlsym(h,n.as_ptr());if p.is_null(){Err(format!("missing GLES symbol {n:?}"))}else{Ok(mem::transmute_copy(&p))}}
  pub unsafe fn load()->Result<Self,String>{let n=CString::new("libGLESv3.so").unwrap();let h=dlopen(n.as_ptr(),RTLD_NOW);if h.is_null(){return Err("dlopen libGLESv3.so failed".into())}Ok(Self{shader:Self::sym(h,"glCreateShader")?,source:Self::sym(h,"glShaderSource")?,compile:Self::sym(h,"glCompileShader")?,get:Self::sym(h,"glGetShaderiv")?,program:Self::sym(h,"glCreateProgram")?,attach:Self::sym(h,"glAttachShader")?,link:Self::sym(h,"glLinkProgram")?,view:Self::sym(h,"glViewport")?,clear_color:Self::sym(h,"glClearColor")?,clear:Self::sym(h,"glClear")?,read:Self::sym(h,"glReadPixels")?})}
  pub unsafe fn compile_program(&self,vs:&str,fs:&str)->Result<u32,String>{let make=|kind,src:&str|->Result<u32,String>{let s=(self.shader)(kind);let c=CString::new(src).unwrap();let p=c.as_ptr();(self.source)(s,1,&p,std::ptr::null());(self.compile)(s);let mut ok=0;(self.get)(s,COMPILE,&mut ok);if ok==0{Err("GLES shader compilation failed".into())}else{Ok(s)}};let v=make(VERTEX,vs)?;let f=make(FRAGMENT,fs)?;let p=(self.program)();(self.attach)(p,v);(self.attach)(p,f);(self.link)(p);let mut ok=0;(self.get)(p,LINK,&mut ok);if ok==0{Err("GLES program link failed".into())}else{Ok(p)}}
  pub unsafe fn begin(&self,w:u32,h:u32){(self.view)(0,0,w as S,h as S);(self.clear_color)(0.04,0.05,0.08,1.0);(self.clear)(0x4000|0x0100);}
  pub unsafe fn read_rgb(&self,w:u32,h:u32,out:&mut [u8]){(self.read)(0,0,w as S,h as S,0x1907,0x1401,out.as_mut_ptr().cast());}
 }
}
#[cfg(not(target_os="android"))]
mod imp { pub struct GlApi; impl GlApi { pub unsafe fn load()->Result<Self,String>{Ok(Self)} pub unsafe fn compile_program(&self,_:&str,_:&str)->Result<u32,String>{Ok(1)} pub unsafe fn begin(&self,_:u32,_:u32){} pub unsafe fn read_rgb(&self,_:u32,_:u32,out:&mut [u8]){out.fill(0);} } }
pub use imp::GlApi;
