pub(crate) mod blackout;
pub(crate) mod quick;
use crate::{core,devices,island,side_widgets,taskbar,ui::wide,Ui};
use std::cell::RefCell;
use std::{ptr::{null,null_mut},time::{Duration,Instant}};
use windows_sys::Win32::{Foundation::*,Graphics::Gdi::*,System::{DataExchange::*,LibraryLoader::GetModuleHandleW,Memory::*,Ole::CF_UNICODETEXT,Registry::*,SystemInformation::GetLocalTime,Threading::*},UI::{Accessibility::{HIGHCONTRASTW,HCF_HIGHCONTRASTON},HiDpi::*,Input::KeyboardAndMouse::*,Shell::*,WindowsAndMessaging::*}};

pub const CALLBACK:u32=WM_APP+25;
pub const REVEAL:u32=WM_APP+26;
pub fn focus(h:HWND){unsafe{SetFocus(h);}}
pub fn dpi(h:HWND)->u32{unsafe{GetDpiForWindow(h).max(96)}}
pub fn confirm(ui:&Ui,s:&str)->bool{unsafe{MessageBoxW(ui.hwnd.0,wide(s).as_ptr(),wide("Buddy").as_ptr(),MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2)==IDYES}}
pub fn clock(mode: &str, custom: &str) -> String {
    if mode=="custom"{return custom.to_owned()}
    #[link(name="kernel32")]
    extern "system" {
        fn GetTimeFormatEx(locale:*const u16,flags:u32,time:*const SYSTEMTIME,format:*const u16,out:*mut u16,size:i32)->i32;
        fn GetDateFormatEx(locale:*const u16,flags:u32,time:*const SYSTEMTIME,format:*const u16,out:*mut u16,size:i32,calendar:*const u16)->i32;
        fn GetLocaleInfoEx(locale:*const u16,key:u32,out:*mut u16,size:i32)->i32;
    }
    let mut local=SYSTEMTIME::default();
    let mut out=[0u16;128];
    unsafe{GetLocalTime(&mut local);}
    let n=unsafe{GetTimeFormatEx(null(),2,&local,null(),out.as_mut_ptr(),128)};
    let time=if n>1{String::from_utf16_lossy(&out[..n as usize-1])}else{format!("{:02}:{:02}",local.wHour,local.wMinute)};
    if mode!="date" && mode!="time-date"{return time}
    let n=unsafe{GetLocaleInfoEx(null(),0x0078,out.as_mut_ptr(),128)};
    let pattern=if n>1 {String::from_utf16_lossy(&out[..n as usize-1]).replace("MMMM","MMM")}else{"MMM d".to_owned()};
    let n=unsafe{GetDateFormatEx(null(),0,&local,wide(&pattern).as_ptr(),out.as_mut_ptr(),128,null())};
    let day=if n>1{String::from_utf16_lossy(&out[..n as usize-1])}else{format!("{:04}-{:02}-{:02}",local.wYear,local.wMonth,local.wDay)};
    if mode=="date"{day}else{format!("{}  {}",time,day)}
}
unsafe extern "system" fn enum_monitor(h:HMONITOR,_:HDC,_:*mut RECT,ctx:isize)->i32{
    let list=&mut *(ctx as *mut Vec<(String,RECT,bool,String)>);let mut i=MONITORINFOEXW::default();i.monitorInfo.cbSize=std::mem::size_of_val(&i) as u32;
    if GetMonitorInfoW(h,&mut i.monitorInfo)!=0{let n=i.szDevice.iter().position(|&p|p==0).unwrap_or(i.szDevice.len());let mut device=DISPLAY_DEVICEW::default();device.cb=std::mem::size_of_val(&device) as u32;
        let hardware=if EnumDisplayDevicesW(i.szDevice.as_ptr(),0,&mut device,EDD_GET_DEVICE_INTERFACE_NAME)!=0{
            let n=device.DeviceID.iter().position(|&c|c==0).unwrap_or(device.DeviceID.len());String::from_utf16_lossy(&device.DeviceID[..n])
        }else{String::new()};
        list.push((String::from_utf16_lossy(&i.szDevice[..n]),i.monitorInfo.rcWork,i.monitorInfo.dwFlags&1!=0,hardware));}1
}
pub fn screens()->Vec<(String,RECT,bool,String)>{let mut monitors=Vec::new();unsafe{EnumDisplayMonitors(null_mut(),null(),Some(enum_monitor),&mut monitors as *mut _ as isize);}monitors}
pub fn remember_display(ui:&mut Ui,name:&str){
    let matched=screens().into_iter().find(|d|d.0==name);
    core::set(ui,"display",name);
    let (hardware,bounds)=matched.map(|m|(m.3,format!("{},{},{},{}",m.1.left,m.1.top,m.1.right,m.1.bottom))).unwrap_or_default();
    core::set(ui,"displayHardware",&hardware);core::set(ui,"displayBounds",&bounds);
}
pub fn color_value(text:&str)->Option<u32>{
    let hex=text.strip_prefix('#')?;
    if hex.len()!=6 || !hex.bytes().all(|c|c.is_ascii_hexdigit()){return None}
    let rgb=u32::from_str_radix(hex,16).ok()?;
    Some(((rgb&0xff)<<16)|(rgb&0xff00)|((rgb>>16)&0xff))
}
pub fn palette(ui:&Ui)->(u32,u32,u32,u32){
    unsafe{
        let mut contrast=HIGHCONTRASTW::default();contrast.cbSize=std::mem::size_of_val(&contrast) as u32;
        if SystemParametersInfoW(SPI_GETHIGHCONTRAST,contrast.cbSize,(&mut contrast as *mut HIGHCONTRASTW).cast(),0)!=0 && (contrast.dwFlags&HCF_HIGHCONTRASTON)!=0{return (GetSysColor(COLOR_BTNFACE),GetSysColor(COLOR_WINDOW),GetSysColor(COLOR_WINDOWTEXT),GetSysColor(COLOR_WINDOWTEXT));}
        let mut light:u32=1;let mut size=4;
        RegGetValueW(HKEY_CURRENT_USER,wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),wide("AppsUseLightTheme").as_ptr(),RRF_RT_REG_DWORD,null_mut(),(&mut light as *mut u32).cast(),&mut size);
        let dark=match core::setting(ui,"theme","system"){"dark"=>true,"light"=>false,_=>light==0};
        let (dark_accent,light_accent,hue)=match core::setting(ui,"accent","cyan"){
            "ocean"=>("#74b5ff","#124f9e",Some(218.0)),"violet"=>("#bd9aff","#61349f",Some(265.0)),"rose"=>("#ff9dbb","#982247",Some(338.0)),
            "forest"=>("#73dfb1","#096342",Some(157.0)),"amber"=>("#f5c16b","#744707",Some(36.0)),_=>("#25d8f5","#007f9c",None)
        };
        let hsl=|h:f64,s:f64,l:f64|{
            let channel=|n:f64|{let k=(n+h/30.0)%12.0;let a=s*l.min(1.0-l);
                ((l-a*(k-3.0).min(9.0-k).clamp(-1.0,1.0))*255.0).round() as u32};
            channel(0.0)|(channel(8.0)<<8)|(channel(4.0)<<16)
        };
        let (bg,field,text)=match (dark,hue){
            (true,Some(h))=>(hsl(h,0.62,0.18),hsl(h,0.56,0.24),0xffffff),
            (false,Some(h))=>(hsl(h,0.82,0.88),hsl(h,0.76,0.94),hsl(h,0.65,0.13)),
            (true,None)=>(0x1b1712,0x27221b,0xfaf8f6),(false,None)=>(0xfbf9f7,0xf4f1ed,0x272017)
        };
        let selected=|key,default|color_value(core::setting(ui,key,"")).unwrap_or(default);
        (selected("customMain",bg),selected("customField",field),selected("customTextColor",text),selected("customAccent",color_value(if dark{dark_accent}else{light_accent}).unwrap()))

    }
}
pub const MOTION_TIMER:usize=9;
pub const COPY_TIMER:usize=12;
const GRACE:Duration=Duration::from_millis(300);
const REOPEN_DELAY:Duration=Duration::from_millis(1_200);

