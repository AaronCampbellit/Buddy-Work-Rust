//! Home layout preferences and compact views of existing Buddy data.
use super::*;
use chrome::{Icon,icon,rect,panel,text,mix};
use std::{cell::RefCell,collections::BTreeSet};
use sha2::{Digest,Sha256};
use windows_sys::Win32::{Foundation::RECT,UI::Controls::{DRAWITEMSTRUCT,ODS_FOCUS,ODS_SELECTED}};

const CUSTOM:u16=4100;
const CANCEL:u16=4101;
const POSITION:u16=4102;
const PANE:u16=4103;
const CHOICES:u16=4104;
const FIRST:u16=4110;
const END:u16=FIRST+18;
const ITEM:u16=4200;
const PICKS:&str="homeItems";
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
struct Layout {notes:Notes,sections:Vec<(Section,bool)>,picks:BTreeSet<String>}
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
        let mut result=Self{notes,sections,picks:BTreeSet::new()};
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

// Keep choices tied to the target, never the current shelf or history index.
// In particular, copying a pin moves it to the top of the clipboard history.
fn item_key(source:&str,row:&[String])->String{
    let mut digest=Sha256::new();
    digest.update(source);
    digest.update([0]);
    digest.update(row[0].as_bytes());
    if source=="clipboard"{digest.update([0]);digest.update(row[1].as_bytes());}
    format!("{:x}",digest.finalize())
}

#[derive(Clone,PartialEq)]
enum Action { Item(String), Event(usize,bool), Heading }
#[derive(Clone,PartialEq)]
struct Entry {section:Section, label:String, hint:String, action:Action}
#[derive(Default,PartialEq)]
struct Content { rows:Vec<Entry>, summaries:Vec<String> }

pub(super) struct Dashboard{
    pane:scroll_pane::ScrollPane,
    header:[Handle;4],
    picking:std::cell::Cell<bool>,
    buttons:Vec<Handle>,
    draft:RefCell<Option<Layout>>,
    shown:RefCell<Vec<Section>>,
    content:RefCell<Content>,
    items:RefCell<Vec<Handle>>,
}
impl Dashboard{
    fn new(ui:&Ui)->Self{
        let pane=scroll_pane::ScrollPane::new(ui,PANE);
        let header=std::array::from_fn(|i|preferences::button(ui.hwnd.0,"",if i==3{CHOICES}else{CUSTOM+i as u16},ui.fonts[0]));
        let buttons=(FIRST..END).map(|i|preferences::button(pane.hwnd,"",i,ui.fonts[0])).collect();
        Self{pane,header,buttons,picking:Default::default(),draft:Default::default(),shown:Default::default(),content:Default::default(),items:Default::default()}
    }
}

fn short(value:&str)->String{
    value.chars().take(96).map(|c|if c.is_control(){' '}else{c}).collect::<String>().trim().to_owned()
}

impl Ui{
    fn saved_home(&self)->Layout{
        let mut layout=Layout::parse(core::setting(self,KEY,""),self.calendar_enabled());
        layout.picks=core::setting(self,PICKS,"").split(',').filter(|s|s.len()==64).map(str::to_owned).collect();
        layout
    }
    #[cfg(test)]
    pub(crate) fn seed_home_picks(&mut self){
        let keys=[item_key("quick",&self.records["quick"][0]),item_key("clipboard",&self.records["clipboard"][1])];
        core::set(self,PICKS,&keys.join(","));
        self.layout();
    }
    pub(super) fn customize_home(&self,picking:bool){
        let d=self.dashboard.get_or_init(||Dashboard::new(self));
        d.picking.set(picking);
        d.draft.replace(Some(self.saved_home()));
        d.pane.reset();
        self.layout();
    }
    pub(super) fn editing_home(&self)->bool{
        self.page=="settings" && self.dashboard.get().is_some_and(|d|d.draft.borrow().is_some())
    }
    pub(super) fn home_note_rect(&self,body:RECT)->Option<RECT>{
        let layout=self.saved_home();
        if layout.notes==Notes::Hidden{return None}
        let left=body.left+self.px(30);
        let width=self.panel_width(body.right-body.left-self.px(60));
        let w=if layout.sections.iter().any(|(_,on)|*on){(width-self.px(10))*56/100}else{width};
        let x=if layout.notes==Notes::Right{left+width-w}else{left};
        Some(RECT{left:x,right:x+w,top:body.top+self.px(90),bottom:body.bottom-self.px(17)})
    }

