//! Small GDI drawing primitives. The same routines paint screen, print and capture DCs.
use std::{cell::Cell, ptr::{null, null_mut}, sync::OnceLock};
use windows_sys::Win32::{
    Foundation::{HWND, RECT}, Graphics::Gdi::*,
    UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*,
        Shell::{SetWindowSubclass, DefSubclassProc, RemoveWindowSubclass}, WindowsAndMessaging::*}
};
use crate::ui::wide;
mod text;
mod picture;
mod tips;
pub(crate) use tips::{disabled_tip, install_tips};
pub(crate) use picture::Picture;
pub(crate) use text::clear_label_cache;
pub(crate) mod menu;
pub(crate) mod edit_menu;
pub(crate) mod scroll;

pub type Colors=(u32,u32,u32,u32);
pub fn rect(x:i32,y:i32,w:i32,h:i32)->RECT { RECT{left:x,top:y,right:x+w,bottom:y+h} }
pub fn inset(r:RECT,n:i32)->RECT { RECT{left:r.left+n,top:r.top+n,right:r.right-n,bottom:r.bottom-n} }
pub fn mix(a:u32,b:u32,amount:u32)->u32 {
    [0,8,16].into_iter().map(|s| ((((a>>s)&255)*(255-amount)+((b>>s)&255)*amount+127)/255)<<s).sum()
}
pub fn control((bg,field,_,_):Colors)->u32 {match (bg,field){(0xfbf9f7,0xf4f1ed)=>0xffffff,(0x1b1712,0x27221b)=>0x2c2720,_=>field}}
pub fn muted((bg,_,ink,_):Colors)->u32{match (bg,ink){(0xfbf9f7,0x272017)=>0x766d5f,(0x1b1712,0xfaf8f6)=>0xafa89c,_=>mix(bg,ink,170)}}
pub fn divider((bg,_,ink,_):Colors)->u32{match bg{0xfbf9f7=>mix(bg,0x3d311c,36),0x1b1712=>mix(bg,0xffffff,31),_=>mix(bg,ink,41)}}
thread_local!{static KEYBOARD:Cell<bool>=const{Cell::new(false)};}
pub(crate) fn keyboard_navigation(active:bool){KEYBOARD.with(|k|k.set(active));}
pub(crate) fn visible_focus()->bool{KEYBOARD.with(Cell::get)}
pub fn fill(dc:HDC,r:RECT,color:u32) {unsafe{
    SetDCBrushColor(dc,color);FillRect(dc,&r,GetStockObject(DC_BRUSH));
}}
pub fn panel(dc:HDC,r:RECT,radius:i32,inside:u32,edge:u32) {unsafe{
    if r.right<=r.left || r.bottom<=r.top{return}
    let brush=SelectObject(dc,GetStockObject(DC_BRUSH));let pen=SelectObject(dc,GetStockObject(DC_PEN));
    SetDCBrushColor(dc,inside);SetDCPenColor(dc,edge);
    RoundRect(dc,r.left,r.top,r.right,r.bottom,2*radius,2*radius);
    SelectObject(dc,brush);SelectObject(dc,pen);
}}
pub(crate) fn update_badge(dc:HDC,x:i32,y:i32,radius:i32,face:u32) {
    let dot=rect(x-radius,y-radius,2*radius,2*radius);
    panel(dc,dot,radius,0x4040ef,face);
}
pub fn text(dc:HDC,r:RECT,s:&str,font:HFONT,color:u32,flags:u32) {unsafe{
    if text::draw(dc,r,s,font,color,flags){return}
    let previous=SelectObject(dc,font);SetBkMode(dc,TRANSPARENT as i32);SetTextColor(dc,color);
    let mut r=r;let data=wide(s);DrawTextW(dc,data.as_ptr(),(data.len()-1) as i32,&mut r,flags|DT_NOPREFIX|DT_END_ELLIPSIS);
    SelectObject(dc,previous);
}}
// Layout and drawing share mask metrics, including fractional glyph advances.
pub fn label_width(dc:HDC,name:&str,font:HFONT,color:u32)->i32{
    unsafe{text::natural_width(name,font,color)}.unwrap_or_else(||width(dc,name,font))
}
pub fn width(dc:HDC,s:&str,font:HFONT)->i32 {unsafe{
    let previous=SelectObject(dc,font);let s=wide(s);let mut size=Default::default();
    GetTextExtentPoint32W(dc,s.as_ptr(),(s.len()-1) as i32,&mut size);SelectObject(dc,previous);size.cx
}}

