//! Prepare one read-only image of the pinned note using Buddy's own native
//! controls. The worker owns its hidden HWND, COM apartment, and GDI objects.
use super::*;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver}, Arc};

struct Job {
    canceled:Arc<AtomicBool>,
    result:Receiver<Option<Vec<u32>>>,
}
impl Drop for Job{
    fn drop(&mut self){self.canceled.store(true,Ordering::Release);}
}

#[derive(Default)]
struct Preview{
    key:Option<u64>,
    job:Option<Job>,
    pixels:Option<Vec<u32>>,
    image:Option<motion_surface::Surface>,
    closing:Option<(std::rc::Rc<WorkspaceBitmap>,EditorView)>,
    showing:bool,
}
thread_local!{static PREVIEW:RefCell<Preview>=RefCell::new(Preview::default());}
pub(super) fn clear(){PREVIEW.with(|s|{
    let mut state=s.borrow_mut();
    if let Some(pixels)=state.pixels.as_mut(){pixels.fill(0);}
    *state=Preview::default();
});}
pub(super) fn active()->bool{PREVIEW.with(|s|s.borrow().showing)}
// Releasing the on-screen preview is separate from invalidating its pixels.
// A later open validates the document, palette, HWND and DPI fingerprint.
pub(super) fn dismiss(){PREVIEW.with(|s|s.borrow_mut().showing=false);}

fn dimensions(ui:&Ui)->Option<(i32,i32)>{
    let mut r=RECT::default();
    if unsafe{GetClientRect(ui.hwnd.0,&mut r)}==0 || r.right<=0 || r.bottom<=0{return None}
    // A single bitmap stays below 12 MiB even on scaled multi-monitor setups.
    (r.right.checked_mul(r.bottom)?<=3*1024*1024).then_some((r.right,r.bottom))
}

fn fingerprint(ui:&Ui,id:&str,width:i32,height:i32)->u64{
    let frame=island::frame();let body=frame.expanded_body;
    let mut key=DefaultHasher::new();
    (ui.hwnd.0 as usize,&ui.profile,id,width,height,body.left,body.right,body.bottom,ui.zoom,ui.appearance,shell::dpi(ui.hwnd.0)).hash(&mut key);
    ui.records.preview_revision().hash(&mut key);
    key.finish()
}

fn preview_records(ui:&Ui,id:&str)->storage::Records{
    let mut records=storage::Records::new();
    for name in ["settings".to_owned(),inline_images::offset_key(id),inline_images::format_key(id)]{
        if let Some(rows)=ui.records.get(&name){records.insert(name,rows.clone());}
    }
    let rows=ui.records["notes"].iter().filter(|r|r.len()>=7).map(|row|{
        if row[0]==id{return row.clone()}
        // Other notes only contribute their title and sidebar excerpt.
        vec![row[0].clone(),row[1].clone(),row[2].chars().take(160).collect(),
            row[3].clone(),row[4].clone(),row[5].clone(),row[6].clone()]
    }).collect();
    records.insert("notes".into(),rows);records
}

impl Preview{
    fn poll(&mut self){
        if let Some(job)=&self.job{
            match job.result.try_recv(){
                Ok(pixels)=>{self.pixels=pixels;self.job=None;}
                Err(mpsc::TryRecvError::Disconnected)=>self.job=None,
                Err(mpsc::TryRecvError::Empty)=>{}
            }
        }
    }
}

// The private host handles only owner painting. It never opens a tray icon,
// registers hotkeys, listens to the clipboard, persists records or starts devices.
unsafe extern "system" fn preview_proc(hwnd:HWND,msg:u32,wp:usize,lp:isize)->isize{
    match msg{
        WM_DRAWITEM if read_ui(|u|u.draw_item(lp))==Some(true)=>1,
        WM_CTLCOLORSTATIC|WM_CTLCOLORBTN|WM_CTLCOLORLISTBOX|WM_CTLCOLOREDIT=>{
            let brush=ui::control_brush(hwnd,msg,wp as _,lp as _);
            if brush!=0{brush}else{DefWindowProcW(hwnd,msg,wp,lp)}
        }
        WM_ERASEBKGND=>1,
        _=>DefWindowProcW(hwnd,msg,wp,lp),
    }
}

