//! The calendar only exists in memory. Dropping a request disconnects its
//! receiver so results cannot repopulate a disabled tab or a different week.
mod date;
use date::{Date,MONTHS,WEEKDAYS};
use super::*;
use crate::chrome::{self,Icon,rect};
use std::{io::Read,os::windows::process::CommandExt,process::{Command,Stdio},sync::mpsc,thread,time::Duration};
use windows_sys::Win32::{Foundation::RECT,UI::Input::KeyboardAndMouse::EnableWindow};

const FIRST:u16=3980;
const DETAILS:u16=3986;
const WEEK:u16=3987;
const MONTH:u16=3988;
const YEAR:u16=3989;
const CELL:u16=4000;
const END:u16=CELL+42;
const TITLES:[&str;10]=["Previous","Today","Next","Refresh","Back","Open link","","Week","Month","Year"];

#[derive(serde::Deserialize)]
struct Event {first:i32,last:i32,subject:String,when:String,location:String,body:String}
impl Event{
    fn on(&self,d:Date)->bool{(self.first..=self.last).contains(&d.key())}
    fn detail(&self)->String{
        format!("{}\r\n{}\r\n{}\r\n\r\n{}",self.subject,self.when,self.location,self.body.replace("\r\n","\n").replace('\n',"\r\n"))
    }
    fn links(&self)->Vec<String>{
        let mut result=vec![];
        for token in self.location.split_whitespace().chain(self.body.split_whitespace()){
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
fn read_schedule(start:Date,cancel:mpsc::Receiver<()>)->ResultSchedule{
    let script=include_str!("calendar.ps1").replace("GRID_START",&format!("{},{},{}",start.year,start.month,start.day));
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
    fn count(self)->usize{match self{Self::Week=>7, Self::Month=>42, Self::Year=>12}}
    fn step(self,day:Date,n:i32)->Date{
        match self{Self::Week=>day.days(n*7), Self::Month=>day.months(n), Self::Year=>day.months(n*12)}
    }
}
#[derive(Default)]
pub(super) struct Calendar {
    controls:std::cell::OnceCell<Vec<Handle>>,
    day:Date,
    view:View,
    grid:Option<Date>,
    schedule:Schedule,
    indices:Vec<usize>,
    detail:Option<usize>,
    error:Option<String>,
    pending:Option<(mpsc::Receiver<ResultSchedule>,mpsc::Sender<()>)>,
    updated:Option<Instant>,
}
impl Calendar{
    fn event(&self,row:usize)->Option<&Event>{
        self.schedule.events.get(*self.indices.get(row)?)
    }
    fn cell(&self,i:usize)->Date{
        match self.view{
            View::Year=>self.day.months(i as i32+1-self.day.month),
            View::Week=>self.day.monday().days(i as i32),
            View::Month=>self.day.grid_start().days(i as i32),
        }
    }
    fn title(&self)->String{
        let d=self.day;
        match self.view{
            View::Year=>d.year.to_string(),
            View::Month=>format!("{} {}",d.name(),d.year),
            View::Week=>{
                let (a,b)=(self.cell(0),self.cell(6));
                if a.month==b.month{format!("{} {}–{}, {}",&a.name()[..3],a.day,b.day,b.year)}
                else{format!("{} {} – {} {}",&a.name()[..3],a.day,&b.name()[..3],b.day)}
            }
        }
    }
    fn in_grid(&self)->bool{
        self.grid.is_some_and(|start|match self.view{
            View::Month=>self.day.grid_start()==start,
            View::Week=>self.cell(0).key()>=start.key() && self.cell(6).key()<start.days(42).key(),
            View::Year=>(start.key()..start.days(42).key()).contains(&self.day.key()),
        })
    }
}
impl Ui{
    pub(crate) fn calendar_enabled(&self)->bool{core::setting(self,"calendar","off")=="on"}
    pub(crate) fn clear_calendar(&mut self){
        // Clear accessible text too, before the utility list is reused by another page.
        if self.page=="calendar"{self.set_rows(&[]);}
        let controls=std::mem::take(&mut self.calendar.controls);
        if let Some(h)=controls.get(){label(h[6],"");}
        self.calendar=Calendar{controls,..Default::default()};
    }
    pub(super) fn load_calendar(&mut self){
        if !self.calendar_enabled() || self.page!="calendar"{return}
        let c=&mut self.calendar;
        let start=c.day.grid_start();
        if !c.in_grid(){
            c.schedule=Schedule::default();
            c.indices.clear();
            c.detail=None;
        }
        c.grid=Some(start);
        c.error=None;
        let (tx,rx)=mpsc::channel();
        let (cancel,signal)=mpsc::channel();
        c.pending=Some((rx,cancel));
        if self.isolated{let _=tx.send(Err("Outlook is disabled in isolated profiles.".into()));}
        else{thread::spawn(move||{let _=tx.send(read_schedule(start,signal));});}
        self.day_rows();
    }
    pub(crate) fn calendar_tick(&mut self){
        if self.page!="calendar" || !self.calendar_enabled(){return}
        if let Some((rx,_))=&self.calendar.pending{
            let result=match rx.try_recv(){
                Ok(result)=>result,Err(mpsc::TryRecvError::Empty)=>return,
                Err(_)=>Err("Could not read Outlook. Choose Refresh.".into())
            };
            let c=&mut self.calendar;
            c.pending=None;
            c.updated=Some(Instant::now());
            // A refresh can finish while the user is reading an event.
            let old=c.detail.and_then(|i|c.event(i)).map(|e|(e.first,e.when.clone(),e.subject.clone()));
            match result{
                Ok(data)=>c.schedule=data,
                Err(message)=>{c.error=Some(message);c.schedule=Schedule::default();c.updated=None;}
            }
            self.day_rows();
            let c=&mut self.calendar;
            c.detail=old.and_then(|(first,time,title)|c.indices.iter().position(|&i|{
                let e=&c.schedule.events[i];
                first==e.first && time==e.when && title==e.subject
            }));
            self.layout();
        }else if self.expanded && self.calendar.detail.is_none() && self.calendar.updated.is_some_and(|t|t.elapsed()>Duration::from_secs(300)){
            self.load_calendar();self.layout();
        }
    }
    fn day_rows(&mut self){
        let c=&mut self.calendar;
        c.indices=c.schedule.events.iter().enumerate().filter_map(|(i,e)|e.on(c.day).then_some(i)).collect();
        let rows=c.indices.iter().map(|&i|{
            let e=&c.schedule.events[i];
            format!("{}   {}",e.when,e.subject)
        }).collect::<Vec<_>>();
        self.set_rows(&rows);
    }
    fn choose_day(&mut self,d:Date){
        if !(1602..=9998).contains(&d.year){return}
        self.calendar.day=d;
        self.calendar.detail=None;
        if self.calendar.in_grid(){self.day_rows();}else{self.load_calendar();}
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
            controls.extend((CELL..END).map(|id|button(id,"")));
            controls
        })
    }
    pub(super) fn calendar_command(&mut self,id:u16,code:u16)->bool{
        if self.page!="calendar"{return false}
        if id==LIST && (code==LBN_SELCHANGE as u16 || code==LBN_DBLCLK as u16){
            self.calendar.detail=self.selected().filter(|&i|self.calendar.event(i).is_some());
        }else if code==BN_CLICKED as u16{
            let d=self.calendar.day;
            match id{
                FIRST|3982=>self.choose_day(self.calendar.view.step(d,if id==FIRST{-1}else{1})),
                3981=>self.choose_day(Date::default()),
                3983=>self.load_calendar(),
                3984=>{self.calendar.detail=None;self.day_rows();}
                3985=>{
                    if let Some(event)=self.calendar.detail.and_then(|i|self.calendar.event(i)){
                        let links=event.links();
                        if let Some(i)=self.choose(self.calendar_controls()[5],&links){
                            if let Err(err)=workspace::open_web_link(self.hwnd.0,&links[i]){self.error(&err);}
                        }
                    }
                }
                WEEK|MONTH|YEAR=>{
                    self.calendar.view=match id{WEEK=>View::Week,YEAR=>View::Year,_=>View::Month};
                    if !self.calendar.in_grid(){self.load_calendar();}
                }
                CELL..END=>{
                    let next=self.calendar.cell((id-CELL)as usize);
                    if self.calendar.view==View::Year{self.calendar.view=View::Month;}
                    self.choose_day(next);
                }
                _=>return false,
            }
        }else{return false}
        self.layout();
        if id==LIST && self.calendar.detail.is_some(){crate::shell::focus(self.calendar_controls()[4]);}
        if id==3984{crate::shell::focus(self.list);}
        crate::repaint_after_update(self.hwnd.0);
        true
    }
}

mod display;
#[test]
fn calendar_links_are_explicit_web_targets(){
    let event=Event{first:20261222,last:20261223,subject:String::new(),when:String::new(),location:"https://meet.test/abc".into(),
        body:"<https://meet.test/abc> Join https://example.org/?a=1&b=2. file:///example https://a@b.c".into()};
    assert_eq!(event.links(),["https://meet.test/abc","https://example.org/?a=1&b=2"]);
    let start=Date{year:2026,month:12,day:22};
    assert!(event.on(start) && event.on(start.days(1)) && !event.on(start.days(2)));
}
#[cfg(test)]
impl Ui {
    pub(crate) fn sample_agenda(&mut self){
        let c=&mut self.calendar;
        c.pending=None;
        c.error=None;
        c.day=Date{year:2026,month:12,day:22};
        c.grid=Some(c.day.grid_start());
        let meeting=|first,last,subject:&str,when:&str,location:&str,body:&str|Event{
            first,last,subject:subject.into(),when:when.into(),location:location.into(),body:body.into()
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
    let result=read_schedule(Date::default().grid_start(),rx);
    assert!(matches!(result,Err(message) if message.starts_with("Open Classic Outlook")));
}