#[derive(Default)]
struct Interaction {
    pinned:bool,
    hover_blocked_until:Option<Instant>,
    copy_until:Option<Instant>,
    left_at:Option<Instant>,
    pointer_seen:bool,
    inside_body:bool,
    inside_union:bool,
    side_open_hold:bool,
    shortcut_point:Option<(i32,i32)>,
    drag:Option<(i32,i32)>,
    resized_height:Option<i32>,
    last_compact_size:(i32,i32),
    last_widgets:Vec<island::Widget>,
    taskbar:Option<taskbar::Anchor>,
}
thread_local! {static INTERACTION:RefCell<Interaction>=RefCell::new(Interaction::default());}

fn widget_list(ui:&Ui)->Vec<island::Widget>{
    use island::Widget::*;
    // Until the taskbar is measured, the cards have no place to stand.
    if core::setting(ui,"widgets","on")!="on" || taskbar_status(ui)==Some(taskbar::Status::Pending){return Vec::new()}
    let mut cards=Vec::new();
    if ui.call_state.is_some(){cards.push(Camera);}
    if core::widget_enabled(ui,"pomWidget","pomEnd"){cards.push(Focus);}
    if core::widget_enabled(ui,"watchWidget","watchStart"){cards.push(Stopwatch);}
    if core::widget_note(ui).is_some(){cards.push(Note);}
    if !crate::workspace::widget_text(ui).is_empty(){cards.push(Clipboard);}
    cards
}

type Display=(String,RECT,bool,String);
fn target_display(ui:&Ui)->Option<Display>{
    let displays=screens();
    let target=core::setting(ui,"display","primary");
    let hardware=core::setting(ui,"displayHardware","");
    let bounds=core::setting(ui,"displayBounds","");
    let requested=if target=="primary"{None}else if !hardware.is_empty(){
        displays.iter().find(|m|m.3==hardware)
    }else{
        displays.iter().find(|m|m.0==target).or_else(||displays.iter().find(|m|
            !bounds.is_empty() && format!("{},{},{},{}",m.1.left,m.1.top,m.1.right,m.1.bottom)==bounds))
    };
    requested.or_else(||displays.iter().find(|m|m.2)).or_else(||displays.first()).cloned()
}
/// `None` unless the taskbar placement is selected.
fn taskbar_status(ui:&Ui)->Option<taskbar::Status>{
    if core::setting(ui,"position","top-center")!="taskbar"{return None}
    Some(target_display(ui).map_or(taskbar::Status::Unavailable,|d|taskbar::status(&d.0)))
}
pub fn sync_taskbar(ui:&Ui){
    if core::setting(ui,"position","top-center")!="taskbar"{taskbar::sync(None);return}
    let Some(display)=target_display(ui) else{return};
    let (width,height)=ui.compact_size();
    taskbar::sync(Some(taskbar::Request{owner:ui.hwnd.0 as isize,monitor:display.0,caption:ui.compact_caption(),
        width:ui.px(width),height:ui.px(height),scale:ui.px(100) as f32/100.0,colors:ui.appearance,
        visible:!ui.locked && !ui.paused && !ui.suppressed && ui.hidden_until.is_none()}));
}
pub fn taskbar_event(ui:&mut Ui,event:usize,value:isize){
    match event{
        taskbar::MOVED=>position(ui),
        taskbar::ENTER|taskbar::LEAVE if ui.isolated=>pointer_at(ui,event==taskbar::ENTER,event==taskbar::ENTER),
        taskbar::ENTER|taskbar::LEAVE=>visibility(ui,false),
        taskbar::CLICK=>expand(ui,true),
        taskbar::MENU=>quick::show(ui,POINT{x:value as i16 as i32,y:(value>>16) as i16 as i32}),
        _=>{}
    }
}

pub fn position(ui:&mut Ui){
    let display=target_display(ui);
    let work=display.as_ref().map_or(RECT{left:0,top:0,right:1024,bottom:768},|d|d.1);
    let center=POINT{x:work.left+(work.right-work.left)/2,y:work.top+(work.bottom-work.top)/2};
    let monitor=unsafe{MonitorFromPoint(center,MONITOR_DEFAULTTONEAREST)};
    let (mut x_dpi,mut y_dpi)=(96u32,96u32);
    if unsafe{GetDpiForMonitor(monitor,MDT_EFFECTIVE_DPI,&mut x_dpi,&mut y_dpi)}<0{x_dpi=dpi(ui.hwnd.0)}
    ui.monitor_dpi=x_dpi.max(96);
    ui.zoom=crate::ui::slider::interface_scale(ui);
    let placement=match core::setting(ui,"position","top-center"){
        "top-left"=>island::Placement::Left,"top-right"=>island::Placement::Right,_=>island::Placement::Center
    };
    let height=INTERACTION.with(|i|i.borrow().resized_height)
        .unwrap_or_else(||core::setting(ui,"expandedHeight","300").parse().unwrap_or(300));
    // Give the canvas working room without changing the saved island height.
    let height=if ui.markup.is_some(){height.max(480)}else if ui.page=="calendar"{height.max(ui.calendar_height())}else{height};
    let widgets=widget_list(ui);
    ui.apply_appearance();
    let compact_size=ui.compact_size();
    let layout=island::Layout::sized(work,x_dpi,ui.zoom,placement,height,&widgets,compact_size,|w|
        side_widgets::widget_height(ui,w));
    let layout=match taskbar_status(ui){
        Some(taskbar::Status::At(anchor)|taskbar::Status::Full(anchor))=>{
            // A timer in the caption resizes the pill. Do not move an open island with it.
            let anchor=INTERACTION.with(|i|{
                let mut i=i.borrow_mut();
                let hold=ui.expanded && i.taskbar.as_ref().is_some_and(|a|a.monitor==anchor.monitor && a.up==anchor.up && island::same_rect(a.bar,anchor.bar));
                if !hold{i.taskbar=Some(anchor);}
                i.taskbar.clone().unwrap()
            });
            layout.from_taskbar(work,anchor.pill,anchor.bar,anchor.up)
        }
        // Without a usable taskbar only the notification icon and the shortcut
        // are left. Open from the lower right corner, never from the top.
        Some(taskbar::Status::Pending|taskbar::Status::Unavailable)=>{
            INTERACTION.with(|i|i.borrow_mut().taskbar=None);
            let edge=RECT{top:work.bottom,..work};
            layout.from_taskbar(work,RECT{left:work.right-ui.px(56),..edge},edge,true)
        }
        None=>{INTERACTION.with(|i|i.borrow_mut().taskbar=None);layout}
    };
    let host=layout.host;
    island::configure(layout,ui.expanded);
    ui.compact_label();
    INTERACTION.with(|i|{let mut state=i.borrow_mut();state.last_widgets=widgets;state.last_compact_size=compact_size;});
    unsafe{
        let mut old=RECT::default();GetWindowRect(ui.hwnd.0,&mut old);
        if !island::same_rect(old,host){
            let mut flags=SWP_NOACTIVATE|SWP_NOOWNERZORDER;
            // The prior rounded bottom is inside the new Year grid. Do not
            // copy the clipped client pixels across a calendar resize.
            if ui.page=="calendar" && old.bottom-old.top!=host.bottom-host.top {
                flags|=SWP_NOCOPYBITS;
            }
            SetWindowPos(ui.hwnd.0,HWND_TOPMOST,host.left,host.top,host.right-host.left,host.bottom-host.top,flags);
        }
    }
    crate::note_preview::validate(ui);
    if island::needs_tick() && reduce_motion(ui){
        island::request(ui.expanded,true);
        unsafe{KillTimer(ui.hwnd.0,MOTION_TIMER);}
    }
    render_frame(ui,true);
}
pub const COMMIT_PAGE:u32=WM_APP+27;
pub const OPEN_WIDGET_NOTE:u32=WM_APP+28;
pub const FIRST_NOTE_PULSE:u32=WM_APP+29;
thread_local!{static FIRST_NOTE:std::cell::Cell<bool>=const {std::cell::Cell::new(false)};}
pub fn take_first_note_pulse()->bool{FIRST_NOTE.take()}

