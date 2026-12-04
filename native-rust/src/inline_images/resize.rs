// Inline image dimensions are stored in logical pixels. RichEdit scales the
// object with the rest of the note when the island zoom or monitor DPI changes.
use super::*;
use windows_sys::Win32::{
    Foundation::POINT,
    UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture},
};

pub(super) const MAX_EDGE:u32=16384;
const FULL:u32=1;
const PREVIEW_SIZE:u32=2;
const FIT:u32=3;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum ImageSize {
    Preview,
    Full,
    Width(u32),
}
impl ImageSize {
    pub(super) fn decode(value:&str)->Self{
        match value{
            "1"=>Self::Full,
            _=>value.strip_prefix("w:").and_then(|s|s.parse().ok())
                .filter(|w|(1..=MAX_EDGE).contains(w)).map_or(Self::Preview,Self::Width),
        }
    }
    pub(super) fn encode(self)->String{
        match self{Self::Preview=>String::new(),Self::Full=>"1".into(),Self::Width(w)=>format!("w:{w}")}
    }
    pub(super) fn dimensions(self,source:(u32,u32))->(u32,u32){
        let Self::Width(width)=self else{return source};
        let scale=(f64::from(width)/f64::from(source.0)).min(f64::from(MAX_EDGE)/f64::from(source.1));
        ((scale*f64::from(source.0)).round().max(1.) as u32,(scale*f64::from(source.1)).round().max(1.) as u32)
    }
}

pub(super) struct Picture {
    pub id:String,
    pub size:ImageSize,
    pub source:(u32,u32),
}
#[derive(Default)]
pub(super) struct EditorInput {
    pub formatted:Cell<bool>,
    pub body_twips:Cell<i32>,
    pub pressed_check:Cell<Option<usize>>,
    pub pictures:RefCell<HashMap<u32,Picture>>,
    pub pending:Cell<Option<(u32,ImageSize)>>,
    drag:Cell<Option<Drag>>,
}
unsafe fn request(hwnd:HWND,input:&EditorInput,token:u32,size:ImageSize){
    input.pending.set(Some((token,size)));
    send_child_action(hwnd,CHANGE_SIZE);
}
pub(super) unsafe fn size_menu(menu:HMENU,size:ImageSize){
    AppendMenuW(menu,MF_STRING,FIT as _,wide("Fit to note &width").as_ptr());
    if size!=ImageSize::Full{AppendMenuW(menu,MF_STRING,FULL as _,wide("Show &full size").as_ptr());}
    if size!=ImageSize::Preview{AppendMenuW(menu,MF_STRING,PREVIEW_SIZE as _,wide("Show as pre&view").as_ptr());}
}
pub(super) unsafe fn menu_choice(hwnd:HWND,input:&EditorInput,token:u32,choice:u32)->bool{
    let size=match choice{
        FULL=>ImageSize::Full,
        PREVIEW_SIZE=>ImageSize::Preview,
        FIT=>{
            let mut area=RECT::default();
            SendMessageW(hwnd,0xb2,0,&mut area as *mut _ as _); // EM_GETRECT
            let width=((area.right-area.left-1) as f64/scale(hwnd)).floor();
            ImageSize::Width(width.clamp(1.,f64::from(MAX_EDGE)) as u32)
        }
        _=>return false,
    };
    request(hwnd,input,token,size);
    true
}

pub(super) unsafe fn scale(hwnd:HWND)->f64{
    let (mut num,mut den)=(0u32,0u32);
    SendMessageW(hwnd,EM_GETZOOM,&mut num as *mut _ as _,&mut den as *mut _ as _);
    let zoom=if den==0{1.0}else{f64::from(num)/f64::from(den)};
    f64::from(crate::shell::dpi(hwnd))/96.0*zoom
}
unsafe fn bounds(hwnd:HWND,item:&REOBJECT,scale:f64)->RECT{
    let mut at=POINT::default();
    SendMessageW(hwnd,0xd6,&mut at as *mut _ as _,item.cp as _); // EM_POSFROMCHAR
    let pixels=|extent:i32|(f64::from(extent)*96.0/2540.0*scale).round().max(1.0) as i32;
    RECT{left:at.x,top:at.y,right:at.x+pixels(item.sizel.cx),bottom:at.y+pixels(item.sizel.cy)}
}
fn grip(rect:RECT,scale:f64)->RECT{
    let edge=(14.0*scale).round() as i32;
    RECT{left:(rect.right-edge).max(rect.left),top:(rect.bottom-edge).max(rect.top),..rect}
}
fn point(lp:LPARAM)->POINT{POINT{x:lp as i16 as i32,y:(lp>>16) as i16 as i32}}
unsafe fn handle_at(hwnd:HWND,at:POINT)->Option<(REOBJECT,RECT)>{
    let scale=scale(hwnd);
    for item in object_details(hwnd).ok()?{
        let rect=bounds(hwnd,&item,scale);
        if PtInRect(&grip(rect,scale),at)!=0{return Some((item,rect));}
    }
    None
}

