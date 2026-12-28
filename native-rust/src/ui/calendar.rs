//! The calendar only exists in memory. Dropping a request disconnects its
//! receiver so results cannot repopulate a disabled tab or a different week.
mod date;
use date::{Date,WEEKDAYS};
mod fiscal;
use fiscal::{Fiscal,Period};
pub(crate) use fiscal::{picker_date,validate_date};
pub(crate) const READY:u32=WM_APP+86;
use super::*;
use crate::chrome::{self,Icon,rect};
use std::{io::Read,os::windows::process::CommandExt,process::{Command,Stdio},sync::mpsc,thread,time::Duration};
use windows_sys::Win32::{Foundation::RECT,UI::Input::KeyboardAndMouse::EnableWindow};

const FIRST:u16=3980;
const DETAILS:u16=3986;
const WEEK:u16=3987;
const MONTH:u16=3988;
const YEAR:u16=3989;
const YEAR_MODE:u16=3990;
const CELL:u16=4000;
const END:u16=CELL+42;
const TITLES:[&str;11]=["Previous","Today","Next","Refresh","Back","Open link","","Week","Month","Year","Fiscal year"];

#[derive(serde::Deserialize)]
struct Event {id:String,first:i32,last:i32,ends:u64,subject:String,when:String,location:String,body:Option<String>}
impl Event{
    fn on(&self,d:Date)->bool{(self.first..=self.last).contains(&d.key())}
    fn ended_today(&self,day:Date,(today,now):(Date,u64))->bool{
        day==today && self.ends<=now
    }
    fn matches(&self,other:&Self)->bool{
        self.id==other.id && self.first==other.first && self.ends==other.ends && self.when==other.when && self.subject==other.subject
    }
    fn detail(&self)->String{
        format!("{}\r\n{}\r\n{}\r\n\r\n{}",self.subject,self.when,self.location,self.body.as_deref().unwrap_or("Reading description…").replace("\r\n","\n").replace('\n',"\r\n"))
    }
    fn links(&self)->Vec<String>{
        let mut result=vec![];
        for token in self.location.split_whitespace().chain(self.body.as_deref().unwrap_or_default().split_whitespace()){
            for part in token.split(['<','>','"','\'']){
                let url=part.trim_start_matches(['(','[']).trim_end_matches(['.',',',';',']']);
                let url=if url.ends_with(')') && !url.contains('('){&url[..url.len()-1]}else{url};
                if workspace::valid_url(url) && !result.iter().any(|s|s==url){
                    result.push(url.to_owned());
                }
            }
        }
        result
    }
}
#[derive(Default,serde::Deserialize)]
struct Schedule{more:bool,events:Vec<Event>}
type ResultSchedule=Result<Schedule,String>;
fn read_schedule(start:Date,selected:Date,one_day:bool,cancel:mpsc::Receiver<()>)->ResultSchedule{
    let date=|d:Date|format!("{},{},{}",d.year,d.month,d.day);
    let script=include_str!("calendar.ps1").replace("GRID_START",&date(start))
        .replace("WINDOW_DAYS",if one_day{"1"}else{"42"}).replace("SELECTED_DAY",&date(selected));
    let exe=PathBuf::from(std::env::var_os("SystemRoot").ok_or("Cannot locate Windows PowerShell.")?)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let mut child=Command::new(exe).args(["-NoLogo","-NoProfile","-NonInteractive","-STA","-Command",&script])
        .creation_flags(0x08000000).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()
        .map_err(|_|"Cannot start Windows PowerShell to read Classic Outlook.")?;
    let mut output=child.stdout.take().unwrap().take(40*1024*1024);
    let reader=thread::spawn(move||{let mut bytes=vec![];output.read_to_end(&mut bytes).map(|_|bytes)});
    let start=Instant::now();
    let status=loop{
        match child.try_wait(){
            Ok(Some(status))=>break status,
            Ok(None) if start.elapsed()<Duration::from_secs(30) && matches!(cancel.try_recv(),Err(mpsc::TryRecvError::Empty))=>thread::sleep(Duration::from_millis(100)),
            _=>{let _=child.kill();let _=child.wait();return Err("Outlook did not respond. Check for a prompt and refresh.".into());}
        }
    };
    if status.code()==Some(2){return Err("Open Classic Outlook, sign in, then choose Refresh.".into())}
    if !status.success(){return Err("Cannot read the default calendar. Check Outlook and your organization’s access policy.".into())}
    let bytes=reader.join().ok().and_then(Result::ok).ok_or("Could not read Outlook results.")?;
    serde_json::from_slice(&bytes).map_err(|_|"Invalid calendar response. Try Refresh.".into())
}

