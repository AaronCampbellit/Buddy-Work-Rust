use super::{bitmap::Bitmap,platform};
#[path="markup_controls.rs"] mod controls;
use controls::{EditorChrome,Overlay};
use windows_sys::Win32::UI::Controls::{BeginBufferedPaint, BufferedPaintInit, BufferedPaintUnInit, EndBufferedPaint, BPBF_COMPATIBLEBITMAP};
use serde::{Serialize,Deserialize};
use std::{rc::Rc,cell::RefCell,path::{Path,PathBuf},ptr::{null,null_mut},sync::mpsc};
use windows_sys::Win32::{Foundation::*,Graphics::Gdi::*,System::LibraryLoader::GetModuleHandleW,UI::{WindowsAndMessaging::*,Input::KeyboardAndMouse::{SetCapture,ReleaseCapture,GetKeyState,VK_CONTROL,VK_SHIFT,VK_DELETE}}};

#[derive(Clone,Copy,Debug,Serialize,Deserialize,PartialEq,Eq)]struct Point{i:i32,j:i32}
#[derive(Clone,Copy,Serialize,Deserialize,PartialEq,Eq)]enum Tool{Select,Pen,Arrow,Rectangle,Ellipse,Text,Highlight,Redact,FuzzyRedact,Number,Crop}
#[derive(Clone,Serialize,Deserialize)]struct Mark {tool:Tool,points:Vec<Point>,text:String,ink:[u8;3],width:i32,#[serde(default="full_opacity")] opacity:u32,#[serde(default)] font_size:i32}
fn full_opacity()->u32{100}
impl Mark{fn radius(&self)->i32{if self.font_size==0{12+self.width}else{(self.font_size*3/4).max(14)}}
fn text_size(&self)->i32{if self.font_size>0{self.font_size}else{self.width*3+12}}}
#[derive(Clone,Default,Serialize,Deserialize)]struct Document {marks:Vec<Mark>,crop:Option<[i32;4]>}
fn rect(a:Point,b:Point)->[i32;4]{[a.i.min(b.i),a.j.min(b.j),a.i.max(b.i),a.j.max(b.j)]}
fn bounds(m:&Mark)->[i32;4]{
    let p=m.points.first().copied().unwrap_or(Point{i:0,j:0});
    let mut b=[p.i,p.j,p.i,p.j];
    for p in &m.points {b[0]=b[0].min(p.i);b[1]=b[1].min(p.j);b[2]=b[2].max(p.i);b[3]=b[3].max(p.j);}
    if m.tool==Tool::Text {
        let (width,height)=text_extent(&m.text,m.text_size());
        b[2]=b[0]+width-1;
        b[3]=b[1]+height-1;
    }
    if m.tool==Tool::Number {let d=m.radius();b=[p.i-d,p.j-d,p.i+d,p.j+d];}b
}
#[derive(Clone,Copy)]
enum Handle{Corner{west:bool,north:bool},Endpoint(usize)}
fn handles(m:&Mark)->Vec<(Handle,Point)>{
    let [l,t,r,b]=bounds(m);
    let mut handles=Vec::new();
    if m.tool==Tool::Arrow {handles.extend([0,m.points.len()-1].map(|i|(Handle::Endpoint(i),m.points[i])));}
    for (west,x) in [(true,l),(false,r)]{for (north,y) in [(true,t),(false,b)]{
        handles.push((Handle::Corner{west,north},Point{i:x,j:y}));
    }}
    handles
}
fn transform(mark:&mut Mark,handle:Option<Handle>,delta:Point,limits:[i32;4]){
    let [l,t,r,b]=bounds(mark);
    let clamp=|p:Point|Point{i:p.i.clamp(limits[0],limits[2]),j:p.j.clamp(limits[1],limits[3])};
    match handle{
        Some(Handle::Endpoint(i))=>{let pt=mark.points[i];mark.points[i]=clamp(Point{i:pt.i+delta.i,j:pt.j+delta.j});}
        Some(Handle::Corner{west,north})=>{
            let (ax,ay)=(if west{r}else{l},if north{b}else{t});
            let end=clamp(Point{i:(if west{l}else{r})+delta.i,j:(if north{t}else{b})+delta.j});
            let mut sx=(if west{ax-end.i}else{end.i-ax}).max(1)as f64/(r-l).max(1)as f64;
            let mut sy=(if north{ay-end.j}else{end.j-ay}).max(1)as f64/(b-t).max(1)as f64;
            if mark.tool==Tool::Text {
                let factor=if (sx-1.).abs()>(sy-1.).abs(){sx}else{sy};
                let size=(mark.text_size() as f64*factor).round() as i32;
                let available=(if west{ax-limits[0]}else{limits[2]-ax},if north{ay-limits[1]}else{limits[3]-ay});
                if let Some((size,w,h))=fit_text(&mark.text,size,available.0+1,available.1+1){
                    mark.font_size=size;
                    mark.points.fill(Point{i:if west{ax-w+1}else{ax},j:if north{ay-h+1}else{ay}});
                }
                return
            }
            if mark.tool==Tool::Number{
                let old=mark.text_size();mark.font_size=((old as f64*(sx+sy)/2.).round()as i32).clamp(10,96);
                sx=mark.font_size as f64/old as f64;sy=sx;
            }
            for pt in &mut mark.points{
                *pt=clamp(Point{i:ax+((pt.i-ax)as f64*sx).round()as i32,j:ay+((pt.j-ay)as f64*sy).round()as i32});
            }
        }
        None=>{
            let (dx,dy)=(delta.i.clamp((limits[0]-l).min(0),(limits[2]-r).max(0)),delta.j.clamp((limits[1]-t).min(0),(limits[3]-b).max(0)));
            for pt in &mut mark.points{*pt=clamp(Point{i:pt.i+dx,j:pt.j+dy});}
        }
    }
}
fn blend(pixel:&mut [u8],ink:[u8;3],opacity:u32){
    let dest_alpha=u32::from(pixel[3])*(255-opacity);
    let alpha=opacity*255+dest_alpha;
    if alpha!=0{for c in 0..3{
        pixel[c]=((u32::from(ink[c])*opacity*255+u32::from(pixel[c])*dest_alpha+alpha/2)/alpha)as u8;
    }}
    pixel[3]=((alpha+127)/255)as u8;
}
fn paint(b:&mut Bitmap,p:Point,r:i32,ink:[u8;3],opacity:u32) {
    let r=r.max(0);let x0=(p.i-r).max(0);let y0=(p.j-r).max(0);
    for y in y0..=(p.j+r).min(b.height as i32-1) {for x in x0..=(p.i+r).min(b.width as i32-1) {
        if (x-p.i)*(x-p.i)+(y-p.j)*(y-p.j)>r*r {continue;}
        let off=(y as usize*b.width+x as usize)*4;
        blend(&mut b.pixels[off..off+4],ink,opacity);
    }}
}
fn line(b:&mut Bitmap,a:Point,z:Point,width:i32,ink:[u8;3],alpha:u32){
    let (mut x,mut y)=(a.i,a.j);
    let dx=(z.i-x).abs();let sx=if x<z.i{1}else{-1};let dy=-(z.j-y).abs();let sy=if y<z.j{1}else{-1};let mut err=dx+dy;
    loop {paint(b,Point{i:x,j:y},width/2,ink,alpha);if x==z.i&&y==z.j{break;}let twice=2*err;if twice>=dy{err+=dy;x+=sx;}if twice<=dx{err+=dx;y+=sy;}}
}
fn composite_for_display(b:&mut Bitmap){
    for p in b.pixels.chunks_exact_mut(4){
        let alpha=u32::from(p[3]);
        if alpha!=255{for (c,bg) in [26,22,17].into_iter().enumerate(){
            p[c]=((u32::from(p[c])*alpha+bg*(255-alpha)+127)/255)as u8;
        }p[3]=255;}
    }
}
fn info(b:&Bitmap)->BITMAPINFO{
    let mut i=BITMAPINFO::default();i.bmiHeader.biSize=40;i.bmiHeader.biWidth=b.width as i32;i.bmiHeader.biHeight=-(b.height as i32);i.bmiHeader.biPlanes=1;i.bmiHeader.biBitCount=32;i
}
unsafe fn label_font(height:i32)->HFONT{
    CreateFontW(-height,0,0,0,600,0,0,0,DEFAULT_CHARSET as u32,0,0,ANTIALIASED_QUALITY as u32,0,platform::wide("Segoe UI").as_ptr())
}
// Use the same font and line origins as the exported bitmap, including wide glyphs.
fn text_extent(value:&str,height:i32)->(i32,i32){unsafe{
    let dc=CreateCompatibleDC(null_mut());
    let font=label_font(height);
    let previous=SelectObject(dc,font);
    let (mut width,mut bottom)=(1,height);
    for (row,line) in value.lines().enumerate(){
        let text=platform::wide(line);
        let mut extent=SIZE::default();
        GetTextExtentPoint32W(dc,text.as_ptr(),text.len() as i32-1,&mut extent);
        width=width.max(extent.cx+1);
        bottom=bottom.max(row as i32*height*5/4+extent.cy);
    }
    SelectObject(dc,previous);DeleteObject(font);DeleteDC(dc);
    (width,bottom)
}}
fn fit_text(text:&str,size:i32,width:i32,height:i32)->Option<(i32,i32,i32)>{
    let (mut lo,mut hi)=(10,size.clamp(10,96));
    let mut best=None;
    while lo<=hi{
        let candidate=if best.is_none() && hi==size{hi}else{(lo+hi)/2};
        let (w,h)=text_extent(text,candidate);
        if w<=width && h<=height {best=Some((candidate,w,h));lo=candidate+1;}
        else{hi=candidate-1;}
    }
    best
}
fn label(b:&mut Bitmap,at:Point,s:&str,height:i32,ink:[u8;3],alpha:u32){unsafe{
    let dc=CreateCompatibleDC(null_mut());if dc.is_null(){return;}
    let font=label_font(height);
    let oldfont=SelectObject(dc,font);
    SetTextColor(dc,0xffffff);SetBkColor(dc,0);SetBkMode(dc,OPAQUE as i32);
    for (row,line) in s.lines().enumerate(){
        let text=platform::wide(line);let len=text.len()as i32-1;
        let mut extent=SIZE::default();
        if len==0||GetTextExtentPoint32W(dc,text.as_ptr(),len,&mut extent)==0{continue;}
        let top=at.j+row as i32*height*5/4;
        let w=(extent.cx+1).min(b.width as i32-at.i);let h=extent.cy.min(b.height as i32-top);
        if w<=0||h<=0||top+h<=0||at.i+w<=0{continue;}
        let mut format=info(b);format.bmiHeader.biWidth=w;format.bmiHeader.biHeight=-h;
        let mut raw=null_mut();let mask=CreateDIBSection(dc,&format,DIB_RGB_COLORS,&mut raw,null_mut(),0);
        if mask.is_null(){continue;}
        let previous=SelectObject(dc,mask);PatBlt(dc,0,0,w,h,BLACKNESS);
        TextOutW(dc,0,0,text.as_ptr(),len);GdiFlush();
        let pixels=std::slice::from_raw_parts(raw.cast::<u8>(),w as usize*h as usize*4);
        for y in (-top).max(0)..h{for x in (-at.i).max(0)..w{
            let coverage=u32::from(pixels[((y*w+x)*4)as usize]);
            if coverage>0{let off=((top+y)as usize*b.width+(at.i+x)as usize)*4;blend(&mut b.pixels[off..off+4],ink,alpha*coverage/255);}
        }}
        SelectObject(dc,previous);DeleteObject(mask);
    }
    SelectObject(dc,oldfont);DeleteObject(font);DeleteDC(dc);
}}
fn colorref(bgr:[u8;3])->u32{bgr[2] as u32|((bgr[1] as u32)<<8)|((bgr[0] as u32)<<16)}
// Downsample in premultiplied alpha, then interpolate the small blurred image
// into the selection. Scratch space scales with the mosaic, not the photo.
fn fuzzy_redact(out:&mut Bitmap,[l,t,r,b]:[i32;4],strength:i32){
    let (width,height)=((r-l+1)as usize,(b-t+1)as usize);
    let block=((strength*5+1)/2).max(8)as usize;
    let (cols,rows)=(width.div_ceil(block),height.div_ceil(block));
    let mosaic=image::RgbaImage::from_fn(cols as u32,rows as u32,|x,y|{
        let (x,y)=(x as usize,y as usize);
        let xs=x*width/cols..(x+1)*width/cols;let ys=y*height/rows..(y+1)*height/rows;
        let count=(xs.len()*ys.len())as u32;let mut sum=[0u32;4];
        for row in ys{for col in xs.clone(){
            let i=((t as usize+row)*out.width+l as usize+col)*4;
            let alpha=u32::from(out.pixels[i+3]);sum[3]+=alpha;
            for c in 0..3{sum[c]+=(u32::from(out.pixels[i+c])*alpha+127)/255;}
        }}
        image::Rgba(sum.map(|n|((n+count/2)/count)as u8))
    });
    let smooth=image::imageops::blur(&mosaic,(strength as f32*0.7).max(2.)/block as f32);
    let weights=|position:usize,total:usize,cells:usize|{
        let pos=((position as f64+0.5)*cells as f64/total as f64-0.5).clamp(0.,(cells-1)as f64);
        let left=pos.floor()as u32;(left,(left+1).min(cells as u32-1),((pos.fract()*256.).round()as u32))
    };

    for y in 0..height{
        let (y0,y1,wy)=weights(y,height,rows);
        for x in 0..width{
            let (x0,x1,wx)=weights(x,width,cols);
            let a=smooth.get_pixel(x0,y0);let b=smooth.get_pixel(x1,y0);
            let c=smooth.get_pixel(x0,y1);let d=smooth.get_pixel(x1,y1);
            let sample=|ch:usize|((u32::from(a[ch])*(256-wx)+u32::from(b[ch])*wx)*(256-wy)
                +(u32::from(c[ch])*(256-wx)+u32::from(d[ch])*wx)*wy+32768)/65536;
            let alpha=sample(3);if alpha==0{continue;}
            let color=[0,1,2].map(|ch|((sample(ch)*255+alpha/2)/alpha).min(255)as u8);
            let i=((t as usize+y)*out.width+l as usize+x)*4;
            blend(&mut out.pixels[i..i+4],color,alpha);
        }
    }
}
fn draw_mark(out:&mut Bitmap,m:&Mark){
    // Stroke each pixel once at the requested opacity, including overlapping pen segments.
    if m.opacity<100&&matches!(m.tool,Tool::Pen|Tool::Rectangle|Tool::Ellipse|Tool::Arrow){
        let [l,t,r,b]=bounds(m);let pad=if m.tool==Tool::Arrow{(4*m.width).max(12)+m.width}else{m.width};
        let x=(l-pad).max(0);let y=(t-pad).max(0);
        let w=(r+pad+1).min(out.width as i32)-x;let h=(b+pad+1).min(out.height as i32)-y;
        if w<=0||h<=0{return;}
        let mut mask=Bitmap{width:w as usize,height:h as usize,pixels:vec![0;w as usize*h as usize*4]};
        let mut opaque=m.clone();opaque.opacity=100;
        for p in &mut opaque.points{p.i-=x;p.j-=y;}
        draw_opaque_or_filled_mark(&mut mask,&opaque);
        for row in 0..mask.height{for col in 0..mask.width{
            if mask.pixels[(row*mask.width+col)*4+3]!=0{
                let off=((row+y as usize)*out.width+col+x as usize)*4;
                blend(&mut out.pixels[off..off+4],m.ink,m.opacity*255/100);
            }
        }}
    }else{draw_opaque_or_filled_mark(out,m);}
}
fn draw_opaque_or_filled_mark(out:&mut Bitmap,m:&Mark){
    let Some(&a)=m.points.first()else{return};let z=*m.points.last().unwrap();let r=rect(a,z);let alpha=m.opacity.min(100)*255/100;
    match m.tool{
        Tool::Pen=>{paint(out,a,m.width/2,m.ink,alpha);for s in m.points.windows(2){line(out,s[0],s[1],m.width,m.ink,alpha);}}
        Tool::Arrow=>{line(out,a,z,m.width,m.ink,alpha);let angle=((z.j-a.j) as f64).atan2((z.i-a.i) as f64);let len=(4*m.width).max(12)as f64;for rad in [-std::f64::consts::FRAC_PI_6,std::f64::consts::FRAC_PI_6]{let tip=Point{i:(z.i as f64-len*(angle+rad).cos()) as i32,j:(z.j as f64-len*(angle+rad).sin())as i32};line(out,z,tip,m.width,m.ink,alpha);}}
        Tool::Rectangle=>{let corners=[a,Point{i:z.i,j:a.j},z,Point{i:a.i,j:z.j},a];for s in corners.windows(2){line(out,s[0],s[1],m.width,m.ink,alpha);}}
        Tool::Ellipse=>{let rx=(r[2]-r[0])as f64/2.;let ry=(r[3]-r[1])as f64/2.;let count=((rx+ry)*3.).clamp(12.,4096.) as usize;let mut prev=None;
            for n in 0..=count{let f=n as f64/count as f64*std::f64::consts::TAU;let pt=Point{i:(r[0]as f64+rx+rx*f.cos())as i32,j:(r[1]as f64+ry+ry*f.sin())as i32};if let Some(prev)=prev{line(out,prev,pt,m.width,m.ink,alpha);}prev=Some(pt);}}
        Tool::Highlight=>{for y in r[1]..=r[3]{for x in r[0]..=r[2]{paint(out,Point{i:x,j:y},0,m.ink,30*alpha/100);}}}
        Tool::FuzzyRedact=>fuzzy_redact(out,r,m.width),
        Tool::Redact=>{let cell=(m.width*2+5)as usize;for by in (r[1]..=r[3]).step_by(cell){for bx in (r[0]..=r[2]).step_by(cell){let mut sum=[0u32;3];let mut count=0;
            let xmax=(bx+cell as i32-1).min(r[2]);let ymax=(by+cell as i32-1).min(r[3]);
            for y in by..=ymax{for x in bx..=xmax{let o=(y as usize*out.width+x as usize)*4;for c in 0..3{sum[c]+=out.pixels[o+c]as u32;}count+=1;}}
            for y in by..=ymax{for x in bx..=xmax{paint(out,Point{i:x,j:y},0,sum.map(|v|(v/count)as u8),alpha);}}
        }}}
        Tool::Text=>label(out,a,&m.text,m.text_size(),m.ink,alpha),
        Tool::Number=>{let radius=m.radius();paint(out,a,radius,m.ink,alpha);let size=radius.max(14);label(out,Point{i:a.i-size*m.text.len()as i32/4,j:a.j-size/2},&m.text,size,[255;3],alpha);}
        _=>{}
    }
}
fn flatten(original:&Bitmap,doc:&Document)->Bitmap{
    let mut out=original.clone();
    for m in &doc.marks{draw_mark(&mut out,m);}
    if let Some([x,y,r,b])=doc.crop {
        let (x,y,r,b)=(x as usize,y as usize,r as usize,b as usize);
        let mut pixels=Vec::with_capacity((r-x+1)*(b-y+1)*4);
        for row in y..=b{pixels.extend_from_slice(&out.pixels[(row*out.width+x)*4..(row*out.width+r+1)*4]);}
        return Bitmap{width:r-x+1,height:b-y+1,pixels};
    }
    out
}

