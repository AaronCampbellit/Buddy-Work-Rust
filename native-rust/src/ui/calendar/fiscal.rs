use super::Date;

fn parse(value:&str)->Option<Date>{
    let mut parts=value.trim().split('-');
    let year=parts.next()?;
    let month=parts.next()?;
    let day=parts.next()?;
    if parts.next().is_some() || year.len()!=4 || month.len()!=2 || day.len()!=2 ||
        !year.bytes().chain(month.bytes()).chain(day.bytes()).all(|b|b.is_ascii_digit()){return None}
    let date=Date{year:year.parse().ok()?,month:month.parse().ok()?,day:day.parse().ok()?};
    ((1602..=9998).contains(&date.year) && (1..=12).contains(&date.month)
        && (1..=date.length()).contains(&date.day)).then_some(date)
}

pub(crate) fn picker_date(value:&str)->Option<(u16,u16,u16)>{
    parse(value).map(|d|(d.year as u16,d.month as u16,d.day as u16))
}

// Each edit changes only one key. A partial pair (including a saved MM-DD
// from an older build) stays inactive until both full dates are supplied.
pub(crate) fn validate_date(value:&str,other:&str,editing_start:bool)->Result<(),String>{
    if value.is_empty(){return Ok(())}
    let date=parse(value).ok_or("Enter a full date in YYYY-MM-DD format.")?;
    if let Some(other)=parse(other){
        let (start,end)=if editing_start{(date,other)}else{(other,date)};
        if start.key()>=end.key(){
            return Err("The fiscal end must be after the start. Clear the other date first to move the whole range.".into())
        }
    }
    Ok(())
}

#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) struct Fiscal{pub start:Date,pub end:Date}

#[derive(Clone,Copy)]
pub(super) struct Period{pub month:Date,pub first:Date,pub last:Date}
impl Period{
    pub fn civil(month:Date)->Self{
        Self{month,first:Date{day:1,..month},last:Date{day:month.length(),..month}}
    }
    pub fn contains(self,d:Date)->bool{(self.first.key()..=self.last.key()).contains(&d.key())}
    pub fn day(self,index:i32)->Option<Date>{
        let d=self.first.monday().days(index);
        self.contains(d).then_some(d)
    }
}

impl Fiscal{
    pub fn new(start:&str,end:&str)->Option<Self>{
        let (start,end)=(parse(start)?,parse(end)?);
        (start.key()<end.key()).then_some(Self{start,end})
    }
    pub fn contains(self,d:Date)->bool{(self.start.key()..=self.end.key()).contains(&d.key())}
    pub fn boundary(self,d:Date)->Option<&'static str>{
        if d==self.start{Some("FY start")}else if d==self.end{Some("FY end")}else{None}
    }
    // Count local Monday rows from the first included date. Partial weeks
    // count once, and neither New Year's Day nor daylight saving restarts them.
    pub fn week(self,d:Date)->Option<i32>{
        self.contains(d).then(||1+(d.ordinal()-self.start.monday().ordinal())/7)
    }
    pub fn row_week(self,monday:Date)->Option<i32>{
        if monday.key()<self.start.key() && monday.days(6).key()>=self.start.key(){Some(1)}
        else{self.week(monday)}
    }
    pub fn weeks(self)->i32{self.week(self.end).unwrap()}
    pub fn full_weeks(self)->bool{
        self.start.weekday()==0 && self.end.weekday()==6 && matches!(self.weeks(),52|53)
    }
    pub fn has_year_grid(self)->bool{
        self.full_weeks() || self.start.months(11).key()/100==self.end.key()/100
    }
    pub fn period(self,i:usize)->Period{
        if !self.full_weeks(){return Period::civil(self.start.months(i as i32))}
        // 4-4-5 quarters. The supplied 53-week calendar adds its extra
        // week to the first period, leaving the remaining quarters intact.
        let offset=|n:usize|13*(n/3) as i32+4*(n%3) as i32+if n>0{self.weeks()-52}else{0};
        let first=self.start.days(offset(i)*7);
        let last=self.start.days(offset(i+1)*7-1);
        Period{month:first.days(14),first,last}
    }
    pub fn caption(self)->String{
        let short=|day:Date|format!("{} {}, {}",&day.name()[..3],day.day,day.year);
        format!("FY {}    {} – {}    ·    {} weeks",self.end.year,short(self.start),short(self.end),self.weeks())
    }
}

#[test]
fn independent_full_dates(){
    assert!(validate_date("2028-02-29","",true).is_ok());
    assert!(validate_date("2027-02-29","",true).is_err());
    assert!(validate_date("2027-10-31","2026-10-26",false).is_ok());
    assert!(validate_date("2027-10-31","2026-10-26",true).is_err());
    assert!(validate_date("","2026-10-26",false).is_ok());
    assert!(Fiscal::new("10-26","10-25").is_none());
    assert!(Fiscal::new("2026-10-26","").is_none());
    let short=Fiscal::new("2026-10-26","2027-10-24").unwrap();
    assert_eq!(short.weeks(),52);
    assert_eq!(short.period(11).last,short.end);
    let mid=Fiscal::new("2026-07-01","2027-06-30").unwrap();
    assert_eq!(mid.week(mid.start.days(-1)),None);
    assert_eq!(mid.row_week(mid.start.monday()),Some(1));
    assert_eq!(mid.week(mid.start.days(5)),Some(2));
    assert_eq!(mid.period(11).last,mid.end);
}

#[test]
fn fiscal_2027_matches_the_week_rows_and_periods(){
    let fy=Fiscal::new("2026-10-26","2027-10-31").unwrap();
    assert_eq!(fy.weeks(),53);
    let mut next=fy.start;
    let weeks=[1,6,10,15,19,23,28,32,36,41,45,49];
    for (i,week) in weeks.into_iter().enumerate(){
        let period=fy.period(i);
        assert_eq!(period.first,next);
        assert_eq!(period.month.month,(i as i32+10)%12+1);
        assert_eq!(fy.week(period.first),Some(week));
        assert_eq!(period.first.weekday(),0);
        assert_eq!(period.last.weekday(),6);
        next=period.last.days(1);
    }
    assert_eq!(next,fy.end.days(1));
    assert_eq!(fy.week(fy.start.days(-1)),None);
    assert_eq!(fy.week(next),None);
    for (value,week) in [("2026-10-26",1),("2026-11-01",1),("2026-12-23",9),
        ("2027-01-01",10),("2027-05-03",28),("2027-08-02",41),("2027-10-31",53)]{
        assert_eq!(fy.week(parse(value).unwrap()),Some(week));
    }
}