struct Render{
    layout:island::Layout,
    profile:PathBuf,
    records:storage::Records,
    id:String,
    width:i32,
    height:i32,
    zoom:i32,
}
impl Render {
    unsafe fn run(self,canceled:&AtomicBool)->Option<Vec<u32>>{
        if canceled.load(Ordering::Acquire){return None}
        let com=CoInitializeEx(null(),COINIT_APARTMENTTHREADED as u32);
        if com<0{return None}
        let name=wide("BuddyPinnedNotePreview");
        let instance=GetModuleHandleW(null());
        let class=WNDCLASSW{lpfnWndProc:Some(preview_proc),hInstance:instance,lpszClassName:name.as_ptr(),..Default::default()};
        RegisterClassW(&class);
        // A hidden window on the same monitor uses the island's real DPI.
        let host=self.layout.host;
        let hwnd=CreateWindowExW(WS_EX_TOOLWINDOW|WS_EX_NOACTIVATE,name.as_ptr(),null(),WS_POPUP|WS_CLIPCHILDREN,
            host.left,host.top,self.width,self.height,null_mut(),null_mut(),instance,null());
        let image=if hwnd.is_null(){None}else{
            let image=(||{
                island::configure(self.layout,true);island::request(true,true);
                let mut preview=Ui::from_records(TypedWindow(hwnd),self.profile,true,self.records,None).ok()?;
                // Skip the normal workspace-leave hooks for this passive host.
                preview.page="notes";preview.expanded=true;preview.zoom=self.zoom;
                preview.active_note=Some(self.id);
                preview.apply_appearance();
                preview.navigate("notes");
                WINDOW.with(|slot|*slot.borrow_mut()=Some(preview));
                if canceled.load(Ordering::Acquire) || read_ui(|u|u.images.contents().is_ok())!=Some(true){return None}
                motion_surface::Surface::snapshot(hwnd,self.width,self.height)
            })();
            DestroyWindow(hwnd);
            WINDOW.with(|slot|{slot.borrow_mut().take();});
            image
        };
        CoUninitialize();image
    }
}

pub(super) fn warm(ui:&Ui,id:&str){
    let Some((width,height))=dimensions(ui)else{clear();return};
    let key=fingerprint(ui,id,width,height);
    PREVIEW.with(|slot|{
        let mut state=slot.borrow_mut();
        state.poll();
        if state.key==Some(key) && closing_view_matches(ui,id,&state){return}
        if let Some(job)=&state.job{
            // Coalesce changes while an obsolete worker releases its HWNDs.
            job.canceled.store(true,Ordering::Release);state.key=None;return
        }
        *state=Preview::default();
        let Some(layout)=island::current_layout()else{return};
        if !ui.records.get("notes").is_some_and(|rows|rows.iter().any(|r|r.len()>=7 && r[0]==id)){return}
        let render=Render{layout,profile:ui.profile.clone(),records:preview_records(ui,id),id:id.to_owned(),width,height,zoom:ui.zoom};
        let (send,result)=mpsc::sync_channel(1);let canceled=Arc::new(AtomicBool::new(false));
        let stop=canceled.clone();
        if std::thread::Builder::new().name("Buddy pinned note preview".into()).spawn(move||{
            let pixels=unsafe{render.run(&stop)};
            if !stop.load(Ordering::Acquire){let _=send.send(pixels);}
        }).is_ok(){state.key=Some(key);state.job=Some(Job{canceled,result});}
    });
}

