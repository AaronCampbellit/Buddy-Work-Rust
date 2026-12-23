//! Shortcut editor and interactions for the combined Quick Access shelf.
use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_CONTROL};

#[derive(Default)]
pub(super) struct Shelf {
    pub(super) editing: Cell<Option<usize>>,
    pub(super) problem: RefCell<String>,
    press: Cell<Option<(i32,i32)>>,
    drag: Cell<Option<usize>>,
    pub(super) destination: Cell<Option<usize>>,
    pub(super) drop: Cell<Option<(usize,usize)>>,
}

impl State {
    pub(super) fn start_form(&self, app: bool, path: bool, card: Option<&Card>) {
        self.suppress.set(true);
        self.form.set(true);
        self.app.set(app);
        self.typed_path.set(path);
        self.quick.editing.set(card.map(|c| c.index));
        self.quick.problem.borrow_mut().clear();
        label(self.hwnd(TARGET), card.map_or("", |c| &c.meta));
        label(self.hwnd(NAME), card.map_or("", |c| &c.title));
        self.set_cue(TARGET, if path {r"C:\Path\File"} else if app {r"C:\Program Files\App\App.exe"} else {"example.com or https://…"});
        self.set_cue(NAME, if app {"Use the app name"} else {"Use the website name"});
        changed_text(self.hwnd(CHOOSE), if app {"Browse"} else {"Paste"});
        changed_text(self.hwnd(ADD), if path {"Add path"} else if card.is_some() {"Save changes"} else if app {"Pin app"} else {"Pin link"});
        self.suppress.set(false);
        self.layout();
        crate::shell::focus(self.hwnd(if app && card.is_none() {CHOOSE} else {TARGET}));
    }

    pub(super) fn form_width(&self, w:i32) -> i32 {
        if w>=550 && !self.typed_path.get() { w-(w/3).min(280)-20 } else { w-8 }
    }

    pub(super) fn layout_form(&self, w:i32, h:i32) {
        show(self.grid.get(),false);
        let path=self.typed_path.get();
        for id in QUERY..=CANCEL {
            if matches!(id,TARGET|ADD|CANCEL) || (!path && matches!(id,CHOOSE|NAME)) {continue}
            let hwnd=self.hwnd(id);
            if !hwnd.is_null() && on(hwnd) {show(hwnd,false)}
        }
        let width=self.form_width(w);
        self.place(TARGET,14,53,width-20-if path{0}else{96},19);
        if !path {
            self.place(CHOOSE,4+width-88,47,88,31);
            self.place(NAME,14,106,width-20,19);
        }
        let y=(h-36).clamp(135,159);
        self.place(CANCEL,w-202,y,76,30);
        self.place(ADD,w-118,y,114,30);
        unsafe {InvalidateRect(self.view.get(),null(),0);}
    }

    fn problem(&self, message:String) {
        self.quick.problem.replace(message);
        unsafe {InvalidateRect(self.view.get(),null(),0);}
    }

    fn reveal(&self, index:usize) {
        self.layout();
        let (cols,ht,gap,_)=self.metrics();
        let y=5+(index/cols) as i32*(ht+gap);
        let height=self.dp(client(self.grid.get()).bottom);
        self.scroll_to(self.scroll.get().min(y-5).max(y+ht+4-height));
        self.highlight.set(Some(index));
        let slot=index.saturating_sub(self.first.get());
        let button=self.hwnd(FIRST_CARD+(slot*STRIDE) as u16);
        unsafe {
            SetTimer(self.grid.get(),2,2000,None);
            RedrawWindow(self.grid.get(),null(),null_mut(),RDW_INVALIDATE|RDW_ALLCHILDREN);
            if on(button) {SetFocus(button);}
        }
    }

    fn mark_destination(&self, target:Option<usize>) {
        if self.quick.destination.replace(target)!=target {
            unsafe {RedrawWindow(self.grid.get(),null(),null_mut(),RDW_INVALIDATE|RDW_ALLCHILDREN);}
        }
    }

    fn hit(&self,x:i32,y:i32)->Option<usize>{
        let area=client(self.grid.get());
        if x<0 || x>=area.right || y<0 || y>=area.bottom {return None}
        let (cols,ht,gap,width)=self.metrics();
        let row=(self.dp(y)+self.scroll.get()-5+gap/2).max(0)/(ht+gap);
        let col=(((self.dp(x)-2+gap/2).max(0) as usize*cols)/(width-4+gap) as usize).min(cols-1);
        let index=row as usize*cols+col;
        (index<self.cards.borrow().len()).then_some(index)
    }

    pub(super) unsafe fn shelf_input(&self,h:HWND,id:u16,msg:u32,wp:usize,lp:isize)->bool{
        if msg==WM_KEYDOWN && GetKeyState(VK_CONTROL as i32)<0 && matches!(wp as u16,VK_LEFT|VK_RIGHT){
            let code=if wp as u16==VK_LEFT{PREVIOUS}else{NEXT};
            SendMessageW(GetParent(self.view.get()),WM_COMMAND,((code as usize)<<16)|id as usize,h as _);
            return true
        }
        if (id-FIRST_CARD) as usize%STRIDE!=0{return false}
        let (x,y)=(lp as i16 as i32,(lp>>16) as i16 as i32);
        match msg {
            WM_LBUTTONDOWN=>self.quick.press.set(Some((x,y))),
            WM_CAPTURECHANGED|WM_CANCELMODE|WM_LBUTTONUP=>self.quick.press.set(None),
            WM_MOUSEMOVE if GetCapture()==h=>{
                let Some((sx,sy))=self.quick.press.get() else{return false};
                if (x-sx).abs().max((y-sy).abs())<self.px(5){return false}
                let grid=self.grid.get();
                let mut point=POINT{x,y};
                MapWindowPoints(h,grid,&mut point,1);
                let index=self.first.get()+(id-FIRST_CARD) as usize/STRIDE;
                // Cancel the native button click before taking capture for a drag.
                SendMessageW(h,WM_CANCELMODE,0,0);
                SetCapture(grid);
                if GetCapture()==grid{
                    self.quick.drag.set(Some(index));
                    self.mark_destination(self.hit(point.x,point.y));
                }
                return true
            }
            _=>{}
        }
        false
    }

