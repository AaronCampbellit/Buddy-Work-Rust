//! Home layout preferences and compact views of existing Buddy data.
use super::*;
use chrome::{Icon,icon,rect,panel,text,mix};
use std::cell::RefCell;
use windows_sys::Win32::{Foundation::RECT,UI::Controls::{DRAWITEMSTRUCT,ODS_FOCUS,ODS_SELECTED}};

const CUSTOM:u16=4100;
const CANCEL:u16=4101;
const POSITION:u16=4102;
const PANE:u16=4103;
const FIRST:u16=4110;
const END:u16=FIRST+18;
const LEFT:u32=DT_LEFT|DT_SINGLELINE|DT_VCENTER;
const CENTER:u32=DT_CENTER|DT_SINGLELINE|DT_VCENTER;
const KEY:&str="homeLayout";

#[derive(Clone,Copy,PartialEq,Debug)]
enum Section { Agenda, Quick, Reminders, Pinned, Timers, Clock }
use Section::*;
const ALL:[Section;6]=[Agenda,Quick,Reminders,Pinned,Timers,Clock];
impl Section {
    fn info(self)->(&'static str,&'static str,Icon){
        match self{
            Agenda=>("agenda","Today’s calendar",Icon::Calendar),
            Quick=>("quick","Quick Access",Icon::Quick),
            Reminders=>("reminders","Reminders",Icon::Bell),
            Pinned=>("pinned","Pinned clipboard",Icon::Pin),
            Timers=>("timers","Timers",Icon::Timer),
            Clock=>("clock","Clock",Icon::Clock),
        }
    }
}
#[derive(Clone,Copy,PartialEq,Debug)]
enum Notes { Left, Right, Hidden }
#[derive(Clone,Debug,PartialEq)]
struct Layout {notes:Notes,sections:Vec<(Section,bool)>}
impl Layout{
    fn parse(value:&str,calendar:bool)->Self{
        let (side,items)=value.split_once('|').unwrap_or(("left",""));
        let notes=match side{"right"=>Notes::Right,"hidden"=>Notes::Hidden,_=>Notes::Left};
        let mut sections=Vec::new();
        for item in items.split(','){
            if let Some(s)=ALL.into_iter().find(|s|s.info().0==item.trim_start_matches('-')){
                if !sections.iter().any(|&(other,_)|other==s){sections.push((s,!item.starts_with('-')));}
            }
        }
        for s in ALL{
            if !sections.iter().any(|&(other,_)|other==s){
                sections.push((s,matches!(s,Quick|Reminders|Timers) || s==Agenda && calendar));
            }
        }
        let mut result=Self{notes,sections};
        if result.empty(){result.notes=Notes::Left;}
        result
    }
    fn empty(&self)->bool{self.notes==Notes::Hidden && !self.sections.iter().any(|(_,on)|*on)}
    fn encode(&self)->String{
        let side=match self.notes{Notes::Left=>"left",Notes::Right=>"right",Notes::Hidden=>"hidden"};
        let items=self.sections.iter().map(|(s,on)|format!("{}{}",if *on{""}else{"-"},s.info().0)).collect::<Vec<_>>();
        format!("{side}|{}",items.join(","))
    }
}

pub(super) struct Dashboard{
    pane:scroll_pane::ScrollPane,
    header:[Handle;3],
    buttons:Vec<Handle>,
    draft:RefCell<Option<Layout>>,
    shown:RefCell<Vec<Section>>,
}
impl Dashboard{
    fn new(ui:&Ui)->Self{
        let pane=scroll_pane::ScrollPane::new(ui,PANE);
        let header=std::array::from_fn(|i|preferences::button(ui.hwnd.0,"",CUSTOM+i as u16,ui.fonts[0]));
        let buttons=(FIRST..END).map(|i|preferences::button(pane.hwnd,"",i,ui.fonts[0])).collect();
        Self{pane,header,buttons,draft:Default::default(),shown:Default::default()}
    }
}

