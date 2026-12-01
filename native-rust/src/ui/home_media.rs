use super::*;
use crate::chrome::{self,Icon};
use super::slider::Steps;
use std::cell::Cell;
use windows_sys::Win32::{Foundation::RECT,UI::{Controls::*,Input::KeyboardAndMouse::EnableWindow}};
const FIRST:u16=3520;
const REFRESH:u16=3524; // 3523 is the shared playback slider.
const TITLE:u16=3525;
const ARTIST:u16=3526;
fn transport_index(id:u16)->Option<usize>{
    if id==REFRESH{Some(3)}else{id.checked_sub(FIRST).filter(|&n|n<3).map(usize::from)}
}
pub(super) struct Controls{
    refresh:Handle,labels:[Handle;2],buttons:[Handle;3],playing:Cell<bool>,seek:Handle,steps:Cell<Option<Steps>>,adjusting:Cell<bool>,
}
fn seek_caption(hwnd:Handle, seconds:i32){
    caption(hwnd,&format!("Media position, {}:{:02}",seconds/60,seconds%60));
}
fn create(ui:&Ui)->Controls{unsafe{
    let flags=INITCOMMONCONTROLSEX{dwSize:std::mem::size_of::<INITCOMMONCONTROLSEX>()as _,dwICC:ICC_BAR_CLASSES};InitCommonControlsEx(&flags);
    let buttons=std::array::from_fn(|i|super::preferences::button(ui.hwnd.0,["Previous","Pause","Next"][i],FIRST+i as u16,ui.fonts[0]));
    let seek=add(ui.hwnd.0,"msctls_trackbar32","Media position",slider::SEEK_ID,WS_TABSTOP|TBS_FIXEDLENGTH,0,ui.fonts[0]);
    let refresh=super::preferences::button(ui.hwnd.0,"Refresh media",REFRESH,ui.fonts[0]);
    let labels=[TITLE,ARTIST].map(|id|add(ui.hwnd.0,"STATIC","",id,0x000D /* SS_OWNERDRAW */,0,ui.fonts[0]));
    Controls{refresh,labels,buttons,playing:Cell::new(true),seek,steps:Cell::new(None),adjusting:Cell::new(false)}
}}
impl Ui{
    pub(super) fn layout_home_media(&self,home:bool,r:RECT){
        let full=home && self.page=="media";
        let p=|n|self.px(n);
        if full{let m=self.home_media.get_or_init(||create(self));pos(m.refresh,r.right-p(40),r.top+p(10),p(30),p(30));show(m.refresh,true);}
        else if let Some(m)=self.home_media.get(){show(m.refresh,false);for &h in &m.labels{show(h,false);}}
        let media=home.then(activity::media_details).flatten();
        if full{
            let m=self.home_media.get().unwrap();
            let (title,artist)=media.as_ref().map(|(title,artist,..)|(if title.is_empty(){"Untitled media"}else{title}.to_owned(),artist.clone()))
                .unwrap_or_else(||("No active playback".into(),activity::media_availability()));
            for (i,(h,s)) in m.labels.iter().zip([title,artist]).enumerate(){
                caption(*h,&s);pos(*h,r.left+p(82),r.top+p(38+i as i32*22),(r.right-r.left-p(104)).max(p(10)),p(20));show(*h,true);
            }
        }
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
        let x=if full{r.left+p(20)}else{r.left+self.panel_width(width)+p(20)};
        let transport=if full{0}else{(r.right-x-p(12)-p(94)).clamp(0,p(62))};
        for (i,&h)in m.buttons.iter().enumerate(){pos(h,x+transport+p(i as i32*34),r.top+p(if full{88}else{74}),p(26),p(26));show(h,true);unsafe{EnableWindow(h,[allowed.previous,if playing{allowed.pause}else{allowed.play},allowed.next][i] as i32);}}
        pos(m.seek,x,r.top+p(if full{133}else{123}),(r.right-x-p(if full{20}else{12})).max(p(20)),p(30));show(m.seek,true);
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
        let pane=if self.page=="media"{r}else{RECT{left:r.left+self.panel_width(r.right-r.left)+self.px(10),..r}};
        unsafe{InvalidateRect(self.hwnd.0,&pane,0);}
    }
    pub(super) fn home_media_tabs(&self)->Vec<Handle>{self.home_media.get().map(|m|m.buttons.iter().copied().chain([m.seek,m.refresh]).collect()).unwrap_or_default()}
    pub(super) fn paint_home_media(&self,dc:HDC,r:RECT){
        let p=|n|self.px(n);let full=self.page=="media";
        let data=activity::media_details();if !full && data.is_none(){return}
        let (bg,field,ink,accent)=self.appearance;let muted=chrome::mix(bg,ink,167);
        let pane=RECT{left:if full{r.left}else{r.left+self.panel_width(r.right-r.left)+p(10)},top:r.top+p(2),..r};chrome::panel(dc,pane,p(10),field,chrome::mix(bg,ink,41));
        let pad=if full{20}else{10};
        let label=|y,right,s:&str,f,color|chrome::text(dc,RECT{left:pane.left+p(if right{pad+62}else{pad}),top:pane.top+p(y),right:pane.right-p(if full{52}else{10}),bottom:pane.top+p(y+18)},s,self.fonts[f],color,DT_LEFT|DT_SINGLELINE|DT_VCENTER|DT_END_ELLIPSIS);
        let art=chrome::rect(pane.left+p(pad),pane.top+p(36),p(52),p(52));chrome::panel(dc,art,p(8),field,chrome::mix(bg,ink,45));
        chrome::icon(dc,art.left+p(10),art.top+p(10),p(32),Icon::Music,accent,field);
        let Some((title,artist,pos,total,playing,_))=data else{
            label(10,false,"Media",1,ink);return
        };
        label(9,false,if playing{"Now playing"}else{"Paused"},1,muted);
        if !full{label(32,true,if title.is_empty(){"Untitled media"}else{&title},1,ink);label(52,true,&artist,8,muted); }
        let pos=self.home_media.get().filter(|m|m.adjusting.get()).and_then(|m|
            m.steps.get().map(|steps|i64::from(steps.read(m.seek)))).unwrap_or(pos);
        label(if full{114}else{105},false,&format!("{}:{:02} / {}:{:02}",pos/60,pos%60,total/60,total%60),8,muted);
    }
    pub(super) fn draw_home_media(&self,di:&DRAWITEMSTRUCT)->bool{
        let id=di.CtlID as u16;
        if matches!(id,TITLE|ARTIST){
            let (bg,field,ink,_)=self.appearance;chrome::fill(di.hDC,di.rcItem,field);
            chrome::text(di.hDC,di.rcItem,&window_text(di.hwndItem,4096),self.fonts[if id==TITLE{1}else{0}],if id==TITLE{ink}else{chrome::mix(bg,ink,167)},DT_LEFT|DT_SINGLELINE|DT_VCENTER|DT_END_ELLIPSIS);return true
        }
        let Some(i)=transport_index(id)else{return false};
        let (_,field,ink,accent)=self.appearance;let r=di.rcItem;let hot=chrome::hovered(di.hwndItem);let focus=di.itemState&ODS_FOCUS!=0&&di.itemState&ODS_NOFOCUSRECT==0;
        let disabled=di.itemState&ODS_DISABLED!=0;let face=if disabled{field}else if i==1{chrome::mix(field,accent,32)}else if hot{chrome::mix(field,ink,23)}else{field};chrome::fill(di.hDC,r,field);
        chrome::panel(di.hDC,r,r.bottom/2,face,if focus{accent}else{face});let n=self.px(18);chrome::icon(di.hDC,(r.right-n)/2,(r.bottom-n)/2,n,[Icon::Previous,if self.home_media.get().is_some_and(|m|m.playing.get()){Icon::Pause}else{Icon::Play},Icon::Next,Icon::Refresh][i as usize],if disabled{chrome::mix(field,ink,96)}else if i==1{accent}else{ink},face);true
    }
    pub(super) fn home_media_command(&mut self,id:u16,code:u16)->bool{
        let Some(i)=transport_index(id)else{return false};if code==BN_CLICKED as u16{if let Err(e)=activity::action(self,"media",["previous",if self.home_media.get().is_some_and(|m|m.playing.get()){"pause"}else{"play"},"next","refresh"][i as usize]){self.error(&e)}}true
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
        let refresh=if self.page=="media"{body}else{label};
        unsafe{InvalidateRect(self.hwnd.0,&refresh,0);}
        if done{if let Err(e)=activity::media_command("seek",i64::from(value)){self.error(&e)}}
    }
}
