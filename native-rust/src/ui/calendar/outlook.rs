//! Read a bounded local calendar window in a separate STA process. Outlook may
//! block synchronously on Exchange or a policy prompt, so the parent owns the timeout.
use super::{Date, Event, Schedule};
use std::{io::{self, IsTerminal, Write}, ptr::null};
use windows::{
    core::{Interface, Result, BSTR, GUID, HSTRING, PCWSTR},
    Win32::{Foundation::{E_FAIL, SYSTEMTIME}, System::{
        Com::{CoInitializeEx, CoUninitialize, IDispatch, COINIT_APARTMENTTHREADED,
            DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET, DISPATCH_PROPERTYPUT, DISPPARAMS},
        Ole::{GetActiveObject, DISPID_PROPERTYPUT},
        Variant::{VariantTimeToSystemTime, VARIANT, VT_DATE, VT_DISPATCH, VT_EMPTY, VT_NULL},
    }},
};
use windows_sys::Win32::{Foundation::SYSTEMTIME as LocalTime, Globalization::{
    GetDateFormatEx, GetTimeFormatEx, DATE_SHORTDATE, LOCALE_USER_DEFAULT, TIME_NOSECONDS,
}};

const OUTLOOK: GUID = GUID::from_u128(0x0006f03a_0000_0000_c000_000000000046);
const LIMIT: usize = 600;

struct Object(IDispatch);
impl Object {
    fn invoke(&self, name: &str, flags: DISPATCH_FLAGS, arg: Option<VARIANT>) -> Result<VARIANT> {
        let name = HSTRING::from(name);
        let mut id = 0;
        let mut named = DISPID_PROPERTYPUT;
        let mut args = DISPPARAMS::default();
        let mut arg = arg;
        if let Some(value) = &mut arg {
            args.cArgs = 1;
            args.rgvarg = value;
        }
        if flags == DISPATCH_PROPERTYPUT {
            args.cNamedArgs = 1;
            args.rgdispidNamedArgs = &mut named;
        }
        let mut result = VARIANT::default();
        // The BSTRs and interface references are owned by the VARIANTs for
        // the entire synchronous call and released by their Drop implementations.
        unsafe {
            self.0.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(name.as_ptr()), 1, LOCALE_USER_DEFAULT, &mut id)?;
            self.0.Invoke(id, &GUID::zeroed(), LOCALE_USER_DEFAULT, flags, &args,
                Some(&mut result), None, None)?;
        }
        Ok(result)
    }

    fn get(&self, name: &str) -> Result<VARIANT> {
        self.invoke(name, DISPATCH_PROPERTYGET, None)
    }

    fn child(&self, name: &str) -> Result<Self> {
        Ok(Self(IDispatch::try_from(&self.get(name)?)?))
    }

    fn text(&self, name: &str) -> Result<String> {
        let v = self.get(name)?;
        if matches!(v.vt(), VT_EMPTY | VT_NULL) {return Ok(String::new())}
        Ok(BSTR::try_from(&v)?.to_string())
    }

    fn item(&self, method: &str) -> Result<Option<Self>> {
        let v = self.invoke(method, DISPATCH_METHOD, None)?;
        // GetFirst/GetNext return Nothing at end of enumeration.
        if matches!(v.vt(), VT_EMPTY | VT_NULL)
            || (v.vt()==VT_DISPATCH && unsafe { v.Anonymous.Anonymous.Anonymous.pdispVal.is_none() }) {
            return Ok(None)
        }
        Ok(Some(Self(IDispatch::try_from(&v)?)))
    }

    fn time(&self, name: &str) -> Result<LocalTime> {
        let value = self.get(name)?;
        if value.vt() != VT_DATE {return Err(E_FAIL.into())}
        let mut t = SYSTEMTIME::default();
        // VT_DATE holds an Automation date in local civil time, not UTC.
        if unsafe { VariantTimeToSystemTime(value.Anonymous.Anonymous.Anonymous.date, &mut t) } == 0 {
            return Err(E_FAIL.into())
        }
        Ok(LocalTime {wYear:t.wYear,wMonth:t.wMonth,wDay:t.wDay,wHour:t.wHour,
            wMinute:t.wMinute,wSecond:t.wSecond,..Default::default()})
    }
}

fn day(t:LocalTime) -> Date {
    Date {year:t.wYear.into(),month:t.wMonth.into(),day:t.wDay.into()}
}

fn midnight(d:Date) -> LocalTime {
    LocalTime {wYear:d.year as _,wMonth:d.month as _,wDay:d.day as _,..Default::default()}
}

fn timestamp(t:LocalTime) -> u64 {
    day(t).key() as u64 * 1_000_000 + t.wHour as u64*10000 + t.wMinute as u64*100 + t.wSecond as u64
}

enum Format {Short, MonthDay, Clock}
fn display(t:LocalTime, format:Format) -> Result<String> {
    let mut buf = [0u16;256];
    let n = buf.len() as i32;
    let dest = buf.as_mut_ptr();
    let len = unsafe {match format {
        Format::Clock => GetTimeFormatEx(null(), TIME_NOSECONDS, &t, null(), dest, n),
        Format::Short => GetDateFormatEx(null(), DATE_SHORTDATE, &t, null(), dest, n, null()),
        Format::MonthDay => GetDateFormatEx(null(), 0, &t, windows_sys::core::w!("MMM d"), dest, n, null()),
    }};
    if len <= 0 {return Err(E_FAIL.into())}
    Ok(String::from_utf16_lossy(&buf[..len as usize-1]))
}

