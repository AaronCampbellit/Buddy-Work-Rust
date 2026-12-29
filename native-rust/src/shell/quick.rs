//! The island context panel. The tray and More keep the full command menu.
use super::*;
use crate::chrome::{self,Icon};
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT,ODS_FOCUS,ODS_SELECTED};
const TILES:[(&str,Icon);9]=[
    ("Hide Buddy",Icon::Clock),("Display",Icon::Devices),("Placement",Icon::PanelTop),
    ("Open on",Icon::External),("Remember",Icon::Timer),("Theme",Icon::Palette),
    ("Pin open",Icon::Pin),("Settings",Icon::Settings),("More",Icon::More),
];
const DURATION:usize=10;
const BLACKOUT:usize=11;
thread_local!{static ACTIVE:std::cell::Cell<HWND>=const{std::cell::Cell::new(null_mut())};}
pub(super) fn dismiss(){
    let h=ACTIVE.get();
    if !h.is_null(){unsafe{DestroyWindow(h);}}
}
pub(crate) unsafe fn dialog(msg:&MSG)->bool{
    let h=ACTIVE.get();
    if h.is_null() || (msg.hwnd!=h && IsChild(h,msg.hwnd)==0){return false}
    if msg.message==WM_KEYDOWN {
        match msg.wParam as u16{
            VK_ESCAPE=>{dismiss();return true}
            VK_RETURN=>{SendMessageW(msg.hwnd,BM_CLICK,0,0);return true}
            _=>{}
        }
    }
    IsDialogMessageW(h,msg)!=0
}
fn values(ui:&Ui)->[String;9]{
    let screen=core::setting(ui,"display","primary");
    let display=if screen=="primary"{"Primary".into()}else{screen.split('.').next_back().unwrap_or(screen).into()};
    let placement=match core::setting(ui,"position","top-center"){"top-left"=>"Left","top-right"=>"Right","taskbar"=>"Taskbar",_=>"Center"};
    let pinned=INTERACTION.with(|i|i.borrow().pinned);
    [format!("{} sec",core::setting(ui,"hide","5")),display,placement.into(),
     core::setting(ui,"open","hover").into(),format!("{} sec",core::setting(ui,"retention","15")),
     core::setting(ui,"theme","system").into(),if pinned{"On"}else{"Off"}.into(),if ui.updates.available{"Update available"}else{"All settings"}.into(),"All actions".into()]
}
pub(crate) fn refresh_badge(ui:&Ui){
    let h=ACTIVE.get();
    if !h.is_null(){unsafe{refresh(h,ui);}}
}
unsafe fn refresh(h:HWND,ui:&Ui){
    for (i,value) in values(ui).iter().enumerate(){
        let name=format!("{} · {value}",TILES[i].0);
        SetWindowTextW(GetDlgItem(h,i as i32+1),wide(&name).as_ptr());
        if i==0{SetWindowTextW(GetDlgItem(h,DURATION as i32),wide(&format!("Hide duration · {value}")).as_ptr());}
    }
    RedrawWindow(h,null(),null_mut(),RDW_INVALIDATE|RDW_ALLCHILDREN);
}
unsafe fn edit(h:HWND,id:usize,ui:&mut Ui){
    let key=match id{2=>"display",3=>"position",4=>"open",5=>"retention",6=>"theme",DURATION=>"hide",_=>return};
    let (_,_,default,format)=core::OPTIONS.iter().find(|o|o.0==key).unwrap();
    let current=core::setting(ui,key,default);
    let options:Vec<(String,String)>=match key{
        "display"=>std::iter::once(("primary".into(),"Follow primary monitor".into())).chain(
            screens().into_iter().enumerate().map(|(i,(name,r,primary,_))|(name,format!("Display {}   {} × {}{}",i+1,r.right-r.left,r.bottom-r.top,if primary{"   Primary"}else{""})))).collect(),
        "hide"|"retention"=>[0,5,10,15,30,45,60,120,300,600].into_iter().filter(|&n|n>0||key=="retention")
            .map(|n|(n.to_string(),if n==0{"Off".into()}else{format!("{n} seconds")})).collect(),
        _=>format.split(" · ").map(|s|(s.into(),s.into())).collect()
    };
    let m=CreatePopupMenu();
    if m.is_null(){return}
    for (i,(value,label)) in options.iter().enumerate(){
        AppendMenuW(m,MF_STRING|if value==current{MF_CHECKED}else{0},i+1,wide(label).as_ptr());
    }
    let mut r=RECT::default();GetWindowRect(GetDlgItem(h,id as _),&mut r);
    let choice=chrome::menu::track(h,m,TPM_RETURNCMD|TPM_NONOTIFY,r.left,r.bottom,ui.appearance);
    DestroyMenu(m);
    if choice<=0 || h!=ACTIVE.get(){return}
    let value=&options[choice as usize-1].0;
    let old=ui.records.get("settings").cloned().unwrap_or_default();
    if key=="display"{remember_display(ui,value)}else{core::set(ui,key,value);}
    if let Err(err)=ui.save(){
        ui.records.insert("settings".into(),old);
        dismiss();ui.error(&err);return
    }
    position(ui);
    refresh(h,ui);
}
unsafe fn draw(d:&DRAWITEMSTRUCT,ui:&Ui){
    let (bg,_,ink,accent)=ui.appearance;
    let id=d.CtlID as usize;
    let i=if id==DURATION{0}else{id-1};
    let rect=d.rcItem;
    let p=|n:i32|(n as f32*ui.monitor_dpi as f32/96.).round() as i32;
    let hot=chrome::hovered(d.hwndItem)||d.itemState&(ODS_SELECTED|ODS_FOCUS)!=0;
    let edge=if hot{accent}else{chrome::divider(ui.appearance)};
    let face=if hot{chrome::mix(bg,accent,35)}else{chrome::control(ui.appearance)};
    chrome::fill(d.hDC,rect,bg);
    chrome::panel(d.hDC,rect,p(9),face,edge);
    let mid=rect.right/2;
    let center=DT_CENTER|DT_SINGLELINE|DT_VCENTER;
    let value=crate::ui::window_text(d.hwndItem,200);
    let value=value.split_once(" · ").map_or("",|(_,v)|v);
    if id==BLACKOUT{
        chrome::text(d.hDC,chrome::rect(0,p(4),rect.right,p(22)),"Agent Mode blackout",ui.dialog_font(),ink,center);
        chrome::text(d.hDC,chrome::rect(0,p(25),rect.right,p(21)),value,ui.dialog_font(),accent,center);
        return
    }
    if id!=DURATION{
        chrome::icon(d.hDC,mid-p(9),p(9),p(18),TILES[i].1,accent,face);
        if id==8 && ui.updates.available{chrome::update_badge(d.hDC,mid+p(9),p(9),p(5),face);}
        chrome::text(d.hDC,chrome::rect(0,p(28),rect.right,p(20)),TILES[i].0,ui.dialog_font(),ink,center);
    }
    if id!=1{
        let top=if id==DURATION{0}else{p(48)};
        let arrow=matches!(id,2..=6|DURATION);
        let margin=if arrow{p(15)}else{0};
        chrome::text(d.hDC,chrome::rect(p(3),top,rect.right-p(6)-margin,rect.bottom-top),value,ui.dialog_font(),accent,center);
        if arrow{chrome::icon(d.hDC,rect.right-p(18),(rect.bottom+top-p(12))/2,p(12),Icon::Down,accent,face);}
    }
}
unsafe extern "system" fn proc(h:HWND,msg:u32,wp:usize,lp:isize)->isize{
    match msg{
        WM_ACTIVATE if wp as u16 as u32==WA_INACTIVE=>{PostMessageW(h,WM_CLOSE,0,0);0}
        WM_NCDESTROY=>{if ACTIVE.get()==h{ACTIVE.set(null_mut());}DefWindowProcW(h,msg,wp,lp)}
        WM_ERASEBKGND=>1,
        WM_PAINT|WM_PRINTCLIENT=>{
            let mut ps=PAINTSTRUCT::default();
            let dc=if msg==WM_PAINT{BeginPaint(h,&mut ps)}else{wp as HDC};
            let mut r=RECT::default();GetClientRect(h,&mut r);
            crate::read_ui(|ui|chrome::panel(dc,r,12,ui.appearance.0,chrome::divider(ui.appearance)));
            if msg==WM_PAINT{EndPaint(h,&ps);}0
        }
        WM_DRAWITEM if lp!=0=>{crate::read_ui(|ui|draw(&*(lp as *const DRAWITEMSTRUCT),ui));1}
        WM_COMMAND if wp>>16==BN_CLICKED as usize=>{
            crate::with_ui(|ui|match wp{
                1=>{dismiss();hide_temporarily(ui);}
                7=>{let pinned=INTERACTION.with(|i|{let mut s=i.borrow_mut();s.pinned=!s.pinned;s.pinned});dismiss();if pinned{expand(ui,true);}}
                8=>{dismiss();expand(ui,true);ui.select_settings();}
                9=>{let mut r=RECT::default();GetWindowRect(h,&mut r);dismiss();show_menu(ui,POINT{x:r.left,y:r.top});}
                BLACKOUT=>{dismiss();blackout::show(ui);}
                _=>edit(h,wp,ui),
            });
            0
        }
        _=>DefWindowProcW(h,msg,wp,lp)
    }
}
pub(super) fn show(ui:&Ui,at:POINT){unsafe{
    dismiss();
    let class=windows_sys::w!("BuddyIslandQuickSettings");
    let instance=GetModuleHandleW(null());
    RegisterClassW(&WNDCLASSW{lpfnWndProc:Some(proc),hInstance:instance,lpszClassName:class,hCursor:LoadCursorW(null_mut(),IDC_ARROW),..Default::default()});
    let p=|n:i32|(n as f32*ui.monitor_dpi as f32/96.).round()as i32;
    let width=p(296);
    let height=p(352);
    let mut info=MONITORINFO{cbSize:std::mem::size_of::<MONITORINFO>()as _,..Default::default()};
    GetMonitorInfoW(MonitorFromPoint(at,MONITOR_DEFAULTTONEAREST),&mut info);
    let r=info.rcWork;
    let h=CreateWindowExW(WS_EX_TOOLWINDOW|WS_EX_TOPMOST,class,windows_sys::w!("Buddy quick settings"),WS_POPUP|WS_CLIPCHILDREN,
        at.x.min(r.right-width).max(r.left),at.y.min(r.bottom-height).max(r.top),width,height,ui.hwnd.0,null_mut(),instance,null());
    if h.is_null(){return}
    ACTIVE.set(h);
    let region=CreateRoundRectRgn(0,0,width+1,height+1,24,24);
    if SetWindowRgn(h,region,0)==0{DeleteObject(region);}
    for id in [1,DURATION,2,3,4,5,6,7,8,9]{
        let i=if id==DURATION{0}else{id as i32-1};
        let x=p(10+i%3*94);
        let y=p(10+i/3*94+if id==DURATION{56}else{0});
        let height=p(match id{1=>54,DURATION=>32,_=>88});
        let button=CreateWindowExW(0,windows_sys::w!("BUTTON"),null(),WS_VISIBLE|WS_CHILD|WS_TABSTOP|BS_OWNERDRAW as u32,
            x,y,p(88),height,h,id as _,instance,null());
        chrome::install_button(button);
    }
    let button=CreateWindowExW(0,windows_sys::w!("BUTTON"),windows_sys::w!("Agent Mode blackout · Double-click or Ctrl+Alt+B to exit"),
        WS_VISIBLE|WS_CHILD|WS_TABSTOP|BS_OWNERDRAW as u32,p(10),p(292),p(276),p(50),h,BLACKOUT as _,instance,null());
    chrome::install_button(button);
    refresh(h,ui);
    ShowWindow(h,SW_SHOW);SetForegroundWindow(h);SetFocus(GetDlgItem(h,1));
    RedrawWindow(h,null(),null_mut(),RDW_INVALIDATE|RDW_ALLCHILDREN);
}}
