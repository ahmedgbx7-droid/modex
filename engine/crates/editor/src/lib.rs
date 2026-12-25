use engine_core::{cross, Vec3};
use engine_platform::{TouchEvent, TouchPoint};
use engine_scene::{Channel, Kind, Scene};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitCamera { pub target: Vec3, pub yaw: f32, pub pitch: f32, pub distance: f32 }
impl Default for OrbitCamera { fn default() -> Self { Self { target: Vec3::ZERO, yaw: 0.0, pitch: 0.25, distance: 6.0 } } }
impl OrbitCamera {
 pub fn position(self) -> Vec3 { let cp=self.pitch.cos(); self.target+Vec3::new(self.distance*cp*self.yaw.sin(),self.distance*self.pitch.sin(),self.distance*cp*self.yaw.cos()) }
 pub fn orbit(&mut self,dx:f32,dy:f32){self.yaw+=dx*0.01;self.pitch=(self.pitch+dy*0.01).clamp(-1.5,1.5);}
 pub fn pan(&mut self,dx:f32,dy:f32){let r=Vec3::new(self.yaw.cos(),0.0,-self.yaw.sin());self.target=self.target+r*(-dx*self.distance*0.002);self.target.y+=dy*self.distance*0.002;}
 pub fn zoom(&mut self,d:f32){self.distance=(self.distance*(1.0-d*0.01)).clamp(0.25,500.0);}
}
#[derive(Clone,Copy,Debug,PartialEq)] struct TouchSlot { point:TouchPoint, previous:TouchPoint, start:TouchPoint }
#[derive(Debug)] pub struct Editor { pub scene:Scene, pub camera:OrbitCamera, pub selected:Option<usize>, pub dirty:bool, viewport:(f32,f32), slots:[Option<TouchSlot>;2] }
impl Editor {
 pub fn open(text:&str,folder:Option<&Path>)->Result<Self,String>{Ok(Self{scene:Scene::parse_in(text,folder)?,camera:OrbitCamera::default(),selected:None,dirty:false,viewport:(0.0,0.0),slots:[None,None]})}
 pub fn save_text(&mut self)->String{self.dirty=false;self.scene.to_text()}
 pub fn set_viewport(&mut self,w:f32,h:f32){self.viewport=(w.max(0.0),h.max(0.0));}
 pub fn select(&mut self,index:Option<usize>)->bool{if let Some(i)=index{if i>=self.scene.objects.len()||matches!(self.scene.objects[i].kind,Kind::Camera{..}|Kind::Light{..}){return false;}}self.selected=index;true}
 pub fn select_named(&mut self,name:&str)->bool{self.select(self.scene.objects.iter().position(|o|o.name==name))}
 pub fn move_selected(&mut self,d:Vec3)->bool{self.edit_selected(|o|o.position=o.position+d)}
 pub fn rotate_selected(&mut self,d:Vec3)->bool{self.edit_selected(|o|o.rotation=o.rotation+d)}
 pub fn scale_selected(&mut self,f:Vec3)->bool{self.edit_selected(|o|o.scale=Vec3::new((o.scale.x*f.x).max(0.001),(o.scale.y*f.y).max(0.001),(o.scale.z*f.z).max(0.001)))}
 fn edit_selected(&mut self,edit:impl FnOnce(&mut engine_scene::Object))->bool{let Some(i)=self.selected else{return false};let Some(o)=self.scene.objects.get_mut(i)else{return false};if matches!(o.kind,Kind::Camera{..}|Kind::Light{..}){return false}edit(o);self.dirty=true;true}
 pub fn pick_screen(&self,x:f32,y:f32)->Option<usize>{let(w,h)=self.viewport;if w<=0.0||h<=0.0{return None}let origin=self.camera.position();let f=(self.camera.target-origin).normalized();let r=cross(f,Vec3::new(0.0,1.0,0.0)).normalized();let u=cross(r,f).normalized();let t=(core::f32::consts::FRAC_PI_3*0.5).tan();let ray=(f+r*((x/w*2.0-1.0)*(w/h)*t)+u*((1.0-y/h*2.0)*t)).normalized();self.scene.objects.iter().enumerate().filter(|(_,o)|!matches!(o.kind,Kind::Camera{..}|Kind::Light{..})).filter_map(|(i,o)|{let d=o.position-origin;let z=d.dot(ray);if z<=0.0{return None}let radius=o.scale.x.abs().max(o.scale.y.abs()).max(o.scale.z.abs()).max(0.05);((d-ray*z).length()<=radius).then_some((z,i))}).min_by(|a,b|a.0.total_cmp(&b.0)).map(|(_,i)|i)}
 pub fn touch(&mut self,event:TouchEvent){match event{TouchEvent::Down(p)=>self.put(p),TouchEvent::Move(p)=>{if !self.slots.iter().flatten().any(|s|s.point.id==p.id){return}for s in self.slots.iter_mut().flatten(){s.previous=s.point;if s.point.id==p.id{s.point=p}}self.apply_gesture()},TouchEvent::Up(p)=>{let tap=self.slots.iter().flatten().find(|s|s.point.id==p.id).copied().filter(|s|{let dx=s.point.x-s.start.x;let dy=s.point.y-s.start.y;dx*dx+dy*dy<=144.0});self.slots.iter_mut().for_each(|s|if s.map_or(false,|v|v.point.id==p.id){*s=None});if let Some(s)=tap{self.select(self.pick_screen(s.point.x,s.point.y));}},TouchEvent::Cancel=>self.slots=[None,None]}}
 fn put(&mut self,p:TouchPoint){if let Some(s)=self.slots.iter_mut().find(|s|s.is_none()){*s=Some(TouchSlot{point:p,previous:p,start:p});}}
 fn apply_gesture(&mut self){let a:Vec<TouchSlot>=self.slots.iter().flatten().copied().collect();match a.as_slice(){[x]=>self.camera.orbit(x.point.x-x.previous.x,x.point.y-x.previous.y),[a,b]=>{let odx=a.previous.x-b.previous.x;let ody=a.previous.y-b.previous.y;let ndx=a.point.x-b.point.x;let ndy=a.point.y-b.point.y;let old=(odx*odx+ody*ody).sqrt().max(1.0);let new=(ndx*ndx+ndy*ndy).sqrt();self.camera.zoom((new-old)*0.5);let ox=(a.previous.x+b.previous.x)*0.5;let oy=(a.previous.y+b.previous.y)*0.5;let nx=(a.point.x+b.point.x)*0.5;let ny=(a.point.y+b.point.y)*0.5;self.camera.pan(nx-ox,ny-oy)},_=>{}}}
 pub fn selected_position(&self)->Option<Vec3>{self.selected.map(|i|self.scene.objects[i].value(Channel::Position,0.0))}
}
