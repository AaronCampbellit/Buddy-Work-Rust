//! The optional compact pill hosted inside the Windows 11 taskbar.
//!
//! Windows has no supported API for this, so the pill is an ordinary child
//! window of the taskbar. A child shares its input queue with its parent's
//! thread. The pill therefore lives on its own thread, which never waits for
//! the island. A busy island must not be able to stall Explorer.
use crate::{chrome,ui::wide};
use std::{cell::RefCell,time::{Duration,Instant},ptr::{null,null_mut},sync::{Mutex,MutexGuard,atomic::{AtomicBool,AtomicIsize,Ordering::SeqCst},mpsc}};
use windows_sys::Win32::{Foundation::*,Graphics::Gdi::*,System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::WM_MOUSELEAVE,HiDpi::GetDpiForWindow,Input::KeyboardAndMouse::*,Shell::DragAcceptFiles,WindowsAndMessaging::*}};

/// Sent to the island window. `wp` is one of the values below.
pub(crate) const EVENT:u32=WM_APP+90;
pub(crate) const MOVED:usize=0;
pub(crate) const ENTER:usize=1;
pub(crate) const LEAVE:usize=2;
pub(crate) const CLICK:usize=3;
pub(crate) const MENU:usize=4;

const UPDATE:u32=WM_APP+91;
const MEASURED:u32=WM_APP+92;
const POLL:usize=1;
const REMEASURE:usize=2;
const POLL_MS:u32=500;
// Explorer publishes a button a moment after its window opens or closes.
const SETTLE_MS:u32=250;
// Pinning an app moves no window that can be watched, so also look now and then.
const REFRESH_POLLS:u32=30;
// Keep the last good position through brief gaps such as an Explorer restart.
const PATIENCE:Duration=Duration::from_secs(3);

/// Where the pill sits, in screen coordinates.
#[derive(Clone)]
pub(crate) struct Anchor{
    pub monitor:String,
    pub pill:RECT,
    /// The taskbar at its shown position, even while it is hidden automatically.
    pub bar:RECT,
    /// The taskbar is along the bottom edge, so the island opens upward.
    pub up:bool,
}
impl PartialEq for Anchor{
    fn eq(&self,o:&Self)->bool{
        self.monitor==o.monitor && self.up==o.up && same(self.pill,o.pill) && same(self.bar,o.bar)
    }
}
#[derive(Clone,Default,PartialEq)]
pub(crate) enum Status{
    /// The taskbar has not been measured yet.
    #[default] Pending,
    /// The taskbar is vertical, missing, or belongs to another shell.
    Unavailable,
    /// No room for the pill. The anchor marks the notification area, whose icon
    /// is then the only way in.
    Full(Anchor),
    At(Anchor),
}
#[derive(Clone,PartialEq)]
pub(crate) struct Request{
    pub owner:isize,
    pub monitor:String,
    pub caption:String,
    pub width:i32,
    pub height:i32,
    pub scale:f32,
    pub colors:chrome::Colors,
    pub visible:bool,
}
struct Shared{request:Option<Request>,status:Status}
static SHARED:Mutex<Shared>=Mutex::new(Shared{request:None,status:Status::Pending});
static CONTROLLER:AtomicIsize=AtomicIsize::new(0);
static PILL:AtomicIsize=AtomicIsize::new(0);
static STARTED:AtomicBool=AtomicBool::new(false);

fn shared()->MutexGuard<'static,Shared>{SHARED.lock().unwrap_or_else(|e|e.into_inner())}
fn same(a:RECT,b:RECT)->bool{crate::island::same_rect(a,b)}

pub(crate) fn status(monitor:&str)->Status{
    let s=shared();
    if s.request.as_ref().is_none_or(|r|r.monitor!=monitor){return Status::Pending}
    s.status.clone()
}
pub(crate) fn is_pill(hwnd:HWND)->bool{!hwnd.is_null() && hwnd as isize==PILL.load(SeqCst)}

