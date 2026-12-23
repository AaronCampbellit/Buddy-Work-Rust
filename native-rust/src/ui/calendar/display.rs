use super::*;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT,ODS_FOCUS,ODS_NOFOCUSRECT,ODS_SELECTED};
// The twelve month buttons remain keyboard accessible. A pointer click
// also identifies the day under it during the synchronous button command.
thread_local!{static CLICK:std::cell::Cell<Option<(Handle,i32,i32)>>=const{std::cell::Cell::new(None)};}
pub(super) fn track_date_clicks(handle:Handle){
    use windows_sys::Win32::UI::Shell::{DefSubclassProc,RemoveWindowSubclass,SetWindowSubclass};
    unsafe extern "system" fn track(hwnd:Handle,msg:u32,wp:usize,lp:isize,id:usize,_:usize)->isize{
        if msg==WM_NCDESTROY{RemoveWindowSubclass(hwnd,Some(track),id);}
        if msg!=WM_LBUTTONUP{return DefSubclassProc(hwnd,msg,wp,lp)}
        let old=CLICK.replace(Some((hwnd,lp as i16 as i32,(lp>>16) as i16 as i32)));
        let result=DefSubclassProc(hwnd,msg,wp,lp);
        CLICK.set(old);
        result
    }
    unsafe{SetWindowSubclass(handle,Some(track),1,0);}
}
const CENTER:u32=DT_CENTER|DT_VCENTER|DT_SINGLELINE;
const LEFT:u32=DT_VCENTER|DT_SINGLELINE;