pub fn finish_navigation(ui:&mut Ui){
    if island::frame().animating || !crate::workspace_masked(){return}
    crate::mask_workspace_for_animation(ui.hwnd.0,false);
    if let Some(page)=ui.pending_page.take(){
        if ui.expanded && !ui.suppressed && !ui.locked && !ui.paused{ui.navigate(page);crate::present_frame(ui.hwnd.0);return}
    }
    ui.layout();crate::present_frame(ui.hwnd.0);
}
fn render_frame(ui:&mut Ui,layout_changed:bool){
    let frame=island::frame();
    if frame.expanded && !frame.animating && ui.pending_widget_note.is_some(){
        if crate::note_preview::active(){
            // Keep the real, full-size note visible during the live HWND swap.
            ui.layout_motion_header();crate::present_frame(ui.hwnd.0);
            unsafe{PostMessageW(ui.hwnd.0,OPEN_WIDGET_NOTE,0,0);}
            return
        }
        side_widgets::finish_widget_open(ui);
    }
    // Keep the last full-width snapshot on screen until the requested page is
    // ready. Laying out and unmasking the obsolete live page first makes the
    // user wait for two complete workspace swaps.
    if !frame.animating && frame.expanded && ui.pending_page.is_some() && crate::workspace_masked(){
        ui.layout_motion_header();
        crate::present_frame(ui.hwnd.0);
        unsafe{PostMessageW(ui.hwnd.0,COMMIT_PAGE,0,0);}
        return
    }
    let full_layout=layout_changed || !frame.animating;
    if full_layout{
        crate::mask_workspace_for_animation(ui.hwnd.0,frame.animating);
    }
    if full_layout{
        ui.layout();
        if !frame.expanded && !frame.animating && unsafe{GetFocus()}==ui.hwnd.0{
            unsafe{SetFocus(GetDlgItem(ui.hwnd.0,crate::ui::COMPACT as i32));}
        }
        side_widgets::sync(ui);
    }else{
        // The workspace was laid out at its full size when the transition began.
        // Moving/repainting every live editor each frame causes missed first frames.
        ui.layout_motion_header();
    }
    crate::present_frame(ui.hwnd.0);

}

#[cfg(test)]
pub fn capture_transition_at(ui:&mut Ui,elapsed:Duration){
    island::sample_after(elapsed);
    render_frame(ui,false);
}
pub fn animate(ui:&mut Ui){
    let moving=island::frame().animating;
    island::sample();
    if moving{
        render_frame(ui,false);
        if ui.pending_widget_note.is_some() && !crate::note_preview::active() && island::frame().progress>0.0{
            unsafe{PostMessageW(ui.hwnd.0,OPEN_WIDGET_NOTE,0,0);}
        }
        // The first reveal can create an editor and several HWNDs. Its CSS
        // opacity clock begins once the strip is actually on screen.
        if !island::frame().animating{island::cards_presented();}
    }else{side_widgets::set_opacity(island::frame().widgets_alpha);}
    if !island::needs_tick(){unsafe{KillTimer(ui.hwnd.0,MOTION_TIMER);}}
}

pub fn motion_setting_changed(ui:&mut Ui){
    if island::needs_tick() && reduce_motion(ui){
        island::request(ui.expanded,true);
        render_frame(ui,true);
        unsafe{KillTimer(ui.hwnd.0,MOTION_TIMER);}
    }
}
pub fn reduce_motion(ui:&Ui)->bool{
    let mut enabled=1i32;
    let known=unsafe{SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION,0,(&mut enabled as *mut i32).cast(),0)}!=0;
    core::setting(ui,"motion","off")=="on" || (known && enabled==0)
}