/// Publishes the pill's content. `None` removes it from the taskbar.
pub(crate) fn sync(next:Option<Request>){
    {
        let mut s=shared();
        if s.request==next{return}
        let moved=s.request.as_ref().map(|r|&r.monitor)!=next.as_ref().map(|r|&r.monitor);
        if moved{s.status=Status::Pending;}
        s.request=next;
        if s.request.is_none() && !STARTED.load(SeqCst){return}
    }
    if !STARTED.swap(true,SeqCst){
        if std::thread::Builder::new().name("taskbar pill".into()).spawn(||unsafe{run()}).is_err(){
            STARTED.store(false,SeqCst);shared().status=Status::Unavailable;
        }
        return
    }
    let controller=CONTROLLER.load(SeqCst);
    // Before the window exists, run() reads the newest request itself.
    if controller!=0{unsafe{PostMessageW(controller as HWND,UPDATE,0,0);}}
}

/// A taskbar element, relative to the taskbar's top-left corner.
#[derive(Clone,Copy,Debug)]
struct Item{left:i32,right:i32,tray:bool,center_y:i32}

/// Chooses a free span for the pill. The space beside the notification area is
/// preferred, then the next one to the left. A narrower pill is used when no gap
/// fits the complete caption.
fn choose_gap(length:i32,items:&[Item],wanted:i32,least:i32,gap:i32)->Option<(i32,i32)>{
    let end=items.iter().filter(|i|i.tray).map(|i|i.left).min()?.min(length);
    let mut taken=items.iter().filter(|i|!i.tray && i.right>0 && i.left<end).map(|i|(i.left,i.right)).collect::<Vec<_>>();
    // Without a single app or Start button the measurement is incomplete.
    if taken.is_empty(){return None}
    taken.sort_unstable();
    let mut free=Vec::new();let mut at=0;
    for (left,right) in taken{
        if left>at{free.push((at,left));}
        at=at.max(right);
    }
    if end>at{free.push((at,end));}
    let usable=|&(a,b):&(i32,i32)|b-a-2*gap;
    let span=free.iter().rev().find(|s|usable(s)>=wanted)
        .or_else(||free.iter().max_by_key(|s|usable(s)).filter(|s|usable(s)>=least))?;
    let width=wanted.min(usable(span));
    // Sit against the notification area, or as far left as the other gap allows.
    // Its right side moves whenever a centered app button is added.
    let x=if span.1==end{span.1-gap-width}else{span.0+gap};
    Some((x,width))
}

type Measurement=(isize,Vec<Item>);
struct Controller{
    window:HWND,
    pill:HWND,
    bar:HWND,
    items:Option<Measurement>,
    jobs:mpsc::Sender<isize>,
    results:mpsc::Receiver<Option<Measurement>>,
    busy:bool,
    again:bool,
    polls:u32,
    missing_since:Option<Instant>,
    /// Edges of the notification area and the Start button when last measured.
    edges:(i32,i32),
    painted:Option<Painted>,
    hot:bool,
    shellhook:u32,
    taskbar_created:u32,
}
#[derive(Clone,PartialEq)]
struct Painted{caption:String,size:(i32,i32),font:i32,edge:i32,colors:chrome::Colors,hot:bool}

thread_local!{static STATE:RefCell<Option<Controller>>=const{RefCell::new(None)};}
fn with_state(f:impl FnOnce(&mut Controller)){
    // Creating or moving the pill sends messages to this thread again.
    STATE.with(|s|if let Ok(mut s)=s.try_borrow_mut(){if let Some(s)=s.as_mut(){f(s);}});
}
fn notify(event:usize,value:isize){
    let owner=shared().request.as_ref().map(|r|r.owner);
    if let Some(owner)=owner{unsafe{PostMessageW(owner as HWND,EVENT,event,value);}}
}