    pub(super) fn layout_dashboard(&self,visible:bool,body:RECT){
        if self.page!="settings"{
            if let Some(d)=self.dashboard.get(){if d.draft.take().is_some(){d.pane.reset();}}
        }
        if !visible{
            if let Some(d)=self.dashboard.get(){
                show(d.pane.hwnd,false);
                for h in d.header{show(h,false)}
                if !self.editing_home(){
                    for &h in d.items.borrow().iter(){show(h,false);caption(h,"");}
                    d.content.take();
                }
            }
            return
        }
        let d=self.dashboard.get_or_init(||Dashboard::new(self));
        let p=|n|self.px(n);
        let editing=self.editing_home();
        let picking=editing && d.picking.get();
        let layout=d.draft.borrow().clone().unwrap_or_else(||self.saved_home());
        let mut bounds=RECT{left:body.left+p(30),right:body.left+p(30)+self.panel_width(body.right-body.left-p(60)),
            top:body.top+p(90),bottom:body.bottom-p(17)};
        let note=if editing{None}else{self.home_note_rect(body)};
        let mut sections=Vec::new();
        if !picking{for &(s,on) in &layout.sections{if editing || on{sections.push(s)}}}
        let button=|i:usize,x:i32,y:i32,width:i32,name:&str|{
            let h=d.header[i];caption(h,name);pos(h,x,y,width,p(27));show(h,true);
        };
        if editing{
            button(0,bounds.right-p(88),bounds.top,p(88),"Save");
            button(1,bounds.right-p(165),bounds.top,p(70),"Cancel");
            button(3,bounds.left,bounds.top,p(122),if picking{"Back to layout"}else{"Choose items"});
            if picking{show(d.header[2],false)}else{
                button(2,bounds.left+p(130),bounds.top,p(145),match layout.notes{
                    Notes::Left=>"Notes on left",Notes::Right=>"Notes on right",Notes::Hidden=>"Notes hidden"
                });
            }
            bounds.top+=p(35);
        }else{
            for h in d.header{show(h,false)}
            if let Some(r)=note{
                if layout.notes==Notes::Left{bounds.left=r.right+p(10)}else{bounds.right=r.left-p(10)}
            }else{
                bounds.top+=p(34);
            }
        }
        d.shown.replace(sections.clone());
        show(d.pane.hwnd,picking || !sections.is_empty());
        let content=if editing && !picking{Content::default()}else{self.home_content(&layout,editing)};
        let columns=if (editing||note.is_none()) && bounds.right-bounds.left>=p(450){2}else{1};
        let mut heights=[0,0];
        let mut boxes=Vec::new();
        let mut entries=Vec::new();
        for (i,&s) in sections.iter().enumerate(){
            let col=i%columns;
            let has_rows=!editing && content.rows.iter().any(|row|row.section==s);
            let height=if editing{40}else if has_rows{32}else{52};
            boxes.push((col,heights[col],height));
            heights[col]+=height+if has_rows{2}else{6};
            if has_rows{
                for entry in content.rows.iter().filter(|r|r.section==s){
                    let h=if matches!(entry.action,Action::Event(..)){42}else{34};
                    entries.push((col,heights[col],h));
                    heights[col]+=h+2;
                }
                heights[col]+=5;
            }
        }
        if editing{
            for entry in &content.rows{
                let col=if entry.section==Pinned{columns-1}else{0};
                let h=if entry.action==Action::Heading{29}else{36};
                entries.push((col,heights[col],h));
                heights[col]+=h+3;
            }
        }
        let width=d.pane.layout(self,bounds,heights[0].max(heights[1]));
        let span=(width+7)/columns as i32;
        for (i,set) in d.buttons.chunks(3).enumerate(){
            let Some(&section)=sections.get(i) else{for &h in set{show(h,false)}caption(set[0],"");continue};
            let (col,y,height)=boxes[i];
            let x=col as i32*span;
            let title=section.info().1;
            d.pane.place(self,set[0],x,y,span-7-if editing{70}else{0},height);
            if editing{
                caption(set[0],&format!("{title}, {}",if layout.sections[i].1{"on"}else{"off"}));
                for j in 1..=2{
                    let up=j==1;
                    caption(set[j],&format!("Move {title} {}",if up{"up"}else{"down"}));
                    d.pane.place(self,set[j],x+span-7-if up{66}else{31},y,31,height);
                    unsafe{windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(set[j],if up{i>0}else{i+1<sections.len()} as _);}
                }
            }else{
                show(set[1],false);show(set[2],false);
                caption(set[0],&format!("{title}\n{}",content.summaries[i]));
            }
        }
        let mut controls=d.items.borrow_mut();
        while controls.len()<entries.len(){
            let id=ITEM+controls.len() as u16;
            controls.push(preferences::button(d.pane.hwnd,"",id,self.fonts[0]));
        }
        for (i,&h) in controls.iter().enumerate(){
            let Some(&(col,y,height))=entries.get(i)else{show(h,false);caption(h,"");continue};
            let entry=&content.rows[i];
            let selected=matches!(&entry.action,Action::Item(key) if editing&&layout.picks.contains(key));
            let suffix=if selected{" · Selected"}else{""};
            caption(h,&format!("{} {}{suffix}",entry.label,entry.hint));
            unsafe{windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(h,(entry.action!=Action::Heading)as _);}
            d.pane.place(self,h,col as i32*span,y,span-7,height);
        }
        d.content.replace(content);
        unsafe{RedrawWindow(d.pane.hwnd,std::ptr::null(),std::ptr::null_mut(),RDW_INVALIDATE|RDW_ALLCHILDREN);}
    }