#[derive(Default,Copy,Clone,PartialEq)]
enum View { Week, #[default] Month, Year }
impl View{
    fn count(self)->usize{match self{Self::Week=>0, Self::Month=>42, Self::Year=>12}}
    fn step(self,day:Date,n:i32)->Date{
        match self{Self::Week=>day.days(n*7), Self::Month=>day.months(n), Self::Year=>day.months(n*12)}
    }
}
struct Request {
    receiver:mpsc::Receiver<ResultSchedule>,
    _cancel:mpsc::Sender<()>,
}
impl Request{
    fn poll(&self)->Option<ResultSchedule>{
        match self.receiver.try_recv(){
            Ok(result)=>Some(result),Err(mpsc::TryRecvError::Empty)=>None,
            Err(_)=>Some(Err("Could not read Outlook. Choose Refresh.".into()))
        }
    }
}
#[derive(Clone,Copy)]
struct Row{day:Date,event:Option<usize>}
#[derive(Default)]
pub(super) struct Calendar {
    controls:std::cell::OnceCell<Vec<Handle>>,
    day:Date,
    view:View,
    fiscal:Option<Fiscal>,
    fiscal_grid:bool,
    grid:Option<Date>,
    schedule:Schedule,
    rows:Vec<Row>,
    // Applied once, after the native list has its final size and row height.
    week_top:std::cell::Cell<Option<usize>>,
    #[cfg(test)]
    sample_today:Option<Date>,
    detail:Option<usize>,
    error:Option<String>,
    pending:Option<Request>,
    description:Option<Request>,
    updated:Option<Instant>,
    clock:u64,
}
const TTL:Duration=Duration::from_secs(300);
impl Calendar{
    fn today(&self)->Date{
        #[cfg(test)]
        if let Some(today)=self.sample_today{return today}
        Date::default()
    }
    fn current_week_start(&self)->usize{
        let today=self.today();
        self.rows.iter().position(|r|r.day==today).unwrap_or(0)
    }
    fn event(&self)->Option<&Event>{self.schedule.events.get(self.detail?)}
    fn year_range(&self)->Option<Fiscal>{
        self.fiscal.filter(|f|self.view==View::Year && self.fiscal_grid && f.has_year_grid())
    }
    fn period(&self,i:usize)->Period{
        if let Some(f)=self.year_range(){return f.period(i)}
        Period::civil(Date{year:self.day.year,month:i as i32+1,day:1})
    }
    fn row_week(&self,monday:Date)->Option<i32>{
        match self.fiscal{Some(f)=>f.row_week(monday),None=>Some(monday.iso_week())}
    }
    fn cell(&self,i:usize)->Date{
        match self.view{
            View::Year=>{
                let period=self.period(i);
                if period.contains(self.day){return self.day}
                let day=Date{day:self.day.day.min(period.month.length()),..period.month};
                if period.contains(day){day}else{period.month}
            }
            View::Week=>self.day.monday().days(i as i32),
            View::Month=>self.day.grid_start().days(i as i32),
        }
    }
    fn title(&self)->String{
        let d=self.day;
        match self.view{
            View::Year if self.year_range().is_some()=>format!("Fiscal {}",self.year_range().unwrap().end.year),
            View::Year=>d.year.to_string(),
            View::Month=>format!("{} {}",d.name(),d.year),
            View::Week=>{
                let (a,b)=(self.cell(0),self.cell(6));
                if a.month==b.month{format!("{} {}–{}, {}",&a.name()[..3],a.day,b.day,b.year)}
                else{format!("{} {} – {} {}, {}",&a.name()[..3],a.day,&b.name()[..3],b.day,b.year)}
            }
        }
    }
    fn in_grid(&self)->bool{
        self.grid.is_some_and(|start|match self.view{
            View::Month=>self.day.grid_start()==start,
            View::Week=>self.cell(0).key()>=start.key() && self.cell(6).key()<start.days(42).key(),
            View::Year=>true,
        })
    }
    fn rebuild(&mut self){
        self.rows.clear();
        if self.view==View::Year || self.updated.is_none(){return}
        let week=self.view==View::Week;
        let first=if week{self.day.monday()}else{self.day};
        for n in 0..if week{7}else{1}{
            let day=first.days(n);
            let before=self.rows.len();
            for (index,event) in self.schedule.events.iter().enumerate(){
                if event.on(day){self.rows.push(Row{day,event:Some(index)});}
            }
            if week && self.rows.len()==before{self.rows.push(Row{day,event:None});}
        }
    }
}
impl Ui{
    pub(crate) fn calendar_height(&self)->i32{
        match self.calendar.view{View::Year=>560,View::Week=>480,View::Month=>if self.calendar.fiscal.is_some(){340}else{300}}
    }
    pub(crate) fn calendar_enabled(&self)->bool{core::setting(self,"calendar","off")=="on"}
    pub(super) fn leave_calendar(&mut self){
        if self.page=="calendar"{self.set_rows(&[]);}
        if let Some(h)=self.calendar.controls.get(){label(h[6],"");}
    }
    pub(crate) fn clear_calendar(&mut self){
        self.leave_calendar();
        let controls=std::mem::take(&mut self.calendar.controls);
        self.calendar=Calendar{controls,..Default::default()};
    }
    fn request(&self,start:Date,one_day:bool)->Request{
        let selected=if self.page=="home"{Date::default()}else{self.calendar.day};
        let (tx,receiver)=mpsc::channel();
        let (cancel,signal)=mpsc::channel();
        if self.isolated{let _=tx.send(Err("Outlook is disabled in isolated profiles.".into()));}
        else{
            let window=self.hwnd.0 as usize;
            thread::spawn(move||{
                if tx.send(read_schedule(start,selected,one_day,signal)).is_ok(){
                    unsafe{PostMessageW(window as _,READY,0,0);}
                }
            });
        }
        Request{receiver,_cancel:cancel}
    }
    pub(crate) fn show_calendar(&mut self,opening:bool){
        if !self.calendar_enabled() || self.page!="calendar" || self.locked{return}
        if opening{
            self.calendar.view=match core::setting(self,"calendarView","Month"){
                "Week"=>View::Week,
                "Year"=>View::Year,
                _=>View::Month,
            };
            if self.calendar.view==View::Week{self.calendar.day=self.calendar.today();}
            self.calendar.rows.clear();
            self.calendar.detail=None;
            self.calendar.description=None;
        }
        self.calendar.fiscal=Fiscal::new(core::setting(self,"fiscalStart",""),core::setting(self,"fiscalEnd",""));
        if opening{self.calendar.fiscal_grid=self.calendar.fiscal.is_some_and(|f|f.contains(self.calendar.day));}
        self.ensure_schedule(false);
    }
    fn ensure_schedule(&mut self,force:bool){
        let c=&mut self.calendar;
        let covered=c.in_grid();
        if c.view!=View::Year && (!covered || force || (c.pending.is_none() && c.updated.is_none_or(|t|t.elapsed()>=TTL))){
            if !covered{
                c.schedule=Schedule::default();
                c.detail=None;
                c.updated=None;
                c.description=None;
            }
            let start=c.day.grid_start();
            c.grid=Some(start);
            c.error=None;
            self.calendar.pending=Some(self.request(start,false));
        }
        self.day_rows();
        self.fetch_description();
    }
    fn fetch_description(&mut self){
        if self.calendar.description.is_none() && self.calendar.event().is_some_and(|e|e.body.is_none()){
            self.calendar.description=Some(self.request(self.calendar.day,true));
        }
    }
    pub(super) fn today_week(&self)->String{
        let today=Date::default();
        match Fiscal::new(core::setting(self,"fiscalStart",""),core::setting(self,"fiscalEnd","")).and_then(|fy|fy.week(today)){
            Some(week)=>format!("Fiscal week {week}"),
            None=>format!("Week {}",today.iso_week()),
        }
    }
    pub(super) fn today_events(&self)->Result<Vec<(usize,String,String,bool)>,&'static str>{
        if !self.calendar_enabled(){return Err("Enable Classic Outlook in Settings")}
        let c=&self.calendar;
        let today=c.today();
        if c.updated.is_none() || !c.grid.is_some_and(|g|g.key()<=today.key() && today.key()<g.days(42).key()){
            return Err(if c.error.is_some(){"Outlook unavailable · Open calendar"}else{"Loading today’s events…"})
        }
        let now=Date::now();
        Ok(c.schedule.events.iter().enumerate().filter(|(_,e)|e.on(today))
            .map(|(i,e)|(i,e.when.clone(),e.subject.clone(),e.ended_today(today,now))).collect())
    }
    pub(super) fn open_home_event(&mut self,index:usize){
        if !self.calendar_enabled(){return}
        let today=self.calendar.today();
        if !self.calendar.schedule.events.get(index).is_some_and(|e|e.on(today)){return}
        self.open_today();
        if self.page=="calendar" && self.calendar.schedule.events.get(index).is_some_and(|e|e.on(today)){
            self.calendar.detail=Some(index);
            self.calendar.description=None;
            self.fetch_description();
            self.layout();
        }
    }
    pub(super) fn open_today(&mut self){
        if !self.calendar_enabled(){self.navigate("settings");return}
        self.calendar.day=self.calendar.today();
        self.navigate("calendar");
        if self.calendar.view==View::Year{
            self.calendar.view=View::Month;
            self.ensure_schedule(false);
            crate::shell::position(self);
            self.layout();
        }
    }
    pub(crate) fn calendar_tick(&mut self){
        if self.locked{return}
        let visible=self.page=="calendar";
        let home=self.home_agenda_enabled();
        if home {
            let today=self.calendar.today();
            let c=&self.calendar;
            // Use the same month grid as open_today so opening a Home event
            // also works when today falls in the previous month's trailing week.
            let covers=c.grid==Some(today.grid_start());
            if !covers || (c.pending.is_none() && c.error.is_none() && c.updated.is_none_or(|t|t.elapsed()>=TTL)){
                // Refresh the schedule without changing the selected Calendar date.
                if !covers{
                    self.calendar.schedule=Schedule::default();
                    self.calendar.updated=None;
                    self.calendar.description=None;
                    self.calendar.detail=None;
                    self.calendar.error=None;
                }
                let start=if covers{self.calendar.grid.unwrap()}else{today.grid_start()};
                self.calendar.grid=Some(start);
                self.calendar.pending=Some(self.request(start,false));
            }
        }
        let c=&mut self.calendar;
        if c.grid.is_none(){return}
        let mut dirty=false;
        let mut new_schedule=false;
        if let Some(result)=c.pending.as_ref().and_then(Request::poll){
            c.pending=None;
            match result{
                Ok(data)=>{
                    c.detail=c.event().and_then(|old|data.events.iter().position(|new|new.matches(old)));
                    if c.detail.is_none(){c.description=None;}
                    c.schedule=data;
                    new_schedule=true;
                    c.updated=Some(Instant::now());
                }
                Err(message)=>{
                    c.error=Some(message);
                    // Keep the previous snapshot on transient errors.
                }
            }
            dirty=true;
        }
        if let Some(result)=c.description.as_ref().and_then(Request::poll){
            c.description=None;
            if let Ok(data)=result{
                for event in data.events{
                    if let Some(old)=c.schedule.events.iter_mut().find(|old|old.matches(&event)){
                        old.body=event.body;
                    }
                }
            }
            if let Some(event)=c.detail.and_then(|i|c.schedule.events.get_mut(i)){
                event.body.get_or_insert_with(||"Description unavailable. Refresh the calendar to try again.".into());
            }
            dirty=true;
        }
        let expired=c.updated.is_some_and(|t|t.elapsed()>=TTL);
        if !visible{
            if !home && expired && c.pending.is_none(){self.clear_calendar();}
            return
        }
        if dirty{
            if new_schedule{
                self.day_rows();
                self.fetch_description();
            }
            self.layout();
            crate::repaint_after_update(self.hwnd.0);
        }else if self.expanded && c.view!=View::Year && expired && c.pending.is_none() && c.detail.is_none() && c.error.is_none(){
            self.ensure_schedule(true);
            self.layout();
        }
        let now=Date::now().1;
        let c=&mut self.calendar;
        if c.clock!=now{
            let changed=c.clock/1000000!=now/1000000;
            if changed || c.schedule.events.iter().any(|e|(e.ends<=now)!=(e.ends<=c.clock)){
                unsafe{InvalidateRect(self.list,std::ptr::null(),0);}
                if changed{self.layout();}
            }
            self.calendar.clock=now;
        }
    }
    fn day_rows(&mut self){
        let c=&mut self.calendar;
        // Preserve a manually scrolled day and its offset through asynchronous
        // refreshes, including insertions earlier in the week.
        let previous=if c.view==View::Week && !c.rows.is_empty(){
            let top=c.week_top.get().unwrap_or_else(||unsafe{SendMessageW(self.list,LB_GETTOPINDEX,0,0).max(0)as usize});
            c.rows.get(top).map(|row|{
                let first=c.rows.partition_point(|r|r.day.key()<row.day.key());
                (row.day,top-first)
            })
        }else{None};
        c.rebuild();
        c.week_top.set(if c.view==View::Week && !c.rows.is_empty(){
            Some(previous.and_then(|(day,offset)|{
                let start=c.rows.partition_point(|r|r.day.key()<day.key());
                let end=c.rows.partition_point(|r|r.day.key()<=day.key());
                (start<end).then(||(start+offset).min(end-1))
            }).unwrap_or_else(||c.current_week_start()))
        }else{None});
        let rows=c.rows.iter().map(|row|{
            let name=row.event.map(|i|{
                let e=&c.schedule.events[i];
                format!("{}   {}",e.when,e.subject)
            }).unwrap_or_else(||"No events".into());
            format!("{}   {name}",row.day.caption())
        }).collect::<Vec<_>>();
        let selected=c.detail.and_then(|id|c.rows.iter().position(|row|row.day==c.day && row.event==Some(id)));
        self.set_rows(&rows);
        if let Some(row)=selected{self.select_row(row);}
    }
    fn choose_day(&mut self,d:Date){
        if !(1602..=9998).contains(&d.year){return}
        self.calendar.day=d;
        self.calendar.rows.clear();
        self.calendar.detail=None;
        self.calendar.description=None;
        self.ensure_schedule(false);
    }
    pub(super) fn calendar_controls(&self)->&[Handle]{
        self.calendar.controls.get_or_init(||{
            let button=|id,name|preferences::button(self.hwnd.0,name,id,self.fonts[0]);
            let mut controls:Vec<_>=TITLES.iter().enumerate().map(|(i,&name)|{
                let id=FIRST+i as u16;
                if id==DETAILS{
                    add(self.hwnd.0,"EDIT","",DETAILS,WS_TABSTOP|WS_VSCROLL|(ES_READONLY|ES_MULTILINE|ES_AUTOVSCROLL)as u32,0,self.fonts[0])
                }else{button(id,name)}
            }).collect();
            controls.extend((CELL..END).map(|id|{
                let handle=button(id,"");
                if id<CELL+12{display::track_date_clicks(handle);}
                handle
            }));
            controls
        })
    }
    pub(super) fn calendar_command(&mut self,id:u16,code:u16)->bool{
        if self.page!="calendar"{return false}
        let height=self.calendar_height();
        if id==LIST && (code==LBN_SELCHANGE as u16 || code==LBN_DBLCLK as u16){
            let Some(row)=self.selected().and_then(|i|self.calendar.rows.get(i)).copied()else{return true};
            self.calendar.day=row.day;
            self.calendar.detail=row.event;
            self.calendar.description=None;
            self.fetch_description();
        }else if code==BN_CLICKED as u16{
            let d=self.calendar.day;
            match id{
                FIRST|3982=>{
                    let next=if let Some(f)=self.calendar.year_range(){
                        if id==FIRST{f.start.days(-1)}else{f.end.days(1)}
                    }else{self.calendar.view.step(d,if id==FIRST{-1}else{1})};
                    self.calendar.fiscal_grid=false;
                    self.choose_day(next);
                }
                3981=>{
                    let today=self.calendar.today();
                    self.calendar.fiscal_grid=self.calendar.fiscal.is_some_and(|f|f.contains(today));
                    self.choose_day(today);
                }
                YEAR_MODE if self.calendar.view==View::Year=>{
                    self.calendar.fiscal_grid=self.calendar.year_range().is_none();
                }
                3983=>self.ensure_schedule(true),
                3984=>{self.calendar.detail=None;self.calendar.description=None;unsafe{SendMessageW(self.list,LB_SETCURSEL,usize::MAX,0);}}
                3985=>{
                    if let Some(event)=self.calendar.event(){
                        let links=event.links();
                        if let Some(i)=self.choose(self.calendar_controls()[5],&links){
                            if let Err(err)=workspace::open_web_link(self.hwnd.0,&links[i]){self.error(&err);}
                        }
                    }
                }
                WEEK|MONTH|YEAR=>{
                    self.calendar.view=match id{WEEK=>View::Week,YEAR=>View::Year,_=>View::Month};
                    self.calendar.fiscal_grid=self.calendar.fiscal.is_some_and(|f|f.contains(d));
                    self.choose_day(d);
                }
                CELL..END=>{
                    let mut next=self.calendar.cell((id-CELL)as usize);
                    if self.calendar.view==View::Year{
                        next=self.clicked_date(self.calendar.period((id-CELL) as usize)).unwrap_or(next);
                        self.calendar.view=View::Month;
                    }
                    self.choose_day(next);
                }
                _=>return false,
            }
        }else{return false}
        if height!=self.calendar_height(){
            // position lays out the full workspace. Stage the new controls
            // and shape together before exposing the taller or shorter grid.
            let hwnd=self.hwnd.0;
            let stage=unsafe{IsWindowVisible(hwnd)!=0} && !crate::island::frame().animating;
            if stage {unsafe{SendMessageW(hwnd,WM_SETREDRAW,0,0);}}
            crate::shell::position(self);
            if stage {
                crate::island::apply_region(hwnd,&crate::island::frame());
                unsafe{SendMessageW(hwnd,WM_SETREDRAW,1,0);}
            }
        }else{self.layout();}
        if id==LIST && self.calendar.detail.is_some(){crate::shell::focus(self.calendar_controls()[4]);}
        if id==3984{crate::shell::focus(self.list);}
        crate::repaint_after_update(self.hwnd.0);
        true
    }
}