#[derive(Clone,Copy)]
struct Drag {
    token:u32,
    start:POINT,
    origin:POINT,
    start_width:u32,
    width:u32,
    source:(u32,u32),
    scale:f64,
}
impl Drag {
    fn moved(self,at:POINT)->Self{
        let (dx,dy)=(f64::from(at.x-self.start.x),f64::from(at.y-self.start.y));
        let ratio=f64::from(self.source.1)/f64::from(self.source.0);
        // Project motion onto the image diagonal so either axis can drive the drag.
        let change=(dx+dy*ratio)/((1.+ratio*ratio)*self.scale);
        let width=if dx==0. && dy==0.{self.start_width}else{
            (f64::from(self.start_width)+change).round().clamp(1.,f64::from(MAX_EDGE)) as u32
        };
        Self{width,..self}
    }
}

pub(super) unsafe fn cancel(hwnd:HWND,input:&EditorInput){
    if input.drag.take().is_some(){
        if GetCapture()==hwnd{ReleaseCapture();}
        InvalidateRect(hwnd,null(),0);
    }
}

pub(super) unsafe fn pointer(hwnd:HWND,msg:u32,wp:WPARAM,lp:LPARAM,input:&EditorInput)->bool{
    match msg {
        WM_SETCURSOR if lp as u16==HTCLIENT as u16=>{
            let mut at=POINT::default();
            GetCursorPos(&mut at);ScreenToClient(hwnd,&mut at);
            if input.drag.get().is_some() || (!input.pictures.borrow().is_empty() && handle_at(hwnd,at).is_some()){
                SetCursor(LoadCursorW(null_mut(),IDC_SIZENWSE));return true
            }
        }
        WM_LBUTTONDOWN=>{
            if input.pictures.borrow().is_empty(){return false}
            let start=point(lp);
            let Some((item,rect))=handle_at(hwnd,start)else{return false};
            let Some(source)=input.pictures.borrow().get(&item.dwUser).map(|p|p.source)else{return false};
            let scale=scale(hwnd);
            let width=((rect.right-rect.left) as f64/scale).round().max(1.) as u32;
            RemovePropW(hwnd,wide("BuddyPressedImage").as_ptr());
            SetFocus(hwnd);
            let drag=Drag{token:item.dwUser,start,origin:POINT{x:rect.left,y:rect.top},start_width:width,width,source,scale};
            input.drag.set(Some(drag));
            SetCapture(hwnd);
            InvalidateRect(hwnd,null(),0);
            return true
        }
        WM_MOUSEMOVE|WM_LBUTTONUP=>{
            let Some(drag)=input.drag.get()else{return false};
            let drag=drag.moved(point(lp));
            if msg==WM_MOUSEMOVE{
                input.drag.set(Some(drag));
                InvalidateRect(hwnd,null(),0);
            }else{
                cancel(hwnd,input);
                if drag.width!=drag.start_width{request(hwnd,input,drag.token,ImageSize::Width(drag.width));}
            }
            return true
        }
        WM_CANCELMODE|WM_CAPTURECHANGED|WM_NCDESTROY=>cancel(hwnd,input),
        WM_SHOWWINDOW if wp==0=>cancel(hwnd,input),
        WM_KEYDOWN if wp==27 && input.drag.get().is_some()=>{cancel(hwnd,input);return true}
        _=>{}
    }
    false
}

pub(super) unsafe fn paint(hwnd:HWND,dc:HDC,input:&EditorInput){
    if dc.is_null() || input.pictures.borrow().is_empty(){return}
    let scale=scale(hwnd);
    let Ok(items)=object_details(hwnd)else{return};
    let saved=SaveDC(dc);
    let mut area=RECT::default();
    SendMessageW(hwnd,0xb2,0,&mut area as *mut _ as _);
    IntersectClipRect(dc,area.left,area.top,area.right,area.bottom);
    for item in items{
        let corner=grip(bounds(hwnd,&item,scale),scale);
        let edge=(corner.right-corner.left).min(corner.bottom-corner.top);
        if edge<4 || RectVisible(dc,&corner)==0{continue}
        // Two contrasting strokes keep the handle visible on any image color.
        SelectObject(dc,GetStockObject(DC_PEN));
        for n in [edge-2,edge*2/3,edge/3]{
            for (offset,color) in [(0,0xffffff),(1,0x454545)]{
                SetDCPenColor(dc,color);
                MoveToEx(dc,corner.right-n+offset,corner.bottom-2,null_mut());
                LineTo(dc,corner.right-2,corner.bottom-n+offset);
            }
        }
    }
    if let Some(drag)=input.drag.get(){
        let (w,h)=ImageSize::Width(drag.width).dimensions(drag.source);
        let rect=RECT{left:drag.origin.x,top:drag.origin.y,
            right:drag.origin.x+(f64::from(w)*drag.scale).round() as i32,
            bottom:drag.origin.y+(f64::from(h)*drag.scale).round() as i32};
        DrawFocusRect(dc,&rect);
    }
    RestoreDC(dc,saved);
}