    pub(super) fn dashboard_wheel_target(&self,point:windows_sys::Win32::Foundation::POINT)->Option<Handle>{
        let pane=self.dashboard.get()?.pane.hwnd;
        unsafe{
            let mut bounds=RECT::default();
            (GetWindowLongW(pane,GWL_STYLE)as u32&WS_VISIBLE!=0 && GetWindowRect(pane,&mut bounds)!=0 && PtInRect(&bounds,point)!=0).then_some(pane)
        }
    }
    pub(super) fn dashboard_tabs(&self)->Vec<Handle>{
        self.dashboard.get().map(|d|vec![d.header[3],d.header[2],d.header[1],d.header[0],d.pane.hwnd]).unwrap_or_default()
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
                    Pinned if r[0]=="image"=>format!("Image · {} × {} · {}",r.get(4).map_or("?",String::as_str),r.get(5).map_or("?",String::as_str),notes_view::note_date(&r[2])),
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
    fn home_content(&self,layout:&Layout,editing:bool)->Content{
        let mut result=Content::default();
        for &(s,on) in &layout.sections{
            if !on || editing{continue}
            let summary=match s{
                Agenda=>match self.today_events(){
                    Err(message)=>message.to_owned(),
                    Ok(events) if events.is_empty()=>"No events today".into(),
                    Ok(events)=>{
                        for (i,time,subject,ended) in events{
                            result.rows.push(Entry{section:s,label:short(&subject),hint:time,action:Action::Event(i,ended)});
                        }
                        String::new()
                    }
                },
                Clock=>format!("{}   ·   {}",crate::shell::clock("time-date",""),self.today_week()),
                Timers=>{
                    let (pom,watch)=core::timers(self);
                    format!("{} {:02}:{:02}   ·   Stopwatch {:02}:{:02}",core::setting(self,"phase","Focus"),pom/60000,pom/1000%60,watch/60000,watch/1000%60)
                }
                Reminders=>{
                    let items=self.home_items(s);
                    if items.is_empty(){"No reminders scheduled".into()}else{
                        items.into_iter().take(3).map(|(_,_,name)|name).collect::<Vec<_>>().join("   ·   ")
                    }
                }
                Quick|Pinned=>{
                    let start=result.rows.len();
                    self.home_choices(s,layout,false,&mut result.rows);
                    if start==result.rows.len(){"Choose items in Settings".into()}else{String::new()}
                }
            };
            result.summaries.push(summary);
        }
        if editing{
            for s in [Quick,Pinned]{
                let heading=result.rows.len();
                result.rows.push(Entry{section:s,label:s.info().1.to_string(),hint:String::new(),action:Action::Heading});
                self.home_choices(s,layout,true,&mut result.rows);
                if heading+1==result.rows.len(){
                    result.rows[heading].label=if s==Quick{"Add items in Quick Access"}else{"Pin items in Clipboard"}.into();
                }
            }
        }
        result
    }
    fn home_choices(&self,s:Section,layout:&Layout,all:bool,rows:&mut Vec<Entry>){
        for (source,index,label) in self.home_items(s){
            let row=&self.records[source][index];
            let key=item_key(source,row);
            if !all && !layout.picks.contains(&key){continue}
            let kind=if source=="clipboard"{row[0].as_str()}else{row.get(2).map_or("",String::as_str)};
            let hint=match kind{"app"=>"App","web"|"link"=>"Link","image"=>"Image","text"=>"Text",_=>"File"};
            rows.push(Entry{section:s,label,hint:hint.into(),action:Action::Item(key)});
        }
    }
    pub(crate) fn refresh_dashboard(&self){
        if !self.expanded || self.page!="home" || self.locked || crate::island::frame().animating{return}
        let Some(d)=self.dashboard.get()else{return};
        if *d.content.borrow()!=self.home_content(&self.saved_home(),false){
            self.layout_dashboard(true,self.body());
        }
    }

    pub(super) fn open_home_note(&mut self,id:String){
        if !self.search.is_empty() && !self.note_ids.contains(&id){self.search.clear();}
        self.active_note=Some(id);
        self.navigate("notes");
    }
    pub(crate) fn cancel_home_edit(&self)->bool{
        if !self.editing_home(){return false}
        let d=self.dashboard.get().unwrap();
        d.draft.take();d.pane.reset();self.status("");self.layout();true
    }
    pub(super) fn home_command(&mut self,id:u16,code:u16)->bool{
        let editing=self.editing_home();
        if self.page!="home" && !editing{return false}
        let Some(d)=self.dashboard.get()else{return false};
        let row=id.checked_sub(ITEM).and_then(|n|d.content.borrow().rows.get(n as usize).cloned());
        if !(CUSTOM..END).contains(&id) && row.is_none(){return false}
        if code!=BN_CLICKED as u16{return true}
        let mut layout=d.draft.borrow().clone().unwrap_or_else(||self.saved_home());
        if let Some(entry)=row{
            match entry.action{
                Action::Item(key) if editing=>{
                    if !layout.picks.remove(&key){
                        layout.picks.insert(key);
                        if let Some((_,on))=layout.sections.iter_mut().find(|(s,_)|*s==entry.section){*on=true;}
                    }
                    d.draft.replace(Some(layout));
                    self.layout();
                }
                Action::Item(key) if layout.picks.contains(&key)=>{
                    let target=self.home_items(entry.section).into_iter()
                        .find(|(source,i,_)|item_key(source,&self.records[*source][*i])==key);
                    if let Some((source,i,_))=target{
                        let action=if entry.section==Pinned{"copy"}else{"open"};
                        match workspace::card_action(self,source,Some(i),action){
                            Ok(message)=>self.status(if action=="copy"{"Copied to clipboard."}else{&message}),
                            Err(reason)=>self.error(&reason),
                        }
                    }else{self.refresh_dashboard();}
                }
                Action::Event(i,_) if !editing=>self.open_home_event(i),
                _=>{}
            }
            return true
        }
        if self.editing_home(){
            match id{
                CANCEL=>{self.cancel_home_edit();return true}
                CHOICES=>{d.picking.set(!d.picking.get());d.pane.reset();}
                CUSTOM=>{
                    if layout.empty(){self.error("Show Notes or at least one Home section.");return true}
                    let old=self.records.get("settings").cloned();
                    core::set(self,KEY,&layout.encode());
                    core::set(self,PICKS,&layout.picks.into_iter().collect::<Vec<_>>().join(","));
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
            Quick|Pinned=>{
                if d.content.borrow().rows.iter().any(|row|row.section==s){
                    self.navigate(if s==Quick{"quick"}else{"clipboard"});
                }else{
                    self.navigate("settings");
                    self.customize_home(true);
                }
            }
            Reminders=>{
                let items=self.home_items(s);
                if items.is_empty(){self.navigate("notes");return true}
                let mut choices=items.iter().map(|(_,_,name)|name.clone()).collect::<Vec<_>>();
                choices.push("Open Notes".into());
                if let Some(i)=self.choose(d.buttons[n],&choices){
                    if let Some((key,index,_))=items.get(i){
                        self.open_home_note(self.records[*key][*index][0].clone());
                    }else{self.navigate("notes")}
                }
            }
        }
        true
    }

    pub(super) fn draw_dashboard(&self,di:&DRAWITEMSTRUCT)->bool{
        let id=di.CtlID as u16;
        let Some(d)=self.dashboard.get()else{return false};
        let row=id.checked_sub(ITEM).and_then(|n|d.content.borrow().rows.get(n as usize).cloned());
        if !(CUSTOM..END).contains(&id) && row.is_none(){return false}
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
        if let Some(row)=row{
            chrome::fill(dc,r,bg);
            if row.action==Action::Heading{
                line(RECT{left:p(4),..r},&row.label,1,accent,LEFT);
                return true
            }
            let picked=matches!(&row.action,Action::Item(key) if editing&&d.draft.borrow().as_ref().is_some_and(|l|l.picks.contains(key)));
            let tint=if picked{mix(face,accent,20)}else{face};
            panel(dc,r,p(7),tint,if picked{mix(edge,accent,85)}else{edge});
            if let Action::Event(_,past)=row.action{
                let color=if past{muted}else{ink};
                let rail=if past{muted}else{accent};
                chrome::fill(dc,rect(p(9),p(8),p(3),h-p(16)),rail);
                line(RECT{left:p(19),right:r.right-p(7),top:p(2),bottom:h/2,..r},&row.label,1,color,LEFT|DT_END_ELLIPSIS);
                line(RECT{left:p(19),top:h/2,bottom:h-p(2),..r},&row.hint,0,if past{muted}else{accent},LEFT);
            }else{
                let symbol=match row.hint.as_str(){"Link"=>Icon::External,"App"=>Icon::Quick,"File"=>Icon::Folder,"Image"=>Icon::Camera,_=>Icon::Clipboard};
                if editing{icon(dc,p(10),cy,p(16),symbol,muted,tint);}
                line(RECT{left:p(if editing{33}else{12}),right:r.right-p(34),..r},&row.label,0,ink,LEFT|DT_END_ELLIPSIS);
                let x=r.right-p(25);
                if editing{
                    panel(dc,rect(x,cy,p(16),p(16)),p(4),if picked{accent}else{bg},if picked{accent}else{muted});
                    if picked{icon(dc,x+p(1),cy+p(1),p(14),Icon::Check,bg,accent);}
                }else{
                    icon(dc,x,cy,p(16),if row.section==Pinned{Icon::Clipboard}else{Icon::External},accent,tint);
                }
            }
            return true
        }
        if id<FIRST{
            chrome::fill(dc,r,bg);
            let face=if matches!(id,CUSTOM|CHOICES){mix(bg,accent,if hot{55}else{28})}else{face};
            panel(dc,r,p(7),face,if matches!(id,CUSTOM|CHOICES){mix(edge,accent,92)}else{edge});
            if matches!(id,CUSTOM|CHOICES){
                icon(dc,p(8),cy,p(16),if id==CUSTOM{Icon::Save}else{Icon::Sliders},accent,face);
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
        }else if name.ends_with('\n'){
            icon(dc,p(6),cy,p(16),glyph,accent,bg);
            line(RECT{left:p(29),..r},title,1,ink,LEFT);
            icon(dc,r.right-p(22),cy,p(16),Icon::External,if hot||focus{accent}else{muted},bg);
        }else{
            panel(dc,r,p(10),face,edge);
            let badge=mix(face,accent,23);
            panel(dc,rect(p(10),(h-p(30))/2,p(30),p(30)),p(8),badge,badge);
            icon(dc,p(16),(h-p(18))/2,p(18),glyph,accent,badge);
            let region=RECT{left:p(49),right:r.right-p(28),..r};
            line(RECT{top:h/2-p(19),bottom:h/2,..region},title,1,ink,LEFT);
            line(RECT{top:h/2,bottom:h/2+p(19),..region},name.split_once('\n').map_or("",|v|v.1),0,muted,LEFT);
            icon(dc,r.right-p(22),cy,p(16),if s==Reminders{Icon::Down}else{Icon::External},muted,face);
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