fn change(ui:&mut Ui,open:bool,explicit:bool){
    if blackout::active(){return}
    let frame=island::frame();
    if !open && !explicit && INTERACTION.with(|i|i.borrow().pinned){return}
    if !open && ui.dirty_note && ui.page=="notes"{
        if let Err(reason)=core::save_note(ui){ui.status(&reason);return}
    }
    if !open{ui.pending_page=None;ui.pending_widget_note=None;crate::note_preview::dismiss();}
    if !open && explicit{
        INTERACTION.with(|i|{let mut i=i.borrow_mut();i.pinned=false;i.hover_blocked_until=Some(Instant::now()+REOPEN_DELAY);});
    }
    if open==ui.expanded{
        if open && explicit{
            ui.hidden_until=None;ui.suppressed=false;
            unsafe{ShowWindow(ui.hwnd.0,SW_SHOWNOACTIVATE);SetForegroundWindow(ui.hwnd.0);}
        }
        return
    }
    let opening=open && !ui.expanded;
    if opening && ui.pending_widget_note.is_none() {if let Err(reason)=side_widgets::flush(ui){ui.status(&reason);balloon(ui,"Buddy note",&reason);return}}
    if !open && ui.expanded {devices::leave(ui.page);ui.collapsed_at=Some(Instant::now());}
    if !open{
        unsafe{if IsChild(ui.hwnd.0,GetFocus())!=0{SetFocus(ui.hwnd.0);}}
    }
    ui.expanded=open;ui.opened_by_hover=open && !explicit;
    ui.hidden_until=None;ui.suppressed=false;
    INTERACTION.with(|i|{let mut i=i.borrow_mut();i.left_at=None;if opening{i.pointer_seen=i.inside_union || !explicit || {let mut p=POINT::default();unsafe{GetCursorPos(&mut p)!=0 && belongs_to_island(ui.hwnd.0,WindowFromPoint(p))}};}if !open{i.pointer_seen=false;i.side_open_hold=false;}});
    if opening {
        let elapsed=ui.collapsed_at.take().map(|t|t.elapsed());
        if ui.pending_widget_note.is_none() {
            let seconds=core::setting(ui,"retention","15").parse::<u64>().unwrap_or(15).min(600);
            let resume=elapsed.is_some_and(|duration|duration<Duration::from_secs(seconds));
            if elapsed.is_some() && !resume {ui.navigate("home");}
            // A clipboard capture must not replace the workspace being resumed.
            if !resume && !ui.isolated && !ui.paused && ui.page=="home"{let _=crate::workspace::open_fresh(ui);}
        }
    }
    FIRST_NOTE.set(false);
    island::request(open,reduce_motion(ui));
    if frame.expanded!=open || frame.animating {
        // The live workspace already occupies its expanded bounds on both legs
        // of a reversal. Keep its snapshot and move only the persistent header.
        let moving=island::frame().animating;
        if moving && !frame.animating && (!open || ui.pending_widget_note.is_some()){
            // Closing already has the expanded workspace laid out. For a pinned
            // note, its destination is prepared after the first moving frame.
            if open{crate::begin_compact_preview();}else{crate::mask_workspace_for_animation(ui.hwnd.0,true);}
            if open{
                // The compact island is already on screen. Count time spent
                // taking its card away toward the first visible movement.
                island::first_frame_presented();FIRST_NOTE.set(true);
                side_widgets::sync(ui);
                island::sample();
            }
            ui.layout_motion_header();
            crate::present_frame(ui.hwnd.0);
        }else{render_frame(ui,!frame.animating || !moving);}
    }
    unsafe{
        if open{SetTimer(ui.hwnd.0,2,50,None);}else{KillTimer(ui.hwnd.0,2);}
        if island::needs_tick(){SetTimer(ui.hwnd.0,MOTION_TIMER,15,None);}else{KillTimer(ui.hwnd.0,MOTION_TIMER);}
        if IsWindowVisible(ui.hwnd.0)==0{ShowWindow(ui.hwnd.0,SW_SHOWNOACTIVATE);}
        if open && explicit && GetForegroundWindow()!=ui.hwnd.0{SetForegroundWindow(ui.hwnd.0);}
    }
}
pub fn expand(ui:&mut Ui,value:bool){change(ui,value,true);}
pub fn expand_from_side(ui:&mut Ui){
    expand(ui,true);
    if ui.expanded{let mut p=POINT::default();let known=unsafe{GetCursorPos(&mut p)!=0};
        INTERACTION.with(|i|{let mut i=i.borrow_mut();i.side_open_hold=true;i.shortcut_point=known.then_some((p.x,p.y));i.pointer_seen=true;});}
}
pub fn model_tick(ui:&mut Ui){
    let widgets=widget_list(ui);
    let size=ui.compact_size();
    if INTERACTION.with(|i|{let i=i.borrow();i.last_widgets!=widgets || i.last_compact_size!=size}){position(ui);}
    else{side_widgets::sync(ui);}
}
pub fn step_height(ui:&mut Ui,dips:i32){
    if !ui.expanded{return}
    // The arrow keys move the edge the pointer drags.
    let dips=if island::frame().up{-dips}else{dips};
    let (scale,limit)=island::scale_and_limit();
    let current=(island::frame().expanded_body.bottom as f32/scale).round() as i32;
    let cap=(limit as f32/scale).round() as i32;
    core::set(ui,"expandedHeight",&(current+dips).clamp(300,cap.max(300)).to_string());
    position(ui);if let Err(e)=ui.save(){ui.status(&e);}
}
pub fn resize_grip(x:i32,y:i32)->bool{
    let f=island::frame();let (scale,_)=island::scale_and_limit();
    if !f.expanded || f.animating{return false}
    let pad=(30.0*scale).round() as i32;
    let h=(12.0*scale).round() as i32;
    x>=f.body.left+pad && x<f.body.right-pad && if f.up{y>=f.body.top && y<f.body.top+h}else{y>=f.body.bottom-h && y<f.body.bottom}
}
pub fn resize_down(ui:&Ui,x:i32,y:i32)->bool{
    if !resize_grip(x,y){return false}
    let mut at=POINT{x,y};unsafe{ClientToScreen(ui.hwnd.0,&mut at);SetCapture(ui.hwnd.0);}
    INTERACTION.with(|i|i.borrow_mut().drag=Some((at.y,island::frame().expanded_body.bottom)));
    true
}
pub fn resize_move(ui:&mut Ui,x:i32,y:i32)->bool{
    let Some((start,height))=INTERACTION.with(|i|i.borrow().drag) else{return false};
    let mut at=POINT{x,y};unsafe{ClientToScreen(ui.hwnd.0,&mut at);}
    let mut change=at.y-start;
    if island::frame().up{
        // This window moves as it is resized, so client points are out of date.
        let screen=unsafe{GetMessagePos()};change=start-(screen>>16) as i16 as i32;
    }
    let (scale,limit)=island::scale_and_limit();
    let new=((height+change).min(limit) as f32/scale).round() as i32;
    INTERACTION.with(|i|i.borrow_mut().resized_height=Some(new.max(300)));
    position(ui);true
}
pub fn resize_up(ui:&mut Ui){
    let height=INTERACTION.with(|i|{let mut i=i.borrow_mut();i.drag=None;i.resized_height.take()});
    if unsafe{GetCapture()}==ui.hwnd.0{unsafe{ReleaseCapture();}}
    if let Some(h)=height{core::set(ui,"expandedHeight",&h.to_string());if let Err(e)=ui.save(){ui.status(&e);}}
}
pub fn hide_temporarily(ui:&mut Ui){expand(ui,false);if ui.expanded{return}ui.hidden_until=Some(Instant::now()+Duration::from_secs(core::setting(ui,"hide","5").parse::<u64>().unwrap_or(5).clamp(1,600)));unsafe{ShowWindow(ui.hwnd.0,SW_HIDE);}side_widgets::sync(ui);}
pub fn autostart(ui:&Ui,enabled:bool)->Result<(),String>{
    if ui.isolated{return Err("Start at sign-in is disabled for isolated test profiles.".into())}
    unsafe{let mut key=null_mut();let name=wide("Buddy Work Rust");
        let result=RegCreateKeyExW(HKEY_CURRENT_USER,wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run").as_ptr(),0,null(),0,KEY_SET_VALUE,null(),&mut key,null_mut());
        if result!=0{return Err(format!("Could not open the startup settings ({result})."))}
        let val=std::env::current_exe().map_err(|e|e.to_string()).map(|p|wide(&format!("\"{}\"",p.display())));
        let res=match val{Ok(v) if enabled=>RegSetValueExW(key,name.as_ptr(),0,REG_SZ,v.as_ptr().cast(),(v.len()*2) as _),Ok(_)=>RegDeleteValueW(key,name.as_ptr()),Err(e)=>{RegCloseKey(key);return Err(e)}};
        RegCloseKey(key);if res==0 || (!enabled && res==ERROR_FILE_NOT_FOUND){Ok(())}else{Err(format!("Could not change startup settings ({res})."))}
    }
}
fn tray_data(ui:&Ui)->NOTIFYICONDATAW{let mut n=NOTIFYICONDATAW::default();n.cbSize=std::mem::size_of_val(&n) as u32;n.hWnd=ui.hwnd.0;n.uID=1;n}
pub const TRAY_RETRY:usize=11;
pub fn taskbar_created()->u32{
    static MESSAGE:std::sync::OnceLock<u32>=std::sync::OnceLock::new();
    *MESSAGE.get_or_init(||unsafe{RegisterWindowMessageW(windows_sys::w!("TaskbarCreated"))})
}
pub fn tray(ui:&Ui,create:bool){
    if ui.isolated{return}
    let mut n=tray_data(ui);
    unsafe{
        KillTimer(ui.hwnd.0,TRAY_RETRY);
        if !create {Shell_NotifyIconW(NIM_DELETE,&n);return}
        n.uFlags=NIF_ICON|NIF_MESSAGE|NIF_TIP;
        n.uCallbackMessage=CALLBACK;
        // Request a small native frame for the taskbar's DPI. Explorer copies
        // the supplied HICON synchronously. Only the LoadImage result is ours.
        let icon=LoadImageW(GetModuleHandleW(null()),101usize as _,IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),GetSystemMetrics(SM_CYSMICON),LR_DEFAULTCOLOR);
        n.hIcon=if icon.is_null(){LoadIconW(null_mut(),IDI_APPLICATION)}else{icon};
        let tip=wide("Buddy");
        n.szTip[..tip.len()].copy_from_slice(&tip);
        // Explorer can be starting at sign-in or rebuilding the notification area.
        // A duplicate add after a taskbar recreation can also mean it survived.
        if Shell_NotifyIconW(NIM_ADD,&n)==0 && Shell_NotifyIconW(NIM_MODIFY,&n)==0{
            SetTimer(ui.hwnd.0,TRAY_RETRY,3000,None);
        }
        if !icon.is_null(){DestroyIcon(icon);}
    }
}
pub fn balloon(ui:&Ui,title:&str,body:&str){if ui.isolated || blackout::active(){return}let mut n=tray_data(ui);n.uFlags=NIF_INFO;n.dwInfoFlags=NIIF_INFO;
    for (slot,ch) in n.szInfoTitle.iter_mut().take(63).zip(title.encode_utf16()){*slot=ch;}for (slot,ch) in n.szInfo.iter_mut().take(255).zip(body.encode_utf16()){*slot=ch;}unsafe{Shell_NotifyIconW(NIM_MODIFY,&n);}}
pub fn menu(ui:&mut Ui){
    let mut point=POINT::default();
    unsafe { GetCursorPos(&mut point); }
    show_menu(ui,point);
}

pub fn context_menu(ui:&mut Ui, target:HWND, position:isize){
    let point=if position != -1 {
        POINT{x:position as i16 as i32,y:(position >> 16) as i16 as i32}
    }else{unsafe{
        let focus=GetFocus();
        let anchor=if IsChild(ui.hwnd.0,focus)!=0 {focus} else {target};
        let mut bounds=RECT::default();
        if IsChild(ui.hwnd.0,anchor)!=0 && IsWindowVisible(anchor)!=0 && GetWindowRect(anchor,&mut bounds)!=0 {
            POINT{x:bounds.left,y:bounds.bottom}
        }else{
            let body=island::frame().body;
            let header_height=(40.0*island::scale_and_limit().0).round() as i32;
            let mut point=POINT{x:(body.left+body.right)/2,y:body.bottom.min(header_height)};
            ClientToScreen(ui.hwnd.0,&mut point);
            point
        }
    }};
    quick::show(ui,point);
}