thread_local!{static HOVERED:Cell<HWND>=const{Cell::new(null_mut())};}
pub fn hovered(hwnd:HWND)->bool { HOVERED.with(|v|v.get()==hwnd) }
unsafe extern "system" fn button_proc(hwnd:HWND,msg:u32,wp:usize,lp:isize,id:usize,_:usize)->isize{
    if GetDlgCtrlID(hwnd)==crate::ui::RESIZE_HANDLE as i32{
        match msg {
            WM_NCHITTEST=>return HTTRANSPARENT as isize,
            WM_GETDLGCODE=>return DLGC_WANTARROWS as isize,
            WM_KEYDOWN if wp==VK_UP as usize || wp==VK_DOWN as usize=>{
                PostMessageW(GetParent(hwnd),WM_COMMAND,if wp==VK_UP as usize{188}else{189},hwnd as _);return 0;
            }
            _=>{}
        }
    }
    match msg {
        // Every owner-drawn button fills its complete client rectangle.
        WM_ERASEBKGND=>return 1,
        WM_LBUTTONDOWN|WM_LBUTTONDBLCLK=>keyboard_navigation(false),
        WM_MOUSEMOVE if !hovered(hwnd)=>{
            HOVERED.with(|v|{let old=v.replace(hwnd);if !old.is_null(){InvalidateRect(old,null(),0);}});
            let mut event=TRACKMOUSEEVENT{cbSize:std::mem::size_of::<TRACKMOUSEEVENT>() as _,dwFlags:TME_LEAVE,hwndTrack:hwnd,dwHoverTime:0};
            TrackMouseEvent(&mut event);InvalidateRect(hwnd,null(),0);
        }
        WM_MOUSELEAVE|WM_NCDESTROY=>{
            if hovered(hwnd){HOVERED.with(|v|v.set(null_mut()));InvalidateRect(hwnd,null(),0);}
            if msg==WM_NCDESTROY {RemoveWindowSubclass(hwnd,Some(button_proc),id);}
        }
        WM_SETCURSOR=>{SetCursor(LoadCursorW(null_mut(),IDC_HAND));return 1;}
        _=>{}
    }
    DefSubclassProc(hwnd,msg,wp,lp)
}
pub fn install_button(hwnd:HWND){unsafe{SetWindowSubclass(hwnd,Some(button_proc),0xB017,0);}}

// The artwork is an alpha atlas of the same Lucide strokes used by Buddy's React renderer.
// Downsample the coverage in the current theme colors at the effective monitor DPI.
#[repr(usize)]
#[derive(Copy,Clone,PartialEq)]
pub enum Icon{Home,Quick,Clipboard,Note,Bell,Widgets,Devices,Settings,Up,Down,Plus,Search,Pencil,Clock,More,Timer,Music,External,Pin,Save,Trash,Close,Calendar,BellOff,PanelTop,Palette,BellRing,Folder,Mic,Volume,Camera,Video,Check,Previous,Next,Pause,Play,Sliders,Refresh,RotateCcw,Flag,Notebook}
fn atlas()->&'static image::GrayImage {
    static IMAGE:OnceLock<image::GrayImage>=OnceLock::new();
    IMAGE.get_or_init(||image::load_from_memory(include_bytes!("island-icons.png")).expect("Buddy icon atlas").into_luma8())
}
pub fn icon(dc:HDC,x:i32,y:i32,size:i32,id:Icon,ink:u32,base:u32){
    atlas_icon(dc,x,y,size,atlas(),id as usize,ink,base);
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct IconKey {
    atlas: *const image::GrayImage,
    index: usize,
    size: i32,
    ink: u32,
    base: u32,
}

thread_local! {
    static ICON_PIXELS: std::cell::RefCell<std::collections::VecDeque<(IconKey,std::rc::Rc<[u32]>)>> =
        const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
}

// The icon atlas is immutable. A focus, theme or DPI change uses a different
// key, while unchanged toolbar and card glyphs can reuse their native pixels.
pub(crate) fn atlas_icon(dc:HDC,x:i32,y:i32,size:i32,atlas:&'static image::GrayImage,index:usize,ink:u32,base:u32){
    if !(1..=160).contains(&size){return}
    let key=IconKey{atlas,index,size,ink,base};
    let pixels=ICON_PIXELS.with_borrow_mut(|cache|{
        if let Some(at)=cache.iter().position(|(cached,_)|*cached==key){
            let entry=cache.remove(at).unwrap();
            let pixels=std::rc::Rc::clone(&entry.1);
            cache.push_front(entry);
            return pixels
        }
        let side=size as usize;
        let offset=index*64;
        let mut pixels=Vec::with_capacity(side*side);
        for iy in 0..side{
            let sy=iy*64/side;let ey=((iy+1)*64/side).max(sy+1);
            for ix in 0..side{
                let sx=ix*64/side;let ex=((ix+1)*64/side).max(sx+1);
                let mut alpha=0;
                for row in sy..ey{
                    let begin=row*atlas.width() as usize+offset+sx;
                    alpha+=atlas.as_raw()[begin..begin+ex-sx].iter().map(|&a|u32::from(a)).sum::<u32>();
                }
                let color=mix(base,ink,alpha/((ex-sx)*(ey-sy)) as u32);
                pixels.push(((color&255)<<16)|(color&0xff00)|((color>>16)&255));
            }
        }
        let pixels:std::rc::Rc<[u32]>=pixels.into();
        cache.push_front((key,std::rc::Rc::clone(&pixels)));
        let mut count=cache.iter().map(|(_,p)|p.len()).sum::<usize>();
        while count>64*1024 || cache.len()>128{
            count-=cache.pop_back().unwrap().1.len();
        }
        pixels
    });
    let mut info=BITMAPINFO::default();
    info.bmiHeader=BITMAPINFOHEADER{biSize:std::mem::size_of::<BITMAPINFOHEADER>() as _,biWidth:size,biHeight:-size,biPlanes:1,biBitCount:32,biCompression:BI_RGB,..Default::default()};
    unsafe{SetDIBitsToDevice(dc,x,y,size as _,size as _,0,0,0,size as _,pixels.as_ptr().cast(),&info,DIB_RGB_COLORS);}
}