unsafe fn process(hwnd:HWND)->u32{let mut pid=0;GetWindowThreadProcessId(hwnd,&mut pid);pid}
unsafe fn monitor(hwnd:HWND)->Option<(String,RECT)>{
    let mut info=MONITORINFOEXW::default();
    info.monitorInfo.cbSize=std::mem::size_of_val(&info) as u32;
    if GetMonitorInfoW(MonitorFromWindow(hwnd,MONITOR_DEFAULTTONEAREST),(&mut info as *mut MONITORINFOEXW).cast())==0{return None}
    let n=info.szDevice.iter().position(|&c|c==0).unwrap_or(info.szDevice.len());
    Some((String::from_utf16_lossy(&info.szDevice[..n]),info.monitorInfo.rcMonitor))
}
unsafe fn find_bar(target:&str)->HWND{
    for class in [windows_sys::w!("Shell_TrayWnd"),windows_sys::w!("Shell_SecondaryTrayWnd")]{
        let mut bar=null_mut();
        loop{
            bar=FindWindowExW(null_mut(),bar,class,null());
            if bar.is_null(){break}
            if monitor(bar).is_some_and(|m|m.0==target){return bar}
        }
    }
    null_mut()
}

unsafe fn run(){
    let instance=GetModuleHandleW(null());
    let hidden=windows_sys::w!("BuddyTaskbarController");let class=windows_sys::w!("BuddyTaskbarPill");
    RegisterClassW(&WNDCLASSW{lpfnWndProc:Some(controller_proc),hInstance:instance,lpszClassName:hidden,..Default::default()});
    RegisterClassW(&WNDCLASSW{lpfnWndProc:Some(pill_proc),hInstance:instance,lpszClassName:class,hCursor:LoadCursorW(null_mut(),IDC_HAND),..Default::default()});
    // Message-only windows do not receive the shell's broadcasts.
    let window=CreateWindowExW(WS_EX_TOOLWINDOW|WS_EX_NOACTIVATE,hidden,null(),WS_POPUP,0,0,0,0,null_mut(),null_mut(),instance,null());
    if window.is_null(){
        shared().status=Status::Unavailable;STARTED.store(false,SeqCst);notify(MOVED,0);return
    }
    let (jobs,inbox)=mpsc::channel();let (outbox,results)=mpsc::channel();
    let reply=window as isize;
    // Accessibility calls cross into Explorer. Keep them away from the thread
    // that must keep answering for the pill.
    let measuring=std::thread::Builder::new().name("taskbar measure".into()).spawn(move||measure::worker(inbox,outbox,reply)).is_ok();
    if !measuring{shared().status=Status::Unavailable;}
    STATE.set(Some(Controller{window,pill:null_mut(),bar:null_mut(),items:None,jobs,results,busy:false,again:false,polls:0,missing_since:None,
        edges:(0,0),painted:None,hot:false,shellhook:RegisterWindowMessageW(windows_sys::w!("SHELLHOOK")),
        taskbar_created:RegisterWindowMessageW(windows_sys::w!("TaskbarCreated"))}));
    CONTROLLER.store(window as isize,SeqCst);
    RegisterShellHookWindow(window);
    with_state(|s|s.update(true));
    let mut msg=MSG::default();
    while GetMessageW(&mut msg,null_mut(),0,0)>0{DispatchMessageW(&msg);}
}