fn show_menu(ui:&mut Ui,mouse:POINT){unsafe{
    const FIRST_WORKSPACE: i32 = 100;
    let m=CreatePopupMenu();
    if m.is_null(){return}
    let item=|id, label:&str| { AppendMenuW(m,MF_STRING,id,wide(label).as_ptr()); };
    let divider=|| { AppendMenuW(m,MF_SEPARATOR,0,null()); };
    item(1,"Open Buddy");
    if !ui.paused && !ui.locked && !ui.suppressed {
        let pages = CreatePopupMenu();
        if !pages.is_null() {
            for (index, &(page, label)) in crate::ui::PAGES.iter().enumerate() {
                if page=="calendar" && !ui.calendar_enabled(){continue}
                let checked = if ui.expanded && ui.page == page { MF_CHECKED } else { 0 };
                AppendMenuW(pages, MF_STRING | checked, FIRST_WORKSPACE as usize + index, wide(label).as_ptr());
            }
            if AppendMenuW(m, MF_POPUP, pages as usize, wide("Workspaces").as_ptr()) == 0 {
                DestroyMenu(pages);
            }
        }
    }
    item(2,"Settings");
    item(6,"Updates and diagnostics");
    divider();
    let pinned=INTERACTION.with(|i|i.borrow().pinned);
    AppendMenuW(m,MF_STRING|if pinned{MF_CHECKED}else{0},8,wide("Pin island open").as_ptr());
    item(4,"Hide temporarily");
    item(9,"Agent Mode blackout  ·  Double-click or Ctrl+Alt+B to exit");
    item(5,"Next display");

    let mut shortcuts=Vec::new();
    if core::due_title(ui).is_some(){
        shortcuts.extend([(30,"Open reminder"),(31,"Snooze reminder 5 minutes"),(32,"Dismiss reminder")]);
    }
    if core::setting(ui,"widgets","on")=="on" {
        if core::widget_enabled(ui,"pomWidget","pomEnd"){shortcuts.push((20,"Start / pause focus timer"));}
        if core::widget_enabled(ui,"watchWidget","watchStart"){
            shortcuts.extend([(21,"Start / pause stopwatch"),(22,"Record stopwatch lap")]);
        }
        if !core::setting(ui,"noteWidget","").is_empty(){shortcuts.push((23,"Open pinned note"));}
        if !crate::workspace::widget_text(ui).is_empty(){
            shortcuts.extend([(24,"Open pinned clipboard item"),(25,"Copy pinned clipboard item")]);
        }
    }
    if ui.call_state.is_some() && !ui.paused && !ui.suppressed && !ui.locked {
        shortcuts.extend([(10,"Freeze camera"),(11,"Resume camera"),(12,"Standby camera")]);
    }
    if !shortcuts.is_empty(){
        divider();
        for (id,label) in shortcuts { item(id,label); }
    }
    divider();
    item(3,if ui.paused{"Resume services"}else{"Pause services"});
    item(7,"Quit Buddy");
    SetForegroundWindow(ui.hwnd.0);
    let cmd=crate::chrome::menu::track(ui.hwnd.0,m,TPM_RETURNCMD|TPM_RIGHTBUTTON,mouse.x,mouse.y,ui.appearance);DestroyMenu(m);
    match cmd{1=>{ui.paused=false;expand(ui,true);},2=>{ui.paused=false;expand(ui,true);ui.switch_page("settings");},3=>{ui.paused=!ui.paused;if ui.paused{devices::stop();crate::activity::stop();ShowWindow(ui.hwnd.0,SW_HIDE);}else{if !ui.isolated{devices::restore(&ui.profile);}ShowWindow(ui.hwnd.0,SW_SHOWNOACTIVATE);}side_widgets::sync(ui);core::tick(ui);},
        4=>hide_temporarily(ui),5=>{let _=core::action(ui,"settings","display");},6=>{expand(ui,true);ui.switch_page("diagnostics")},7=>{ui.quitting=true;PostMessageW(ui.hwnd.0,WM_CLOSE,0,0);},8=>{let pin=INTERACTION.with(|i|{let mut i=i.borrow_mut();i.pinned=!i.pinned;i.pinned});if pin{expand(ui,true);}},
        9=>blackout::show(ui),
        10..=12 if !ui.paused && !ui.suppressed && !ui.locked=>{
            let key=match cmd{10=>"freeze",11=>"resume",_=>"standby"};
            let msg=devices::call_control(key).unwrap_or_else(|e|e);
            ui.status(&msg);
        },
        20..=22=>{let key=match cmd{20=>"pom",21=>"watch",_=>"lap"};match core::action(ui,"widgets",key){Ok(s)=>ui.status(&s),Err(s)=>ui.status(&s)}core::tick(ui);},
        23=>{let id=core::setting(ui,"noteWidget","").to_owned();expand(ui,true);ui.navigate("notes");if ui.page=="notes" && !ui.dirty_note{if let Some(i)=ui.note_ids.iter().position(|s|s==&id){ui.select_row(i);ui.run_action("select");}}},
        24=>{expand(ui,true);if let Err(e)=crate::workspace::open_widget(ui){ui.status(&e);}},
        25=>{if let Err(e)=crate::workspace::copy_widget(ui){ui.status(&e);balloon(ui,"Buddy clipboard",&e);}},
        30=>{if let Some(id)=ui.due_note.clone(){expand(ui,true);ui.navigate("notes");if ui.page=="notes"&&!ui.dirty_note{if let Some(i)=ui.note_ids.iter().position(|s|s==&id){ui.select_row(i);ui.run_action("select");}}}},
        31|32=>{if let Err(e)=core::acknowledge_reminder(ui,cmd==31){ui.status(&e);balloon(ui,"Buddy reminder",&e);}core::tick(ui);},
        id if id >= FIRST_WORKSPACE && !ui.paused && !ui.locked && !ui.suppressed => {
            if let Some(&(page, _)) = crate::ui::PAGES.get((id - FIRST_WORKSPACE) as usize) {
                expand(ui, true);
                ui.select_workspace(page);
            }
        }
        _=>{}}
}}
fn foreground_hidden(ui:&Ui)->bool{unsafe{
    let foreground=GetForegroundWindow();if foreground.is_null()||foreground==ui.hwnd.0{return false}
    let mut pid=0;GetWindowThreadProcessId(foreground,&mut pid);if pid==0||pid==GetCurrentProcessId(){return false}
    let mut executable=String::new();let process=OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,0,pid);
    if !process.is_null(){let mut buf=vec![0u16;1024];let mut n=buf.len() as u32;if QueryFullProcessImageNameW(process,0,buf.as_mut_ptr(),&mut n)!=0{executable=String::from_utf16_lossy(&buf[..n as usize]).rsplit('\\').next().unwrap_or("").to_ascii_lowercase();}CloseHandle(process);}
    if core::setting(ui,"exclude","").split(',').map(str::trim).any(|s|!s.is_empty()&&s.eq_ignore_ascii_case(&executable)){return true}
    if core::setting(ui,"fullscreen","on")!="on"||matches!(executable.as_str(),"explorer.exe"|"chrome.exe"|"msedge.exe"|"firefox.exe"|"obs64.exe"|"vlc.exe"|"wmplayer.exe"){return false}
    let mut rc=RECT::default();if GetWindowRect(foreground,&mut rc)==0{return false}let mut info=MONITORINFO::default();info.cbSize=std::mem::size_of_val(&info) as u32;
    if GetMonitorInfoW(MonitorFromWindow(foreground,MONITOR_DEFAULTTONEAREST),&mut info)==0{return false}let r=info.rcMonitor;
    rc.left==r.left && rc.right==r.right && rc.top==r.top && rc.bottom==r.bottom
}}
fn focus_blocks(ui:&Ui)->bool{unsafe{
    let capture=GetCapture();
    if ui.read_error.is_some() || belongs_to_island(ui.hwnd.0,capture){return true}
    let mut thread=GUITHREADINFO::default();thread.cbSize=std::mem::size_of_val(&thread) as u32;
    if GetGUIThreadInfo(0,&mut thread)!=0 &&
        (thread.flags&(GUI_INMENUMODE|GUI_POPUPMENUMODE|GUI_INMOVESIZE))!=0 && thread.hwndActive==ui.hwnd.0{return true}
    let foreground=GetForegroundWindow();
    let active=if foreground.is_null(){GetActiveWindow()}else{foreground};
    if active.is_null(){return false}
    if active!=ui.hwnd.0 {
        // Keep owned dialogs open while their controls have focus.
        let mut pid=0;GetWindowThreadProcessId(active,&mut pid);
        return pid==GetCurrentProcessId() && IsWindowVisible(active)!=0 && GetAncestor(active,GA_ROOTOWNER)==ui.hwnd.0;
    }
    let focused=GetFocus();
    !focused.is_null() && {
        let mut name=[0u16;64];let n=GetClassNameW(focused,name.as_mut_ptr(),64);
        String::from_utf16_lossy(&name[..n.max(0) as usize]).eq_ignore_ascii_case("ComboBox") && SendMessageW(focused,CB_GETDROPPEDSTATE,0,0)!=0
    }
}}
impl Interaction {
    fn side_hold(&mut self,body:bool,settled_open:bool)->bool{
        // A side shortcut can move the animated header under a stationary
        // pointer. Only a fresh entry into the settled panel releases its hold.
        if body && !self.inside_body && settled_open{self.side_open_hold=false;}
        self.side_open_hold
    }
    fn pointer(&mut self,now:Instant,expanded:bool,body:bool,inside:bool,blocked:bool)->(bool,bool){
        let entered=body && !self.inside_body;
        if inside{self.pointer_seen=true;self.left_at=None;}
        else if self.inside_union && expanded{self.left_at=Some(now);}
        if !inside && expanded && self.pointer_seen && !blocked && !self.pinned && self.left_at.is_none(){self.left_at=Some(now);}
        if blocked || self.pinned{self.left_at=None;}
        let open=entered && !expanded && self.hover_blocked_until.is_none_or(|d|now>=d);
        let close=!inside && !self.pinned && !blocked && self.left_at.is_some_and(|t|now.duration_since(t)>=GRACE);
        self.inside_body=body;self.inside_union=inside;
        if close{self.left_at=None;self.pointer_seen=false;}
        (open,close)
    }
}
pub fn pointer_at(ui:&mut Ui,body:bool,inside:bool){
    if ui.locked || ui.suppressed || ui.paused || ui.hidden_until.is_some(){return}
    let now=Instant::now();
    let held=INTERACTION.with(|state|state.borrow_mut().side_hold(body,ui.expanded && !island::frame().animating));
    let blocked=held || focus_blocks(ui);
    let (open,close)=INTERACTION.with(|i|i.borrow_mut().pointer(now,ui.expanded,body,inside,blocked));
    if open && core::setting(ui,"open","hover")=="hover"{change(ui,true,false);}
    else if close && ui.expanded{change(ui,false,false);}
}
pub fn deactivated(ui:&Ui,next:HWND){
    if !ui.expanded || ui.isolated{return}
    let mut pid=0;
    if !next.is_null(){unsafe{GetWindowThreadProcessId(next,&mut pid);}}
    if pid!=unsafe{GetCurrentProcessId()}{
        INTERACTION.with(|i|{let mut i=i.borrow_mut();i.side_open_hold=false;i.pointer_seen=true;i.left_at=Some(Instant::now());});
    }
}
fn belongs_to_island(island:HWND,hit:HWND)->bool{unsafe{
    // Geometry alone still matches when another topmost window covers Buddy.
    // Its side cards and their controls share the island's root owner.
    !hit.is_null() && GetAncestor(hit,GA_ROOTOWNER)==island
}}
// A copy banner can appear just after the clipboard changes. Reassert the
// island's place in the topmost group briefly, without activating the window.
pub fn clipboard_updated(ui:&mut Ui){
    if ui.isolated || ui.locked || ui.paused || !crate::workspace::image_available(){return}
    let mut owner_pid=0;
    unsafe{
        let owner=GetClipboardOwner();
        if !owner.is_null(){GetWindowThreadProcessId(owner,&mut owner_pid);}
        if owner_pid==GetCurrentProcessId(){return}
    }
    if ui.hidden_until.is_none(){
        INTERACTION.with(|i|i.borrow_mut().copy_until=Some(Instant::now()+Duration::from_millis(1600)));
        unsafe{SetTimer(ui.hwnd.0,COPY_TIMER,100,None);}
        check_copy_overlay(ui);
    }
    crate::workspace::capture_clipboard(ui,true);
}
fn raise_if_covered(hwnd:HWND,hit:HWND){
    if hit.is_null() || belongs_to_island(hwnd,hit){return}
    unsafe{SetWindowPos(hwnd,HWND_TOPMOST,0,0,0,0,SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE|SWP_NOOWNERZORDER);}
}
pub fn check_copy_overlay(ui:&mut Ui){
    let expired=INTERACTION.with(|i|i.borrow().copy_until.is_none_or(|end|Instant::now()>=end));
    if expired || blackout::active() || ui.isolated || ui.paused || ui.locked || ui.hidden_until.is_some(){
        unsafe{KillTimer(ui.hwnd.0,COPY_TIMER);}
        INTERACTION.with(|i|i.borrow_mut().copy_until=None);
        return
    }
    // The snipping surface itself can temporarily suppress the island.
    // Respect fullscreen exclusions and let normal visibility restore it.
    if ui.suppressed{visibility(ui,true);}
    if ui.suppressed || focus_blocks(ui){return}
    let body=island::frame().body;
    // The taskbar pill stands in for a closed island.
    if body.bottom<=body.top{return}
    let mut point=POINT{x:(body.left+body.right)/2,y:body.top+((body.bottom-body.top)/2).min(ui.px(20))};
    unsafe{
        if IsWindowVisible(ui.hwnd.0)==0 || ClientToScreen(ui.hwnd.0,&mut point)==0{return}
        let hit=WindowFromPoint(point);
        if !belongs_to_island(ui.hwnd.0,hit) && !foreground_hidden(ui){
            raise_if_covered(ui.hwnd.0,hit);
        }
    }
}
pub fn visibility(ui:&mut Ui,check_foreground:bool){
    if blackout::active() || ui.locked || ui.paused{return}
    let expired=if let Some(deadline)=ui.hidden_until{
        if deadline>Instant::now(){return}
        ui.hidden_until=None;
        true
    }else{false};
    let suppressed=if !ui.isolated && (check_foreground || expired){foreground_hidden(ui)}else{ui.suppressed};
    if expired || suppressed!=ui.suppressed{
        if suppressed && !ui.suppressed{devices::leave(ui.page);}
        ui.suppressed=suppressed;
        unsafe{ShowWindow(ui.hwnd.0,if suppressed{SW_HIDE}else{SW_SHOWNOACTIVATE});}
        side_widgets::sync(ui);
    }
    if suppressed{return}
    if ui.isolated {
        // The isolated window handles expiry normally, without reading the user's cursor.
        let (body,union)=INTERACTION.with(|i|{let i=i.borrow();(i.inside_body,i.inside_union)});
        pointer_at(ui,body,union);
        return
    }
    let mut screen=POINT::default();
    if unsafe{GetCursorPos(&mut screen)}==0{return}
    let mut local=screen;unsafe{ScreenToClient(ui.hwnd.0,&mut local);}
    local.y-=island::frame().drop();
    let hit=unsafe{WindowFromPoint(screen)};
    let over_buddy=belongs_to_island(ui.hwnd.0,hit);
    let body=taskbar::is_pill(hit) || (over_buddy && island::contains(&island::frame(),local.x,local.y));
    let union=body || (over_buddy && side_widgets::contains_screen_point(screen.x,screen.y));
    INTERACTION.with(|i|{let mut state=i.borrow_mut();if state.side_open_hold && state.shortcut_point.is_some_and(|(x,y)|(x-screen.x).abs()>3 || (y-screen.y).abs()>3){
        state.side_open_hold=false;state.pointer_seen=true;
    }});
    pointer_at(ui,body,union);
}
pub fn copy_text(ui:&Ui,text:&str)->Result<(),String>{unsafe{
    let buf=wide(text);let mem=GlobalAlloc(GMEM_MOVEABLE,buf.len()*2);if mem.is_null(){return Err("Insufficient clipboard memory.".into())}let p=GlobalLock(mem);if p.is_null(){GlobalFree(mem);return Err("Could not prepare the clipboard.".into())}
    std::ptr::copy_nonoverlapping(buf.as_ptr(),p.cast(),buf.len());GlobalUnlock(mem);
    if OpenClipboard(ui.hwnd.0)==0{GlobalFree(mem);return Err("The clipboard is busy.".into())}let ok=EmptyClipboard()!=0&&!SetClipboardData(CF_UNICODETEXT as u32,mem).is_null();CloseClipboard();if !ok{GlobalFree(mem);return Err("Could not copy the note.".into())}Ok(())
}}
struct DialogStyle {
    result: std::cell::Cell<i32>,
    colors: crate::chrome::Colors,
    font: HFONT,
    scale: f32,
}
impl DialogStyle {
    fn px(&self, value:i32)->i32 { (value as f32*self.scale).round() as i32 }
}