struct Geometry{
    grid:RECT,
    agenda:RECT,
    columns:i32,
    rows:i32,
    width:i32,
    quarters:bool,
}
impl Geometry{
    fn new(ui:&Ui,r:RECT)->Self{
        let p=|n|ui.px(n);
        let width=((r.right-r.left)*45/100).min(p(390));
        let (columns,rows)=if ui.calendar.view==View::Year{(4,3)}else{(7,6)};
        let top=r.top+p(if ui.calendar.fiscal.is_some() || ui.calendar.view==View::Week{55}else{35});
        let quarters=ui.calendar.year_range().is_some_and(Fiscal::full_weeks);
        let grid=match ui.calendar.view{
            View::Year=>RECT{top,..r},
            View::Week=>RECT{right:r.left+width,top,..r},
            View::Month=>RECT{left:r.left+p(30),right:r.left+width,top:top+p(16),..r},
        };
        let agenda=RECT{left:r.left+width+p(26),top,..r};
        Self{grid,agenda,columns,rows,width,quarters}
    }
    fn cell(&self,index:i32)->RECT{
        let g=self.grid;
        let x=|i|g.left+(g.right-g.left)*i/self.columns;
        let y=|i|g.top+(g.bottom-g.top)*i/self.rows;
        let (col,row)=if self.quarters{(index/self.rows,index%self.rows)}else{(index%self.columns,index/self.columns)};
        RECT{left:x(col),right:x(col+1),top:y(row),bottom:y(row+1)}
    }
}
impl Ui{
    // Keep the unused part of a short agenda responsive to the wheel, too.
    pub(crate) fn week_wheel_target(&self,root:Handle,mut point:windows_sys::Win32::Foundation::POINT)->Option<Handle>{
        if self.page!="calendar" || self.calendar.view!=View::Week || self.calendar.rows.is_empty()
            || root!=self.hwnd.0 || !self.expanded || crate::island::frame().animating{return None}
        let body=self.body();
        let r=RECT{left:body.left+self.px(30),right:body.right-self.px(30),top:body.top+self.px(88),bottom:body.bottom-self.px(17)};
        let g=Geometry::new(self,r);
        let area=if self.calendar.detail.is_some(){g.grid}else{RECT{left:r.left,..g.agenda}};
        unsafe{ScreenToClient(root,&mut point);(PtInRect(&area,point)!=0).then_some(self.list)}
    }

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
        let event=c.event();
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
            place(7+i,r.left+g.width-step*(3-i as i32),r.top,step-p(2),p(27));
        }
        for i in 0..42{
            let index=TITLES.len()+i;
            if i>=c.view.count(){show(controls[index],false);continue}
            let name=if c.view==View::Year{
                let month=c.period(i).month;
                format!("{} {}",month.name(),month.year)
            }else{c.cell(i).caption()};
            caption(controls[index],&name);
            let b=g.cell(i as i32);
            place(index,b.left,b.top,b.right-b.left,b.bottom-b.top);
        }
        for i in [1,3,4,5]{show(controls[i],if i<4{event.is_none()}else{event.is_some()});}
        let week=c.view==View::Week;
        let year=c.view==View::Year;
        let list=(week || event.is_none()) && !c.rows.is_empty();
        if year{show(controls[3],false);}
        if let Some(f)=c.fiscal.filter(|f|year && f.has_year_grid()){
            let mode=if c.year_range().is_some(){"Calendar year".to_owned()}else{format!("FY {}",f.end.year)};
            caption(controls[10],&mode);
            place(10,a.right-p(164),r.top,p(100),p(27));
        }else{show(controls[10],false);}
        show(self.list,list);
        let detail=controls[6];
        if list{
            let area=if week && event.is_some(){g.grid}
                else if week{RECT{left:r.left,..a}}else{a};
            let footer=if c.schedule.more || c.error.is_some(){p(18)}else{0};
            let row_height=p(if week{38}else{47});
            let available=area.bottom-area.top-footer;
            // A Windows list box clamps its top index so the final page is
            // filled. On short weeks leave room below the real rows instead
            // of adding selectable blank entries to the agenda.
            let height=if week{
                let start=c.current_week_start();
                if start>0{available.min((c.rows.len()-start)as i32*row_height)}else{available}
            }else{available};
            let top=if week{
                Some(c.week_top.take().unwrap_or_else(||unsafe{SendMessageW(self.list,LB_GETTOPINDEX,0,0).max(0)as usize}))
            }else{None};
            pos(self.list,area.left,area.top,area.right-area.left,height);
            unsafe{
                SendMessageW(self.list,LB_SETITEMHEIGHT,0,row_height as _);
                if let Some(index)=top{
                    SendMessageW(self.list,LB_SETTOPINDEX,index,0);
                }
            }
        }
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
            place(1,a.right-p(if year{57}else{92}),r.top,p(57),p(27));
            if !year{
                place(3,a.right-p(30),r.top,p(30),p(27));
                unsafe{EnableWindow(controls[3],c.pending.is_none()as _);}
            }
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
        let banner=rect(r.left+p(4),r.top+p(30),r.right-r.left-p(8),p(20));
        if let Some(fiscal)=c.fiscal{
            let week=if c.view==View::Week{fiscal.row_week(c.day.monday())}else{fiscal.week(c.day)};
            let mut caption=fiscal.caption();
            if let Some(week)=week{
                caption.push_str(&format!("    ·    Week {week}"));
            }else if c.year_range().is_none(){caption.push_str("    ·    Outside fiscal year");}
            if let Some(label)=fiscal.boundary(c.day){caption.push_str(&format!("    ·    {label}"));}
            chrome::text(dc,banner,&caption,self.fonts[1],accent,LEFT);
        }else if c.view==View::Week{
            chrome::text(dc,banner,&format!("Week {}",c.day.iso_week()),self.fonts[1],accent,LEFT);
        }
        if c.view==View::Year{return}
        if c.view==View::Month || c.detail.is_some(){
            chrome::fill(dc,rect(a.left-p(13),r.top+p(3),p(1),r.bottom-r.top-p(6)),edge);
        }
        if c.view==View::Month{
            let gutter=RECT{left:r.left,right:g.grid.left,top:g.grid.top-p(19),bottom:g.grid.top};
            chrome::text(dc,gutter,"WK",self.fonts[10],accent,CENTER);
            for i in 0..6{
                let day=c.cell(i*7);
                if let Some(number)=c.row_week(day){
                    let row=g.cell((i*7) as i32);
                    let bounds=RECT{top:row.top,bottom:row.bottom-p(3),..gutter};
                    chrome::text(dc,bounds,&number.to_string(),self.fonts[1],accent,CENTER);
                }
            }
            for (i,day) in WEEKDAYS.iter().enumerate(){
                let cell=g.cell(i as i32);
                chrome::text(dc,RECT{top:g.grid.top-p(19),bottom:g.grid.top,..cell},day,self.fonts[3],muted,CENTER);
            }
        }
        let label=if c.view==View::Week && c.detail.is_none(){
            if c.updated.is_some(){format!("{} events",c.schedule.events.iter().filter(|e|
                e.first<=c.cell(6).key() && e.last>=c.cell(0).key()).count())}else{String::new()}
        }else{format!("{}, {}",WEEKDAYS[c.day.weekday()as usize],c.day.caption())};
        let inset=if c.detail.is_some(){p(66)}else{0};
        chrome::text(dc,rect(a.left+inset,r.top,a.right-a.left-p(98)-inset,p(27)),&label,self.fonts[4],ink,LEFT);
        if c.detail.is_some(){
            chrome::panel(dc,a,p(8),field,edge);
        }else if c.rows.is_empty(){
            let a=if c.view==View::Week{RECT{left:r.left,..a}}else{a};
            let message=if c.pending.is_some(){"Reading Classic Outlook…"}
                else if let Some(err)=&c.error{err}
                else if c.schedule.more{"Some events are unavailable. The calendar reached its 600-event limit."}
                else{"No events on this day"};
            chrome::panel(dc,a,p(8),chrome::control(self.appearance),edge);
            chrome::text(dc,chrome::inset(a,p(16)),message,self.fonts[0],muted,DT_WORDBREAK|DT_CENTER|DT_VCENTER);
        }else if c.schedule.more || c.error.is_some(){
            let message=if c.error.is_some(){"Refresh failed. Showing saved events."}else{"Showing the first 600 events in this period"};
            chrome::text(dc,RECT{top:a.bottom-p(18),..a},message,self.fonts[3],accent,LEFT);
        }
    }

    pub(in crate::ui) fn draw_calendar_button(&self,d:&DRAWITEMSTRUCT)->bool{
        let id=d.CtlID as u16;
        if !(FIRST..=YEAR_MODE).contains(&id) && !(CELL..END).contains(&id){return false}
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
        let same=|other:Date|if c.view==View::Year{c.period((id-CELL)as usize).contains(other)}else{date==other};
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
        chrome::panel(dc,tile,p(6),face,border);
        let cx=r.right/2;
        if cell{
            match c.view{
                View::Year=>self.mini_month(dc,tile,(id-CELL)as usize),
                View::Month=>{
                    if c.fiscal.and_then(|f|f.boundary(date)).is_some(){
                        chrome::panel(dc,tile,p(6),chrome::mix(face,accent,55),accent);
                    }
                    chrome::text(dc,rect(0,0,r.right,r.bottom-p(3)),&date.day.to_string(),self.fonts[1],fg,CENTER);
                    if c.schedule.events.iter().any(|e|e.on(date)){
                        let size=p(3).max(2);
                        chrome::panel(dc,rect(cx-size/2,tile.bottom-size-p(1),size,size),size,accent,accent);
                    }
                }
                View::Week=>{}
            }
        }else if matches!(id,FIRST|3982|3983){
            let icon=match id{FIRST=>Icon::Previous,3982=>Icon::Next,_=>Icon::Refresh};
            chrome::icon(dc,cx-p(7),(r.bottom-p(14))/2,p(14),icon,fg,face);
        }else{
            if id==YEAR_MODE{
                chrome::text(dc,r,&window_text(d.hwndItem,64),self.fonts[0],fg,CENTER);
            }else{
                chrome::text(dc,r,TITLES[(id-FIRST)as usize],self.fonts[if active{1}else{0}],fg,CENTER);
            }
        }
        true
    }
    fn month_grid(&self,r:RECT)->(RECT,impl Fn(i32,i32)->RECT){
        let area=chrome::inset(r,self.px(3));
        let height=area.bottom-area.top;
        let heading=self.px(20).min(height/6);
        let top=area.top+heading;
        let y=move |i|top+(height-heading)*i/7;
        let x=move |i|area.left+(area.right-area.left)*(i+1)/8;
        (RECT{bottom:top,..area},move |col,row|RECT{left:x(col),right:x(col+1),top:y(row),bottom:y(row+1)})
    }
    pub(super) fn clicked_date(&self,period:Period)->Option<Date>{
        let (handle,x,y)=CLICK.get()?;
        let mut r=RECT::default();
        unsafe{GetClientRect(handle,&mut r);}
        let (_,cell)=self.month_grid(chrome::inset(r,self.px(2)));
        (0..42).find_map(|index|{
            let b=cell(index%7,1+index/7);
            if (b.left..b.right).contains(&x) && (b.top..b.bottom).contains(&y){period.day(index)}else{None}
        })
    }
    fn mini_month(&self,dc:HDC,r:RECT,index:usize){
        let c=&self.calendar;
        let period=c.period(index);
        let date=period.month;
        let p=|n|self.px(n);
        let (bg,_,ink,accent)=self.appearance;
        let muted=chrome::muted(self.appearance);
        let today=Date::default();
        let (heading,cell)=self.month_grid(r);
        let title=if c.year_range().is_some_and(Fiscal::full_weeks){
            format!("Q{}    {} {}",1+index/3,date.name(),date.year)
        }else if c.year_range().is_some(){format!("{} {}",date.name(),date.year)}
        else{date.name().to_string()};
        chrome::text(dc,heading,&title,self.fonts[1],ink,CENTER);
        chrome::text(dc,cell(-1,0),"WK",self.fonts[10],accent,CENTER);
        for (col,name) in WEEKDAYS.iter().enumerate(){
            chrome::text(dc,cell(col as i32,0),&name[..2],self.fonts[8],muted,CENTER);
        }
        for row in 0..6{
            let monday=period.first.monday().days(7*row);
            if monday.key()>period.last.key(){break}
            if let Some(number)=c.row_week(monday){
                chrome::text(dc,cell(-1,1+row),&number.to_string(),self.fonts[10],accent,CENTER);
            }
        }
        for index in 0..42{
            let Some(day)=period.day(index)else{continue};
            let bounds=cell(index%7,1+index/7);
            let boundary=c.fiscal.and_then(|f|f.boundary(day)).is_some();
            let marked=day==today || day==c.day || boundary;
            if marked{
                chrome::panel(dc,chrome::inset(bounds,1),p(4),chrome::mix(bg,accent,60),if day==today || boundary{accent}else{bg});
            }
            let font=if marked{1}else if bounds.bottom-bounds.top<p(13){8}else{0};
            chrome::text(dc,bounds,&day.day.to_string(),self.fonts[font],if marked{accent}else if day.month!=date.month{muted}else{ink},CENTER);
        }
    }

    pub(in crate::ui) fn calendar_row(&self,dc:HDC,bounds:RECT,i:usize){
        let c=&self.calendar;
        let Some(row)=c.rows.get(i)else{return};
        let p=|n|self.px(n);
        let r=chrome::inset(bounds,p(4));
        let mid=(r.top+r.bottom)/2;
        let (_,_,ink,accent)=self.appearance;
        let muted=chrome::muted(self.appearance);
        let mut left=r.left;
        let now=Date::now();
        if c.view==View::Week{
            let day=row.day;
            let new_day=i>0 && c.rows[i-1].day!=day;
            if new_day{
                chrome::fill(dc,rect(r.left,bounds.top,r.right-r.left,p(1)),chrome::divider(self.appearance));
            }
            let first=i==0 || new_day || i==unsafe{SendMessageW(self.list,LB_GETTOPINDEX,0,0)} as usize;
            let width=p(if c.detail.is_some(){78}else{138});
            if first{
                let label=format!("{}   {} {}",WEEKDAYS[day.weekday()as usize],&day.name()[..3],day.day);
                let color=if day==now.0 || day==c.day{accent}else{ink};
                let fiscal=c.fiscal.and_then(|f|f.boundary(day));
                let bounds=rect(left+p(6),r.top,width-p(7),r.bottom-r.top);
                let font=if c.detail.is_some(){1}else{4};
                if let Some(name)=fiscal{
                    chrome::text(dc,RECT{bottom:mid,..bounds},&label,self.fonts[1],color,LEFT);
                    chrome::text(dc,RECT{top:mid,..bounds},name,self.fonts[3],accent,LEFT);
                }else{chrome::text(dc,bounds,&label,self.fonts[font],color,LEFT);}
            }
            left+=width;
        }
        let Some(e)=row.event.and_then(|index|c.schedule.events.get(index))else{
            let empty=if c.schedule.more{"Event limit reached"}else{"No events"};
            chrome::text(dc,RECT{left:left+p(15),..r},empty,self.fonts[0],muted,LEFT);
            return
        };
        let ended=e.ended_today(row.day,now);
        let line=|area:RECT,text:&str,font:usize,color|{
            let font=self.fonts[font];
            let color=if ended{muted}else{color};
            chrome::text(dc,area,text,font,color,LEFT);
            if ended{
                let width=chrome::label_width(dc,text,font,color).min(area.right-area.left);
                chrome::fill(dc,rect(area.left,(area.top+area.bottom)/2,width,p(1)),color);
            }
        };
        let marker=if ended{muted}else{accent};
        chrome::panel(dc,rect(left+p(3),r.top+p(3),p(3),r.bottom-r.top-p(6)),p(1),marker,marker);
        let text=RECT{left:left+p(15),right:r.right-p(5),..r};
        if c.view==View::Week && c.detail.is_none(){
            let x=text.left+p(179);
            let end=text.right-p(145);
            line(RECT{right:x-p(8),..text},&e.when,0,muted);
            line(RECT{left:x,right:end-p(8),..text},&e.subject,1,ink);
            line(RECT{left:end,..text},&e.location,0,muted);
        }else{
            line(RECT{bottom:mid,..text},&e.subject,1,ink);
            let info=if e.location.is_empty(){e.when.clone()}else{format!("{}   ·   {}",e.when,e.location)};
            line(RECT{top:mid,..text},&info,0,muted);
        }
    }
}