impl Controller{
    /// `measure` is false while handling a result, so a failed one waits for the timer.
    unsafe fn update(&mut self,measure:bool){
        let Some(request)=shared().request.clone() else{
            KillTimer(self.window,POLL);KillTimer(self.window,REMEASURE);
            self.remove();self.bar=null_mut();self.items=None;self.missing_since=None;self.polls=0;
            return
        };
        SetTimer(self.window,POLL,POLL_MS,None);
        let bar=find_bar(&request.monitor);
        if bar!=self.bar{
            self.remove();self.bar=bar;self.items=None;
        }
        if !self.pill.is_null() && IsWindow(self.pill)==0{self.remove();}
        if bar.is_null(){self.missed(Status::Unavailable);return}
        self.polls+=1;
        let tray=self.edge(bar,windows_sys::w!("TrayNotifyWnd"));
        // Centered buttons move Start whenever one is added or removed.
        let edges=(tray,self.edge(bar,windows_sys::w!("Start")));
        if measure && (self.items.is_none() || self.polls>=REFRESH_POLLS || edges!=self.edges){self.measure();}
        self.edges=edges;
        match self.locate(bar,tray,&request){
            Some(anchor)=>{self.missing_since=None;self.place(bar,&anchor,&request);self.publish(Status::At(anchor));}
            None=>self.missed(self.corner(bar,tray).map_or(Status::Unavailable,Status::Full)),
        }
    }
    fn missed(&mut self,status:Status){
        if self.missing_since.get_or_insert_with(Instant::now).elapsed()<PATIENCE{return}
        unsafe{self.remove();}
        self.publish(status);
    }
    fn publish(&self,status:Status){
        {let mut s=shared();if s.status==status{return}s.status=status;}
        notify(MOVED,0);
    }
    unsafe fn remove(&mut self){
        PILL.store(0,SeqCst);
        if !self.pill.is_null(){if IsWindow(self.pill)!=0{DestroyWindow(self.pill);}self.pill=null_mut();}
        self.painted=None;self.hot=false;
    }
    fn measure(&mut self){
        if self.busy{self.again=true;return}
        self.polls=0;self.again=false;
        self.busy=self.jobs.send(self.bar as isize).is_ok();
    }
    unsafe fn measured(&mut self){
        while let Ok(result)=self.results.try_recv(){
            self.busy=false;
            // Keep the previous answer when Explorer was too busy to reply.
            if let Some(result)=result.filter(|r|r.0==self.bar as isize){self.items=Some(result);}
        }
        if self.again{self.measure();}
        self.update(false);
    }
    /// The left edge of one of the taskbar's own windows, relative to the taskbar.
    unsafe fn edge(&self,bar:HWND,class:windows_sys::core::PCWSTR)->i32{
        let part=FindWindowExW(bar,null_mut(),class,null());
        let (mut r,mut b)=(RECT::default(),RECT::default());
        if part.is_null() || GetWindowRect(part,&mut r)==0 || GetWindowRect(bar,&mut b)==0 || r.right<=r.left{return 0}
        r.left-b.left
    }
    /// Where the island opens when only the notification icon is left.
    unsafe fn corner(&self,bar:HWND,tray:i32)->Option<Anchor>{
        let (monitor,screen)=monitor(bar)?;
        let mut r=RECT::default();
        if GetWindowRect(bar,&mut r)==0{return None}
        let (length,thickness)=(r.right-r.left,r.bottom-r.top);
        if thickness<1 || length<=thickness{return None}
        let up=(r.top+r.bottom)/2>=(screen.top+screen.bottom)/2;
        let top=if up{screen.bottom-thickness}else{screen.top};
        let left=r.left+if tray>0{tray}else{length};
        Some(Anchor{monitor,up,bar:RECT{left:r.left,top,right:r.right,bottom:top+thickness},
            pill:RECT{left,top,right:r.right,bottom:top+thickness}})
    }
    unsafe fn locate(&self,bar:HWND,tray:i32,request:&Request)->Option<Anchor>{
        let (monitor,screen)=monitor(bar)?;
        let mut r=RECT::default();
        if GetWindowRect(bar,&mut r)==0{return None}
        let (length,thickness)=(r.right-r.left,r.bottom-r.top);
        // Side taskbars are too narrow for the caption.
        if thickness<1 || length<=thickness{return None}
        let up=(r.top+r.bottom)/2>=(screen.top+screen.bottom)/2;
        let dpi=GetDpiForWindow(bar).max(96) as f32/96.0;
        let px=|n:f32|(n*dpi).round() as i32;
        let mut items=self.items.as_ref().filter(|m|m.0==bar as isize)?.1.clone();
        let center=items.iter().find(|i|!i.tray).map_or(thickness/2,|i|i.center_y);
        if tray>0{items.push(Item{left:tray,right:length,tray:true,center_y:center});}
        // Leave room for other programs that also place a window here.
        let owner=process(bar);
        let mut other=GetTopWindow(bar);
        while !other.is_null(){
            let mut o=RECT::default();
            if other!=self.pill && IsWindowVisible(other)!=0 && process(other)!=owner && GetWindowRect(other,&mut o)!=0 && o.right>o.left{
                items.push(Item{left:o.left-r.left,right:o.right-r.left,tray:false,center_y:center});
            }
            other=GetWindow(other,GW_HWNDNEXT);
        }
        let height=request.height.min(thickness-px(8.0)).max(px(16.0));
        let (x,width)=choose_gap(length,&items,request.width,px(56.0),px(6.0))?;
        // While hidden automatically, the taskbar rests outside the screen.
        let top=if up{screen.bottom-thickness}else{screen.top};
        let y=(center-height/2).clamp(0,(thickness-height).max(0));
        Some(Anchor{monitor,up,bar:RECT{left:r.left,top,right:r.right,bottom:top+thickness},
            pill:RECT{left:r.left+x,top:top+y,right:r.left+x+width,bottom:top+y+height}})
    }
    unsafe fn place(&mut self,bar:HWND,anchor:&Anchor,request:&Request){
        let (x,y)=(anchor.pill.left-anchor.bar.left,anchor.pill.top-anchor.bar.top);
        let size=(anchor.pill.right-anchor.pill.left,anchor.pill.bottom-anchor.pill.top);
        if self.pill.is_null(){
            self.pill=CreateWindowExW(WS_EX_LAYERED|WS_EX_NOACTIVATE|WS_EX_TOOLWINDOW|WS_EX_NOPARENTNOTIFY,windows_sys::w!("BuddyTaskbarPill"),
                wide(&request.caption).as_ptr(),WS_CHILD,x,y,size.0,size.1,bar,null_mut(),GetModuleHandleW(null()),null());
            if self.pill.is_null(){return}
            DragAcceptFiles(self.pill,1);
            PILL.store(self.pill as isize,SeqCst);
        }
        let mut now=RECT::default();GetWindowRect(self.pill,&mut now);
        let mut live=RECT::default();GetWindowRect(bar,&mut live);
        if (now.left-live.left,now.top-live.top,now.right-now.left,now.bottom-now.top)!=(x,y,size.0,size.1){
            SetWindowPos(self.pill,null_mut(),x,y,size.0,size.1,SWP_NOACTIVATE|SWP_NOZORDER|SWP_NOOWNERZORDER);
        }
        self.paint(request,size,GetDpiForWindow(bar).max(96) as f32/96.0);
        // Explorer recreates its content window after some display changes.
        let owner=process(bar);let mut above=GetWindow(self.pill,GW_HWNDPREV);let mut covered=false;
        while !above.is_null(){covered|=process(above)==owner;above=GetWindow(above,GW_HWNDPREV);}
        if covered{SetWindowPos(self.pill,HWND_TOP,0,0,0,0,SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE|SWP_NOOWNERZORDER);}
        if (GetWindowLongW(self.pill,GWL_STYLE) as u32&WS_VISIBLE!=0)!=request.visible{
            ShowWindow(self.pill,if request.visible{SW_SHOWNOACTIVATE}else{SW_HIDE});
        }
    }
    unsafe fn paint(&mut self,request:&Request,size:(i32,i32),dpi:f32){
        // A zoomed caption must still fit the fixed height of the taskbar.
        let font=((14.0*request.scale).round() as i32).min(size.1*11/20).max(8);
        let next=Painted{caption:request.caption.clone(),size,font,edge:(dpi.round() as i32).max(1),colors:request.colors,hot:self.hot};
        if self.painted.as_ref()==Some(&next){return}
        if self.painted.as_ref().is_none_or(|p|p.caption!=next.caption){SetWindowTextW(self.pill,wide(&next.caption).as_ptr());}
        if draw(self.pill,&next){self.painted=Some(next);}
    }
    unsafe fn hover(&mut self,on:bool){
        if self.hot==on{return}
        self.hot=on;
        let request=shared().request.clone();
        let mut r=RECT::default();
        if let Some(request)=request.filter(|_|!self.pill.is_null() && GetClientRect(self.pill,&mut r)!=0){
            self.paint(&request,(r.right,r.bottom),GetDpiForWindow(self.bar).max(96) as f32/96.0);
        }
    }
}