unsafe extern "system" fn dialog_proc(hwnd:HWND,msg:u32,wp:usize,lp:isize)->isize{
    use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT,ODS_FOCUS,ODS_SELECTED};
    if msg==WM_NCCREATE {
        SetWindowLongPtrW(hwnd,GWLP_USERDATA,(*(lp as *const CREATESTRUCTW)).lpCreateParams as isize);
    }
    let Some(style)=(GetWindowLongPtrW(hwnd,GWLP_USERDATA) as *const DialogStyle).as_ref() else {return DefWindowProcW(hwnd,msg,wp,lp)};
    let (bg,_,ink,accent)=style.colors;
    match msg {
        WM_CLOSE=>{style.result.set(IDCANCEL);0}
        WM_COMMAND if matches!((wp&0xffff) as i32,IDOK|IDCANCEL)=>{style.result.set((wp&0xffff) as i32);0}
        WM_ERASEBKGND|WM_PRINTCLIENT=>{
            let mut r=RECT::default();GetClientRect(hwnd,&mut r);crate::chrome::fill(wp as _,r,bg);1
        }
        WM_CTLCOLORSTATIC|WM_CTLCOLORLISTBOX|WM_CTLCOLOREDIT|WM_CTLCOLORBTN=>{
            let face=if msg==WM_CTLCOLORSTATIC{bg}else{crate::chrome::control(style.colors)};
            let dc=wp as HDC;SetTextColor(dc,ink);SetBkColor(dc,face);SetDCBrushColor(dc,face);
            GetStockObject(DC_BRUSH) as isize
        }
        WM_DRAWITEM if (wp==IDOK as usize||wp==IDCANCEL as usize)&&lp!=0=>{
            let item=&*(lp as *const DRAWITEMSTRUCT);let focus=item.itemState&ODS_FOCUS!=0;
            let face=crate::chrome::control(style.colors);
            let face=if item.itemState&ODS_SELECTED!=0{crate::chrome::mix(face,ink,35)}else{face};
            crate::chrome::fill(item.hDC,item.rcItem,bg);
            crate::chrome::panel(item.hDC,item.rcItem,style.px(5),face,if focus{accent}else{crate::chrome::divider(style.colors)});
            crate::chrome::text(item.hDC,item.rcItem,if wp==IDOK as usize{"OK"}else{"Cancel"},style.font,ink,DT_CENTER|DT_VCENTER|DT_SINGLELINE);1
        }
        DM_GETDEFID=>((0x534b<<16)|IDOK) as isize,
        _=>DefWindowProcW(hwnd,msg,wp,lp)
    }
}
fn dialog<T>(ui:&Ui,title:&str,caption:&str,build:impl FnOnce(HWND,&DialogStyle)->HWND,accept:impl Fn(HWND)->Result<T,String>)->Option<T>{unsafe{
    let class=wide("BuddyWorkRustDialog");
    let descriptor=WNDCLASSW{lpfnWndProc:Some(dialog_proc),hInstance:GetModuleHandleW(null()),lpszClassName:class.as_ptr(),hCursor:LoadCursorW(null_mut(),IDC_ARROW),..Default::default()};
    RegisterClassW(&descriptor);
    let style=DialogStyle{result:std::cell::Cell::new(0),colors:ui.appearance,font:ui.dialog_font(),scale:ui.monitor_dpi as f32/96.0*ui.zoom as f32/100.0};
    let p=|n|style.px(n);
    let flags=WS_POPUP|WS_CAPTION|WS_SYSMENU;let ex=WS_EX_DLGMODALFRAME|WS_EX_CONTROLPARENT;
    let mut bounds=crate::chrome::rect(0,0,p(384),p(118));AdjustWindowRectExForDpi(&mut bounds,flags,0,ex,ui.monitor_dpi);
    let w=bounds.right-bounds.left;let h=bounds.bottom-bounds.top;
    let mut owner=RECT::default();GetWindowRect(ui.hwnd.0,&mut owner);
    let mut x=(owner.left+owner.right-w)/2;let mut y=(owner.top+owner.bottom-h)/2;
    let mut mi=MONITORINFO{cbSize:std::mem::size_of::<MONITORINFO>() as _,..Default::default()};
    if GetMonitorInfoW(MonitorFromWindow(ui.hwnd.0,MONITOR_DEFAULTTONEAREST),&mut mi)!=0{
        let r=mi.rcWork;x=x.clamp(r.left,(r.right-w).max(r.left));y=y.clamp(r.top,(r.bottom-h).max(r.top));
    }
    let popup=CreateWindowExW(ex,class.as_ptr(),wide(title).as_ptr(),flags,x,y,w,h,ui.hwnd.0,null_mut(),descriptor.hInstance,(&style as *const DialogStyle).cast());
    if popup.is_null(){return None}
    #[link(name="dwmapi")] extern "system" {fn DwmSetWindowAttribute(hwnd:HWND,id:u32,value:*const std::ffi::c_void,size:u32)->i32;}
    let dark=u32::from(((ui.appearance.0&255)*299+((ui.appearance.0>>8)&255)*587+((ui.appearance.0>>16)&255)*114)<128000);
    for (key,val) in [(20,dark),(35,ui.appearance.0),(36,ui.appearance.2)]{DwmSetWindowAttribute(popup,key,(&val as *const u32).cast(),4);}
    let child=|class:&str,name:&str,id:usize,x,y,w,h,flags|CreateWindowExW(0,wide(class).as_ptr(),wide(name).as_ptr(),WS_CHILD|WS_VISIBLE|flags,p(x),p(y),p(w),p(h),popup,id as _,null_mut(),null());
    let label=child("STATIC",caption,0,12,9,360,22,0);let control=build(popup,&style);
    let ok=child("BUTTON","OK",IDOK as _,202,77,80,29,WS_TABSTOP|BS_OWNERDRAW as u32);let cancel=child("BUTTON","Cancel",IDCANCEL as _,292,77,80,29,WS_TABSTOP|BS_OWNERDRAW as u32);
    for h in [label,control,ok,cancel]{crate::chrome::scroll::register_themed_window(h);SendMessageW(h,WM_SETFONT,style.font as _,0);}
    let origin=GetFocus();EnableWindow(ui.hwnd.0,0);ShowWindow(popup,SW_SHOW);SetFocus(control);
    let mut value=None;let mut msg=MSG::default();
    while IsWindow(popup)!=0{
        match style.result.replace(0){
            IDOK=>match accept(control){Ok(v)=>{value=Some(v);break},Err(reason)=>{MessageBoxW(popup,wide(&reason).as_ptr(),wide(title).as_ptr(),MB_ICONINFORMATION);}},
            IDCANCEL=>break,_=>{}
        }
        let status=GetMessageW(&mut msg,null_mut(),0,0);if status<=0{if status==0{PostQuitMessage(msg.wParam as i32)}break}
        if IsDialogMessageW(popup,&msg)==0{TranslateMessage(&msg);DispatchMessageW(&msg);}
    }
    EnableWindow(ui.hwnd.0,1);
    if IsWindow(popup)!=0{SetWindowLongPtrW(popup,GWLP_USERDATA,0);DestroyWindow(popup);}
    SetForegroundWindow(ui.hwnd.0);if IsWindow(origin)!=0 && IsWindowEnabled(origin)!=0 && IsWindowVisible(origin)!=0{SetFocus(origin);}value
}}
pub fn prompt(ui:&Ui,title:&str,caption:&str,initial:&str)->Option<String>{
    dialog(ui,title,caption,|owner,style|unsafe{
        let edit=CreateWindowExW(WS_EX_CLIENTEDGE,wide("EDIT").as_ptr(),wide(initial).as_ptr(),WS_CHILD|WS_VISIBLE|WS_TABSTOP|ES_AUTOHSCROLL as u32,style.px(12),style.px(36),style.px(360),style.px(25),owner,10usize as _,null_mut(),null());
        crate::chrome::edit_menu::attach(edit);
        edit
    },
        |edit|Ok(crate::ui::window_text(edit,32768)))
}
pub fn choice(ui:&Ui,title:&str,caption:&str,items:&[String])->Option<usize>{
    dialog(ui,title,caption,|owner,style|unsafe{
        let choices=CreateWindowExW(0,wide("COMBOBOX").as_ptr(),null(),WS_CHILD|WS_VISIBLE|WS_TABSTOP|WS_VSCROLL|CBS_DROPDOWNLIST as u32,style.px(12),style.px(36),style.px(360),style.px(200),owner,10usize as _,null_mut(),null());
        crate::chrome::scroll::attach(choices,WS_VSCROLL,true);
        for item in items{SendMessageW(choices,CB_ADDSTRING,0,wide(item).as_ptr() as isize);}
        SendMessageW(choices,CB_SETCURSEL,0,0);choices
    },|choices|{
        let index=unsafe{SendMessageW(choices,CB_GETCURSEL,0,0)};
        usize::try_from(index).ok().filter(|n|*n<items.len()).ok_or_else(||"Select an attached image.".into())
    })
}
pub fn fiscal_date(ui:&Ui,title:&str,caption:&str,old:&str)->Option<String>{
    use windows_sys::Win32::UI::Controls::*;
    dialog(ui,title,caption,|owner,style|unsafe{
        let init=INITCOMMONCONTROLSEX{dwSize:std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,dwICC:ICC_DATE_CLASSES};
        InitCommonControlsEx(&init);
        let picker=CreateWindowExW(WS_EX_CLIENTEDGE,DATETIMEPICK_CLASSW,null(),WS_CHILD|WS_VISIBLE|WS_TABSTOP|DTS_SHOWNONE as u32,
            style.px(12),style.px(36),style.px(360),style.px(28),owner,10usize as _,null_mut(),null());
        SendMessageW(picker,DTM_SETFORMATW,0,wide("yyyy-MM-dd").as_ptr() as _);
        if let Some((year,month,day))=crate::ui::calendar::picker_date(old){
            let date=SYSTEMTIME{wYear:year,wMonth:month,wDay:day,..Default::default()};
            SendMessageW(picker,DTM_SETSYSTEMTIME,GDT_VALID as _,&date as *const _ as _);
        }else{
            SendMessageW(picker,DTM_SETSYSTEMTIME,GDT_NONE as _,0);
        }
        picker
    },|picker|unsafe{
        let mut date=SYSTEMTIME::default();
        let state=SendMessageW(picker,DTM_GETSYSTEMTIME,0,&mut date as *mut _ as _);
        if state==GDT_NONE as isize{return Ok(String::new())}
        if state!=GDT_VALID as isize{return Err("Choose a valid date.".into())}
        Ok(format!("{:04}-{:02}-{:02}",date.wYear,date.wMonth,date.wDay))
    })
}
pub fn schedule_reminder(ui:&Ui)->Option<u64>{
    use windows_sys::Win32::{UI::Controls::*,System::Time::*};
    dialog(ui,"Schedule reminder","Date and time on this computer",|owner,style|unsafe{
        let init=INITCOMMONCONTROLSEX{dwSize:std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,dwICC:ICC_DATE_CLASSES};
        InitCommonControlsEx(&init);
        let picker=CreateWindowExW(WS_EX_CLIENTEDGE,DATETIMEPICK_CLASSW,null(),WS_CHILD|WS_VISIBLE|WS_TABSTOP,style.px(12),style.px(36),style.px(360),style.px(28),owner,10usize as _,null_mut(),null());
        SendMessageW(picker,DTM_SETFORMATW,0,wide("yyyy-MM-dd  HH:mm").as_ptr() as isize);
        picker
    },|picker|unsafe{
        let mut local=SYSTEMTIME::default();let mut universal=SYSTEMTIME::default();let mut file=FILETIME::default();
        if SendMessageW(picker,DTM_GETSYSTEMTIME,0,&mut local as *mut _ as isize)!=GDT_VALID as isize ||
            TzSpecificLocalTimeToSystemTime(null(),&local,&mut universal)==0 || SystemTimeToFileTime(&universal,&mut file)==0{return Err("Choose a valid local date and time.".into())}
        let ticks=(u64::from(file.dwHighDateTime)<<32)|u64::from(file.dwLowDateTime);
        let millis=(ticks/10000).saturating_sub(11644473600000);
        if millis<=core::now(){Err("Choose a date and time in the future.".into())}else{Ok(millis)}
    })
}