fn valid(doc:&Document,b:&Bitmap)->bool{
    let valid=|p:Point|p.i>=0&&p.j>=0&&(p.i as usize)<b.width&&(p.j as usize)<b.height;
    doc.marks.len()<=500&&doc.marks.iter().all(|m|(1..=24).contains(&m.width)&&(10..=100).contains(&m.opacity)&&(m.font_size==0||(10..=96).contains(&m.font_size))&&!m.points.is_empty()&&m.points.len()<=10_000&&m.points.iter().all(|p|valid(*p))&&m.text.chars().count()<=2048)
    &&doc.crop.is_none_or(|[l,t,r,b]|l<=r&&t<=b&&valid(Point{i:l,j:t})&&valid(Point{i:r,j:b}))
}
struct Editor{
    chrome:EditorChrome,
    revision:u64,
    pending:Option<(u64,bool,mpsc::Receiver<Result<crate::devices::Scan,String>>)>,
    words:Option<crate::devices::Scan>,
    text_selection:Option<(usize,usize)>,selecting_text:bool,zoom:f64,pan:(i32,i32),panning:Option<(i32,i32)> ,
    original:Bitmap,shown:Bitmap,doc:Document,file:PathBuf,undo:Vec<Document>,redo:Vec<Document>,
    handle:Option<Handle>,matte:Option<Bitmap>,crop_shade:Option<Bitmap>,tool:Tool,ink:[u8;3],width:i32,drag:Vec<Point>,selected:Option<usize>,original_mode:bool,edit:HWND,
}
impl Editor{
    fn clear_drag(&mut self){
        self.drag.clear();self.handle=None;self.crop_shade=None;
    }
    fn notify_saved(&self){
        if self.chrome.overlay.owner!=0{unsafe{PostMessageW(self.chrome.overlay.owner as HWND,super::MARKUP_CHANGED,0,0);}}
    }
    fn edited(&mut self) {
        self.revision=self.revision.wrapping_add(1);
        self.words=None;self.text_selection=None;self.selecting_text=false;
    }
    fn apply(&mut self,next:Document)->Result<(),String>{
        if !valid(&next,&self.original){return Err("Annotation limit or image boundary reached.".into());}
        let data=serde_json::to_vec(&next).map_err(|e|e.to_string())?;
        if data.len()>3*1024*1024{return Err("Markup document is too large.".into());}
        crate::storage::write_protected(&self.file,&data)?;
        if self.undo.len()>=24{self.undo.remove(0);}self.undo.push(self.doc.clone());self.redo.clear();self.doc=next;
        self.notify_saved();self.edited();self.shown=flatten(&self.original,&self.doc);self.original_mode=false;self.refresh_matte();Ok(())
    }
    fn history(&mut self,undo:bool)->Result<(),String>{
        let stack=if undo{&mut self.undo}else{&mut self.redo};let Some(previous)=stack.last()else{return Ok(())};
        let bytes=serde_json::to_vec(previous).map_err(|e|e.to_string())?;crate::storage::write_protected(&self.file,&bytes)?;
        let next=stack.pop().unwrap();let other=if undo{&mut self.redo}else{&mut self.undo};other.push(std::mem::replace(&mut self.doc,next));self.notify_saved();self.edited();self.shown=flatten(&self.original,&self.doc);self.original_mode=false;self.selected=None;self.refresh_matte();Ok(())
    }
    fn preview(&self,doc:&Document)->Bitmap{
        let mut image=if doc.marks.len()>self.doc.marks.len(){
            let mut image=self.shown.clone();
            let mut mark=doc.marks.last().unwrap().clone();
            if let Some([left,top,_,_])=doc.crop{for p in &mut mark.points{p.i-=left;p.j-=top;}}
            draw_mark(&mut image,&mark);image
        }else{flatten(&self.original,doc)};
        if self.matte.is_some(){composite_for_display(&mut image);}
        image
    }
    fn refresh_matte(&mut self){
        self.matte=if self.view().pixels.chunks_exact(4).any(|p|p[3]!=255){
            let mut bitmap=self.view().clone();composite_for_display(&mut bitmap);Some(bitmap)
        }else{None};
    }
    fn view(&self)->&Bitmap{if self.original_mode{&self.original}else{&self.shown}}
    fn layout(&self,hwnd:HWND)->(i32,i32,i32,i32){
        let mut r=RECT::default();unsafe{GetClientRect(hwnd,&mut r)};let b=self.view();
        let stage=self.chrome.stage(r);let pw=stage.right-stage.left;let ph=stage.bottom-stage.top;
        let scale=(pw.max(1)as f64/b.width as f64).min(ph.max(1)as f64/b.height as f64);
        let scale=scale*self.zoom;
        let (w,h)=((b.width as f64*scale).max(1.) as i32,(b.height as f64*scale).max(1.) as i32);
        (stage.left+self.pan.0.clamp((pw-w).min(0),0),stage.top+self.pan.1.clamp((ph-h).min(0),0),w,h)
    }
    fn clamp_pan(&mut self,h:HWND){
        let (left,top,_,_)=self.layout(h);
        let mut rect=RECT::default();unsafe{GetClientRect(h,&mut rect);}
        let stage=self.chrome.stage(rect);self.pan=(left-stage.left,top-stage.top);
    }
    fn point(&self,h:HWND,lp:LPARAM,clamp:bool)->Option<Point>{
        let x=(lp as i16) as i32;let y=((lp>>16) as i16) as i32;let(l,t,w,ht)=self.layout(h);let b=self.view();
        if !clamp&&(x<l||y<t||x>=l+w||y>=t+ht){return None;}
        let crop=if self.original_mode{[0;4]}else{self.doc.crop.unwrap_or([0;4])};
        let boundary=self.tool==Tool::Crop&&!self.chrome.scan_mode&&self.handle.is_none();
        let coordinate=|pos:i32,drawn:i32,size:usize|{
            let n=i64::from(pos)*size as i64;
            if boundary{((n+i64::from(drawn/2))/i64::from(drawn)).clamp(0,size as i64)as i32}
            else{(n/i64::from(drawn)).clamp(0,size as i64-1)as i32}
        };
        Some(Point{i:crop[0]+coordinate(x-l,w,b.width),j:crop[1]+coordinate(y-t,ht,b.height)})
    }
    fn draft(&self,p:Point,resize:bool)->Result<Option<Document>,String>{
        let Some(&start)=self.drag.first()else{return Ok(None)};let mut doc=self.doc.clone();
        match self.tool{
            _ if self.handle.is_some()||self.tool==Tool::Select=>{
                let Some(m)=self.selected.and_then(|i|doc.marks.get_mut(i))else{return Ok(None)};
                if start==p{return Ok(None);}
                let handle=self.handle.or_else(||resize.then_some(Handle::Corner{west:false,north:false}));
                transform(m,handle,Point{i:p.i-start.i,j:p.j-start.j},self.doc.crop.unwrap_or([0,0,self.original.width as i32-1,self.original.height as i32-1]));
            }
            Tool::Crop=>{
                let [l,t,r,b]=rect(start,p);if r-l<2||b-t<2{return Ok(None);}
                // Saved documents use inclusive pixel indexes. The pointer selects pixel boundaries.
                doc.crop=Some([l,t,r-1,b-1]);
            }
            tool=>{
                if start==p && !matches!(tool,Tool::Number|Tool::Text) && self.drag.len()<2{return Ok(None);}
                let text=if tool==Tool::Number{(doc.marks.iter().filter(|m|m.tool==Tool::Number).filter_map(|m|m.text.parse::<usize>().ok()).max().unwrap_or(0).saturating_add(1)).to_string()}else if tool==Tool::Text{let value=crate::ui::window_text(self.edit,2049).replace("\r\n","\n");if value.trim().is_empty(){return Err("Type a label above the image first.".into());}value}else{String::new()};
                let points=if tool==Tool::Pen {let mut v=self.drag.clone();if v.last()!=Some(&p)&&v.len()<10_000{v.push(p);}v}else{vec![start,p]};
                let mut mark=Mark{tool,points,text,ink:self.ink,width:self.width,opacity:self.chrome.opacity,font_size:self.chrome.font_size};
                if tool==Tool::Text{
                    let [l,t,r,b]=doc.crop.unwrap_or([0,0,self.original.width as i32-1,self.original.height as i32-1]);
                    let (size,w,h)=fit_text(&mark.text,mark.font_size,r-l+1,b-t+1)
                        .ok_or("Label is too large for this image. Shorten it or use Shift+Enter for another line.")?;
                    mark.font_size=size;
                    mark.points.fill(Point{i:start.i.clamp(l,r-w+1),j:start.j.clamp(t,b-h+1)});
                }
                doc.marks.push(mark);
            }
        }
        Ok(Some(doc))
    }
    fn finish(&mut self,p:Point,resize:bool)->Result<(),String>{
        let Some(doc)=self.draft(p,resize)? else{return Ok(())};
        let added=doc.marks.len()>self.doc.marks.len();
        self.apply(doc)?;
        if added{self.selected=self.doc.marks.len().checked_sub(1);}
        if self.tool==Tool::Crop&&self.handle.is_none(){self.zoom=1.;self.pan=(0,0);self.selected=None;}
        Ok(())
    }

}
fn load_document(file:&Path,image:&Bitmap)->Result<Document,String>{
    let doc:Document=if file.try_exists().map_err(|e|e.to_string())?{let bytes=crate::storage::read_protected(file,3*1024*1024)?;serde_json::from_slice(&bytes).map_err(|_|"Cannot read saved markup.")?}else{Document::default()};
    if !valid(&doc,image){return Err("Invalid saved annotations.".into());}
    Ok(doc)
}
pub(super) fn saved_bitmap(file:&Path,image:Bitmap)->Result<Bitmap,String>{
    let doc=load_document(file,&image)?;
    if doc.marks.is_empty()&&doc.crop.is_none(){Ok(image)}else{Ok(flatten(&image,&doc))}
}
pub(crate) const CLOSE:u32=WM_APP+85;
const PANE:i32=3950;