/// Coverage of one pixel by a rounded rectangle inset by `inset`, from 0 to 1.
fn coverage(x:i32,y:i32,(w,h):(i32,i32),radius:f32,inset:f32)->f32{
    let (px,py)=(x as f32+0.5-w as f32/2.0,y as f32+0.5-h as f32/2.0);
    let r=(radius-inset).max(0.0);
    let dx=px.abs()-(w as f32/2.0-inset-r);let dy=py.abs()-(h as f32/2.0-inset-r);
    let outside=(dx.max(0.0).powi(2)+dy.max(0.0).powi(2)).sqrt()+dx.max(dy).min(0.0)-r;
    (0.5-outside).clamp(0.0,1.0)
}
unsafe fn draw(pill:HWND,p:&Painted)->bool{
    let (w,h)=p.size;
    if w<1 || h<1{return false}
    let dc=CreateCompatibleDC(null_mut());if dc.is_null(){return false}
    let mut info=BITMAPINFO::default();
    info.bmiHeader=BITMAPINFOHEADER{biSize:std::mem::size_of::<BITMAPINFOHEADER>() as _,biWidth:w,biHeight:-h,biPlanes:1,biBitCount:32,biCompression:BI_RGB,..Default::default()};
    let mut data=null_mut();
    let image=CreateDIBSection(dc,&info,DIB_RGB_COLORS,&mut data,null_mut(),0);
    if image.is_null() || data.is_null(){DeleteDC(dc);return false}
    let old=SelectObject(dc,image);
    let (bg,_,ink,accent)=p.colors;
    let face=if p.hot{chrome::mix(bg,ink,18)}else{bg};
    let edge=if p.hot{chrome::mix(bg,accent,110)}else{chrome::divider(p.colors)};
    let all=RECT{left:0,top:0,right:w,bottom:h};
    chrome::fill(dc,all,face);
    let mut face_font=LOGFONTW{lfHeight:-p.font,lfWeight:650,lfQuality:ANTIALIASED_QUALITY,..Default::default()};
    let family=wide("Segoe UI Variable Text");face_font.lfFaceName[..family.len()].copy_from_slice(&family);
    let font=CreateFontIndirectW(&face_font);
    let pad=p.font*4/7;
    chrome::text(dc,RECT{left:pad,right:w-pad,..all},&p.caption,font,ink,DT_CENTER|DT_VCENTER|DT_SINGLELINE);
    GdiFlush();
    // GDI does not write alpha. Derive it, the border and the smooth corners
    // from the outline. Layered windows take premultiplied colors.
    let radius=h as f32/2.0;
    let edge_rgb=[(edge>>16)&255,(edge>>8)&255,edge&255];
    let pixels=std::slice::from_raw_parts_mut(data.cast::<u32>(),(w*h) as usize);
    for y in 0..h{for x in 0..w{
        let pixel=&mut pixels[(y*w+x) as usize];
        let outer=coverage(x,y,p.size,radius,0.0);let inner=coverage(x,y,p.size,radius,p.edge as f32);
        let mut value=(outer*255.0).round() as u32;
        value<<=24;
        for (i,shift) in [0u32,8,16].into_iter().enumerate(){
            let inside=((*pixel>>shift)&255) as f32;
            value|=(((edge_rgb[i] as f32*(1.0-inner)+inside*inner)*outer).round() as u32)<<shift;
        }
        *pixel=value;
    }}
    let blend=BLENDFUNCTION{BlendOp:AC_SRC_OVER as u8,BlendFlags:0,SourceConstantAlpha:255,AlphaFormat:AC_SRC_ALPHA as u8};
    let ok=UpdateLayeredWindow(pill,null_mut(),null(),&SIZE{cx:w,cy:h},dc,&POINT::default(),0,&blend,ULW_ALPHA)!=0;
    SelectObject(dc,old);DeleteObject(image);DeleteDC(dc);
    // A running timer draws a new caption every second. Keep none of them.
    chrome::clear_label_cache();DeleteObject(font);
    ok
}

