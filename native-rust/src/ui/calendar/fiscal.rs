use super::Date;

// The boundaries describe one recurring year. Editing either end keeps the
// other adjacent, including a February end that moves with leap years.
fn parse(value:&str)->Option<Date>{
    let (m,d)=value.trim().split_once(['-','/'])?;
    if m.len()>2 || d.len()>2 || !m.bytes().chain(d.bytes()).all(|b|b.is_ascii_digit()){return None}
    let date=Date{year:2000,month:m.parse().ok()?,day:d.parse().ok()?};
    ((1..=12).contains(&date.month) && (1..=date.length()).contains(&date.day)).then_some(date)
}
pub(crate) fn fiscal_dates(key:&str,value:&str)->Result<(String,String),String>{
    if value.trim().is_empty(){return Ok(Default::default())}
    let mut date=parse(value).ok_or("Enter a valid month and day in MM-DD format.")?;
    if date.month==2 && date.day==29{
        if key=="fiscalStart"{return Err("Choose a start date that occurs every year.".into())}
        date.day=28;
    }
    date.year=2001;
    let start=if key=="fiscalStart"{date}else{date.days(1)};
    let fmt=|d:Date|format!("{:02}-{:02}",d.month,d.day);
    Ok((fmt(start),fmt(start.days(-1))))
}

#[derive(Clone,Copy)]
pub(super) struct Fiscal{month:i32,day:i32}
impl Fiscal{
    pub fn new(start:&str,end:&str)->Option<Self>{
        let date=parse(start)?;
        if fiscal_dates("fiscalStart",start).ok()?.1!=end{return None}
        Some(Self{month:date.month,day:date.day})
    }
    pub fn start(self,d:Date)->Date{
        let start=Date{year:d.year,month:self.month,day:self.day};
        if start.key()>d.key(){start.months(-12)}else{start}
    }
    pub fn boundary(self,d:Date)->Option<&'static str>{
        if self.start(d)==d{Some("FY start")}
        else if self.start(d.days(1))==d.days(1){Some("FY end")}
        else{None}
    }
    pub fn caption(self,d:Date)->String{
        let start=self.start(d);
        let end=start.months(12).days(-1);
        let short=|day:Date|format!("{} {}, {}",&day.name()[..3],day.day,day.year);
        format!("FY {}    {} – {}",end.year,short(start),short(end))
    }
}

#[test]
fn recurring_fiscal_year_rolls_over_on_the_selected_day(){
    assert_eq!(fiscal_dates("fiscalEnd","6/30").unwrap(),("07-01".into(),"06-30".into()));
    assert_eq!(fiscal_dates("fiscalStart","01-01").unwrap().1,"12-31");
    assert!(fiscal_dates("fiscalStart","02-29").is_err());
    assert!(fiscal_dates("fiscalEnd","04-31").is_err());
    assert_eq!(fiscal_dates("fiscalEnd","").unwrap(),Default::default());
    let fy=Fiscal::new("07-01","06-30").unwrap();
    let june=Date{year:2026,month:6,day:30};
    assert_eq!(fy.start(june).key(),20250701);
    assert_eq!(fy.boundary(june),Some("FY end"));
    assert_eq!(fy.boundary(june.days(1)),Some("FY start"));
    assert_eq!(fy.caption(june.days(1)),"FY 2027    Jul 1, 2026 – Jun 30, 2027");
    let leap=Fiscal::new("03-01","02-28").unwrap();
    assert_eq!(leap.boundary(Date{year:2028,month:2,day:29}),Some("FY end"));
}