// The pane owns the model. Each callback keeps it alive across nested modal messages.
pub(crate) struct Pane{
    pub hwnd:HWND,
    editor:Rc<RefCell<Editor>>,
    previous:&'static str,
    buffered:bool,
}
impl Drop for Pane{
    fn drop(&mut self){unsafe{
        if IsWindow(self.hwnd)!=0{DestroyWindow(self.hwnd);}
        if self.buffered{BufferedPaintUnInit();}
    }}
}
impl Pane{
    pub(crate) fn layout(&self,visible:bool,r:RECT,scale:f32,colors:crate::chrome::Colors){
        if visible {
            if let Ok(mut e)=self.editor.try_borrow_mut(){
                unsafe{e.chrome.restyle(self.hwnd,scale,colors);}
            }
            crate::ui::pos(self.hwnd,r.left,r.top,r.right-r.left,r.bottom-r.top);
            if let Ok(mut e)=self.editor.try_borrow_mut(){
                if e.chrome.layout.is_none(){unsafe{controls::layout(self.hwnd,&mut e);}}
            }
        }
        crate::ui::show(self.hwnd,visible);
    }
}
pub(crate) fn close(ui:&mut crate::Ui,h:HWND){
    if let Some(pane)=ui.markup.as_ref().filter(|p|p.hwnd==h){
        let previous=pane.previous;
        ui.markup=None;
        ui.navigate(previous);
        crate::shell::position(ui);
    }
}
pub(super) fn show(ui:&mut crate::Ui,file:&Path,image:Bitmap,scan_on_open:bool)->Result<(),String>{
    let doc=load_document(file,&image)?;
    if !ui.expanded{crate::shell::expand_from_side(ui);}
    if !ui.expanded{return Err("Could not open the island.".into());}
    let previous=ui.markup.as_ref().map_or(ui.page,|pane|pane.previous);
    let overlay=Overlay{owner:ui.hwnd.0 as usize,colors:ui.appearance,scale:ui.monitor_dpi as f32/96.*ui.zoom as f32/100.};
    let shown=flatten(&image,&doc);
    let editor=Rc::new(RefCell::new(Editor{chrome:EditorChrome::new(overlay),revision:0,pending:None,words:None,text_selection:None,selecting_text:false,zoom:1.0,pan:(0,0),panning:None,original:image,shown,doc,file:file.to_owned(),undo:vec![],redo:vec![],handle:None,matte:None,crop_shade:None,tool:Tool::Select,ink:controls::COLORS[0],width:4,drag:vec![],selected:None,original_mode:false,edit:null_mut()}));
    editor.borrow_mut().refresh_matte();
    let hwnd=unsafe{create_pane(ui.hwnd.0,&editor)?};
    let pane=Pane{hwnd,editor,previous,buffered:unsafe{BufferedPaintInit()>=0}};
    if ui.page!="markup" && !ui.load_page("markup"){return Err("Save the current note before editing an image.".into());}
    ui.markup=Some(pane);
    crate::shell::position(ui);
    crate::shell::focus(hwnd);
    if scan_on_open{unsafe{SendMessageW(hwnd,WM_COMMAND,7,0);}}
    Ok(())
}
const TOOLS:[(Tool,&str);10]=[(Tool::Select,"Select and move"),(Tool::Pen,"Pen"),(Tool::Arrow,"Arrow"),(Tool::Rectangle,"Rectangle"),(Tool::Ellipse,"Ellipse"),(Tool::Text,"Text label"),(Tool::Highlight,"Highlight"),(Tool::FuzzyRedact,"Fuzzy redact"),(Tool::Number,"Numbered callout"),(Tool::Crop,"Crop")];
unsafe fn create_pane(parent:HWND,editor:&Rc<RefCell<Editor>>)->Result<HWND,String>{
    let class=platform::wide("BuddyWorkMarkupWindow");let instance=GetModuleHandleW(null());
    let wc=WNDCLASSW{lpfnWndProc:Some(proc),hInstance:instance,lpszClassName:class.as_ptr(),hCursor:LoadCursorW(null_mut(),IDC_CROSS),..Default::default()};RegisterClassW(&wc);
    let hwnd=CreateWindowExW(WS_EX_CONTROLPARENT,class.as_ptr(),platform::wide("Buddy image markup · Ready").as_ptr(),
        WS_CHILD|WS_CLIPCHILDREN|WS_CLIPSIBLINGS,0,0,1,1,parent,PANE as _,instance,Rc::as_ptr(editor) as _);
    if hwnd.is_null(){return Err(format!("Cannot open image editor: {}",std::io::Error::last_os_error()));}
    Ok(hwnd)
}

