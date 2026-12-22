use super::*;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT,ODS_FOCUS,ODS_NOFOCUSRECT,ODS_SELECTED};
const CENTER:u32=DT_CENTER|DT_VCENTER|DT_SINGLELINE;
const LEFT:u32=DT_VCENTER|DT_SINGLELINE;

struct Geometry{
    grid:RECT,
    agenda:RECT,
    columns:i32,
    rows:i32,
    width:i32,
}
impl Geometry{
    fn new(ui:&Ui,r:RECT)->Self{
        let p=|n|ui.px(n);
        let width=((r.right-r.left)*45/100).min(p(390));
        let (columns,rows)=match ui.calendar.view{View::Month=>(7,6),View::Week=>(7,1),View::Year=>(3,4)};
        let grid=RECT{right:r.left+width,top:r.top+p(if rows==6{51}else{35}),..r};
        let agenda=RECT{left:grid.right+p(26),top:r.top+p(35),..r};
        Self{grid,agenda,columns,rows,width}
    }
    fn cell(&self,index:i32)->RECT{
        let g=self.grid;
        let x=|i|g.left+(g.right-g.left)*i/self.columns;
        let y=|i|g.top+(g.bottom-g.top)*i/self.rows;
        let (col,row)=(index%self.columns,index/self.columns);
        RECT{left:x(col),right:x(col+1),top:y(row),bottom:y(row+1)}
    }
}
impl Ui{
    pub(in crate::ui) fn layout_calendar(&self,on:bool,r:RECT){
        let c=&self.calendar;
        if !on{
            if let Some(handles)=c.controls.get(){for &h in handles{show(h,false)}}
            return
        }
        let controls=self.calendar_controls();
        let p=|n|self.px(n);
        let g=Geometry::new(self,r);
        let a=g.agenda;
        let event=c.detail.and_then(|i|c.event(i));
        let place=|i:usize,x,y,w,h|{
            let handle=controls[i];
            pos(handle,x,y,w,h);
            show(handle,true);
            unsafe{InvalidateRect(handle,std::ptr::null(),0);}
        };
        let step=(g.width/6).min(p(51));
        place(0,r.left,r.top,p(25),p(27));
        place(2,r.left+p(28),r.top,p(25),p(27));
        for i in 0..3{
            place(7+i,g.grid.right-step*(3-i as i32),r.top,step-p(2),p(27));
        }
        for i in 0..42{
            if i>=c.view.count(){show(controls[10+i],false);continue}
            let date=c.cell(i);
            let name=if c.view==View::Year{format!("{} {}",date.name(),date.year)}else{date.caption()};
            caption(controls[10+i],&name);
            let b=g.cell(i as i32);
            place(10+i,b.left,b.top,b.right-b.left,b.bottom-b.top);
        }
        for i in [1,3,4,5]{show(controls[i],if i<4{event.is_none()}else{event.is_some()});}
        let list=event.is_none() && !c.indices.is_empty();
        show(self.list,list);
        let detail=controls[6];
        if let Some(e)=event{
            place(4,a.left,r.top,p(56),p(27));
            let links=!e.links().is_empty();
            if links{place(5,a.right-p(82),r.top,p(82),p(27));}
            else{show(controls[5],false);}
            let text=e.detail();
            if window_text(detail,65536)!=text{label(detail,&text);}
            unsafe{SendMessageW(detail,WM_SETFONT,self.fonts[0]as _,0);}
            place(6,a.left+p(12),a.top+p(10),a.right-a.left-p(24),a.bottom-a.top-p(20));
        }else{
            show(detail,false);
            caption(detail,"");
            place(1,a.right-p(92),r.top,p(57),p(27));
            place(3,a.right-p(30),r.top,p(30),p(27));
            unsafe{EnableWindow(controls[3],c.pending.is_none()as _);}
            let footer=if c.schedule.more{p(18)}else{0};
            pos(self.list,a.left,a.top,a.right-a.left,a.bottom-a.top-footer);
            unsafe{SendMessageW(self.list,LB_SETITEMHEIGHT,0,p(47)as _);}
        }
    }

    pub(in crate::ui) fn paint_calendar(&self,dc:HDC,r:RECT){
        let c=&self.calendar;
        let p=|n|self.px(n);
        let g=Geometry::new(self,r);
        let a=g.agenda;
        let (_,field,ink,accent)=self.appearance;
        let muted=chrome::muted(self.appearance);
        let edge=chrome::divider(self.appearance);
        let step=(g.width/6).min(p(51));
        chrome::text(dc,rect(r.left+p(62),r.top,g.width-step*3-p(65),p(27)),&c.title(),self.fonts[4],ink,LEFT);
        chrome::fill(dc,rect(a.left-p(13),r.top+p(3),p(1),r.bottom-r.top-p(6)),edge);
        if c.view==View::Month{
            for (i,day) in WEEKDAYS.iter().enumerate(){
                let cell=g.cell(i as i32);
                chrome::text(dc,RECT{top:r.top+p(31),bottom:g.grid.top,..cell},day,self.fonts[3],muted,CENTER);
            }
        }
        let label=format!("{}, {}",WEEKDAYS[c.day.weekday()as usize],c.day.caption());
        let inset=if c.detail.is_some(){p(66)}else{0};
        chrome::text(dc,rect(a.left+inset,r.top,a.right-a.left-p(98)-inset,p(27)),&label,self.fonts[4],ink,LEFT);
        if c.detail.is_some(){
            chrome::panel(dc,a,p(8),field,edge);
        }else if c.indices.is_empty(){
            let message=if c.pending.is_some(){"Reading Classic Outlook…"}
                else if let Some(err)=&c.error{err}
                else if c.schedule.more{"Some events are unavailable. The calendar reached its 600-event limit."}
                else{"No events on this day"};
            chrome::panel(dc,a,p(8),chrome::control(self.appearance),edge);
            chrome::text(dc,chrome::inset(a,p(16)),message,self.fonts[0],muted,DT_WORDBREAK|DT_CENTER|DT_VCENTER);
        }else if c.schedule.more{
            chrome::text(dc,RECT{top:a.bottom-p(18),..a},"Showing the first 600 events in this period",self.fonts[3],accent,LEFT);
        }
    }