mod display;
#[test]
fn calendar_links_are_explicit_web_targets(){
    let event=Event{id:"".into(),ends:20261223100000,first:20261222,last:20261223,subject:String::new(),when:String::new(),location:"https://meet.test/abc".into(),
        body:Some("<https://meet.test/abc> Join https://example.org/?a=1&b=2. file:///example https://a@b.c".into())};
    assert_eq!(event.links(),["https://meet.test/abc","https://example.org/?a=1&b=2"]);
    let start=Date{year:2026,month:12,day:22};
    assert!(event.on(start) && event.on(start.days(1)) && !event.on(start.days(2)));
}
#[cfg(test)]
impl Ui {
    pub(crate) fn sample_week(&mut self,weekday:i32,extra:usize){
        let c=&mut self.calendar;
        let day=c.day.monday().days(weekday);
        c.sample_today=Some(day);
        for i in 0..extra{
            c.schedule.events.push(Event{id:i.to_string(),first:day.key(),last:day.key(),ends:day.key()as u64*1000000+235959,
                subject:format!("Meeting {i}"),when:"Afternoon".into(),location:String::new(),body:Some(String::new())});
        }
        self.choose_day(day);
        self.layout();
    }
    pub(crate) fn sample_home_agenda(&mut self){
        self.sample_agenda();
        self.calendar.sample_today=Some(self.calendar.day);
        self.layout();
    }
    pub(crate) fn sample_agenda(&mut self){
        let c=&mut self.calendar;
        c.pending=None;
        c.error=None;
        c.day=Date{year:2026,month:12,day:22};
        c.sample_today=Some(c.day.days(1));
        c.updated=Some(Instant::now());
        c.grid=Some(c.day.grid_start());
        let meeting=|first,last,subject:&str,when:&str,location:&str,body:&str|Event{
            id:subject.into(),ends:last as u64*1000000+if subject=="Project review"{93000}else{235959},
            first,last,subject:subject.into(),when:when.into(),location:location.into(),body:Some(body.into())
        };
        c.schedule=Schedule{more:false,events:vec![
            meeting(20261215,20261215,"Planning","11:00 AM - 12:00 PM","Studio",""),
            meeting(20261222,20261222,"Project review","9:00 AM - 9:30 AM","Room 1","Join https://meet.example.org/review"),
            meeting(20261222,20261222,"Design workshop","1:00 PM - 2:00 PM","Studio","Bring sketches."),
            meeting(20261223,20261224,"Team retreat","All day","Lodge","Bring a jacket."),
        ]};
        self.day_rows();
        self.layout();
    }
}
#[test]
#[ignore="only on a Windows test VM without a running Outlook profile"]
fn no_outlook_profile(){
    let (_cancel,rx)=mpsc::channel();
    let result=read_schedule(Date::default().grid_start(),Date::default(),false,rx);
    assert!(matches!(result,Err(message) if message.starts_with("Open Classic Outlook")));
}