fn short(value:&str)->String{
    value.chars().take(96).map(|c|if c.is_control(){' '}else{c}).collect::<String>().trim().to_owned()
}

impl Ui{
    fn saved_home(&self)->Layout{Layout::parse(core::setting(self,KEY,""),self.calendar_enabled())}
    pub(super) fn editing_home(&self)->bool{
        self.dashboard.get().is_some_and(|d|d.draft.borrow().is_some())
    }
    pub(super) fn home_note_rect(&self,body:RECT)->Option<RECT>{
        if self.editing_home(){return None}
        let layout=self.saved_home();
        if layout.notes==Notes::Hidden{return None}
        let left=body.left+self.px(30);
        let width=self.panel_width(body.right-body.left-self.px(60));
        let w=if layout.sections.iter().any(|(_,on)|*on){(width-self.px(10))*56/100}else{width};
        let x=if layout.notes==Notes::Right{left+width-w}else{left};
        Some(RECT{left:x,right:x+w,top:body.top+self.px(90),bottom:body.bottom-self.px(17)})
    }

    pub(super) fn layout_dashboard(&self,visible:bool,body:RECT){
        if !visible{
            if let Some(d)=self.dashboard.get(){
                show(d.pane.hwnd,false);
                for h in d.header{show(h,false)}
                if self.page!="home"{d.draft.take();}
            }
            return
        }
        let d=self.dashboard.get_or_init(||Dashboard::new(self));
        let p=|n|self.px(n);
        let editing=self.editing_home();
        let layout=d.draft.borrow().clone().unwrap_or_else(||self.saved_home());
        let mut bounds=RECT{left:body.left+p(30),right:body.left+p(30)+self.panel_width(body.right-body.left-p(60)),
            top:body.top+p(90),bottom:body.bottom-p(17)};
        let note=self.home_note_rect(body);
        let mut sections=Vec::new();
        for &(s,on) in &layout.sections{if editing || on{sections.push(s)}}
        let button=|i:usize,x:i32,y:i32,width:i32,name:&str|{
            let h=d.header[i];caption(h,name);pos(h,x,y,width,p(27));show(h,true);
        };
        if editing{
            button(0,bounds.right-p(88),bounds.top,p(88),"Save");
            button(1,bounds.right-p(165),bounds.top,p(70),"Cancel");
            button(2,bounds.left,bounds.top,p(163),match layout.notes{
                Notes::Left=>"Notes on left",Notes::Right=>"Notes on right",Notes::Hidden=>"Notes hidden"
            });
            bounds.top+=p(35);
        }else{
            show(d.header[1],false);show(d.header[2],false);
            if let Some(r)=note{
                button(0,r.right-p(103),r.top+p(10),p(93),"Customize");
                if layout.notes==Notes::Left{bounds.left=r.right+p(10)}else{bounds.right=r.left-p(10)}
            }else{
                button(0,bounds.right-p(96),bounds.top,p(96),"Customize");
                bounds.top+=p(34);
            }
        }
        d.shown.replace(sections.clone());
        show(d.pane.hwnd,!sections.is_empty());
        if sections.is_empty(){for &h in &d.buttons{show(h,false);caption(h,"");}return}
        let columns=if (editing||note.is_none()) && bounds.right-bounds.left>=p(450){2}else{1};
        let step=if editing{47}else if note.is_none(){52}else{65};
        let height=sections.len().div_ceil(columns) as i32*step-5;
        let width=d.pane.layout(self,bounds,height);
        let span=(width+7)/columns as i32;
        for (i,set) in d.buttons.chunks(3).enumerate(){
            let Some(&section)=sections.get(i) else{for &h in set{show(h,false)}caption(set[0],"");continue};
            let x=(i%columns)as i32*span;
            let y=(i/columns)as i32*step;
            let title=section.info().1;
            d.pane.place(self,set[0],x,y,span-7-if editing{70}else{0},step-5);
            if editing{
                caption(set[0],&format!("{title}, {}",if layout.sections[i].1{"on"}else{"off"}));
                for j in 1..=2{
                    let up=j==1;
                    caption(set[j],&format!("Move {title} {}",if up{"up"}else{"down"}));
                    d.pane.place(self,set[j],x+span-7-if up{66}else{31},y,31,step-5);
                    unsafe{windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(set[j],if up{i>0}else{i+1<sections.len()} as _);}
                }
            }else{show(set[1],false);show(set[2],false);}
        }
        self.refresh_dashboard();
    }