    pub(in crate::ui) fn draw_calendar_button(&self,d:&DRAWITEMSTRUCT)->bool{
        let id=d.CtlID as u16;
        if !(FIRST..=YEAR).contains(&id) && !(CELL..END).contains(&id){return false}
        let c=&self.calendar;
        let dc=d.hDC;
        let p=|n|self.px(n);
        let r=d.rcItem;
        let (bg,_,ink,accent)=self.appearance;
        let muted=chrome::muted(self.appearance);
        let hot=chrome::hovered(d.hwndItem)||d.itemState&ODS_SELECTED!=0;
        let focus=chrome::visible_focus()&&d.itemState&ODS_FOCUS!=0&&d.itemState&ODS_NOFOCUSRECT==0;
        let cell=id>=CELL;
        let date=if cell{c.cell((id-CELL)as usize)}else{c.day};
        let same=|other:Date|if c.view==View::Year{date.month==other.month && date.year==other.year}else{date==other};
        let active=if cell{same(c.day)}else{id==match c.view{View::Month=>MONTH,View::Week=>WEEK,View::Year=>YEAR}};
        let today=cell && same(Date::default());
        let plain=cell && c.view==View::Month;
        let edge=chrome::divider(self.appearance);
        let face=if active{chrome::mix(bg,accent,40)}else if hot{chrome::mix(bg,accent,20)}
            else if plain{bg}else{chrome::control(self.appearance)};
        let border=if focus || today{accent}else if active{chrome::mix(bg,accent,120)}else if plain{bg}else{edge};
        let fg=if active||today{accent}else if plain && date.month!=c.day.month{muted}else{ink};
        chrome::fill(dc,r,bg);
        let mut tile=chrome::inset(r,if plain{1}else if cell{p(2)}else{0});
        if plain {
            let margin=((r.right-p(34))/2).max(1);
            tile.left=margin; tile.right=r.right-margin;
        }
        if cell && c.view==View::Week{tile.bottom=tile.bottom.min(tile.top+p(100));}
        chrome::panel(dc,tile,p(6),face,border);
        let cx=r.right/2;
        if cell{
            let count=c.schedule.events.iter().filter(|e|e.on(date)).count();
            match c.view{
                View::Year=>chrome::text(dc,tile,MONTHS[date.month as usize-1],self.fonts[1],fg,CENTER),
                View::Month=>{
                    chrome::text(dc,rect(0,0,r.right,r.bottom-p(3)),&date.day.to_string(),self.fonts[1],fg,CENTER);
                    if count>0{
                        let size=p(3).max(2);
                        chrome::panel(dc,rect(cx-size/2,tile.bottom-size-p(1),size,size),size,accent,accent);
                    }
                }
                View::Week=>{
                    chrome::text(dc,rect(0,p(12),r.right,p(16)),WEEKDAYS[date.weekday()as usize],self.fonts[0],muted,CENTER);
                    chrome::text(dc,rect(0,p(31),r.right,p(24)),&date.day.to_string(),self.fonts[2],fg,CENTER);
                    if count>0{
                        chrome::panel(dc,rect(cx-p(10),p(64),p(20),p(18)),p(8),chrome::mix(face,accent,30),face);
                        chrome::text(dc,rect(0,p(64),r.right,p(18)),&count.to_string(),self.fonts[1],accent,CENTER);
                    }
                }
            }
        }else if matches!(id,FIRST|3982|3983){
            let icon=match id{FIRST=>Icon::Previous,3982=>Icon::Next,_=>Icon::Refresh};
            chrome::icon(dc,cx-p(7),(r.bottom-p(14))/2,p(14),icon,fg,face);
        }else{
            chrome::text(dc,r,TITLES[(id-FIRST)as usize],self.fonts[if active{1}else{0}],fg,CENTER);
        }
        true
    }
    pub(in crate::ui) fn calendar_row(&self,dc:HDC,r:RECT,i:usize){
        if let Some(e)=self.calendar.event(i){
            let p=|n|self.px(n);
            let mid=(r.top+r.bottom)/2;
            let (_,_,ink,accent)=self.appearance;
            chrome::panel(dc,rect(r.left+p(3),r.top+p(5),p(3),r.bottom-r.top-p(10)),p(1),accent,accent);
            let row=RECT{left:r.left+p(15),right:r.right-p(5),..r};
            chrome::text(dc,RECT{bottom:mid,..row},&e.subject,self.fonts[1],ink,LEFT);
            let info=if e.location.is_empty(){e.when.clone()}else{format!("{}   ·   {}",e.when,e.location)};
            chrome::text(dc,RECT{top:mid,..row},&info,self.fonts[0],chrome::muted(self.appearance),LEFT);
        }
    }
}
