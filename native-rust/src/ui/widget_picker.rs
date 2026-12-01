// The Win32 combo still owns its dropdown, focus, scrolling, cancellation and selection.
// Its owner-drawn no-data list asks Buddy for labels as they're needed.
use super::wide;
use windows_sys::Win32::Foundation::HWND;
use std::{cell::{Cell,RefCell},ptr::{null,null_mut},sync::{Arc,RwLock},time::{Duration,Instant}};
use windows::core::{implement,BOOL,BSTR,GUID};
use windows::Win32::{Foundation::HWND as Window,System::{Com::{CoCreateInstance,CLSCTX_INPROC_SERVER},Variant::VARIANT},UI::Accessibility::{IAccPropServer,IAccPropServer_Impl,IAccPropServices,CAccPropServices,ANNO_CONTAINER,PROPID_ACC_NAME}};
use windows_sys::Win32::{System::Threading::GetCurrentThreadId,UI::{Controls::{GetComboBoxInfo,COMBOBOXINFO},Shell::{SetWindowSubclass,RemoveWindowSubclass,DefSubclassProc},WindowsAndMessaging::*}};

type Rows=Arc<RwLock<Vec<String>>>;
fn row(labels:&[String],index:usize)->Option<&str>{if index==0{Some("Off")}else{labels.get(index-1).map(String::as_str)}}

#[implement(IAccPropServer)]
struct RowNames{services:IAccPropServices,rows:Rows}

impl IAccPropServer_Impl for RowNames_Impl{
    fn GetPropValue(&self,identity:*const u8,length:u32,prop:&GUID,value:*mut VARIANT,has:*mut BOOL)->windows::core::Result<()>{
        unsafe{
            if has.is_null() || value.is_null(){return Err(windows::Win32::Foundation::E_POINTER.into())}
            *has=BOOL(0);value.write(VARIANT::default());
            if *prop!=PROPID_ACC_NAME || identity.is_null(){return Ok(())}
            let mut window=Window::default();let mut object=0;let mut child=0;
            self.services.DecomposeHwndIdentityString(std::slice::from_raw_parts(identity,length as usize),&mut window,&mut object,&mut child)?;
            if object==OBJID_CLIENT as u32 && child>0{
                if let Ok(labels)=self.rows.read(){
                    if let Some(label)=row(&labels,(child-1)as usize){
                        value.write(VARIANT::from(BSTR::from(label)));*has=BOOL(1);
                    }
                }
            }
        }Ok(())
    }
}

pub(super) struct Picker{combo:HWND,list:HWND,annotated:Cell<bool>,rows:Rows,services:IAccPropServices,surrogate:Cell<Option<u16>>,typed:RefCell<(String,Option<Instant>)>}

unsafe extern "system" fn prepare_list(code:i32,wp:usize,lp:isize)->isize{
    if code==HCBT_CREATEWND as i32 && lp!=0{
        let hwnd=wp as HWND;let mut class=[0u16;16];let len=GetClassNameW(hwnd,class.as_mut_ptr(),class.len()as i32);
        if len==9 && class[..9].iter().zip(b"combolbox").all(|(&a,&b)|a|32==u16::from(b)){
            let create=(*(lp as *mut CBT_CREATEWNDW)).lpcs;
            let style=((*create).style & !LBS_HASSTRINGS)|LBS_NODATA|LBS_OWNERDRAWFIXED;
            (*create).style=style;SetWindowLongW(hwnd,GWL_STYLE,style);
        }
    }
    CallNextHookEx(null_mut(),code,wp,lp)
}

impl Picker{
    pub(super) unsafe fn create(parent:HWND,id:u16,name:&str,style:u32)->Option<(HWND,Box<Self>)>{
        let services:IAccPropServices=CoCreateInstance(&CAccPropServices,None,CLSCTX_INPROC_SERVER).ok()?;
        let hook=SetWindowsHookExW(WH_CBT,Some(prepare_list),null_mut(),GetCurrentThreadId());if hook.is_null(){return None}
        let hwnd=CreateWindowExW(0,windows_sys::w!("COMBOBOX"),wide(name).as_ptr(),WS_CHILD|style,0,0,0,0,parent,id as usize as _,null_mut(),null());
        UnhookWindowsHookEx(hook);
        let mut info=COMBOBOXINFO{cbSize:std::mem::size_of::<COMBOBOXINFO>()as _,..Default::default()};
        if hwnd.is_null(){return None}
        if GetComboBoxInfo(hwnd,&mut info)==0 || SendMessageW(info.hwndList,LB_SETCOUNT,1,0)<0{DestroyWindow(hwnd);return None}
        let rows=Rows::default();
        let names:IAccPropServer=RowNames{services:services.clone(),rows:rows.clone()}.into();
        if services.SetHwndPropServer(Window(info.hwndList),OBJID_CLIENT as _,0,&[PROPID_ACC_NAME],&names,ANNO_CONTAINER).is_err(){
            DestroyWindow(hwnd);return None
        }
        let picker=Box::new(Self{combo:hwnd,list:info.hwndList,annotated:Cell::new(true),rows,services,surrogate:Default::default(),typed:Default::default()});
        if SetWindowSubclass(hwnd,Some(picker_proc),41,&*picker as *const Self as usize)==0{drop(picker);DestroyWindow(hwnd);return None}
        Some((hwnd,picker))
    }
    unsafe fn clear_annotation(&self){
        if self.annotated.replace(false){let _=self.services.ClearHwndProps(Window(self.list),OBJID_CLIENT as _,0,&[PROPID_ACC_NAME]);}
    }
    pub(super) unsafe fn update(&self,labels:Vec<String>){
        let count=labels.len()+1;
        if let Ok(mut current)=self.rows.write(){if *current==labels{return}*current=labels;}
        SendMessageW(self.list,LB_SETCOUNT,count,0);
    }
    fn find(&self,from:isize,prefix:&str,exact:bool)->isize{
        let Ok(labels)=self.rows.read()else{return -1};
        let count=labels.len()+1;let start=(from+1).max(0)as usize%count;
        let needle=prefix.to_lowercase();
        (0..count).map(|n|(n+start)%count).find(|&n|{
            let value=row(&labels,n).unwrap_or_default().to_lowercase();
            if exact{value==needle}else{value.starts_with(&needle)}
        }).map_or(-1,|n|n as isize)
    }
}
impl Drop for Picker{
    fn drop(&mut self){unsafe{self.clear_annotation();if IsWindow(self.combo)!=0{RemoveWindowSubclass(self.combo,Some(picker_proc),41);}}}
}

