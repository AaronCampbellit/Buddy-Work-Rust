//! The calendar only exists in memory. Dropping a request disconnects its
//! receiver so results cannot repopulate a disabled tab or a different week.
use super::*;
use std::{io::Read,os::windows::process::CommandExt,process::{Command,Stdio},sync::mpsc,thread,time::Duration};
use windows_sys::Win32::{Foundation::RECT,UI::Input::KeyboardAndMouse::EnableWindow};

pub(super) const FIRST:u16=3980;
pub(super) const LAST:u16=3985;
const DETAILS:u16=3986;

#[derive(serde::Deserialize)]
struct Event {subject:String,when:String,location:String,body:String}
impl Event{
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
struct Week{range:String,events:Vec<Event>}
type ResultWeek=Result<Week,String>;
fn read_week(offset:i32,cancel:mpsc::Receiver<()>)->ResultWeek{
    let script=include_str!("calendar.ps1").replace("WEEK_OFFSET",&offset.to_string());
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

#[derive(Default)]
pub(super) struct Calendar{
    controls:std::cell::OnceCell<[Handle;7]>,
    offset:i32,
    week:Week,
    message:String,
    expanded:bool,
    pending:Option<(mpsc::Receiver<ResultWeek>,mpsc::Sender<()>)>,
    updated:Option<Instant>,
}
impl Ui{
    pub(crate) fn calendar_enabled(&self)->bool{core::setting(self,"calendar","off")=="on"}
    pub(crate) fn clear_calendar(&mut self){
        let c=&mut self.calendar;
        c.pending=None;c.week=Week::default();c.offset=0;c.updated=None;c.expanded=false;
        if let Some(handles)=c.controls.get(){label(handles[6],"");}
    }
    pub(super) fn load_calendar(&mut self){
        if !self.calendar_enabled() || self.page!="calendar"{return}
        let c=&mut self.calendar;
        c.expanded=false;
        c.message="Reading Classic Outlook…".into();
        let offset=c.offset;
        let (tx,rx)=mpsc::channel();
        let (cancel,signal)=mpsc::channel();
        c.pending=Some((rx,cancel));
        if self.isolated{let _=tx.send(Err("Outlook is disabled in isolated profiles.".into()));}
        else{thread::spawn(move||{let _=tx.send(read_week(offset,signal));});}
    }
    pub(crate) fn calendar_tick(&mut self){
        if self.page!="calendar" || !self.calendar_enabled(){return}
        if let Some((rx,_))=&self.calendar.pending{
            let result=match rx.try_recv(){
                Ok(result)=>result,Err(mpsc::TryRecvError::Empty)=>return,
                Err(_)=>Err("Could not read Outlook. Choose Refresh.".into())
            };
            self.calendar.pending=None;
            self.calendar.updated=Some(Instant::now());
            self.show_week(result);
            self.layout();
        }else if self.expanded && !self.calendar.expanded && self.calendar.updated.is_some_and(|t|t.elapsed()>Duration::from_secs(300)){
            self.load_calendar();self.layout();
        }
    }
    fn show_week(&mut self,result:ResultWeek){
        let failed=result.is_err();
        let old=self.selected().and_then(|i|self.calendar.week.events.get(i));
        let week=result.unwrap_or_else(|message|Week{range:message,events:vec![]});
        let selected=old.and_then(|o|week.events.iter().position(|e|e.subject==o.subject && e.when==o.when)).unwrap_or(0);
        let rows=week.events.iter().map(|e|format!("{}   {}",e.when,e.subject)).collect::<Vec<_>>();
        self.set_rows(&rows);
        if !rows.is_empty(){self.select_row(selected);}
        self.calendar.message=week.range.clone();
        if failed{self.calendar.updated=None;}
        self.calendar.week=week;
    }
    pub(super) fn calendar_controls(&self)->&[Handle;7]{
        self.calendar.controls.get_or_init(||{
            let button=|id,name|preferences::button(self.hwnd.0,name,id,self.fonts[0]);
            [button(FIRST,"Previous"),button(FIRST+1,"Today"),button(FIRST+2,"Next"),button(FIRST+3,"Refresh"),
             button(FIRST+4,"Details"),button(LAST,"Open link"),
             add(self.hwnd.0,"EDIT","",DETAILS,WS_TABSTOP|WS_VSCROLL|(ES_READONLY|ES_MULTILINE|ES_AUTOVSCROLL)as u32,0,self.fonts[0])]
        })
    }
    pub(super) fn layout_calendar(&self,on:bool,r:RECT){
        if !on{if let Some(handles)=self.calendar.controls.get(){for &h in handles{show(h,false)}}return}
        let c=&self.calendar;
        let controls=self.calendar_controls();
        let event=self.selected().and_then(|i|c.week.events.get(i));
        let p=|n|self.px(n);
        let w=r.right-r.left;
        let split=w*45/100;
        let height=(r.bottom-r.top-p(38)).max(1);
        let step=((w-p(130))/6).clamp(1,p(78));
        for (i,&h) in controls[..6].iter().enumerate(){
            let enabled=match i{4=>event.is_some(),5=>event.is_some_and(|e|!e.links().is_empty()),_=>c.pending.is_none()};
            unsafe{EnableWindow(h,enabled as _);SendMessageW(h,WM_SETFONT,self.fonts[0]as _,0);}
            pos(h,r.right-step*(6-i as i32),r.top,step-p(3),p(28));show(h,true);
        }
        caption(controls[4],if c.expanded{"Back"}else{"Details"});
        pos(self.list,r.left,r.top+p(37),split-p(7),height);
        unsafe{SendMessageW(self.list,LB_SETITEMHEIGHT,0,p(43)as _);}
        show(self.list,!c.expanded && !c.week.events.is_empty());
        let left=if c.expanded{r.left}else{r.left+split};
        let detail=controls[6];
        let text=event.map_or_else(||if c.pending.is_some(){String::new()}else{"No events to display.".into()},Event::detail);
        if window_text(detail,65536)!=text{label(detail,&text);}
        unsafe{SendMessageW(detail,WM_SETFONT,self.fonts[0]as _,0);}
        pos(detail,left+p(9),r.top+p(45),r.right-left-p(18),(height-p(17)).max(1));show(detail,true);
    }
    pub(super) fn paint_calendar(&self,dc:HDC,r:RECT){
        let w=r.right-r.left;
        let p=|n|self.px(n);
        let step=((w-p(130))/6).clamp(1,p(78));
        let area=chrome::rect(r.left,r.top,w-6*step-p(4),p(29));
        chrome::text(dc,area,&self.calendar.message,self.fonts[1],self.appearance.2,DT_VCENTER|DT_SINGLELINE);
        let split=if self.calendar.expanded{0}else{w*45/100};
        chrome::panel(dc,RECT{left:r.left+split,top:r.top+p(37),..r},p(7),self.appearance.1,chrome::divider(self.appearance));
        if self.calendar.week.events.is_empty(){
            chrome::text(dc,RECT{right:r.left+split-p(7),top:r.top+p(40),..r},&self.calendar.message,self.fonts[0],chrome::muted(self.appearance),DT_WORDBREAK);
        }
    }
    pub(super) fn calendar_row(&self,dc:HDC,r:RECT,i:usize){
        if let Some(event)=self.calendar.week.events.get(i){
            let y=(r.top+r.bottom)/2;
            chrome::text(dc,RECT{bottom:y,..r},&event.when,self.fonts[3],self.appearance.3,DT_SINGLELINE|DT_VCENTER);
            chrome::text(dc,RECT{top:y,..r},&event.subject,self.fonts[1],self.appearance.2,DT_SINGLELINE|DT_VCENTER);
        }
    }
    pub(super) fn calendar_command(&mut self,id:u16,code:u16)->bool{
        if self.page!="calendar"{return false}
        if id==LIST && (code==LBN_SELCHANGE as u16||code==LBN_DBLCLK as u16){
            self.calendar.expanded=code==LBN_DBLCLK as u16;
            if self.calendar.expanded{crate::shell::focus(self.calendar_controls()[4]);}
        }else if (FIRST..=LAST).contains(&id) && code==BN_CLICKED as u16{
            match id-FIRST{
                4=>self.calendar.expanded=!self.calendar.expanded,
                5=>{
                    if let Some(event)=self.selected().and_then(|i|self.calendar.week.events.get(i)){
                        let links=event.links();
                        if let Some(i)=self.choose(self.calendar_controls()[5],&links){
                            if let Err(err)=workspace::open_web_link(self.hwnd.0,&links[i]){self.error(&err);}
                        }
                    }
                }
                n=>{
                    let offset=self.calendar.offset;
                    self.calendar.offset=match n{0=>offset-1,1=>0,2=>offset+1,_=>offset};
                    if self.calendar.offset!=offset{self.calendar.week=Week::default();self.set_rows(&[]);}
                    self.load_calendar();
                }
            }
        }else{return false}
        self.layout();crate::repaint_after_update(self.hwnd.0);true
    }
}

#[test]
fn calendar_links_are_explicit_web_targets(){
    let event=Event{subject:String::new(),when:String::new(),location:"https://meet.test/abc".into(),
        body:"<https://meet.test/abc> Join https://example.org/?a=1&b=2. file:///example https://a@b.c".into()};
    assert_eq!(event.links(),["https://meet.test/abc","https://example.org/?a=1&b=2"]);
}

#[cfg(test)]
impl Ui {
    pub(crate) fn sample_agenda(&mut self) {
        self.calendar.pending=None;
        self.show_week(Ok(Week{
            range:"Dec 22 - Dec 28, 2026".into(),
            events:vec![
                Event{subject:"Project review".into(),when:"Tue Dec 22   9:00 AM - 9:30 AM".into(),location:"Room 1".into(),body:"Join https://meet.example.org/review".into()},
                Event{subject:"Design day".into(),when:"Wed Dec 23   All day".into(),location:"Studio".into(),body:"Bring sketches.".into()},
            ]
        }));
        self.layout();
    }
}

#[test]
#[ignore="only on a Windows test VM without a running Outlook profile"]
fn no_outlook_profile(){
    let (_cancel,rx)=mpsc::channel();
    let result=read_week(0,rx);
    assert!(matches!(result,Err(message) if message.starts_with("Open Classic Outlook")));
}