fn boundary(d:Date) -> Result<String> {
    let t = midnight(d);
    let s = format!("{} {}",display(t,Format::Short)?,display(t,Format::Clock)?);
    Ok(s.replace('\'',"''"))
}

fn description(mut text:String) -> String {
    // Match the old UTF-16 limit without cutting through a surrogate pair.
    let mut units=0;
    for (i,c) in text.char_indices() {
        units+=c.len_utf16();
        if units>16384 {
            text.truncate(i);
            text.push_str(" [truncated]");
            break;
        }
    }
    text
}

fn event(item:&Object, start:LocalTime, selected:Date) -> Result<Event> {
    let end=item.time("End")?;
    let first=day(start);
    let ends=timestamp(end);
    let last=if ends<=timestamp(start) {first}
        else if ends%1_000_000==0 {day(end).days(-1)}
        else {day(end)};
    let md=|d|display(midnight(d),Format::MonthDay);
    let when=if bool::try_from(&item.get("AllDayEvent")?)? {
        if first==last {"All day".into()} else {format!("All day   {} - {}",md(first)?,md(last)?)}
    } else {
        let a=display(start,Format::Clock)?;
        let b=display(end,Format::Clock)?;
        if first==day(end) {format!("{a} - {b}")}
        else {format!("{} {a} - {} {b}",md(first)?,md(day(end))?)}
    };
    let mut subject=item.text("Subject")?;
    if subject.is_empty(){subject="(No subject)".into()}
    let body=(first.key()..=last.key()).contains(&selected.key()).then(|| {
        description(item.text("Body").unwrap_or_else(|_|"Outlook did not allow access to this description.".into()))
    });
    Ok(Event{id:item.text("EntryID")?,first:first.key(),last:last.key(),ends,subject,when,
        location:item.text("Location")?,body})
}

fn read(app:Object,start:Date,selected:Date,days:i32)->Result<Schedule> {
    let session=app.child("Session")?;
    let folder=session.invoke("GetDefaultFolder", DISPATCH_METHOD, Some(9i32.into()))?;
    let items=Object(IDispatch::try_from(&folder)?).child("Items")?;
    // Outlook expands recurrences only on a list sorted by ascending Start.
    items.invoke("Sort", DISPATCH_METHOD, Some("[Start]".into()))?;
    items.invoke("IncludeRecurrences", DISPATCH_PROPERTYPUT, Some(true.into()))?;
    let until=start.days(days);
    let filter=format!("[Start] < '{}' AND [End] >= '{}'",boundary(until)?,boundary(start)?);
    let restricted=items.invoke("Restrict",DISPATCH_METHOD,Some(filter.as_str().into()))?;
    let list=Object(IDispatch::try_from(&restricted)?);
    let mut schedule=Schedule::default();
    let mut current=list.item("GetFirst")?;
    while let Some(item)=current {
        let time=item.time("Start")?;
        if day(time).key()>=until.key(){break}
        if schedule.events.len()==LIMIT {schedule.more=true;break}
        schedule.events.push(event(&item,time,selected)?);
        current=list.item("GetNext")?;
    }
    Ok(schedule)
}

fn parse(s:&str)->Option<Date>{
    let k=s.parse::<i32>().ok()?;
    let d=Date{year:k/10000,month:k/100%100,day:k%100};
    ((1601..=9999).contains(&d.year) && (1..=12).contains(&d.month) && (1..=d.length()).contains(&d.day)).then_some(d)
}

fn run(start:Date,selected:Date,days:i32)->std::result::Result<(),i32>{
    let mut active=None;
    // GetActiveObject only consults the Running Object Table. Never activate
    // Outlook, start a session, write to a folder or call Quit.
    unsafe { GetActiveObject(&OUTLOOK,None,&mut active) }.map_err(|_|2)?;
    let app=Object(active.ok_or(2)?.cast().map_err(|_|3)?);
    let schedule=read(app,start,selected,days).map_err(|_|3)?;
    let bytes=serde_json::to_vec(&schedule).map_err(|_|3)?;
    if bytes.len()>40*1024*1024 {return Err(3)}
    io::stdout().lock().write_all(&bytes).map_err(|_|3)
}

pub(crate) fn worker()->i32{
    let args:Vec<_>=std::env::args_os().skip(2).collect();
    if args.len()!=3 || io::stdout().is_terminal(){return 3}
    let Some(start)=args[0].to_str().and_then(parse) else{return 3};
    let Some(selected)=args[1].to_str().and_then(parse) else{return 3};
    let days=match args[2].to_str(){Some("1")=>1,Some("42")=>42,_=>return 3};
    if unsafe{CoInitializeEx(None,COINIT_APARTMENTTHREADED)}.is_err(){return 3}
    let code=run(start,selected,days).err().unwrap_or(0);
    unsafe{CoUninitialize()};
    code
}

#[cfg(test)]
mod tests;