unsafe fn copy_text(value:&str,dst:*mut u16,limit:usize)->isize{
    if dst.is_null() || limit==0{return 0}
    let mut count=0;
    for c in value.encode_utf16().filter(|&c|c!=0).take(limit-1){dst.add(count).write(c);count+=1;}
    dst.add(count).write(0);count as isize
}
unsafe extern "system" fn picker_proc(h:HWND,msg:u32,wp:usize,lp:isize,sub:usize,data:usize)->isize{
    let p=&*(data as *const Picker);
    match msg{
        CB_GETLBTEXTLEN|CB_GETLBTEXT|WM_GETTEXT|WM_GETTEXTLENGTH=>{
            let selected=matches!(msg,WM_GETTEXT|WM_GETTEXTLENGTH);
            let n=if selected{SendMessageW(h,CB_GETCURSEL,0,0)as usize}else{wp};
            let Ok(labels)=p.rows.read()else{return -1};let Some(label)=row(&labels,n)else{
                if msg==WM_GETTEXT && wp>0 && lp!=0{(lp as *mut u16).write(0);}
                return if selected{0}else{-1}
            };
            if msg==CB_GETLBTEXTLEN || msg==WM_GETTEXTLENGTH{return label.encode_utf16().filter(|&c|c!=0).count() as isize}
            return copy_text(label,lp as _,if selected{wp}else{usize::MAX})
        }
        CB_FINDSTRING|CB_FINDSTRINGEXACT|CB_SELECTSTRING if lp!=0=>{
            let needle=windows::core::PCWSTR(lp as _).to_string().unwrap_or_default();
            let n=p.find(wp as isize,&needle,msg==CB_FINDSTRINGEXACT);
            if n>=0 && msg==CB_SELECTSTRING{SendMessageW(h,CB_SETCURSEL,n as _,0);}
            return n
        }
        WM_CHAR if wp>=32 && wp<=u16::MAX as usize=>{
            let unit=wp as u16;
            if (0xd800..=0xdbff).contains(&unit){p.surrogate.set(Some(unit));return 0}
            let scalar=if let Some(high)=p.surrogate.take(){
                if (0xdc00..=0xdfff).contains(&unit){0x10000+(((high as u32)-0xd800)<<10)+(unit as u32-0xdc00)}else{unit as u32}
            }else{unit as u32};
            if let Some(ch)=char::from_u32(scalar){
                let mut typed=p.typed.borrow_mut();let now=Instant::now();
                let repeat=typed.1.is_some_and(|last|now.duration_since(last)<Duration::from_millis(900));
                if !repeat || typed.0.chars().all(|c|c==ch){typed.0.clear();}
                typed.0.push(ch);typed.1=Some(now);
                let current=SendMessageW(h,CB_GETCURSEL,0,0);let from=if typed.0.chars().count()==1{current}else{current-1};
                let next=p.find(from,&typed.0,false);drop(typed);
                if next>=0 && next!=current{
                    SendMessageW(h,CB_SETCURSEL,next as _,0);
                    SendMessageW(GetParent(h),WM_COMMAND,GetDlgCtrlID(h)as usize|((CBN_SELCHANGE as usize)<<16),h as _);
                }
            }return 0
        }
        WM_KILLFOCUS=>{p.surrogate.set(None);*p.typed.borrow_mut()=Default::default();}
        WM_DESTROY=>p.clear_annotation(),
        WM_NCDESTROY=>{RemoveWindowSubclass(h,Some(picker_proc),sub);}
        _=>{}
    }
    DefSubclassProc(h,msg,wp,lp)
}