#[cfg(test)]
mod pointer_tests {
    use super::*;
    #[test]
    fn side_cards_hold_the_surface_without_opening_it_and_edits_pause_the_leave_timer(){
        let now=Instant::now();
        let ms=|n|now+Duration::from_millis(n);
        let mut p=Interaction::default();
        assert_eq!(p.pointer(ms(0),false,false,true,false),(false,false));
        assert_eq!(p.pointer(ms(1),false,true,true,false),(true,false));
        assert_eq!(p.pointer(ms(10),true,false,false,false),(false,false));
        assert_eq!(p.pointer(ms(309),true,false,false,false),(false,false));
        assert_eq!(p.pointer(ms(310),true,false,false,false),(false,true));
        p.pointer(ms(330),true,true,true,false);
        p.pointer(ms(340),true,false,false,true);
        assert_eq!(p.pointer(ms(1000),true,false,false,true),(false,false));
        p.pointer(ms(1100),true,false,false,false);
        assert_eq!(p.pointer(ms(1399),true,false,false,false),(false,false));
        assert_eq!(p.pointer(ms(1400),true,false,false,false),(false,true));
    }
    #[test]
    fn shortcut_open_holds_until_a_real_entry_into_the_settled_workspace(){
        let now=Instant::now();
        let mut p=Interaction{side_open_hold:true,..Interaction::default()};
        assert!(p.side_hold(true,false));
        p.pointer(now,true,true,true,true);
        assert!(p.side_hold(true,true));
        p.pointer(now,true,false,false,true);
        assert!(!p.side_hold(true,true));
        p.pointer(now,true,true,true,false);
        p.pointer(now,true,false,false,false);
        assert_eq!(p.pointer(now+GRACE,true,false,false,false),(false,true));
    }
    #[test]
    fn pin_and_explicit_collapse_do_not_trap_focus_or_immediately_reopen(){
        let now=Instant::now();
        let mut p=Interaction::default();
        p.pinned=true;
        p.pointer(now,true,true,true,false);
        p.pointer(now,true,false,false,false);
        assert_eq!(p.pointer(now+Duration::from_secs(1),true,false,false,false),(false,false));
        p.pinned=false;p.hover_blocked_until=Some(now+REOPEN_DELAY);
        assert_eq!(p.pointer(now+Duration::from_secs(1),false,true,true,false),(false,false));
        p.pointer(now+REOPEN_DELAY,false,false,false,false);
        assert_eq!(p.pointer(now+REOPEN_DELAY,false,true,true,false),(true,false));
    }
}