    pub(super) fn dashboard_wheel_target(&self,point:windows_sys::Win32::Foundation::POINT)->Option<Handle>{
        let pane=self.dashboard.get()?.pane.hwnd;
        unsafe{
            let mut bounds=RECT::default();
            (GetWindowLongW(pane,GWL_STYLE)as u32&WS_VISIBLE!=0 && GetWindowRect(pane,&mut bounds)!=0 && PtInRect(&bounds,point)!=0).then_some(pane)
        }
    }
    pub(super) fn dashboard_tabs(&self)->Vec<Handle>{
        self.dashboard.get().map(|d|vec![d.header[2],d.header[1],d.header[0],d.pane.hwnd]).unwrap_or_default()
    }
    pub(super) fn home_agenda_enabled(&self)->bool{
        self.page=="home" && self.expanded && self.calendar_enabled() && self.saved_home().sections.contains(&(Agenda,true))
    }
    fn home_items(&self,section:Section)->Vec<(&'static str,usize,String)>{
        let mut items=Vec::new();
        let sources:&[&'static str]=match section{Quick=>&["files","quick"],Pinned=>&["clipboard"],Reminders=>&["notes"],_=>&[]};
        for &key in sources{
            for (i,r) in self.records.get(key).into_iter().flatten().enumerate(){
                let Some(value)=r.get(1) else{continue};
                let name=match section{
                    Pinned if !r.get(3).is_some_and(|s|s=="1")=>continue,
                    Pinned if r[0]=="image"=>format!("Image · {} × {}",r.get(4).map_or("?",String::as_str),r.get(5).map_or("?",String::as_str)),
                    Reminders=>{
                        if r.len()<7 || r[5].parse::<u64>().unwrap_or(0)==0{continue}
                        format!("{} · {}",notes_view::note_date(&r[5]),short(value))
                    }
                    _=>short(value),
                };
                items.push((key,i,name));
            }
        }
        match section{
            Quick=>items.sort_by_key(|&(k,i,_)|workspace::quick::rank(&self.records,(k,i))),
            Reminders=>items.sort_by_key(|&(k,i,_)|self.records[k][i][5].parse::<u64>().unwrap_or(0)),
            _=>{}
        }
        items
    }
    fn home_summary(&self,s:Section)->String{
        match s{
            Agenda=>self.today_summary(),
            Clock=>format!("{}   ·   {}",crate::shell::clock("time-date",""),self.today_week()),
            Timers=>{
                let (pom,watch)=core::timers(self);
                format!("{} {:02}:{:02}   ·   Stopwatch {:02}:{:02}",core::setting(self,"phase","Focus"),pom/60000,pom/1000%60,watch/60000,watch/1000%60)
            }
            _=>{
                let items=self.home_items(s);
                if items.is_empty(){return match s{Quick=>"Add a shortcut",Pinned=>"Pin items in Clipboard",_=>"No reminders scheduled"}.into()}
                items.into_iter().take(3).map(|(_,_,name)|name).collect::<Vec<_>>().join("   ·   ")
            }
        }
    }
    pub(crate) fn refresh_dashboard(&self){
        if !self.expanded || self.page!="home" || self.locked || self.editing_home(){return}
        let Some(d)=self.dashboard.get()else{return};
        for (i,&s) in d.shown.borrow().iter().enumerate(){
            let h=d.buttons[3*i];
            let value=format!("{}\n{}",s.info().1,self.home_summary(s));
            if window_text(h,512)!=value{label(h,&value);unsafe{InvalidateRect(h,std::ptr::null(),0);}}
        }
    }

    pub(super) fn open_home_note(&mut self,id:String){
        if !self.search.is_empty() && !self.note_ids.contains(&id){self.search.clear();}
        self.active_note=Some(id);
        self.navigate("notes");
    }
    pub(crate) fn cancel_home_edit(&self)->bool{
        if self.page!="home" || !self.editing_home(){return false}
        let d=self.dashboard.get().unwrap();
        d.draft.take();d.pane.reset();self.status("");self.layout();true
    }
    pub(super) fn home_command(&mut self,id:u16,code:u16)->bool{
        if self.page!="home" || !(CUSTOM..END).contains(&id){return false}
        if code!=BN_CLICKED as u16{return true}
        let Some(d)=self.dashboard.get()else{return true};
        let mut layout=d.draft.borrow().clone().unwrap_or_else(||self.saved_home());
        if id==CUSTOM && !self.editing_home(){
            d.draft.replace(Some(layout));d.pane.reset();self.layout();return true
        }
        if self.editing_home(){
            match id{
                CANCEL=>{self.cancel_home_edit();return true}
                CUSTOM=>{
                    if layout.empty(){self.error("Show Notes or at least one Home section.");return true}
                    let old=self.records.get("settings").cloned();
                    core::set(self,KEY,&layout.encode());
                    if let Err(e)=self.save(){
                        if let Some(rows)=old{self.records.insert("settings".into(),rows);}else{self.records.remove("settings");}
                        self.error(&e);return true
                    }
                    self.cancel_home_edit();return true
                }
                POSITION=>{
                    let choices=["Notes on left","Notes on right","Hide notes"].map(String::from);
                    if let Some(i)=self.choose(d.header[2],&choices){layout.notes=[Notes::Left,Notes::Right,Notes::Hidden][i];}
                }
                FIRST..END=>{
                    let n=(id-FIRST)as usize;let i=n/3;
                    match n%3{
                        0=>layout.sections[i].1^=true,
                        1 if i>0=>layout.sections.swap(i,i-1),
                        2 if i+1<layout.sections.len()=>layout.sections.swap(i,i+1),
                        _=>{}
                    }
                }
                _=>return true
            }
            d.draft.replace(Some(layout));self.layout();return true
        }
        if id<FIRST{return true}
        let n=(id-FIRST)as usize;
        let Some(s)=d.shown.borrow().get(n/3).copied()else{return true};
        match s{
            Agenda=>self.open_today(),
            Clock=>if self.calendar_enabled(){self.open_today()}else{self.navigate("settings")},
            Timers=>self.navigate("widgets"),
            _=>{
                let items=self.home_items(s);
                let mut choices=items.iter().map(|(_,_,name)|name.clone()).collect::<Vec<_>>();
                let (destination,all)=match s{Quick=>("quick","Open Quick Access"),Pinned=>("clipboard","Open Clipboard"),_=>("notes","Open Notes")};
                if choices.is_empty(){self.navigate(destination);return true}
                choices.push(all.into());
                let Some(i)=self.choose(d.buttons[n],&choices)else{return true};
                if let Some((key,index,_))=items.get(i){
                    if s==Reminders{
                        self.open_home_note(self.records[*key][*index][0].clone());
                    }else{
                        match workspace::card_action(self,key,Some(*index),if s==Pinned{"copy"}else{"open"}){
                            Ok(message)=>self.status(&message),Err(e)=>self.error(&e)
                        }
                    }
                }else{self.navigate(destination)}
            }
        }
        true
    }

    pub(super) fn draw_dashboard(&self,di:&DRAWITEMSTRUCT)->bool{
        let id=di.CtlID as u16;
        if !(CUSTOM..END).contains(&id){return false}
        let Some(d)=self.dashboard.get()else{return false};
        let p=|n|self.px(n);
        let dc=di.hDC;
        let r=di.rcItem;
        let (bg,field,ink,accent)=self.appearance;
        let muted=chrome::muted(self.appearance);
        let editing=self.editing_home();
        let hot=chrome::hovered(di.hwndItem)||di.itemState&ODS_SELECTED!=0;
        let focus=di.itemState&ODS_FOCUS!=0;
        let edge=if focus{accent}else{chrome::divider(self.appearance)};
        let face=if hot{mix(field,ink,16)}else{field};
        let line=|area,s:&str,f,c,align|text(dc,area,s,self.fonts[f],c,align);
        let h=r.bottom-r.top;
        let cy=(h-p(16))/2;
        let name=window_text(di.hwndItem,512);
        if id<FIRST{
            let base=if id==CUSTOM&&!editing && self.home_note_rect(self.body()).is_some(){field}else{bg};
            chrome::fill(dc,r,base);
            let face=if id==CUSTOM{mix(base,accent,if hot{55}else{28})}else{face};
            panel(dc,r,p(7),face,if id==CUSTOM{mix(edge,accent,92)}else{edge});
            if id==CUSTOM{
                icon(dc,p(8),cy,p(16),if editing{Icon::Save}else{Icon::Sliders},accent,face);
                line(RECT{left:p(21),..r},&name,1,accent,CENTER);
            }else{
                line(r,&name,1,ink,CENTER);
                if id==POSITION{icon(dc,r.right-p(21),cy,p(16),Icon::Down,muted,face);}
            }
            return true
        }
        let i=(id-FIRST)as usize;
        let Some(s)=d.shown.borrow().get(i/3).copied()else{return true};
        let (_,title,glyph)=s.info();
        chrome::fill(dc,r,bg);
        if i%3!=0{
            panel(dc,r,p(7),face,edge);
            let color=if di.itemState&windows_sys::Win32::UI::Controls::ODS_DISABLED!=0{mix(bg,ink,50)}else{ink};
            icon(dc,(r.right-p(16))/2,cy,p(16),if i%3==1{Icon::Up}else{Icon::Down},color,face);
        }else if editing{
            let on=d.draft.borrow().as_ref().unwrap().sections[i/3].1;
            let tint=if on{mix(face,accent,19)}else{face};
            panel(dc,r,p(8),tint,if on{mix(edge,accent,78)}else{edge});
            icon(dc,p(11),cy,p(16),glyph,if on{accent}else{muted},tint);
            line(RECT{left:p(34),right:r.right-p(48),..r},title,1,ink,LEFT);
            line(RECT{left:r.right-p(42),..r},if on{"On"}else{"Off"},1,if on{accent}else{muted},CENTER);
        }else{
            panel(dc,r,p(10),face,edge);
            let badge=mix(face,accent,23);
            panel(dc,rect(p(10),(h-p(30))/2,p(30),p(30)),p(8),badge,badge);
            icon(dc,p(16),(h-p(18))/2,p(18),glyph,accent,badge);
            let region=RECT{left:p(49),right:r.right-p(28),..r};
            line(RECT{top:h/2-p(19),bottom:h/2,..region},title,1,ink,LEFT);
            line(RECT{top:h/2,bottom:h/2+p(19),..region},name.split_once('\n').map_or("",|v|v.1),0,muted,LEFT);
            icon(dc,r.right-p(22),cy,p(16),if matches!(s,Pinned|Quick|Reminders){Icon::Down}else{Icon::External},muted,face);
        }
        true
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn home_sections_round_trip(){
        let mut layout=Layout::parse("",true);
        assert!(layout.sections.contains(&(Pinned,false)));
        layout.notes=Notes::Right;
        layout.sections.swap(0,3);
        layout.sections[0].1=true;
        assert_eq!(Layout::parse(&layout.encode(),false),layout);
        let invalid=Layout::parse("hidden|-quick,-quick,-agenda,-timers,-pinned,-reminders,-clock",false);
        assert_eq!(invalid.sections.len(),6);
        assert_eq!(invalid.notes,Notes::Left);
    }
}
