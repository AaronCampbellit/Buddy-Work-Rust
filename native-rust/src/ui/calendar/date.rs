// Civil dates are local to the Outlook profile. A day need not be 24 hours.
use windows_sys::Win32::{Foundation::SYSTEMTIME,System::SystemInformation::GetLocalTime};

pub(super) const WEEKDAYS:[&str;7]=["Mon","Tue","Wed","Thu","Fri","Sat","Sun"];
pub(super) const MONTHS:[&str;12]=["January","February","March","April","May","June",
    "July","August","September","October","November","December"];

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) struct Date {pub year:i32,pub month:i32,pub day:i32}
impl Default for Date{
    fn default()->Self{
        Self::now().0
    }
}
impl Date{
    pub fn now()->(Self,u64){
        let mut t=SYSTEMTIME::default();
        unsafe{GetLocalTime(&mut t);}
        let date=Self{year:t.wYear.into(),month:t.wMonth.into(),day:t.wDay.into()};
        (date,date.key() as u64*1000000+t.wHour as u64*10000+t.wMinute as u64*100+t.wSecond as u64)
    }
}
impl Date{
    pub fn key(self)->i32{self.year*10000+self.month*100+self.day}
    pub fn name(self)->&'static str{MONTHS[self.month as usize-1]}
    pub fn caption(self)->String{format!("{} {}, {}",self.name(),self.day,self.year)}
    pub fn length(self)->i32{
        match self.month{
            2 if self.year%4==0 && (self.year%100!=0 || self.year%400==0)=>29,
            2=>28,4|6|9|11=>30,_=>31
        }
    }
    pub fn months(self,n:i32)->Self{
        let m=self.month-1+n;
        let mut result=Self{year:self.year+m.div_euclid(12),month:m.rem_euclid(12)+1,day:self.day};
        result.day=result.day.min(result.length());
        result
    }
    pub fn days(mut self,n:i32)->Self{
        self.day+=n;
        while self.day<1{
            self=self.months(-1);
            self.day+=self.length();
        }
        while self.day>self.length(){
            let day=self.day-self.length();
            self=self.months(1);
            self.day=day;
        }
        self
    }
    // January 1, year 1 was a Monday in the proleptic Gregorian calendar.
    pub fn ordinal(self)->i32{
        let y=self.year-1;
        let before=(1..self.month).map(|month|Self{month,..self}.length()).sum::<i32>();
        365*y+y/4-y/100+y/400+before+self.day-1
    }
    pub fn weekday(self)->i32{self.ordinal()%7}
    pub fn iso_week(self)->i32{
        let thursday=self.days(3-self.weekday());
        let january=Self{year:thursday.year,month:1,day:1};
        1+(thursday.ordinal()-january.ordinal())/7
    }
    pub fn monday(self)->Self{self.days(-self.weekday())}
    pub fn grid_start(self)->Self{Self{day:1,..self}.monday()}
}
#[test]
fn civil_dates_and_month_grids(){
    let leap=Date{year:2024,month:2,day:29};
    assert_eq!(leap.weekday(),3);
    assert_eq!(Date{year:2027,month:1,day:1}.iso_week(),53);
    assert_eq!(Date{year:2027,month:1,day:4}.iso_week(),1);
    assert_eq!(leap.months(12).key(),20250228);
    assert_eq!(leap.days(1).key(),20240301);
    assert_eq!(leap.grid_start().key(),20240129);
    assert_eq!(leap.days(-60).key(),20231231);
    assert_eq!(leap.days(-60).days(60),leap);
    assert_eq!(Date{year:2100,month:3,day:1}.days(-1).key(),21000228);
    assert_eq!(Date{year:2026,month:12,day:31}.monday().days(6).key(),20270103);
}
