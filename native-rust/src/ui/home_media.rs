use super::*;
use crate::chrome::{self,Icon};
use super::slider::Steps;
use std::cell::Cell;
use windows_sys::Win32::{Foundation::RECT,UI::{Controls::*,Input::KeyboardAndMouse::EnableWindow}};
const FIRST:u16=3520;
pub(super) struct Controls{
    buttons:[Handle;3],playing:Cell<bool>,seek:Handle,steps:Cell<Option<Steps>>,adjusting:Cell<bool>,
}
fn seek_caption(hwnd:Handle, seconds:i32){
    caption(hwnd,&format!("Media position, {}:{:02}",seconds/60,seconds%60));
}
fn create(ui:&Ui)->Controls{unsafe{
    let flags=INITCOMMONCONTROLSEX{dwSize:std::mem::size_of::<INITCOMMONCONTROLSEX>()as _,dwICC:ICC_BAR_CLASSES};InitCommonControlsEx(&flags);
    let buttons=std::array::from_fn(|i|super::preferences::button(ui.hwnd.0,["Previous","Pause","Next"][i],FIRST+i as u16,ui.fonts[0]));
    let seek=add(ui.hwnd.0,"msctls_trackbar32","Media position",slider::SEEK_ID,WS_TABSTOP|TBS_FIXEDLENGTH,0,ui.fonts[0]);
    Controls{buttons,playing:Cell::new(true),seek,steps:Cell::new(None),adjusting:Cell::new(false)}
}}
impl Ui{
    pub(super) fn layout_home_media(&self,home:bool,r:RECT){
        let media=home.then(activity::media_details).flatten();
        let Some((_,_,now,total,playing,allowed))=media else{
            if let Some(m)=self.home_media.get(){
                m.steps.set(None);m.adjusting.set(false);
                for h in m.buttons.iter().copied().chain([m.seek]){show(h,false)}
            }
            return
        };
        let m=self.home_media.get_or_init(||create(self));let width=r.right-r.left;let p=|n|self.px(n);
        if m.playing.replace(playing)!=playing{
            caption(m.buttons[1],if playing{"Pause"}else{"Play"});
            unsafe{InvalidateRect(m.buttons[1],std::ptr::null(),0);}
        }
        let x=r.left+self.panel_width(width)+p(20);
        let transport=(r.right-x-p(12)-p(94)).clamp(0,p(62));
        for (i,&h)in m.buttons.iter().enumerate(){pos(h,x+transport+p(i as i32*34),r.top+p(74),p(26),p(26));show(h,true);unsafe{EnableWindow(h,[allowed.previous,if playing{allowed.pause}else{allowed.play},allowed.next][i] as i32);}}
        pos(m.seek,x,r.top+p(123),(r.right-x-p(12)).max(p(20)),p(30));show(m.seek,true);
        slider::size_thumb(self,m.seek);
        let steps=Steps::playback(total);
        if m.steps.replace(Some(steps))!=Some(steps){
            // Group long timelines into at most ten marked intervals.
            let major=((steps.last()+9)/10).max(1);
            steps.configure(m.seek,major,major);
            m.adjusting.set(false);
        }
        unsafe{EnableWindow(m.seek,(total>0&&allowed.seek)as i32);}
        if !m.adjusting.get(){
            let seconds=now.clamp(0,i64::from(i32::MAX)) as i32;
            steps.set(m.seek,seconds);
            seek_caption(m.seek,steps.snap(seconds));
        }
    }
    pub(crate) fn refresh_home_media(&self) {
        let body=self.body();
        let r=RECT{left:body.left+self.px(30),right:body.right-self.px(30),top:body.top+self.px(88),bottom:body.bottom-self.px(17)};
        self.layout_home_media(true,r);
        let pane=RECT{left:r.left+self.panel_width(r.right-r.left)+self.px(10),..r};
        unsafe{InvalidateRect(self.hwnd.0,&pane,0);}
    }
    pub(super) fn home_media_tabs(&self)->Vec<Handle>{self.home_media.get().map(|m|m.buttons.iter().copied().chain([m.seek]).collect()).unwrap_or_default()}
    pub(super) fn paint_home_media(&self,dc:HDC,r:RECT){
        let Some((title,artist,pos,total,playing,_))=activity::media_details()else{return};let p=|n|self.px(n);
        let (bg,field,ink,accent)=self.appearance;let muted=chrome::mix(bg,ink,167);
        let pane=RECT{left:r.left+self.panel_width(r.right-r.left)+p(10),top:r.top+p(2),..r};chrome::panel(dc,pane,p(10),field,chrome::mix(bg,ink,41));
        let label=|y,right,s:&str,f,color|chrome::text(dc,RECT{left:pane.left+p(if right{72}else{10}),top:pane.top+p(y),right:pane.right-p(10),bottom:pane.top+p(y+16)},s,self.fonts[f],color,DT_LEFT|DT_SINGLELINE|DT_VCENTER);
        label(9,false,if playing{"Now playing"}else{"Paused"},1,muted);let art=chrome::rect(pane.left+p(10),pane.top+p(36),p(52),p(52));chrome::panel(dc,art,p(8),field,chrome::mix(bg,ink,45));
        chrome::icon(dc,art.left+p(10),art.top+p(10),p(32),Icon::Music,accent,field);
        label(32,true,&title,1,ink);label(49,true,&artist,8,muted);
        let pos=self.home_media.get().filter(|m|m.adjusting.get()).and_then(|m|
            m.steps.get().map(|steps|i64::from(steps.read(m.seek)))).unwrap_or(pos);
        label(105,false,&format!("{}:{:02} / {}:{:02}",pos/60,pos%60,total/60,total%60),8,muted);
    }
    pub(super) fn draw_home_media(&self,di:&DRAWITEMSTRUCT)->bool{
        let Some(i)=(di.CtlID as u16).checked_sub(FIRST).filter(|n|*n<3)else{return false};
        let (_,field,ink,accent)=self.appearance;let r=di.rcItem;let hot=chrome::hovered(di.hwndItem);let focus=di.itemState&ODS_FOCUS!=0&&di.itemState&ODS_NOFOCUSRECT==0;
        let disabled=di.itemState&ODS_DISABLED!=0;let face=if disabled{field}else if i==1{chrome::mix(field,accent,32)}else if hot{chrome::mix(field,ink,23)}else{field};chrome::fill(di.hDC,r,field);
        chrome::panel(di.hDC,r,r.bottom/2,face,if focus{accent}else{face});let n=self.px(18);chrome::icon(di.hDC,(r.right-n)/2,(r.bottom-n)/2,n,[Icon::Previous,if self.home_media.get().is_some_and(|m|m.playing.get()){Icon::Pause}else{Icon::Play},Icon::Next][i as usize],if disabled{chrome::mix(field,ink,96)}else if i==1{accent}else{ink},face);true
    }
    pub(super) fn home_media_command(&mut self,id:u16,code:u16)->bool{
        let Some(i)=id.checked_sub(FIRST).filter(|n|*n<3)else{return false};if code==BN_CLICKED as u16{if let Err(e)=activity::action(self,"media",["previous",if self.home_media.get().is_some_and(|m|m.playing.get()){"pause"}else{"play"},"next"][i as usize]){self.error(&e)}}true
    }
    pub(crate) fn home_seek_scroll(&mut self,sender:Handle,event:u16){
        let Some(m)=self.home_media.get().filter(|m|m.seek==sender)else{return};
        let Some(steps)=m.steps.get()else{return};
        let value=steps.read(sender);
        seek_caption(sender,value);
        let done=u32::from(event)==TB_ENDTRACK;
        m.adjusting.set(!done);
        let body=self.body();
        let inner=body.right-body.left-2*self.px(30);
        let label=RECT{left:body.left+self.px(30)+self.panel_width(inner)+self.px(10),
            top:body.top+self.px(193),right:body.right-self.px(30),bottom:body.top+self.px(212)};
        unsafe{InvalidateRect(self.hwnd.0,&label,0);}
        if done{if let Err(e)=activity::media_command("seek",i64::from(value)){self.error(&e)}}
    }
}