#[test]
fn week_includes_empty_days_and_each_day_of_a_multiday_event(){
    let mut c=Calendar{day:Date{year:2026,month:12,day:22},view:View::Week,updated:Some(Instant::now()),..Default::default()};
    let event=|end|Event{id:String::new(),first:20261222,last:(end/1000000u64) as i32,ends:end,
        subject:"Meeting".into(),when:"All day".into(),location:String::new(),body:None};
    c.schedule.events=vec![event(20261222093000),event(20261223100000)];
    c.rebuild();
    assert_eq!(c.rows.len(),8);
    assert_eq!(c.rows[0].event,None);
    assert_eq!(c.rows[1].event,Some(0));
    assert_eq!(c.rows[2].event,Some(1));
    assert_eq!(c.rows[3].event,Some(1));
    let morning=&c.schedule.events[0];
    assert!(!morning.ended_today(c.day,(c.day,20261222092959)));
    assert!(morning.ended_today(c.day,(c.day,20261222093000)));
    assert!(!morning.ended_today(c.day,(c.day.days(1),20261223093000)));
    assert!(!c.schedule.events[1].ended_today(c.day,(c.day,20261222235959)));
    c.view=View::Year;
    c.rebuild();
    assert!(c.rows.is_empty());
    assert_eq!(c.cell(0).key(),20260122);
    assert_eq!(c.cell(11).key(),20261222);
}