unsafe extern "system" fn controller_proc(hwnd:HWND,msg:u32,wp:usize,lp:isize)->isize{
    match msg{
        UPDATE=>{with_state(|s|s.update(true));return 0}
        MEASURED=>{with_state(|s|s.measured());return 0}
        WM_TIMER if wp==POLL=>{with_state(|s|s.update(true));return 0}
        WM_TIMER if wp==REMEASURE=>{KillTimer(hwnd,REMEASURE);with_state(|s|if !s.bar.is_null(){s.measure();});return 0}
        WM_DISPLAYCHANGE=>{SetTimer(hwnd,REMEASURE,SETTLE_MS,None);}
        _=>{}
    }
    let mut opened=false;let mut recreated=false;
    with_state(|s|{opened=msg==s.shellhook;recreated=msg==s.taskbar_created;});
    // Window created, destroyed or replaced: the app buttons may have changed.
    if opened && matches!(wp&0x7fff,1|2|13) && shared().request.is_some(){SetTimer(hwnd,REMEASURE,SETTLE_MS,None);}
    if recreated{with_state(|s|s.update(true));}
    DefWindowProcW(hwnd,msg,wp,lp)
}
unsafe extern "system" fn pill_proc(hwnd:HWND,msg:u32,wp:usize,lp:isize)->isize{
    match msg{
        // Hover and clicks open Buddy without activating the taskbar.
        WM_MOUSEACTIVATE=>MA_NOACTIVATE as isize,
        WM_MOUSEMOVE=>{
            let mut entered=false;
            with_state(|s|{entered=!s.hot;s.hover(true);});
            if entered{
                let mut track=TRACKMOUSEEVENT{cbSize:std::mem::size_of::<TRACKMOUSEEVENT>() as _,dwFlags:TME_LEAVE,hwndTrack:hwnd,dwHoverTime:0};
                TrackMouseEvent(&mut track);notify(ENTER,0);
            }
            0
        }
        WM_MOUSELEAVE=>{with_state(|s|s.hover(false));notify(LEAVE,0);0}
        WM_LBUTTONUP=>{notify(CLICK,0);0}
        WM_RBUTTONUP=>{
            let mut at=POINT{x:lp as i16 as i32,y:(lp>>16) as i16 as i32};ClientToScreen(hwnd,&mut at);
            notify(MENU,((at.y as u16 as isize)<<16)|at.x as u16 as isize);0
        }
        // Do not let the taskbar add its own menu.
        WM_CONTEXTMENU=>0,
        WM_DROPFILES=>{
            let owner=shared().request.as_ref().map(|r|r.owner);
            if let Some(owner)=owner{PostMessageW(owner as HWND,WM_DROPFILES,wp,lp);}
            0
        }
        _=>DefWindowProcW(hwnd,msg,wp,lp)
    }
}