#[test]
#[ignore = "uses a private Windows desktop in its own process"]
fn hover_accepts_the_island_and_owned_card_controls_only(){
    crate::workspace::with_private_test_desktop(||unsafe{
        let window=|owner,style,x|CreateWindowExW(0,windows_sys::w!("BUTTON"),null(),style,
            x,10,100,70,owner,null_mut(),GetModuleHandleW(null()),null());
        let island=window(null_mut(),WS_POPUP|WS_VISIBLE,10);
        let cover=window(null_mut(),WS_POPUP|WS_VISIBLE,10);
        assert!(!island.is_null() && !cover.is_null());
        assert!(!belongs_to_island(island,cover));
        let flags=SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE;
        SetWindowPos(island,HWND_TOPMOST,0,0,0,0,flags);
        SetWindowPos(cover,HWND_TOPMOST,0,0,0,0,flags);
        let active=GetActiveWindow();
        assert_eq!(GetWindow(cover,GW_HWNDNEXT),island);
        raise_if_covered(island,cover);
        assert_eq!(GetWindow(island,GW_HWNDNEXT),cover);
        assert_eq!(GetActiveWindow(),active,"raising Buddy must not take focus");
        assert!(!belongs_to_island(island,null_mut()));
        assert!(belongs_to_island(island,island));
        let card=window(island,WS_POPUP|WS_VISIBLE,125);
        let edit=window(card,WS_CHILD|WS_VISIBLE,0);
        assert!(!edit.is_null());
        assert!(belongs_to_island(island,card));
        assert!(belongs_to_island(island,edit));
        DestroyWindow(cover);
        DestroyWindow(island);
    });
}
