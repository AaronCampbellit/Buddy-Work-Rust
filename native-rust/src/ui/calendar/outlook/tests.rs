use super::*;
use std::cell::{Cell,RefCell};
use windows::{core::{implement, IUnknownImpl},Win32::System::Com::{IDispatch_Impl,ITypeInfo,EXCEPINFO}};

const MEMBERS: &[&str]=&["Session","GetDefaultFolder","Items","Sort","IncludeRecurrences",
    "Restrict","GetFirst","GetNext","Start","End","Subject","AllDayEvent","EntryID","Location","Body"];

#[implement(IDispatch)]
struct Fixture {
    index:Cell<usize>,
    event_count:usize,
    calls:RefCell<Vec<String>>,
}

impl IDispatch_Impl for Fixture_Impl {
    fn GetTypeInfoCount(&self)->Result<u32>{Ok(0)}
    fn GetTypeInfo(&self,_:u32,_:u32)->Result<ITypeInfo>{Err(E_FAIL.into())}
    fn GetIDsOfNames(&self,_:*const GUID,names:*const PCWSTR,_:u32,_:u32,id:*mut i32)->Result<()>{
        let name=unsafe{(*names).to_string()?};
        let i=MEMBERS.iter().position(|s|*s==name).ok_or(E_FAIL)?;
        unsafe{*id=i as i32}
        Ok(())
    }
    fn Invoke(&self,id:i32,_:*const GUID,_:u32,flags:DISPATCH_FLAGS,params:*const DISPPARAMS,
        result:*mut VARIANT,_:*mut EXCEPINFO,_:*mut u32)->Result<()> {
        let name=MEMBERS[id as usize];
        let p=unsafe{&*params};
        let arg=|| if p.cArgs==1 {Ok(unsafe{&*p.rgvarg})}else{Err(E_FAIL)};
        let expected=match name{
            "GetDefaultFolder"|"Sort"|"Restrict"|"GetFirst"|"GetNext"=>DISPATCH_METHOD,
            "IncludeRecurrences"=>DISPATCH_PROPERTYPUT,
            _=>DISPATCH_PROPERTYGET,
        };
        if flags!=expected {return Err(E_FAIL.into())}
        self.calls.borrow_mut().push(name.into());
        let object=||VARIANT::from(self.to_interface::<IDispatch>());
        let i=self.index.get();
        let date=|value:f64|{
            let mut v=VARIANT::from(value);
            unsafe {let inner=&mut *v.Anonymous.Anonymous; inner.vt=VT_DATE;}
            v
        };
        let value=match name{
            "Session"|"Items"=>object(),
            "GetDefaultFolder" if i32::try_from(arg()?)?==9=>object(),
            "Sort" if BSTR::try_from(arg()?)?.to_string()=="[Start]"=>VARIANT::default(),
            "IncludeRecurrences" if p.cNamedArgs==1 && unsafe{*p.rgdispidNamedArgs}==DISPID_PROPERTYPUT && bool::try_from(arg()?)?=>VARIANT::default(),
            "Restrict"=>{
                self.calls.borrow_mut().push(BSTR::try_from(arg()?)?.to_string());
                object()
            }
            "GetFirst"|"GetNext"=>{
                let next=if name=="GetFirst"{0}else{i+1};
                self.index.set(next);
                if next<self.event_count {object()}else{
                    let mut none=VARIANT::default();
                    unsafe {let inner=&mut *none.Anonymous.Anonymous;inner.vt=VT_DISPATCH;}
                    none
                }
            }
            // 45292 is 1 January 2024 in Automation dates.
            "Start"=>date(match i {0=>45292.,1=>45293.5,_=>45294.}),
            "End"=>date(match i {0=>45294.,1=>45293.75,_=>45294.}),
            "AllDayEvent"=>(i==0).into(),
            "Subject"=>if i==0 {""}else{"日程 📆"}.into(),
            "EntryID"=>"series".into(),
            "Location"=>"Room A".into(),
            "Body" if i==0=>"Briefing".into(),
            "Body"=>return Err(E_FAIL.into()),
            _=>return Err(E_FAIL.into()),
        };
        unsafe{result.write(value)}
        Ok(())
    }
}

fn fixture(event_count:usize)->windows_core::ComObject<Fixture>{
    windows_core::ComObject::new(Fixture{event_count,index:Cell::new(0),calls:RefCell::new(vec![])})
}
#[test]
fn dispatch_calendar(){
    let data=fixture(3);
    let d=parse("20240101").unwrap();
    let result=read(Object(data.to_interface()),d,d.days(1),42).unwrap();
    let calls=data.calls.borrow();
    assert_eq!(calls[..6],["Session","GetDefaultFolder","Items","Sort","IncludeRecurrences","Restrict"]);
    assert_eq!(calls[6],format!("[Start] < '{}' AND [End] >= '{}'",boundary(d.days(42)).unwrap(),boundary(d).unwrap()));
    assert_eq!(calls.iter().filter(|s|*s=="Body").count(),2);
    let bytes=serde_json::to_vec(&result).unwrap();
    let schedule:Schedule=serde_json::from_slice(&bytes).unwrap();
    let events=schedule.events;
    assert_eq!(events.len(),3);
    assert!(!schedule.more);
    assert_eq!((events[0].first,events[0].last,events[0].ends),(20240101,20240102,20240103000000));
    assert!(events[0].when.starts_with("All day   "));
    assert_eq!(events[0].subject,"(No subject)");
    assert_eq!(events[0].body.as_deref(),Some("Briefing"));
    assert_eq!(events[1].subject,"日程 📆");
    assert_eq!(events[1].ends,20240102180000);
    assert!(events[1].body.as_ref().unwrap().contains("did not allow"));
    assert_eq!(events[2].body,None);
    assert_eq!(events[2].last,20240103);
}
#[test]
fn windows_and_limits(){
    let d=parse("20240101").unwrap();
    for (event_count,days,len,more) in [(0,42,0,false),(3,1,1,false),(600,42,600,false),(601,42,600,true)]{
        let data=fixture(event_count);
        let result=read(Object(data.to_interface()),d,d,days).unwrap();
        assert_eq!((result.events.len(),result.more),(len,more));
    }
    assert!(parse("20230229").is_none());
    assert_eq!(parse("20240229").unwrap().days(1).key(),20240301);
    let text="a".repeat(16383);
    assert_eq!(description(format!("{text}🎉")),format!("{text} [truncated]"));
}