/// Reads the app button positions. Windows 11 draws them in one XAML surface,
/// so their windows no longer describe them and accessibility is the only source.
mod measure{
    use super::*;
    use windows::Win32::{Foundation::HWND as Window,System::Com::*,UI::Accessibility::*};

    pub(super) fn worker(inbox:mpsc::Receiver<isize>,outbox:mpsc::Sender<Option<Measurement>>,reply:isize){unsafe{
        let com=CoInitializeEx(None,COINIT_MULTITHREADED).is_ok();
        let automation=connect();
        while let Ok(mut bar)=inbox.recv(){
            while let Ok(newer)=inbox.try_recv(){bar=newer;}
            let found=automation.as_ref().and_then(|a|read(a,bar as HWND)).map(|items|(bar,items));
            if outbox.send(found).is_err(){break}
            PostMessageW(reply as HWND,MEASURED,0,0);
        }
        drop(automation);
        if com{CoUninitialize();}
    }}
    unsafe fn connect()->Option<IUIAutomation>{
        let automation:IUIAutomation2=CoCreateInstance(&CUIAutomation8,None,CLSCTX_INPROC_SERVER).ok()?;
        // The defaults wait up to 20 seconds for an unresponsive Explorer.
        let _=automation.SetConnectionTimeout(1000);let _=automation.SetTransactionTimeout(2000);
        windows_core::Interface::cast(&automation).ok()
    }
    unsafe fn read(automation:&IUIAutomation,bar:HWND)->Option<Vec<Item>>{
        // Start below the taskbar window. Searching from the taskbar itself
        // would include the pill and make Explorer wait for this process.
        let surface=FindWindowExW(bar,null_mut(),windows_sys::w!("Windows.UI.Composition.DesktopWindowContentBridge"),null());
        let mut frame=RECT::default();
        if surface.is_null() || GetWindowRect(bar,&mut frame)==0{return None}
        let root=automation.ElementFromHandle(Window(surface.cast())).ok()?;
        let cache=automation.CreateCacheRequest().ok()?;
        for property in [UIA_BoundingRectanglePropertyId,UIA_ClassNamePropertyId,UIA_AutomationIdPropertyId,UIA_ControlTypePropertyId]{cache.AddProperty(property).ok()?;}
        // Only cached values are used. Explorer keeps no references for them.
        cache.SetAutomationElementMode(AutomationElementMode_None).ok()?;
        let all=root.FindAllBuildCache(TreeScope_Descendants,&automation.CreateTrueCondition().ok()?,&cache).ok()?;
        let width=frame.right-frame.left;
        let mut items=Vec::new();
        for i in 0..all.Length().ok()?{
            let Ok(element)=all.GetElement(i) else{continue};
            let Ok(r)=element.CachedBoundingRectangle() else{continue};
            // Containers span the taskbar and say nothing about free space.
            if r.right<=r.left || r.bottom<=r.top || element.CachedControlType().is_ok_and(|t|t==UIA_PaneControlTypeId) || r.right-r.left>width*3/4{continue}
            let class=element.CachedClassName().map(|s|s.to_string()).unwrap_or_default();
            let id=element.CachedAutomationId().map(|s|s.to_string()).unwrap_or_default();
            items.push(Item{left:r.left-frame.left,right:r.right-frame.left,center_y:(r.top+r.bottom)/2-frame.top,
                tray:class.starts_with("SystemTray.") || matches!(id.as_str(),"SystemTrayIcon"|"NotifyItemIcon")});
        }
        (!items.is_empty()).then_some(items)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn item(left:i32,right:i32)->Item{Item{left,right,tray:false,center_y:24}}
    fn tray(left:i32,right:i32)->Item{Item{left,right,tray:true,center_y:24}}
    #[test]
    fn pill_sits_beside_the_notification_area_and_never_covers_a_button(){
        // The measured layout of a centered 1280 pixel Windows 11 taskbar.
        let bar=[item(420,465),item(465,509),item(817,861),tray(1098,1130),tray(1268,1280)];
        assert_eq!(choose_gap(1280,&bar,180,56,6),Some((912,180)));
        // Too wide for the right gap, so the larger free span on the left wins.
        assert_eq!(choose_gap(1280,&bar,300,56,6),Some((6,300)));
        // The other gap starts after the Widgets button. Stay beside that button,
        // because the app buttons on the far side keep moving.
        let weather=[item(0,120),item(620,1040),tray(1098,1280)];
        assert_eq!(choose_gap(1280,&weather,180,56,6),Some((126,180)));
        // Nothing fits the caption. The widest gap holds a shorter pill.
        assert_eq!(choose_gap(1280,&bar,700,56,6),Some((6,408)));
    }
    #[test]
    fn crowded_or_unmeasured_taskbars_have_no_place_for_the_pill(){
        let full=[item(0,1060),tray(1098,1280)];
        assert_eq!(choose_gap(1280,&full,180,56,6),None);
        assert_eq!(choose_gap(1280,&[tray(1098,1280)],180,56,6),None);
        assert_eq!(choose_gap(1280,&[item(0,45)],180,56,6),None);
        // Overlapping and nested elements count once.
        let nested=[item(0,300),item(10,40),item(250,500),tray(700,800)];
        assert_eq!(choose_gap(800,&nested,150,56,6),Some((544,150)));
    }
    #[test]
    fn outline_is_opaque_inside_smooth_at_the_corner_and_clear_outside(){
        let size=(180,40);
        assert_eq!(coverage(90,20,size,20.0,0.0),1.0);
        assert_eq!(coverage(0,0,size,20.0,0.0),0.0);
        assert_eq!(coverage(90,0,size,20.0,0.0),1.0);
        assert!((0..20).any(|x|{let c=coverage(x,4,size,20.0,0.0);c>0.1 && c<0.9}));
        assert_eq!(coverage(90,0,size,20.0,1.0),0.0,"the border occupies the outer pixel");
    }
}