pub(crate) unsafe fn shortcut(root:HWND,msg:&MSG)->bool{
    if msg.message!=WM_KEYDOWN{return false}
    let hwnd=GetDlgItem(root,PANE);
    if hwnd.is_null() || IsWindowVisible(hwnd)==0 || (msg.hwnd!=hwnd && IsChild(hwnd,msg.hwnd)==0){return false}
    let ptr=GetWindowLongPtrW(hwnd,GWLP_USERDATA)as *const RefCell<Editor>;
    if ptr.is_null(){return false}
    let Ok(e)=(*ptr).try_borrow()else{return false};
    let typing=msg.hwnd==e.edit;
    let gesture=!e.drag.is_empty()||e.selecting_text||e.panning.is_some();
    let has_words=e.words.is_some();
    drop(e);
        let ctrl=GetKeyState(VK_CONTROL as i32)<0;
            let cmd=if typing{match msg.wParam{13 if GetKeyState(VK_SHIFT as i32)>=0=>440,27=>441,_=>0}}
                else if gesture{if msg.wParam==27{442}else{0}}else if msg.wParam==27{6}else if ctrl{match msg.wParam{83=>2,67=>if has_words{8}else{1},90=>11,89=>12,_=>0}}
                else{"VPARETHDNX".bytes().position(|b|usize::from(b)==msg.wParam).map_or(0,|i|100+i)};
    if cmd!=0{SendMessageW(hwnd,WM_COMMAND,cmd,0);return true}
    gesture&&!typing
}
unsafe fn command(h:HWND,e:&mut Editor,id:usize)->Result<(),String>{
    match id {
        1=>platform::copy_bitmap(h,&e.shown)?,
        2|4=>if let Some(path)=platform::choose_files(h,true,false)?.first(){let byte=if id==4{e.original.png()?}else{e.shown.png()?};std::fs::write(path,byte).map_err(|err|err.to_string())?;},
        3=>{e.edited();e.original_mode=!e.original_mode;e.refresh_matte();},
        5|7=>{
            if e.pending.is_some(){return Err("A text scan is already running.".into());}
            e.chrome.scan_mode=true;let source=e.view().clone();
            let (tx,rx)=mpsc::channel();
            if SetTimer(h,1,100,None)==0{return Err("Cannot start the text scan.".into());}
            if let Err(err)=std::thread::Builder::new().name("Buddy markup OCR".into()).spawn(move||{
                let _=tx.send(source.png().and_then(|bytes|crate::devices::recognize_words(&bytes)));
            }){
                KillTimer(h,1);return Err(err.to_string());
            }
            e.pending=Some((e.revision,id==5,rx));
            SetWindowTextW(h,platform::wide("Buddy image markup · Recognizing text…").as_ptr());
        }
        442=>{e.clear_drag();e.selecting_text=false;e.panning=None;ReleaseCapture();}
        6=>{PostMessageW(GetParent(h),CLOSE,h as _,0);return Ok(());},
        8=>{
            let scan=e.words.as_ref().ok_or("Choose Select image text first.")?;
            let text=selected_text(scan,e.text_selection);
            platform::copy_text(h,&text)?;
            SetWindowTextW(h,platform::wide("Buddy image markup · Text copied").as_ptr());
        }
        300..=306=>{
            match id {
                300=>e.zoom=(e.zoom+0.25).min(3.),
                301=>e.zoom=(e.zoom-0.25).max(0.25),
                302=>{e.zoom=1.0;e.pan=(0,0);}
                303=>e.pan.0+=80,304=>e.pan.0-=80,305=>e.pan.1+=80,306=>e.pan.1-=80,_=>{}
            }
            e.clamp_pan(h);
        }
        11|12=>e.history(id==11)?,
        13=>if let Some(i)=e.selected.take(){let mut d=e.doc.clone();if i<d.marks.len(){d.marks.remove(i);e.apply(d)?;}},
        14=>{let mut d=e.doc.clone();d.crop=None;e.apply(d)?;}
        100..=109=>{let(tool,label)=TOOLS[id-100];e.edited();e.chrome.scan_mode=false;e.tool=tool;if tool!=Tool::Select{e.selected=None;}if e.original_mode{e.original_mode=false;e.refresh_matte();}SetWindowTextW(h,platform::wide(format!("Buddy image markup · {label}")).as_ptr());}
        200..=205=>e.ink=controls::COLORS[id-200],
        210..=212=>e.width=[2,4,9][id-210],_=>controls::command(h,e,id)?
    }
    controls::layout(h,e);controls::invalidate_bars(h,e);invalidate_canvas(h,e);Ok(())
}
unsafe fn finish_scan(h:HWND,e:&mut Editor)->Result<(),String> {
    let Some((revision,copy,rx))=e.pending.as_ref()else{return Ok(())};
    let result=match rx.try_recv(){
        Ok(result)=>result,
        Err(mpsc::TryRecvError::Empty)=>return Ok(()),
        Err(mpsc::TryRecvError::Disconnected)=>Err("The scan stopped before completing.".into())
    };
    let (revision,copy)=(*revision,*copy);
    KillTimer(h,1);
    e.pending=None;
    if revision!=e.revision{return Ok(());}
    let scan=result?;
    if scan.text.trim().is_empty(){return Err("No text found.".into());}
    let title=if copy {
        platform::copy_text(h,&scan.text)?;
        "Buddy image markup · Recognized text copied"
    }else{
        e.words=Some(scan);
        "Buddy image markup · Drag to select characters, Ctrl+C to copy, Shift-click for a line"
    };
    SetWindowTextW(h,platform::wide(title).as_ptr());
    invalidate_canvas(h,e);
    Ok(())
}
fn text_content(scan:&crate::devices::Scan)->String{
    scan.lines.iter().map(|line|line.iter().map(|w|w.text.as_str()).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n")
}
fn selected_text(scan:&crate::devices::Scan,selection:Option<(usize,usize)>)->String{
    let text=text_content(scan);
    if let Some((a,b))=selection.filter(|(a,b)|a!=b){
        text.chars().skip(a.min(b)).take(a.abs_diff(b)).collect()
    }else{text}
}
struct Hit{caret:usize,word:(usize,usize),line:(usize,usize)}
fn hit_text(scan:&crate::devices::Scan,p:Point,nearest:bool)->Option<Hit>{
    let mut offset=0;
    let mut best=None;
    let mut distance=i64::MAX;
    for line in &scan.lines{
        let line_start=offset;
        let line_len=line.iter().map(|w|w.text.chars().count()).sum::<usize>()+line.len().saturating_sub(1);
        for word in line{
            let len=word.text.chars().count();
            let r=word.x+word.width.max(1);let b=word.y+word.height.max(1);
            let (dx,dy)=(p.i-p.i.clamp(word.x,r),p.j-p.j.clamp(word.y,b));
            let d=i64::from(dx)*i64::from(dx)+i64::from(dy)*i64::from(dy);
            if d<distance&&(nearest||d==0){
                let relative=((p.i-word.x).clamp(0,word.width.max(1))as f64*len as f64/word.width.max(1)as f64).round()as usize;
                best=Some(Hit{caret:offset+relative,word:(offset,offset+len),line:(line_start,line_start+line_len)});distance=d;
            }
            offset+=len+1;
        }
        offset=line_start+line_len+1;
    }
    best
}
unsafe fn text_pointer(h:HWND,e:&mut Editor,lp:LPARAM,stage:u8)->Result<(),String>{
    let Some(scan)=e.words.as_ref()else{return Ok(())};
    let Some(p)=e.point(h,lp,stage!=0)else{return Ok(())};
    let crop=if e.original_mode{[0;4]}else{e.doc.crop.unwrap_or([0;4])};
    if let Some(hit)=hit_text(scan,Point{i:p.i-crop[0],j:p.j-crop[1]},stage!=0){
        if stage==0{
            if GetKeyState(VK_SHIFT as i32)<0{
                e.text_selection=Some(hit.line);e.selecting_text=false;
            }else{e.text_selection=Some((hit.caret,hit.caret));e.selecting_text=true;SetCapture(h);}
        }else if let Some((a,_))=e.text_selection{
            e.text_selection=Some(if stage==2&&a==hit.caret{hit.word}else{(a,hit.caret)});
        }
    }
    if stage==2{e.selecting_text=false;ReleaseCapture();}
    invalidate_canvas(h,e);Ok(())
}
// Test handles in screen pixels. The outer half of a handle at the edge of
// an image is still clickable, even on a very large downscaled photograph.
fn hit_handle(h:HWND,e:&Editor,lp:LPARAM)->Option<Handle>{
    let mark=e.doc.marks.get(e.selected?)?;
    let (l,t,w,height)=e.layout(h);
    let crop=e.doc.crop.unwrap_or_default();
    let x=lp as i16 as i32;
    let y=(lp>>16) as i16 as i32;
    let tolerance=e.chrome.px(9);
    handles(mark).into_iter().filter_map(|(handle,point)|{
        let dx=l-x+((point.i-crop[0])as i64*w as i64/e.view().width as i64)as i32;
        let dy=t-y+((point.j-crop[1])as i64*height as i64/e.view().height as i64)as i32;
        if dx.abs()>tolerance || dy.abs()>tolerance{return None}
        let distance=dx*dx+dy*dy;
        (distance<=tolerance*tolerance).then_some((distance,handle))
    }).min_by_key(|entry|entry.0).map(|entry|entry.1)
}
unsafe fn begin_drag(h:HWND,e:&mut Editor,lp:LPARAM)->Result<(),String>{
    if e.original_mode{return Ok(())}
    if e.chrome.text_point.is_some(){command(h,e,440)?;}
    crate::shell::focus(h);
    e.handle=hit_handle(h,e,lp);
    let Some(p)=e.point(h,lp,e.handle.is_some())else{return Ok(())};
    if e.handle.is_none(){
        if e.tool==Tool::Text{return controls::start_text(h,e,lp);}
        e.selected=if e.tool==Tool::Select{e.doc.marks.iter().rposition(|m|{let[l,t,r,b]=bounds(m);p.i>=l-5&&p.j>=t-5&&p.i<=r+5&&p.j<=b+5})}else{None};
    }
    if e.tool==Tool::Crop&&e.handle.is_none(){
        let mut shade=e.matte.as_ref().unwrap_or_else(||e.view()).clone();
        for px in shade.pixels.chunks_exact_mut(4){for c in &mut px[..3]{*c=(u16::from(*c)*45/100)as u8;}}
        e.crop_shade=Some(shade);
    }
    e.drag=vec![p];SetCapture(h);invalidate_canvas(h,e);
    Ok(())
}
unsafe fn invalidate_canvas(h:HWND,e:&Editor){
    let mut client=RECT::default();GetClientRect(h,&mut client);
    InvalidateRect(h,&e.chrome.canvas(client),0);
}

unsafe fn paint_editor(h:HWND,e:&Editor,dc:HDC){
    let save=SaveDC(dc);let(l,t,w,ht)=e.layout(h);let draft=e.drag.last().filter(|_|e.drag.len()>1&&(e.tool!=Tool::Crop||e.handle.is_some()))
        .and_then(|&p|e.draft(p,GetKeyState(VK_SHIFT as i32)<0).ok().flatten());
    let preview=draft.as_ref().map(|doc|e.preview(doc));
    let b=preview.as_ref().or(e.matte.as_ref()).unwrap_or_else(||e.view());let mut client=RECT::default();GetClientRect(h,&mut client);
    controls::paint(h,e,dc,client);controls::clip_history(e,dc,client);
    let canvas=e.chrome.canvas(client);IntersectClipRect(dc,canvas.left,canvas.top,canvas.right,canvas.bottom);SetStretchBltMode(dc,HALFTONE);StretchDIBits(dc,l,t,w,ht,0,0,b.width as i32,b.height as i32,b.pixels.as_ptr().cast(),&info(b),DIB_RGB_COLORS,SRCCOPY);
    let crop=if e.original_mode{[0;4]}else{e.doc.crop.unwrap_or([0;4])};let xy=|p:Point|(l+((p.i-crop[0])as i64*w as i64/b.width as i64)as i32,t+((p.j-crop[1])as i64*ht as i64/b.height as i64)as i32);
    if let Some(shade)=e.crop_shade.as_ref().filter(|_|e.drag.len()>1){
        let (x1,y1)=xy(e.drag[0]);let (x2,y2)=xy(*e.drag.last().unwrap());
        let selection=RECT{left:x1.min(x2),top:y1.min(y2),right:x1.max(x2),bottom:y1.max(y2)};
        let state=SaveDC(dc);ExcludeClipRect(dc,selection.left,selection.top,selection.right,selection.bottom);
        StretchDIBits(dc,l,t,w,ht,0,0,shade.width as i32,shade.height as i32,shade.pixels.as_ptr().cast(),&info(shade),DIB_RGB_COLORS,SRCCOPY);
        RestoreDC(dc,state);DrawFocusRect(dc,&selection);
    }
    let displayed_doc=draft.as_ref().unwrap_or(&e.doc);
    if let Some(mark)=e.selected.filter(|_|!e.original_mode&&!e.chrome.scan_mode).and_then(|i|displayed_doc.marks.get(i)){
        let [x,y,r,b]=bounds(mark);let(l,t)=xy(Point{i:x,j:y});let(r,b)=xy(Point{i:r,j:b});
        DrawFocusRect(dc,&RECT{left:l,top:t,right:r.max(l+1),bottom:b.max(t+1)});
        let radius=e.chrome.px(5).max(3);
        for (_,point) in handles(mark){let(x,y)=xy(point);Ellipse(dc,x-radius,y-radius,x+radius+1,y+radius+1);}
    }
    if let Some(scan)=&e.words {
        let selection=e.text_selection.map(|(a,b)|(a.min(b),a.max(b)));
        let mut start=0;
        for line in &scan.lines{
            for word in line{
                let len=word.text.chars().count();
                let top=Point{i:word.x+crop[0],j:word.y+crop[1]};
                let (x,y)=xy(top);
                let (r,b)=xy(Point{i:top.i+word.width,j:top.j+word.height});

                if let Some((a,z))=selection.filter(|(a,z)|*a<start+len&&*z>start){
                    let l=x+((r-x)as i64*(a.max(start)-start)as i64/len.max(1)as i64)as i32;
                    let end=x+((r-x)as i64*(z.min(start+len)-start)as i64/len.max(1)as i64)as i32;
                    InvertRect(dc,&RECT{left:l,top:y,right:end,bottom:b});
                }
                start+=len+1;
            }
            if line.is_empty(){start+=1;}
        }
    }
    RestoreDC(dc,save);
}

unsafe extern "system" fn proc(h:HWND,msg:u32,wp:WPARAM,lp:LPARAM)->LRESULT{
    if msg==WM_NCCREATE {let cs=&*(lp as *const CREATESTRUCTW);SetWindowLongPtrW(h,GWLP_USERDATA,cs.lpCreateParams as isize);}
    if msg==WM_DESTROY { SetWindowLongPtrW(h,GWLP_USERDATA,0); return 0; }
    if msg==WM_ERASEBKGND{return 1;}
    let ptr=GetWindowLongPtrW(h,GWLP_USERDATA)as *const RefCell<Editor>;
    if ptr.is_null(){return DefWindowProcW(h,msg,wp,lp);}
    Rc::increment_strong_count(ptr);
    let model=Rc::from_raw(ptr);
    let Ok(mut editor)=model.try_borrow_mut() else { return DefWindowProcW(h,msg,wp,lp); };
    let e=&mut *editor;
    let result=match msg {
        WM_CREATE=>{controls::create(h,e);controls::layout(h,e);Ok(())}
        WM_DRAWITEM if lp!=0=>{controls::draw(h,e,&*(lp as *const windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT));return 1;}
        WM_CTLCOLORLISTBOX|WM_CTLCOLOREDIT=>{let (_,field,ink,_)=e.chrome.overlay.colors;let dc=wp as HDC;SetTextColor(dc,ink);SetBkColor(dc,field);SetDCBrushColor(dc,field);return GetStockObject(DC_BRUSH)as _;}
        WM_PAINT=>{
            let mut ps=PAINTSTRUCT::default();
            let target=BeginPaint(h,&mut ps);
            if !target.is_null() && IsRectEmpty(&ps.rcPaint)==0 {
                let mut dc=null_mut();
                let buffer=BeginBufferedPaint(target,&ps.rcPaint,BPBF_COMPATIBLEBITMAP,null(),&mut dc);
                if buffer!=0 {
                    paint_editor(h,e,dc);
                    if EndBufferedPaint(buffer,1)<0 {paint_editor(h,e,target);}
                } else {
                    paint_editor(h,e,target);
                }
            }
            EndPaint(h,&ps);Ok(())
        }
        WM_PRINT|WM_PRINTCLIENT=>{
            let dc=wp as HDC;
            if !dc.is_null(){
                paint_editor(h,e,dc);
                if lp as i32&PRF_CHILDREN!=0{controls::print_controls(h,e,dc);}
            }
            Ok(())
        }
        WM_TIMER if wp==1=>{let result=finish_scan(h,e);if e.pending.is_none(){controls::layout(h,e);controls::invalidate_bars(h,e);}result},
        WM_SIZE=>{controls::layout(h,e);InvalidateRect(h,null(),1);Ok(())}
        WM_COMMAND if lp==0||(wp>>16)==BN_CLICKED as usize=>command(h,e,wp&65535),
        WM_COMMAND if wp&65535==405&&(wp>>16)==LBN_SELCHANGE as usize=>controls::select_history(h,e),
        WM_COMMAND if wp&65535==450&&(wp>>16)==EN_KILLFOCUS as usize=>{
            let focus=windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus();
            if e.chrome.text_point.is_some() && IsChild(GetParent(h),focus)!=0{command(h,e,440)}else{Ok(())}
        }
        WM_SETCURSOR if wp==h as usize && !e.chrome.scan_mode && !e.original_mode=>{
            let mut at=POINT::default();GetCursorPos(&mut at);ScreenToClient(h,&mut at);
            let pos=((at.x as isize)&65535)|((at.y as isize)<<16);
            let cursor=match hit_handle(h,e,pos){
                Some(Handle::Corner{west,north}) if west==north=>IDC_SIZENWSE,
                Some(_)=>IDC_SIZENESW,
                None if e.tool==Tool::Text=>IDC_IBEAM,
                None if e.tool==Tool::Select && e.point(h,pos,false).is_some_and(|p|e.doc.marks.iter().rev().any(|m|{
                    let [l,t,r,b]=bounds(m);p.i>=l && p.i<=r && p.j>=t && p.j<=b
                }))=>IDC_SIZEALL,
                _=>IDC_CROSS,
            };
            SetCursor(LoadCursorW(null_mut(),cursor));return 1
        }
        WM_KEYDOWN=>{let ctrl=GetKeyState(VK_CONTROL as i32)<0;
            if ctrl&&wp==67&&e.words.is_some(){command(h,e,8)}
            else if ctrl&&wp==65&&e.words.is_some(){let len=text_content(e.words.as_ref().unwrap()).chars().count();e.text_selection=Some((0,len));invalidate_canvas(h,e);Ok(())}
            else if wp==27 {e.clear_drag();e.selecting_text=false;e.panning=None;ReleaseCapture();invalidate_canvas(h,e);Ok(())}
            else if wp==VK_DELETE as usize {command(h,e,13)}else if ctrl&&wp==90 {command(h,e,11)}else if ctrl&&wp==89{command(h,e,12)}else{return DefWindowProcW(h,msg,wp,lp);}}
        WM_MOUSEWHEEL=>command(h,e,if ((wp>>16)as i16)>0{300}else{301}),
        WM_MBUTTONDOWN=>{e.panning=Some(((lp as i16)as i32,((lp>>16)as i16)as i32));SetCapture(h);Ok(())}
        WM_MBUTTONUP=>{e.panning=None;ReleaseCapture();Ok(())}
        WM_MOUSEMOVE if e.panning.is_some()=>{let last=e.panning.unwrap();let next=((lp as i16)as i32,((lp>>16)as i16)as i32);e.pan.0+=next.0-last.0;e.pan.1+=next.1-last.1;e.panning=Some(next);e.clamp_pan(h);invalidate_canvas(h,e);Ok(())}

        WM_LBUTTONDOWN if e.chrome.scan_mode=>text_pointer(h,e,lp,0),
        WM_MOUSEMOVE if e.selecting_text=>text_pointer(h,e,lp,1),
        WM_LBUTTONUP if e.selecting_text=>text_pointer(h,e,lp,2),
        WM_LBUTTONDOWN=>begin_drag(h,e,lp),
        WM_MOUSEMOVE=>{if !e.drag.is_empty(){if let Some(p)=e.point(h,lp,true){if e.tool!=Tool::Pen||e.handle.is_some(){e.drag.truncate(1);}if e.drag.len()<10_000&&e.drag.last()!=Some(&p){e.drag.push(p);}invalidate_canvas(h,e);}}Ok(())}
        WM_LBUTTONUP=>{if e.drag.is_empty(){return 0;}let p=e.point(h,lp,true).unwrap_or(e.drag[0]);let r=e.finish(p,GetKeyState(VK_SHIFT as i32)<0);e.clear_drag();ReleaseCapture();controls::layout(h,e);invalidate_canvas(h,e);r}
        WM_CAPTURECHANGED|WM_KILLFOCUS=>{e.clear_drag();e.panning=None;e.selecting_text=false;invalidate_canvas(h,e);Ok(())}
        _=>{
            // DefWindowProc dispatches WM_SIZE synchronously from
            // WM_WINDOWPOSCHANGED. Allow that callback to lay out the toolbar.
            drop(editor);
            return DefWindowProcW(h,msg,wp,lp)
        }
    };
    if let Err(message)=result{SetWindowTextW(h,platform::wide(format!("Buddy markup · {message}")).as_ptr());InvalidateRect(h,null(),0);}
    0
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]
    fn fuzzy_redaction_softens_an_edge_and_preserves_pixels_outside_the_selection(){
        let mut image=Bitmap{width:64,height:16,pixels:vec![255;64*16*4]};
        for y in 0..16{for x in 0..32{image.pixels[(y*64+x)*4..(y*64+x)*4+3].fill(0);}}
        fuzzy_redact(&mut image,[8,2,55,13],4);
        let pixel=|x:usize,y:usize|image.pixels[(y*64+x)*4];
        assert_eq!((pixel(31,1),pixel(32,1)),(0,255));
        assert!(pixel(30,8)>0&&pixel(33,8)<255&&pixel(30,8)<pixel(33,8));
    }
    #[test]
    fn label_handles_respect_the_crop_and_anchor(){
        let mut label=Mark{tool:Tool::Text,points:vec![Point{i:50,j:40}],text:"WWW\nlabel".into(),ink:[0;3],width:4,opacity:100,font_size:16};
        let [_,_,x,y]=bounds(&label);
        transform(&mut label,Some(Handle::Corner{west:true,north:true}),Point{i:-20,j:-20},[10,10,159,99]);
        let [l,t,r,b]=bounds(&label);
        assert!(label.font_size>16 && l>=10 && t>=10);
        assert_eq!((r,b),(x,y));
        transform(&mut label,None,Point{i:500,j:500},[10,10,159,99]);
        assert_eq!(bounds(&label)[2..],[159,99]);
        assert!(fit_text("Too big",96,1,1).is_none());
    }
    #[test]
    fn corner_resize_keeps_its_anchor_and_stroke_opacity(){
        let mut mark=Mark{tool:Tool::Rectangle,points:vec![Point{i:3,j:3},Point{i:16,j:16}],text:String::new(),ink:[30,60,90],width:4,opacity:50,font_size:28};
        transform(&mut mark,Some(Handle::Corner{west:true,north:false}),Point{i:2,j:-4},[0,0,19,19]);
        assert_eq!(bounds(&mark),[5,3,16,12]);
        let mut image=Bitmap{width:20,height:20,pixels:[255,0,255,0].repeat(400)};
        draw_mark(&mut image,&mark);
        let pixel=|x,y|&image.pixels[(y*20+x)*4..(y*20+x)*4+4];
        assert_eq!(pixel(5usize,8usize),&[30,60,90,127]);
        assert_eq!(pixel(5,3),pixel(5,8));
        assert_eq!(pixel(10,8),&[255,0,255,0]);
    }
    #[test]
    fn legacy_markup_keeps_original_ink_and_size(){
        let bytes=br#"{"marks":[{"tool":"Rectangle","points":[{"i":1,"j":1},{"i":3,"j":3}],"text":"","ink":[0,0,255],"width":2}],"crop":null}"#;
        let mut doc:Document=serde_json::from_slice(bytes).unwrap();
        let image=Bitmap{width:6,height:6,pixels:vec![255;6*6*4]};
        assert!(valid(&doc,&image));
        assert_eq!(doc.marks[0].opacity,100);
        assert_eq!(doc.marks[0].text_size(),18);
        assert_eq!(&flatten(&image,&doc).pixels[28..31],&[0,0,255]);
        doc.marks[0].opacity=50;
        let blend=flatten(&image,&doc).pixels[28];
        assert!(blend>0&&blend<255);
    }
    #[test]fn crop_boundaries_and_flatten(){
        let src=Bitmap{width:8,height:8,pixels:vec![255;8*8*4]};
        let mut doc=Document{marks:vec![Mark{tool:Tool::Rectangle,points:vec![Point{i:1,j:1},Point{i:6,j:6}],text:String::new(),ink:[0,0,255],width:2,opacity:100,font_size:0}],crop:Some([1,1,4,4])};
        assert!(valid(&doc,&src));let result=flatten(&src,&doc);assert_eq!((result.width,result.height),(4,4));assert_eq!(&result.pixels[..4],&[0,0,255,255]);assert_eq!(src.pixels[0],255);doc.crop=Some([0,0,8,8]);assert!(!valid(&doc,&src));}
    #[test]
    #[ignore="run alone with --ignored --test-threads=1; uses its own Windows window station"]
    fn private_desktop_markup_window(){
        platform::isolation_test::with_private_desktop(||{
            let original=if let Some(path)=std::env::var_os("BUDDY_MARKUP_TEST_IMAGE"){
                Bitmap::from_png(&std::fs::read(path).unwrap()).unwrap()
            }else{
                let mut image=Bitmap{width:90,height:110,pixels:vec![255;90*110*4]};
                for px in image.pixels[90*80*4..].chunks_exact_mut(4){px.copy_from_slice(&[255,0,255,0]);}image
            };
            let overlay=Overlay{owner:0,colors:(0x1b1712,0x27221b,0xfaf8f6,0xf5d825),scale:1.};
            let file=std::env::temp_dir().join(format!("buddy-markup-{}-{}.dpapi",std::process::id(),super::super::now()));
            let e=Rc::new(RefCell::new(Editor{
                chrome:EditorChrome::new(overlay),revision:0,pending:None,words:None,text_selection:None,selecting_text:false,zoom:1.0,pan:(0,0),panning:None,shown:original.clone(),original,doc:Document::default(),file:file.clone(),
                undo:vec![],redo:vec![],handle:None,matte:None,crop_shade:None,tool:Tool::Select,ink:controls::COLORS[0],width:4,drag:vec![],selected:None,original_mode:false,edit:null_mut()
            }));
            e.borrow_mut().refresh_matte();
            unsafe{
                let parent=CreateWindowExW(0,windows_sys::w!("STATIC"),null(),WS_POPUP|WS_VISIBLE,0,0,840,376,null_mut(),null_mut(),GetModuleHandleW(null()),null());
                let h=create_pane(parent,&e).unwrap();
                SetWindowPos(h,HWND_TOP,0,0,840,376,SWP_SHOWWINDOW);
                assert_eq!(GetParent(h),parent);
                assert_ne!(GetWindowLongW(h,GWL_STYLE) as u32 & WS_CHILD,0);
                use windows_sys::Win32::UI::Controls::{TTM_GETTOOLINFOW,TTF_IDISHWND,TTF_SUBCLASS,TTTOOLINFOW};
                let tips=GetPropW(h,windows_sys::w!("BuddyControlTooltips"));
                assert!(!tips.is_null());
                let mut button=GetTopWindow(h);
                let mut count=0;
                while !button.is_null(){
                    if !matches!(GetDlgCtrlID(button),405|450){
                        let mut buf=[0u16;128];
                        let mut info=TTTOOLINFOW{cbSize:std::mem::size_of::<TTTOOLINFOW>() as _,
                            hwnd:h,uId:button as usize,uFlags:TTF_IDISHWND,lpszText:buf.as_mut_ptr(),..Default::default()};
                        assert_ne!(SendMessageW(tips,TTM_GETTOOLINFOW,0,&mut info as *mut _ as _),0);
                        assert_ne!(info.uFlags&TTF_SUBCLASS,0,"control relays hover to the tooltip");
                        let name=String::from_utf16_lossy(&buf[..buf.iter().position(|&n|n==0).unwrap()]);
                        assert_eq!(name,crate::ui::window_text(button,128));
                        assert!(!name.is_empty()); count+=1;
                    }
                    button=GetWindow(button,GW_HWNDNEXT);
                }
                assert!(count>=38);
                // Disabled Undo routes mouse messages to the parent window.
                let mut undo=RECT::default();GetWindowRect(GetDlgItem(h,11),&mut undo);
                let mut center=POINT{x:(undo.left+undo.right)/2,y:(undo.top+undo.bottom)/2};
                ScreenToClient(h,&mut center);
                use windows_sys::Win32::UI::Controls::{TTHITTESTINFOW,TTM_HITTESTW};
                let mut hit=TTHITTESTINFOW{hwnd:h,pt:center,..Default::default()};
                hit.ti.cbSize=std::mem::size_of::<TTTOOLINFOW>() as _;
                assert_ne!(SendMessageW(tips,TTM_HITTESTW,0,&mut hit as *mut _ as _),0);
                assert_eq!(hit.ti.uId,11);

                SendMessageW(h,WM_COMMAND,103,0);
                assert!(e.borrow().tool==Tool::Rectangle);
                let(l,t,w,ht)=e.borrow().layout(h);
                let loc=|n:i32|((l+w*n/10)as isize&0xffff) | (((t+ht*n/10)as isize&0xffff)<<16);
                SendMessageW(h,WM_LBUTTONDOWN,0,loc(2));
                SendMessageW(h,WM_MOUSEMOVE,0,loc(6));
                let mut client=RECT::default();GetClientRect(h,&mut client);
                let frame=crate::island_capture_test::render(h,client);
                let px=|x:i32,y:i32|frame.get_pixel((l+w*x/10)as u32,(t+ht*y/10)as u32).0;
                // HALFTONE resampling dithers display colors. Check the image pixels separately on Copy.
                let near=|actual:[u8;4],target:[u8;3]|actual[..3].iter().zip(target).all(|(a,b)|a.abs_diff(b)<=10);
                assert!(near(px(2,4),[229,57,53]),"live rectangle must show its left edge");
                assert!(!near(px(4,4),[229,57,53]),"no diagonal through the rectangle");
                assert!(near(px(5,9),[17,22,26]),"transparent PNG uses the canvas backdrop");
                if let Some(dir)=std::env::var_os("BUDDY_UI_CAPTURE_DIR"){frame.save(PathBuf::from(dir).join("native-image-editor-drag.png")).unwrap();}
                assert!(e.borrow().doc.marks.is_empty());
                SendMessageW(h,WM_COMMAND,442,0);
                assert!(e.borrow().drag.is_empty());
                SendMessageW(h,WM_LBUTTONDOWN,0,loc(2));
                SendMessageW(h,WM_MOUSEMOVE,0,loc(6));
                SendMessageW(h,WM_LBUTTONUP,0,loc(6));
                if file.exists(){
                    assert_eq!(e.borrow().doc.marks.len(),1);
                    let bytes=crate::storage::read_protected(&file,1024*1024).unwrap();
                    let doc:Document=serde_json::from_slice(&bytes).unwrap();
                    assert_eq!(doc.marks.len(),1);
                    assert_eq!(saved_bitmap(&file,e.borrow().original.clone()).unwrap().pixels,e.borrow().shown.pixels);
                    assert!(!std::fs::read(&file).unwrap().windows(9).any(|s|s==b"Rectangle"));
                    SendMessageW(h,WM_COMMAND,11,0);
                    assert!(e.borrow().doc.marks.is_empty());
                    SendMessageW(h,WM_COMMAND,12,0);
                    assert_eq!(e.borrow().doc.marks.len(),1);
                    let points=e.borrow().doc.marks[0].points.clone();
                    SendMessageW(h,WM_COMMAND,100,0);
                    SendMessageW(h,WM_LBUTTONDOWN,0,loc(4));
                    SendMessageW(h,WM_MOUSEMOVE,0,loc(5));
                    SendMessageW(h,WM_LBUTTONUP,0,loc(5));
                    assert_ne!(e.borrow().doc.marks[0].points,points,"Select and move changes the saved coordinates");
                    SendMessageW(h,WM_COMMAND,13,0);assert!(e.borrow().doc.marks.is_empty());
                    SendMessageW(h,WM_COMMAND,11,0);SendMessageW(h,WM_COMMAND,11,0);
                    assert_eq!(e.borrow().doc.marks[0].points,points);
                    for id in [300,301,300,302] {SendMessageW(h,WM_COMMAND,id,0);}
                    assert_eq!(e.borrow().zoom,1.);
                    for id in [201,421,422,101] {SendMessageW(h,WM_COMMAND,id,0);}
                    SendMessageW(h,WM_LBUTTONDOWN,0,loc(3));SendMessageW(h,WM_MOUSEMOVE,0,loc(5));
                    SendMessageW(h,WM_LBUTTONUP,0,loc(5));
                    let stroke=e.borrow().doc.marks.last().unwrap().clone();
                    assert_eq!((stroke.ink,stroke.width,stroke.opacity),(controls::COLORS[1],5,95));
                    SendMessageW(h,WM_COMMAND,11,0);
                    SendMessageW(h,WM_COMMAND,105,0);
                    SendMessageW(h,WM_LBUTTONDOWN,0,loc(9));
                    let edit=GetDlgItem(h,450);
                    let mut box_=RECT::default();GetWindowRect(edit,&mut box_);
                    MapWindowPoints(null_mut(),h,(&mut box_ as *mut RECT).cast(),2);
                    let stage=e.borrow().chrome.stage(client);
                    assert!(box_.left>=stage.left && box_.top>=stage.top && box_.right<=stage.right && box_.bottom<=stage.bottom);
                    SetWindowTextW(edit,platform::wide("Frog").as_ptr());
                    SendMessageW(h,WM_COMMAND,440,0);
                    assert!(e.borrow().tool==Tool::Select);
                    let mark=e.borrow().doc.marks.last().unwrap().clone();
                    let [x,y,right,bottom]=bounds(&mark);
                    assert!(x>=0 && y>=0 && right<e.borrow().original.width as i32 && bottom<e.borrow().original.height as i32);
                    SendMessageW(h,WM_COMMAND,11,0);
                    println!("Verified encrypted markup, text placement, select and move, delete, undo, redo, zoom, palette, thickness and opacity.");
                }else{
                    let mut title=[0u16;512];
                    let n=GetWindowTextW(h,title.as_mut_ptr(),title.len() as i32);
                    assert!(String::from_utf16_lossy(&title[..n as usize]).contains("encryption is unavailable"));
                    println!("Real editor denied a save when Windows user encryption was unavailable.");
                    assert!(e.borrow().doc.marks.is_empty());
                }
                SendMessageW(h,WM_COMMAND,109,0);
                SendMessageW(h,WM_LBUTTONDOWN,0,loc(2));SendMessageW(h,WM_MOUSEMOVE,0,loc(6));
                let crop_frame=crate::island_capture_test::render(h,client);
                let at=|n:i32|((l+w*n/10)as u32,(t+ht*n/10)as u32);
                if let Some(dir)=std::env::var_os("BUDDY_UI_CAPTURE_DIR"){crop_frame.save(PathBuf::from(dir).join("native-image-editor-crop.png")).unwrap();}
                let (x,y)=at(8);let before=frame.get_pixel(x,y);let after=crop_frame.get_pixel(x,y);
                assert!(after[0]<before[0]||after[1]<before[1]||after[2]<before[2],"crop dims excluded pixels");
                let (x,y)=at(4);assert_eq!(frame.get_pixel(x,y),crop_frame.get_pixel(x,y));
                let editor=e.borrow();let start=editor.drag[0];let end=*editor.drag.last().unwrap();
                let crop=editor.draft(end,false).unwrap().unwrap().crop.unwrap();
                assert_eq!((crop[2]-crop[0]+1,crop[3]-crop[1]+1),(end.i-start.i,end.j-start.j));
                drop(editor);SendMessageW(h,WM_COMMAND,442,0);
                SendMessageW(h,WM_COMMAND,1,0);
                let Some(platform::Clip::Image(img))=platform::read_clip(h,true).unwrap()else{panic!("No image copied")};
                assert_eq!(img.pixels,e.borrow().shown.pixels);
                SendMessageW(h,WM_COMMAND,6,0);
                DestroyWindow(parent);
            }
            if file.exists(){std::fs::remove_file(file).unwrap();}
        });
    }

    #[test]
    fn selected_characters_across_words_and_lines(){
        let word=|text:&str,x:i32,y:i32,width:i32|crate::devices::Word{text:text.into(),x,y,width,height:10};
        let scan=crate::devices::Scan{text:"Hello 世界\nnext".into(),lines:vec![
            vec![word("Hello",0,0,50),word("世界",60,0,20)],vec![word("next",0,20,40)]
        ]};
        let a=hit_text(&scan,Point{i:20,j:2},false).unwrap();
        let b=hit_text(&scan,Point{i:70,j:2},false).unwrap();
        assert_eq!(selected_text(&scan,Some((a.caret,b.caret))),"llo 世");
        let c=hit_text(&scan,Point{i:20,j:25},false).unwrap();
        assert_eq!(selected_text(&scan,Some((c.caret,b.caret))),"界\nne");
        assert_eq!(selected_text(&scan,Some(b.word)),"世界");
        assert_eq!(selected_text(&scan,Some(a.line)),"Hello 世界");
        assert!(hit_text(&scan,Point{i:100,j:60},false).is_none());
    }

}