#[derive(PartialEq)]
struct EditorView{scroll: (i32,i32),selection:(u32,u32)}
fn current_view(ui:&Ui,id:&str)->Option<EditorView>{
    if ui.page!="notes" || ui.active_note.as_deref()!=Some(id) || ui.dirty_note || ui.new_note || !ui.search.is_empty(){return None}
    let row=core::widget_note(ui)?;
    if row.first().map(String::as_str)!=Some(id) || ui.input()!=row[1] || !inline_images::saved_note_is_loaded(ui,row){return None}
    let mut scroll=POINT::default();let mut from=0u32;let mut to=0u32;
    unsafe{
        SendMessageW(ui.images.editor,windows::Win32::UI::Controls::RichEdit::EM_GETSCROLLPOS,0,&mut scroll as *mut _ as _);
        SendMessageW(ui.images.editor,0xb0,&mut from as *mut _ as usize,&mut to as *mut _ as isize); // EM_GETSEL
    }
    Some(EditorView{scroll:(scroll.x,scroll.y),selection:(from,to)})
}
fn closing_view_matches(ui:&Ui,id:&str,state:&Preview)->bool{
    state.closing.as_ref().is_none_or(|(_,view)|current_view(ui,id).as_ref()==Some(view))
}
pub(super) fn can_cover_live_note(ui:&Ui)->bool{
    let id=core::setting(ui,"noteWidget","");
    let key=dimensions(ui).map(|(w,h)|fingerprint(ui,id,w,h));
    PREVIEW.with(|slot|{let state=slot.borrow();state.closing.is_some() && key==state.key && closing_view_matches(ui,id,&state)})
}

// Closing already captures the real workspace for its fade. When it shows the
// saved pinned document, retain that same bitmap so a quick reopen after an
// edit never waits for an independent worker to reconstruct the OLE editor.
pub(super) fn remember_closing(ui:&Ui,bitmap:&std::rc::Rc<WorkspaceBitmap>){
    if ui.locked || ui.paused || ui.suppressed || ui.hidden_until.is_some() || ui.dirty_note || ui.new_note
        || !ui.search.is_empty() || core::setting(ui,"widgets","on")!="on"{return}
    let Some(row)=core::widget_note(ui)else{return};
    let Some(view)=current_view(ui,&row[0])else{return};
    let Some((width,height))=dimensions(ui)else{return};
    if (width,height)!=(bitmap.width,bitmap.height){return}
    let key=fingerprint(ui,&row[0],width,height);
    PREVIEW.with(|slot|*slot.borrow_mut()=Preview{key:Some(key),closing:Some((bitmap.clone(),view)),..Preview::default()});
}

pub(super) fn validate(ui:&Ui){
    if PREVIEW.with(|s|s.borrow().key.is_none()){return}
    let id=core::setting(ui,"noteWidget","");
    let key=dimensions(ui).map(|(w,h)|fingerprint(ui,id,w,h));
    if key.is_none() || !PREVIEW.with(|s|s.borrow().key==key){clear();}
}

pub(super) fn activate(ui:&Ui,id:&str)->bool{
    let Some((width,height))=dimensions(ui)else{clear();return false};
    let expected=fingerprint(ui,id,width,height);
    PREVIEW.with(|slot|{
        let mut state=slot.borrow_mut();state.poll();
        if Some(expected)!=state.key || !closing_view_matches(ui,id,&state){*state=Preview::default();return false}
        if let Some(pixels)=state.pixels.take(){
            state.image=unsafe{motion_surface::Surface::from_pixels(width,height,&pixels)};
        }
        state.showing=state.image.is_some() || state.closing.is_some();
        state.showing
    })
}
pub(super) unsafe fn paint(dc:HDC,frame:&island::Frame,alpha:u8)->bool{
    PREVIEW.with(|s|{
        let state=s.borrow();
        if !state.showing{return false}
        if let Some((image,_))=&state.closing{
            image.blend(dc,frame.visible_workspace(island::scale_and_limit().0),alpha,frame.workspace_offset());true
        }else if let Some(image)=&state.image{image.blend(dc,frame,alpha);true}else{false}
    })
}


#[cfg(test)]
pub(crate) fn fixture_colors()->usize{
    PREVIEW.with(|s|s.borrow().image.as_ref().map_or(0,|image|unsafe{image.fixture_colors()}))
}
