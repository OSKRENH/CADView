#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem="windows")]
use eframe::egui::{self,Color32,Vec2,Pos2,Rect,Sense,TextureHandle,TextureOptions,ColorImage};
use resvg::{usvg,tiny_skia};
use std::{path::{Path,PathBuf},fs,thread,sync::mpsc,collections::BTreeSet};
fn load(path:&Path)->Result<String,String>{
 if fs::metadata(path).map_err(|e|e.to_string())?.len()>256*1024*1024{return Err("Файл больше 256 МБ".into())}
 let doc=cadkit::open(path).map_err(|e|e.to_string())?;
 cadkit::to_svg(&doc,&cadkit::SvgOptions::new()).map_err(|e|e.to_string())
}
fn layers(svg:&str)->Vec<String>{
 let Ok(doc)=roxmltree::Document::parse(svg) else{return vec![]};
 doc.descendants().filter_map(|n|n.attribute("data-layer").map(str::to_string)).collect::<BTreeSet<_>>().into_iter().collect()
}
fn filtered(svg:&str,hidden:&BTreeSet<String>)->String{
 if hidden.is_empty(){return svg.to_string()}
 let Ok(doc)=roxmltree::Document::parse(svg) else{return svg.to_string()};
 let mut ranges=vec![];
 for n in doc.descendants().filter(|n|n.is_element()){
  if n.attribute("data-layer").is_some_and(|x|hidden.contains(x))&&!n.ancestors().skip(1).any(|a|a.attribute("data-layer").is_some_and(|x|hidden.contains(x))){ranges.push(n.range());}
 }
 let mut result=svg.to_string();for r in ranges.into_iter().rev(){result.replace_range(r,"");}result
}
fn raster(svg:&str,edge:u32,white:bool)->Result<tiny_skia::Pixmap,String>{
 let mut opt=usvg::Options::default();opt.fontdb_mut().load_system_fonts();opt.image_href_resolver.resolve_string=Box::new(|_,_|None);
 let tree=usvg::Tree::from_str(svg,&opt).map_err(|e|e.to_string())?;
 let size=tree.size();let s=edge as f32/size.width().max(size.height());
 let w=(size.width()*s).ceil().max(1.) as u32;let h=(size.height()*s).ceil().max(1.) as u32;
 let mut pix=tiny_skia::Pixmap::new(w,h).ok_or("Слишком большой чертёж")?;
 if white{pix.fill(tiny_skia::Color::WHITE);}
 resvg::render(&tree,tiny_skia::Transform::from_scale(s,s),&mut pix.as_mut());Ok(pix)
}
struct Drawing{path:PathBuf,svg:Option<String>,names:Vec<String>,hidden:BTreeSet<String>,texture:Option<TextureHandle>,rx:Option<mpsc::Receiver<Result<String,String>>>,error:String,zoom:f32,pan:Vec2,fit:bool}
impl Drawing{
 fn new(path:PathBuf,ctx:&egui::Context)->Self{let p=path.clone();let ctx=ctx.clone();let(tx,rx)=mpsc::channel();thread::spawn(move||{let _=tx.send(load(&p));ctx.request_repaint();});Self{path,svg:None,names:vec![],hidden:BTreeSet::new(),texture:None,rx:Some(rx),error:String::new(),zoom:1.,pan:Vec2::ZERO,fit:true}}
 fn refresh(&mut self,ctx:&egui::Context){if let Some(svg)=&self.svg{match raster(&filtered(svg,&self.hidden),4096,true){Ok(p)=>{let i=ColorImage::from_rgba_premultiplied([p.width() as usize,p.height() as usize],p.data());self.texture=Some(ctx.load_texture(self.path.to_string_lossy(),i,TextureOptions::LINEAR));self.error.clear();},Err(e)=>self.error=e}}}
}
#[derive(Default)]struct App{tabs:Vec<Drawing>,active:usize,status:String,layers:bool}
impl App{
 fn add(&mut self,p:PathBuf,ctx:&egui::Context){if let Some(i)=self.tabs.iter().position(|t|t.path==p){self.active=i;return}if self.tabs.len()>=12{self.status="До 12 вкладок".into();return}if !p.extension().and_then(|x|x.to_str()).is_some_and(|s|["dwg","dxf"].contains(&s.to_ascii_lowercase().as_str())){self.status="Выберите DWG или DXF".into();return}self.tabs.push(Drawing::new(p,ctx));self.active=self.tabs.len()-1;}
 fn pick(&mut self,ctx:&egui::Context){if let Some(ps)=rfd::FileDialog::new().add_filter("Чертежи CAD",&["dwg","dxf"]).pick_files(){for p in ps{self.add(p,ctx);}}}
 fn close(&mut self,i:usize){if i<self.tabs.len(){self.tabs.remove(i);if i<self.active{self.active-=1;}self.active=self.active.min(self.tabs.len().saturating_sub(1));}}
 fn export(&mut self,fmt:&str){let Some(t)=self.tabs.get(self.active) else{return};let Some(svg)=&t.svg else{return};let name=t.path.file_stem().unwrap_or_default().to_string_lossy();let Some(p)=rfd::FileDialog::new().add_filter(fmt,&[fmt]).set_file_name(format!("{name}.{fmt}")).save_file() else{return};
  let p=p.with_extension(fmt);let svg=filtered(svg,&t.hidden);
  let result=(||->Result<(),String>{if fmt=="svg"{fs::write(&p,svg).map_err(|e|e.to_string())?;}else{let pix=raster(&svg,4096,true)?;if fmt=="png"{pix.save_png(&p).map_err(|e|e.to_string())?;}else{let rgba=image::RgbaImage::from_raw(pix.width(),pix.height(),pix.data().to_vec()).ok_or("Ошибка изображения")?;let rgb=image::DynamicImage::ImageRgba8(rgba).into_rgb8();rgb.save_with_format(&p,image::ImageFormat::Jpeg).map_err(|e|e.to_string())?;}}Ok(())})();self.status=match result{Ok(())=>format!("Сохранено: {}",p.display()),Err(e)=>e};
 }
}
impl eframe::App for App{
 fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame){
 for t in &mut self.tabs{if let Some(r)=t.rx.as_ref().and_then(|r|r.try_recv().ok()){t.rx=None;match r{Ok(s)=>{t.names=layers(&s);t.svg=Some(s);t.refresh(ctx);},Err(e)=>t.error=e}}}
 for p in ctx.input(|i|i.raw.dropped_files.iter().filter_map(|f|f.path.clone()).collect::<Vec<_>>()){self.add(p,ctx);}
 if ctx.input(|i|i.modifiers.ctrl&&i.key_pressed(egui::Key::O)){self.pick(ctx);}
 if ctx.input(|i|i.modifiers.ctrl&&i.key_pressed(egui::Key::W)){self.close(self.active);}
 if ctx.input(|i|i.modifiers.ctrl&&i.key_pressed(egui::Key::Tab))&&!self.tabs.is_empty(){self.active=(self.active+1)%self.tabs.len();}
 let mut export=None;
 egui::TopBottomPanel::top("tools").show(ctx,|ui|{ui.horizontal(|ui|{
 ui.strong("CADView");if ui.button("Открыть…").clicked(){self.pick(ctx);}ui.menu_button("Экспорт",|ui|{for f in ["svg","png","jpg"]{if ui.button(f.to_uppercase()).clicked(){export=Some(f);ui.close_menu();}}});ui.toggle_value(&mut self.layers,"Слои");if let Some(t)=self.tabs.get_mut(self.active){if ui.button("−").clicked(){t.fit=false;t.zoom*=0.8;}ui.label(format!("{:.0}%",t.zoom*100.));if ui.button("+").clicked(){t.fit=false;t.zoom*=1.25;}if ui.button("Вписать").clicked(){t.fit=true;t.pan=Vec2::ZERO;}}
 });});
 if let Some(fmt)=export{self.export(fmt);}
 let mut close=None;
 egui::TopBottomPanel::top("tabs").show(ctx,|ui|{egui::ScrollArea::horizontal().show(ui,|ui|{ui.horizontal(|ui|{for(i,t)in self.tabs.iter().enumerate(){if ui.selectable_label(i==self.active,t.path.file_name().unwrap_or_default().to_string_lossy()).clicked(){self.active=i;}if ui.small_button("×").clicked(){close=Some(i);}ui.separator();}});});});
 if let Some(i)=close{self.close(i);}
 if self.layers{egui::SidePanel::left("layers").resizable(true).default_width(210.).show(ctx,|ui|{ui.heading("Слои");if let Some(t)=self.tabs.get_mut(self.active){let mut changed=false;if ui.button("Показать все").clicked(){t.hidden.clear();changed=true;}egui::ScrollArea::vertical().show(ui,|ui|{for name in &t.names{let mut visible=!t.hidden.contains(name);if ui.checkbox(&mut visible,name).changed(){if visible{t.hidden.remove(name);}else{t.hidden.insert(name.clone());}changed=true;}}});if changed{t.refresh(ctx);}}});}
 egui::TopBottomPanel::bottom("status").show(ctx,|ui|{ui.label(if self.status.is_empty(){"Колесо — масштаб · Перетаскивание — панорама · F — вписать"}else{&self.status});});
 egui::CentralPanel::default().frame(egui::Frame::NONE.fill(Color32::from_gray(28))).show(ctx,|ui|{let(r,response)=ui.allocate_exact_size(ui.available_size(),Sense::click_and_drag());let painter=ui.painter_at(r);if let Some(t)=self.tabs.get_mut(self.active){
 if let Some(tex)=t.texture.clone(){let size=tex.size_vec2();if response.double_clicked()||ctx.input(|i|i.key_pressed(egui::Key::F)){t.fit=true;t.pan=Vec2::ZERO;}if t.fit{t.zoom=((r.width()-30.).max(1.)/size.x).min((r.height()-30.).max(1.)/size.y);}if response.dragged(){t.fit=false;t.pan+=response.drag_delta();}if response.hovered(){let delta=ctx.input(|i|i.raw_scroll_delta.y);if delta!=0.{let old=t.zoom;t.fit=false;t.zoom=(t.zoom*(delta*0.0025).exp()).clamp(0.001,32.);let pos=ctx.input(|i|i.pointer.hover_pos()).unwrap_or(r.center());t.pan+=(pos-r.center()-t.pan)*(1.-t.zoom/old);}}
 let area=Rect::from_center_size(r.center()+t.pan,size*t.zoom);painter.image(tex.id(),area,Rect::from_min_max(Pos2::ZERO,Pos2::new(1.,1.)),Color32::WHITE);
 }else{painter.text(r.center(),egui::Align2::CENTER_CENTER,if t.error.is_empty(){"Чтение чертежа…"}else{&t.error},egui::FontId::proportional(18.),Color32::LIGHT_GRAY);}
 }else{painter.text(r.center(),egui::Align2::CENTER_CENTER,"DWG / DXF\nПеретащите чертёж или нажмите Ctrl+O",egui::FontId::proportional(22.),Color32::LIGHT_GRAY);}});
 }
}
fn main()->eframe::Result<()>{eframe::run_native("CADView",eframe::NativeOptions{viewport:egui::ViewportBuilder::default().with_inner_size([1100.,760.]).with_min_inner_size([700.,400.]),..Default::default()},Box::new(|cc|{cc.egui_ctx.set_visuals(egui::Visuals::dark());if let Some(w)=std::env::var_os("WINDIR"){if let Ok(bytes)=fs::read(PathBuf::from(w).join("Fonts/segoeui.ttf")){let mut fonts=egui::FontDefinitions::default();fonts.font_data.insert("segoe".into(),egui::FontData::from_owned(bytes).into());fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0,"segoe".into());cc.egui_ctx.set_fonts(fonts);}}let mut app=App{layers:true,..Default::default()};for p in std::env::args_os().skip(1){app.add(p.into(),&cc.egui_ctx);}Ok(Box::new(app))}))}
#[cfg(test)]mod tests{use super::*;#[test]fn dxf_to_svg(){let d=tempfile::tempdir().unwrap();let p=d.path().join("test.dxf");fs::write(&p,include_str!("../fixtures/example.dxf")).unwrap();let svg=load(&p).unwrap();assert!(svg.contains("<svg"));assert!(raster(&svg,800,true).is_ok());}}