    pub(super) unsafe fn drag_input(&self,msg:u32,lp:isize)->bool{
        let Some(from)=self.quick.drag.get() else{return false};
        match msg {
            WM_MOUSEMOVE=>{
                self.mark_destination(self.hit(lp as i16 as i32,(lp>>16) as i16 as i32));
                SetCursor(LoadCursorW(null_mut(),if self.quick.destination.get().is_some(){IDC_SIZEALL}else{IDC_NO}));
            }
            WM_LBUTTONUP|WM_CANCELMODE|WM_CAPTURECHANGED=>{
                self.quick.drag.set(None);
                self.mark_destination(None);
                if GetCapture()==self.grid.get(){ReleaseCapture();}
                if msg==WM_LBUTTONUP{
                    if let Some(to)=self.hit(lp as i16 as i32,(lp>>16) as i16 as i32){
                        self.quick.drop.set(Some((from,to)));
                        SendMessageW(GetParent(self.view.get()),WM_COMMAND,((DROP_CARD as usize)<<16)|GRID as usize,0);
                    }
                }
            }
            _=>return false
        }
        true
    }
}

impl Ui {
    pub(crate) fn fill_dropped_app(&self,paths:&[std::path::PathBuf])->bool{
        if !shelf(self.page){return false}
        let Some(w)=self.active_card_view() else{return false};
        let s=&w.state;
        if !s.form.get() || !s.app.get(){return false}
        if paths.len()==1 && paths[0].extension().is_some_and(|e|e.eq_ignore_ascii_case("exe")){
            label(s.hwnd(TARGET),&paths[0].to_string_lossy());
            s.problem(String::new());
            crate::shell::focus(s.hwnd(NAME));
        }else{
            s.problem("Drop one Windows app (.exe) here.".into());
        }
        true
    }

    pub(crate) fn quick_escape(&self)->bool{
        if !shelf(self.page){return false}
        let Some(w)=self.active_card_view() else{return false};
        let s=&w.state;
        if s.quick.drag.get().is_some(){
            unsafe {SendMessageW(s.grid.get(),WM_CANCELMODE,0,0);}
            return true
        }
        if !s.form.replace(false){return false}
        s.layout();
        crate::shell::focus(s.hwnd(if s.app.get(){TOGGLE}else{KIND}));
        true
    }

    pub(super) fn show_shelf_card(&self,key:workspace::quick::Key){
        let Some(w)=self.active_card_view() else{return};
        let s=&w.state;
        s.form.set(false);
        s.suppress.set(true);
        label(s.hwnd(QUERY),"");
        s.suppress.set(false);
        s.query.borrow_mut().clear();
        s.filter.set(0);
        s.reload(self);
        let index=s.cards.borrow().iter().position(|c|(c.section,c.index)==key);
        if let Some(i)=index{s.reveal(i)}else{s.layout()}
        s.initialize_pictures(self);
    }

    pub(super) fn move_card(&mut self,from:usize,to:usize){
        let Some(w)=self.active_card_view() else{return};
        let visible=w.state.cards.borrow().iter().map(|c|(c.section,c.index)).collect::<Vec<_>>();
        if from==to || to>=visible.len(){return}
        if let Err(e)=workspace::quick::reorder(self,&visible,from,to){
            self.error(&e);
            return
        }
        let s=&self.active_card_view().unwrap().state;
        s.reload(self);
        s.reveal(to);
        s.initialize_pictures(self);
        self.status("");
    }

    pub(super) fn handle_form(&mut self,id:u16,code:u16)->bool{
        let s=&self.active_card_view().unwrap().state;
        if matches!(id,NAME|TARGET) && code==EN_CHANGE as u16 {s.problem(String::new());}
        if code!=BN_CLICKED as u16{return true}
        let target=s.hwnd(TARGET);
        match id{
            CANCEL=>{self.quick_escape();}
            CHOOSE=>{
                if s.app.get(){
                    match workspace::quick::browse(self){
                        Ok(Some(p))=>{label(target,&p);s.problem(String::new());crate::shell::focus(s.hwnd(NAME));}
                        Ok(None)=>{}
                        Err(e)=>s.problem(e)
                    }
                }else{
                    crate::shell::focus(target);
                    unsafe{SendMessageW(target,0xb1,0,-1);SendMessageW(target,WM_PASTE,0,0);}
                    s.problem(String::new());
                }
            }
            ADD=>{
                let input=window_text(target,32768);
                let editing=s.quick.editing.get();
                let result=if s.typed_path.get(){
                    self.set_input(&input);
                    workspace::card_action(self,"files",None,"addpath").map(|_|("files",0))
                }else{
                    let app=s.app.get();
                    let name=window_text(s.hwnd(NAME),128);
                    workspace::quick::save_pin(self,editing,app,&input,&name).map(|i|("quick",i))
                };
                match result{
                    Ok(key)=>{self.show_shelf_card(key);self.status(if editing.is_some(){"Shortcut updated."}else{"Added to Quick Access."});}
                    Err(e)=>self.active_card_view().unwrap().state.problem(e),
                }
            }
            _=>{}
        }
        true
    }
}
