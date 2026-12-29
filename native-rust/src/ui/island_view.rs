use super::*;
use chrome::{fill,icon,inset,mix,panel,rect,text,Icon};
use windows_sys::Win32::{Foundation::RECT,UI::Controls::{DRAWITEMSTRUCT,ODT_BUTTON,ODT_LISTBOX,ODS_FOCUS,ODS_HOTLIGHT,ODS_NOFOCUSRECT,ODS_SELECTED}};

pub(super) const TAB:u16=170;
pub(super) const HEAD:u16=180;
pub(super) const COLLAPSE:u16=184;
pub(super) const HOME_PICK:u16=185;
pub(super) const SEARCH:u16=186;
pub(super) const TABS:[(&str,&str,Icon);5]=[("home","Home",Icon::Home),("quick","Quick Access",Icon::Quick),("clipboard","Clipboard",Icon::Clipboard),("notes","Notes",Icon::Note),("calendar","Calendar",Icon::Calendar)];
pub(super) const HEADER:[(&str,&str,Icon);4]=[("notifications","Recent notifications",Icon::Bell),("widgets","Widgets",Icon::Widgets),("audio","Devices",Icon::Devices),("settings","Settings",Icon::Settings)];
const CENTER:u32=DT_CENTER|DT_VCENTER|DT_SINGLELINE;
const LEFT:u32=DT_LEFT|DT_VCENTER|DT_SINGLELINE;

#[derive(PartialEq)]
pub(super) struct HeaderText {
    center:String,
    status:Option<(Icon,String)>,
}

pub(super) fn fonts(scale:f32)->Vec<HFONT>{
    [(11,400),(11,650),(18,650),(10,400),(14,650),(15,650),(16,650),(17,650),(9,400),(22,660),(9,650),(11,580)].into_iter().map(|(size,weight)|unsafe{
        let mut lf=LOGFONTW::default();lf.lfHeight=-(size as f32*scale).round() as i32;
        lf.lfWeight=weight;lf.lfQuality=ANTIALIASED_QUALITY;
        let family=wide("Segoe UI Variable Text");lf.lfFaceName[..family.len()].copy_from_slice(&family);CreateFontIndirectW(&lf)
    }).collect()
}

pub(super) fn install_header_tips(owner:Handle, header:&[Handle], collapse:Handle) {
    let names = ["Recent notifications", "Widgets", "Devices", "Settings", "Collapse island"];
    chrome::install_tips(owner, header.iter().copied().chain([collapse]).zip(names));
}

impl Ui {
    fn current_header_page(&self)->&str {
        match self.page {
            "audio"|"camera"|"studio"|"media"=>"audio",
            "settings"|"diagnostics"=>"settings",
            page=>page,
        }
    }

    fn current_tab(&self)->&str {
        match self.page {
            "files"|"downloads"=>"quick",
            "markup"|"ocr"|"rewrite"|"text-editor"=>"clipboard",
            page=>page,
        }
    }
    pub(crate) fn refresh_update_badge(&self) {
        self.update_header_names();
        unsafe { InvalidateRect(self.header[3],std::ptr::null(),0); }
        crate::shell::quick::refresh_badge(self);
    }
    fn update_header_names(&self) {
        // Native buttons expose their window text through the Windows
        // accessibility provider, including its name-change notifications.
        let tabs=self.tabs.iter().zip(TABS.iter()).map(|(h,(page,name,_))|(h,*name,self.current_tab()==*page));
        let tools=self.header.iter().zip(HEADER.iter()).map(|(h,(page,name,_))|(h,*name,self.current_header_page()==*page));
        for (button,name,active) in tabs.chain(tools) {
            if *button==self.header[3] {
                let label=match (self.updates.available,active) {
                    (true,true)=>"Settings, update available, current page",
                    (true,false)=>"Settings, update available",
                    (false,true)=>"Settings, current page",
                    (false,false)=>"Settings",
                };
                caption(*button,label);
                continue;
            }
            let key=windows_sys::w!("BuddyCurrentTool");
            unsafe {
                let was_active=!GetPropW(*button,key).is_null();
                if was_active==active {continue}
                if active {SetPropW(*button,key,1usize as _); label(*button,&format!("{name}, current page"));}
                else {RemovePropW(*button,key); label(*button,name);}
            }
        }
    }

    pub(super) fn scale(&self)->f32 {self.monitor_dpi as f32/96.0*self.zoom as f32/100.0}
    pub(crate) fn px(&self,n:i32)->i32 {(n as f32*self.scale()).round() as i32}
    fn home_record(&self)->Option<&Vec<String>>{
        let id=self.home_note.as_ref()?;self.records.get("notes")?.iter().find(|r|r.len()>=7&&r.first()==Some(id))
    }
    pub(crate) fn select_home_note(&mut self,next:Option<String>) {
        let previous=self.home_note.clone();
        core::set(self,"homeNote",next.as_deref().unwrap_or(""));
        match self.save() {
            Ok(()) => self.home_note=next,
            Err(error) => {
                core::set(self,"homeNote",previous.as_deref().unwrap_or(""));
                self.error(&error);
            }
        }
        self.layout();
    }
    pub(crate) fn home_note_view(&self)->Option<&inline_images::Controls>{
        self.home_images.get()?.as_ref().ok()
    }
    fn layout_home_note(&self,note:Option<&Vec<String>>,bounds:RECT)->bool{
        let Some(row)=note else{
            if let Some(view)=self.home_note_view(){show(view.editor,false);}
            return false
        };
        let view=self.home_images.get_or_init(||{
            let view=inline_images::Controls::create(self.hwnd.0,inline_images::HOME_BODY)?;
            editor_navigation::attach(view.editor);
            Ok(view)
        });
        let Ok(view)=view else{return false};
        view.note_layout(true,bounds,self.zoom,self.appearance,10);
        if let Err(error)=view.load_home(self,row){
            show(view.editor,false);
            self.status(&error);
            return false
        }
        true
    }
    pub(crate) fn resize_home_image(&mut self)->Result<(),String>{
        let row=self.home_record().ok_or("Select a Home note first.")?;
        let view=self.home_note_view().ok_or("The Home note is no longer open.")?;
        let Some((index,_,id,size))=view.requested_size()? else{return Ok(())};
        let mut scroll=windows_sys::Win32::Foundation::POINT::default();
        unsafe{SendMessageW(view.editor,windows::Win32::UI::Controls::RichEdit::EM_GETSCROLLPOS,0,&mut scroll as *mut _ as _);}
        let mut images=inline_images::placements(row,self.records.get(&inline_images::offset_key(&row[0])));
        let image=images.get_mut(index).filter(|p|p.id==id).ok_or("The note image has changed.")?;
        image.size=size;
        let position=image.offset+index;
        let note_index=self.records["notes"].iter().position(|r|r.first()==row.first()).unwrap();
        let format=inline_images::saved_format(&self.records,&row[0]);
        core::write_note(self,note_index,row[1].clone(),row[2].clone(),&images,format)?;
        self.layout();
        if let Some(view)=self.home_note_view(){view.finish_resize(position,size,scroll);}
        Ok(())
    }
    fn media_visible(&self)->bool {self.page=="home" && activity::has_media_session()}
    pub(super) fn panel_width(&self,w:i32)->i32 {if self.media_visible(){(w-self.px(10))*69/100}else{w}}

    pub(crate) fn home_wheel_target(&self,root:Handle,mut point:windows_sys::Win32::Foundation::POINT)->Option<Handle> {
        if root!=self.hwnd.0 || (self.page!="home" && !self.editing_home()) || !self.expanded || crate::island::frame().animating{return None}
        if let Some(pane)=self.dashboard_wheel_target(point){return Some(pane)}
        if self.editing_home(){return None}
        let editor=self.home_note_view()?.editor;
        unsafe {
            if GetWindowLongW(editor,GWL_STYLE) as u32 & WS_VISIBLE==0{return None}
            ScreenToClient(root,&mut point);
            (PtInRect(&self.home_note_rect(self.body())?,point)!=0).then_some(editor)
        }
    }

    // Use the actual button as the menu anchor for keyboard and pointer activation alike.
    pub(super) fn choose(&self,anchor:Handle,labels:&[String])->Option<usize>{unsafe{
        let menu=CreatePopupMenu();if menu.is_null(){return None}
        for (index,label) in labels.iter().enumerate(){AppendMenuW(menu,MF_STRING,index+1,wide(&label.replace('&',"&&")).as_ptr());}
        let mut r=RECT::default();GetWindowRect(anchor,&mut r);
        let choice=chrome::menu::track(self.hwnd.0,menu,TPM_RETURNCMD|TPM_NONOTIFY|TPM_LEFTALIGN,r.left,r.bottom,self.appearance);
        DestroyMenu(menu);(choice>0).then(||(choice-1) as usize)
    }}
    fn related(&self)->&'static [&'static str] {match self.page{
        "quick"|"files"|"downloads"=>&["quick","files","downloads"],
        "clipboard"|"markup"|"ocr"|"rewrite"|"text-editor"=>&["clipboard","markup","ocr","rewrite"],
        "audio"|"camera"|"studio"|"media"=>&["audio","camera","studio","media"],
        "settings"|"diagnostics"=>&["settings","diagnostics"],_=>&[]
    }}
    fn more_menu(&mut self){
        let actions=self.actions.iter().skip(PRIMARY).copied().collect::<Vec<_>>();
        let pages=self.related().iter().copied().filter(|p|*p!=self.page).collect::<Vec<_>>();
        let mut choices=actions.iter().map(|(_,s)|s.to_string()).collect::<Vec<_>>();
        choices.extend(pages.iter().filter_map(|page|PAGES.iter().find(|p|p.0==*page).map(|p|p.1.to_string())));
        if let Some(i)=self.choose(self.more_go,&choices){
            if let Some((key,_))=actions.get(i){self.run_action(key)}else if let Some(page)=pages.get(i-actions.len()){self.select_workspace(page)}
        }
    }
    pub(crate) fn select_workspace(&mut self,page:&'static str){
        // Building a Rich Edit page can take longer than the remaining frames.
        // Keep only the latest tab or header choice while the old page is fading.
        self.pending_page=None;
        if self.pending_widget_note.is_some(){
            if page=="notes"{return}
            self.pending_widget_note=None;crate::note_preview::clear();
        }
        if !self.expanded || self.page==page{return}
        if crate::island::frame().animating || crate::workspace_masked(){
            self.pending_page=Some(page);
        }else{self.switch_page(page);}
    }
    pub(super) fn island_command(&mut self,id:u16,code:u16)->bool{
        if code!=BN_CLICKED as u16{return false}
        if let Some(tab)=id.checked_sub(TAB).and_then(|i|TABS.get(i as usize)){
            self.select_workspace(tab.0);
            return true
        }
        if let Some(action)=id.checked_sub(HEAD).and_then(|i|HEADER.get(i as usize)){
            if action.0=="notifications"{notification_popup::toggle(self)}
            else{
                if !self.expanded{crate::shell::expand(self,true);}
                if action.0=="settings"{self.select_settings();}else{self.select_workspace(action.0);}
            }
            return true
        }
        match id{
            COLLAPSE=>crate::shell::expand(self,false),
            MORE_GO=>self.more_menu(),
            HOME_PICK=>{
                let mut choices=vec!["Notes".to_owned()];
                let notes=self.records.get("notes").into_iter().flatten().filter(|n|n.len()>=7).collect::<Vec<_>>();
                choices.extend(notes.iter().map(|r|if r[1].is_empty(){"Untitled note".to_owned()}else{r[1].clone()}));
                if let Some(i)=self.choose(self.home_pick,&choices){
                    let next=i.checked_sub(1).and_then(|i|notes.get(i)).map(|r|r[0].clone());
                    self.select_home_note(next);
                }
            }
            ACTION if self.page=="home"=>{
                if let Some(id)=self.home_record().map(|r|r[0].clone()){self.open_home_note(id);}
                else{self.navigate("notes");}
            }
            _=>return false
        }
        true
    }
    fn redraw(&self){unsafe{RedrawWindow(self.hwnd.0,std::ptr::null(),std::ptr::null_mut(),RDW_INVALIDATE|RDW_ALLCHILDREN);}}
    pub(super) fn body(&self)->RECT{
        let body=crate::island::frame().body;
        if body.right>body.left && body.bottom>body.top{return body}
        let mut r=RECT::default();unsafe{GetClientRect(self.hwnd.0,&mut r);}r
    }
    // The same destinations serve the visible pixels and their hit targets,
    // including a pre-rendered note whose live tab HWNDs are still compact.
    fn navigation_slots(&self,content:RECT)->Vec<(Handle,RECT)>{
        let p=|n|self.px(n);
        let w=content.right-content.left;
        let gap=p(4);
        let count=if self.calendar_enabled(){5}else{4};
        let tw=((w-p(60)-(count-1)*gap)/count).min(p(154));
        let start=content.left+(w-(tw*count+gap*(count-1)))/2;
        let mut slots=Vec::with_capacity(5);
        let configured=core::setting(self,"moduleOrder","");
        for key in configured.split(',').map(str::trim).chain(TABS.iter().map(|t|t.0)){
            if key=="calendar" && count==4{continue}
            if let Some(i)=TABS.iter().position(|t|t.0==key){
                if !slots.iter().any(|&(h,_)|h==self.tabs[i]){
                    let x=start+slots.len() as i32*(tw+gap);
                    slots.push((self.tabs[i],rect(x,content.top+p(51),tw,p(31))));
                }
            }
        }
        slots.push((self.collapse,rect(content.right-p(28),content.top+p(46),p(22),p(26))));
        slots
    }
    pub(crate) fn visible_navigation_at(&self,x:i32,y:i32)->Option<Handle>{
        let frame=crate::island::frame();
        if !self.expanded || !crate::island::contains(&frame,x,y){return None}
        for (child,r,on) in self.motion_tool_bounds(&frame){
            if on && x>=r.left && x<r.right && y>=r.top && y<r.bottom{return Some(child)}
        }
        if frame.body_alpha<=0.0{return None}
        let viewport=frame.visible_workspace(self.scale());
        if x<viewport.left || x>=viewport.right || y<viewport.top || y>=viewport.bottom{return None}
        let x=x-frame.workspace_offset();
        self.navigation_slots(frame.expanded_body).into_iter().find_map(|(child,r)|{
            (x>=r.left && x<r.right && y>=r.top && y<r.bottom).then_some(child)
        })
    }
    pub(crate) fn motion_tool_bounds(&self, frame:&crate::island::Frame)->[(Handle,RECT,bool);4]{
        let scale=self.scale();
        let px=|n:i32|(n as f32*scale).round() as i32;
        let end_inset=px(60)+3*px(37);
        let inset=px(45)+((end_inset-px(45)) as f32*frame.progress.clamp(0.,1.)).round() as i32;
        let y=frame.body.top+px(3)+(5.0*scale*frame.header_progress).round() as i32;
        std::array::from_fn(|i|{
            let x=frame.body.right-inset+i as i32*px(37);
            let r=rect(x,y,px(30),px(30));
            let visible=frame.progress>0.02 && r.right<=frame.body.right-px(4);
            (self.header[i],r,visible)
        })
    }
    pub(crate) fn paint_motion_tools(&self,dc:HDC,frame:&crate::island::Frame){
        let focus=unsafe{windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus()};
        let mut pointer=windows_sys::Win32::Foundation::POINT::default();
        let pointer_known=unsafe{GetCursorPos(&mut pointer)!=0 && ScreenToClient(self.hwnd.0,&mut pointer)!=0};
        pointer.y-=frame.drop();
        for (i,(hwnd,bounds,visible)) in self.motion_tool_bounds(frame).into_iter().enumerate(){
            if !visible{continue}
            let mut state=if hwnd==focus{ODS_FOCUS}else{0};
            if pointer_known && pointer.x>=bounds.left && pointer.x<bounds.right && pointer.y>=bounds.top && pointer.y<bounds.bottom{
                state|=ODS_HOTLIGHT;
                if crate::NAV_PRESS.get()==hwnd{state|=ODS_SELECTED;}
            }
            let item=DRAWITEMSTRUCT{CtlType:ODT_BUTTON,CtlID:u32::from(HEAD)+i as u32,
                hwndItem:hwnd,rcItem:bounds,hDC:dc,itemState:state,
                ..Default::default()};
            self.draw_item(&item as *const _ as isize);
        }
    }
    pub(crate) fn prepare_motion_tools(&self){
        if crate::motion_tools_masked(){return}
        let frame=crate::island::frame();
        // Keep each header command in the keyboard navigation order.
        // Its pointer target follows the painted bounds until settling.
        let batch=ChildLayout::new(true);
        for (hwnd,r,_) in self.motion_tool_bounds(&frame){batch.place(hwnd,true,r.left,r.top,r.right-r.left,r.bottom-r.top);}
        batch.place(self.compact,false,0,0,0,0);
        batch.place(self.resize,false,0,0,0,0);
        batch.apply();
        crate::mask_motion_tools(self.motion_controls());
    }
    pub(crate) fn layout_motion_header(&self){
        let frame=crate::island::frame();
        // Native placement is committed at either endpoint. During the
        // transition the one composited image handles visual geometry, and
        // visible_navigation_at dispatches its moving toolbar hit targets.
        if frame.animating{
            // A pinned-note preview already routes pointer input through the
            // host. Keep its native compact controls until a keyboard request
            // or the final live layout actually needs their replacements.
            if self.pending_widget_note.is_none(){self.prepare_motion_tools();}
            return
        }
        let body=self.body();
        let surface_w=body.right-body.left;let surface_h=body.bottom-body.top;
        let open=self.expanded;
        let batch=ChildLayout::new(false);
        let place=|handle,on,x,y,w,h|batch.place(handle,on,body.left+x,body.top+y,w,h);
        place(self.compact,!open,0,0,surface_w,surface_h);
        for (hwnd,r,on) in self.motion_tool_bounds(&frame){
            batch.place(hwnd,on,r.left,r.top,r.right-r.left,r.bottom-r.top);
        }
        batch.apply();
    }
    pub(crate) fn layout(&self){
        let frame=crate::island::frame();let body=self.body();
        let p=|n|self.px(n);

        let content=if frame.animating{frame.expanded_body}else{body};
        let w=content.right-content.left;let h=content.bottom-content.top;
        let open=self.expanded || frame.animating;
        let home=open && self.page=="home";let notes=open && self.page=="notes";
        let custom=self.page=="calendar" || workspaces_page::handles(self.page) || editor_views::handles(self.page) || matches!(self.page,"media"|"widgets"|"settings"|"diagnostics"|"audio"|"camera"|"studio"|"notifications");
        let utility=open && !home && !notes && !custom;
        let batch=ChildLayout::new(frame.animating);
        let place=|handle:Handle,on:bool,x:i32,y:i32,w:i32,h:i32|{
            let id=unsafe{GetDlgCtrlID(handle)};
            let origin=if workspace_child(id){content}else{body};
            batch.place(handle,on,origin.left+x,origin.top+y,w,h);
        };
        self.update_header_names();
        self.layout_motion_header();
        let inner=w-p(60);
        let navigation=self.navigation_slots(content);
        if !self.calendar_enabled(){show(self.tabs[4],false);}
        for &(child,r) in &navigation{
            batch.place(child,open,r.left,r.top,r.right-r.left,r.bottom-r.top);
        }
        if frame.up{place(self.resize,open && !frame.animating,(w-p(70))/2,p(1),p(70),p(12));}
        else{place(self.resize,open && !frame.animating,(w-p(70))/2,h-p(15),p(70),p(15));}
        let left=p(30);let top=p(88);let bottom=h-p(17);let main_h=bottom-top;
        let widgets_visible=open && self.page=="widgets";
        let widget_bounds=rect(content.left+left,content.top+top,inner,main_h);
        if widgets_visible{self.widgets_page().layout(self,true,widget_bounds);}
        else if let Some(widgets)=self.widgets_page.get(){widgets.layout(self,false,widget_bounds);}
        self.layout_home_media(home || (open && self.page=="media"),widget_bounds);
        self.layout_dashboard(home || (open && self.editing_home()),content);
        let note_rect=if home{self.home_note_rect(content)}else{None};
        let show_note=note_rect.is_some();
        let card=note_rect.unwrap_or_default();
        let note_w=card.right-card.left-p(20);
        let note_left=card.left-content.left+p(10);
        place(self.home_pick,show_note,note_left,top+p(12),note_w,p(27));
        let selected_home=show_note&&self.home_record().is_some();
        let (x,y,bw,bh)=if selected_home {(note_left,top+p(48),note_w,main_h-p(58))}
            else{(note_left+(note_w-p(101))/2,(top+p(39)+bottom-p(28))/2-p(2),p(101),p(28))};
        let image_area=rect(content.left+x,content.top+y,bw,(bh-p(28)).max(1));
        let rich_home=self.layout_home_note(if show_note{self.home_record()}else{None},image_area);
        let textbox=|ctrl,on,x,y,w,h|{let n=p(3);place(ctrl,on,x+n,y+n,w-2*n,h-2*n);};
        if !notes{
            place(self.buttons[0],show_note||utility,if home{x}else{left},if rich_home{y+bh-p(25)}else if home{y}else{bottom-p(28)},if home{bw}else{(inner-p(56))/4-p(4)},if rich_home{p(25)}else if home{bh}else{p(29)});
            for i in 1..PRIMARY {
                {place(self.buttons[i],utility && self.actions.len()>i,left+i as i32*((inner-p(56))/4),bottom-p(28),(inner-p(56))/4-p(4),p(28));}
            }
            place(self.more_go,utility && (self.actions.len()>PRIMARY || !self.related().is_empty()),w-p(65),bottom-p(28),p(34),p(27));
            show(self.search_box,false);
            let list_w=inner*41/100;
            if utility{unsafe{SendMessageW(self.list,LB_SETITEMHEIGHT,0,p(28) as _);}}
            place(self.list,utility,left,top+p(29),list_w,main_h-p(86));
            let ux=left+list_w+p(12);let uw=inner-list_w-p(12);
            textbox(self.input_box,utility,ux,top+p(22),uw,p(26));
            let dy=top+p(71);let dh=main_h-p(129);
            let has_images=self.images.layout(self.page,utility,(content.left+ux,content.top+dy,uw,dh),self.zoom,self.appearance);
            textbox(self.detail_box,utility && !has_images,ux,dy,uw,dh);
        }
        let list_w=inner*41/100;let ux=left+list_w+p(12);let uw=inner-list_w-p(12);
        place(self.title,utility,left,top,list_w,p(24));place(self.input_label,utility,ux,top,uw,p(19));
        place(self.detail_label,utility,ux,top+p(50),uw,p(18));
        show(self.more,false);show(self.nav,false);
        batch.apply();
        self.layout_notes(notes,content);
        self.layout_workspaces(open && workspaces_page::handles(self.page),widget_bounds);
        self.layout_editors(open && self.markup.is_none() && editor_views::handles(self.page),widget_bounds);
        if let Some(editor)=&self.markup {
            editor.layout(open,widget_bounds,self.scale(),self.appearance);
        }
        self.layout_calendar(open && self.page=="calendar",widget_bounds);
        self.layout_diagnostics(open && self.page=="diagnostics",widget_bounds);
        self.layout_preferences(open && self.page=="settings" && !self.editing_home(),widget_bounds);
        let issue=self.read_error.is_some() || unsafe{!GetPropW(self.notice,wide("BuddyIssue").as_ptr()).is_null()};
        // Leave room outside the studio's scroll pane for startup and setup errors.
        let studio_issue=open && self.page=="studio" && issue;
        let notice_height=if studio_issue{p(38)}else{p(17)};
        let device_bounds=if studio_issue{RECT{bottom:widget_bounds.bottom-notice_height-p(4),..widget_bounds}}else{widget_bounds};
        self.layout_device_view(open && matches!(self.page,"audio"|"camera"|"studio"|"notifications"),device_bounds);
        let notice_y=if utility{bottom-p(51)}else{bottom-notice_height-p(1)};
        place(self.notice,utility || (open && issue),left,notice_y,inner-p(12),notice_height);
        batch.apply();
        if !frame.animating {
            let mut focus_order=Vec::new();
            if open {
                focus_order.push(self.resize);
                focus_order.extend(self.header.iter().copied());
                focus_order.extend(navigation.iter().map(|&(h,_)|h).filter(|&h|h!=self.collapse));
                match self.page {
                    "home"=>{focus_order.push(self.home_pick);if let Some(view)=self.home_note_view(){focus_order.push(view.editor);}focus_order.push(self.buttons[0]);focus_order.extend(self.dashboard_tabs());focus_order.extend(self.home_media_tabs());}
                    "calendar"=>{focus_order.extend(self.calendar_controls().iter().copied());focus_order.push(self.list);}
                    "media"=>focus_order.extend(self.home_media_tabs()),
                    "notes"=>{focus_order.extend(self.note_tab_stops());}
                    "markup" if self.markup.is_some()=>focus_order.push(self.markup.as_ref().unwrap().hwnd),
                    page if editor_views::handles(page)=>focus_order.extend(self.editor_tab_stops()),
                    "diagnostics"=>focus_order.push(unsafe{GetDlgItem(self.hwnd.0,diagnostics::PANE as i32)}),
                    "settings" if self.editing_home()=>focus_order.extend(self.dashboard_tabs()),
                    "settings"=>focus_order.extend(self.preference_tab_stops()),
                    "audio"|"camera"|"studio"|"notifications"=>focus_order.extend(self.device_tab_stops()),
                    page if workspaces_page::handles(page)=>{focus_order.push(unsafe{GetDlgItem(self.hwnd.0,2200)});}
                    "widgets"=>{focus_order.push(unsafe{GetDlgItem(self.hwnd.0,1900)});}
                    _=>{focus_order.extend([self.list,self.input_box,self.detail_box,unsafe{GetDlgItem(self.hwnd.0,1561)}]);
                        focus_order.extend(self.buttons.iter().copied());focus_order.push(self.more_go);}
                }
                focus_order.push(self.collapse);
            }else{focus_order.push(self.compact);}
            // Search and autosave can show the Notes list without laying out the page.
            // Keep its tab position reserved. Windows skips it while it is hidden.
            focus_order.retain(|hwnd|!hwnd.is_null() && ((notes && *hwnd==self.list)
                || unsafe{GetWindowLongW(*hwnd,GWL_STYLE) as u32&WS_VISIBLE!=0}));
            if *self.tab_order.borrow()!=focus_order{
                // IsDialogMessage follows sibling Z order, including Shift+Tab in reverse.
                unsafe{
                    let mut previous=HWND_TOP;
                    for &hwnd in &focus_order{
                        // The header and tabs usually already lead the sibling
                        // list. Preserve their actual position without sending
                        // position-change messages to every unchanged control.
                        if GetWindow(hwnd,GW_HWNDPREV)!=previous{
                            SetWindowPos(hwnd,previous,0,0,0,0,SWP_NOACTIVATE|SWP_NOMOVE|SWP_NOSIZE|SWP_NOREDRAW);
                        }
                        previous=hwnd;
                    }
                }
                self.tab_order.replace(focus_order);
            }
        }
        crate::workspace_layout_changed(self.hwnd.0);
        self.redraw();
    }

    pub(crate) fn paint(&self,dc:HDC){
        self.paint_surface(dc);
        if self.expanded{self.paint_workspace(dc);}
    }
    pub(crate) fn compact_caption(&self)->String {
        if self.paused{return "Buddy paused".into()}
        let mut parts=vec![crate::shell::clock(core::setting(self,"center","time-date"),core::setting(self,"custom","Buddy"))];
        let (focus,watch)=core::timers(self);
        for (running,label,ms) in [("pomEnd",core::setting(self,"phase","Focus"),focus),("watchStart","Stopwatch",watch)] {
            if core::setting(self,running,"0")!="0"{parts.push(format!("{label} {:02}:{:02}",ms/60000,ms/1000%60));}
        }
        if let Some(preview)=activity::compact_preview().or_else(||core::due_title(self).map(|s|format!("Reminder · {s}"))){parts.push(preview);}
        parts.join("   ·   ")
    }
    fn compact_height(&self)->i32{
        core::setting(self,"compactHeight","40").parse().unwrap_or(40)
    }
    pub(crate) fn compact_size(&self)->(i32,i32) {
        let height=self.compact_height();
        if let Ok(width)=core::setting(self,"compactWidth","Auto").parse(){return (width,height)}
        // Digits differ slightly in width. A running timer must not resize the
        // island and move the side cards every second.
        let caption=self.compact_caption().replace(|c:char|c.is_ascii_digit(),"0");
        unsafe {
            let dc=GetDC(self.hwnd.0);
            let pixels=chrome::label_width(dc,&caption,self.fonts[4],self.appearance.2);
            ReleaseDC(self.hwnd.0,dc);
            ((pixels as f32/self.scale()).ceil() as i32+32,height)
        }
    }
    fn header_text(&self)->HeaderText {
        if !self.expanded{return HeaderText{center:self.compact_caption(),status:None}}

        let (pom,watch)=core::timers(self);
        for (run,label,ms) in [("pomEnd","Pomodoro",pom),("watchStart","Stopwatch",watch)] {
            if core::setting(self,run,"0")!="0" {
                return HeaderText{center:format!("{:02}:{:02}",ms/60000,ms/1000%60),status:Some((Icon::Timer,label.into()))}
            }
        }
        HeaderText{
            center:crate::shell::clock(core::setting(self,"center","time-date"),core::setting(self,"custom","Buddy")),
            status:activity::home_media().map(|m|(Icon::Music,m)),
        }
    }
    pub(crate) fn header_damage(&mut self)->Option<(Handle,RECT)> {
        let header=self.header_text();
        if self.last_header.as_ref()==Some(&header){return None}
        self.last_header=Some(header);
        let body=self.body();
        if self.expanded {
            Some((self.hwnd.0,RECT{bottom:body.top+self.px(46),..body}))
        }else{
            Some((self.compact,rect(0,0,body.right-body.left,body.bottom-body.top)))
        }
    }
    pub(crate) fn compact_label(&mut self){
        let s=self.compact_caption();
        if window_text(self.compact,2048)!=s {label(self.compact,&s);}
        if let Some((hwnd,area))=self.header_damage(){unsafe{InvalidateRect(hwnd,&area,0);}}
    }
    pub(crate) fn paint_surface(&self,dc:HDC){
        let r=self.body();let (bg,_,ink,_)=self.appearance;let p=|n|self.px(n);
        let w=r.right-r.left;let h=r.bottom-r.top;
        let box_at=|x,y,w,h| rect(r.left+x,r.top+y,w,h);
        let frame=crate::island::frame();let progress=frame.progress.clamp(0.0,1.0);
        fill(dc,r,bg);
        if !self.expanded && !frame.animating{return}
        let edge=mix(bg,chrome::divider(self.appearance),(255.0*progress).round() as u32);
        let muted=chrome::muted(self.appearance);
        let rad=p((20.0+6.0*progress) as i32);
        // The square edge meets the display edge or the taskbar.
        panel(dc,rect(r.left,if frame.up{r.top}else{r.top-rad},w,h+rad),rad,bg,edge);
        let grip=mix(bg,muted,(150.0*frame.body_alpha).round() as u32);
        if frame.body_alpha>0.0{panel(dc,box_at((w-p(44))/2,if frame.up{p(5)}else{h-p(8)},p(44),p(3)),p(2),grip,grip);}
        let HeaderText{center,status:left_status}=self.header_text();
        let progress=frame.header_progress.clamp(0.,1.);
        let compact=self.compact_height().clamp(crate::island::HEIGHT_RANGE.0,crate::island::HEIGHT_RANGE.1);
        let header_height=p((compact as f32+(46-compact)as f32*progress).round()as i32);
        let header_font=[4,5,6,7,2][(4.0*progress).round() as usize];
        if frame.animating && progress<0.5 {
            text(dc,box_at(p(12),0,w-p(24),header_height),&self.compact_caption(),self.fonts[4],ink,CENTER);
            return
        }
        text(dc,box_at(w/3,0,w/3,header_height),&center,self.fonts[header_font],ink,CENTER);
        if let Some((glyph,s))=left_status{
            let pad=p(18+(12.0*progress).round() as i32);
            icon(dc,r.left+pad,r.top+(header_height-p(16))/2,p(16),glyph,muted,bg);
            text(dc,box_at(pad+p(24),0,w/3-pad-p(25),header_height),&s,self.fonts[0],muted,LEFT);
        }
    }
    pub(crate) fn paint_workspace(&self,dc:HDC){
        let f=crate::island::frame();let r=if f.animating{f.expanded_body}else{self.body()};
        let p=|n|self.px(n);
        let (w,h)=(r.right-r.left,r.bottom-r.top);
        let box_at=|x,y,w,h|rect(r.left+x,r.top+y,w,h);
        let (_,field,_,_)=self.appearance;let edge=chrome::divider(self.appearance);
        let inner=w-p(60);let top=p(88);let bottom=h-p(17);
        fill(dc,box_at(p(30),p(46),inner,p(1).max(1)),edge);
        if self.page=="widgets" {if let Some(widgets)=self.widgets_page.get(){widgets.paint(self,dc,box_at(p(30),top,inner,bottom-top));}}
        else if self.page=="home" {
            if let Some(card)=self.home_note_rect(r){panel(dc,card,p(10),field,edge);}
            else if !self.editing_home(){
                text(dc,box_at(p(32),top,p(210),p(30)),"At a glance",self.fonts[4],self.appearance.2,LEFT);
            }
            self.paint_home_media(dc,box_at(p(30),top,inner,bottom-top));
        } else if self.page=="media" { self.paint_home_media(dc,box_at(p(30),top,inner,bottom-top)); }
        else if self.page=="calendar"{self.paint_calendar(dc,box_at(p(30),top,inner,bottom-top));}
        else if self.page=="notes" { self.paint_notes(dc,r); }
        else if self.markup.is_none() && editor_views::handles(self.page){self.paint_editors(dc,box_at(p(30),top,inner,bottom-top));}
        else if self.page=="settings" && !self.editing_home() { self.paint_preferences(dc,box_at(p(30),top,inner,bottom-top)); }
        else if matches!(self.page,"audio"|"camera"|"studio"|"notifications"){self.paint_device_view(dc,box_at(p(30),top,inner,bottom-top));}

    }

    fn paint_home_stamp(&self,dc:HDC,r:RECT,note:&[String]){
        let p=|n|self.px(n);
        let muted=chrome::muted(self.appearance);
        let stamp=notes_view::note_date(&note[6]);
        text(dc,rect(r.left+p(10),r.bottom-p(21),r.right-r.left-p(if note.len()>7{106}else{40}),p(15)),&format!("Updated {stamp}"),self.fonts[8],muted,LEFT);
        let images=note.len().saturating_sub(7);
        if images>0{text(dc,rect(r.right-p(103),r.bottom-p(21),p(70),p(15)),&format!("{images} image{}",if images==1{""}else{"s"}),self.fonts[8],muted,DT_RIGHT|DT_VCENTER|DT_SINGLELINE);}
    }

    pub(crate) fn draw_item(&self,lp:isize)->bool{
        if lp==0{return false}
        let di=unsafe{&*(lp as *const DRAWITEMSTRUCT)};
        if self.draw_dashboard(di) || self.draw_home_media(di) || self.draw_note_item(di) || self.draw_editor_button(di) || self.draw_preference_item(di) || self.draw_device_item(di){return true}
        if self.widgets_page.get().is_some_and(|widgets|widgets.draw(self,di)){return true}
        let (bg,field,ink,accent)=self.appearance;
        let id=di.CtlID as u16;let r=di.rcItem;let dc=di.hDC;let p=|n|self.px(n);
        let muted=chrome::muted(self.appearance);let edge=mix(bg,ink,43);let control=chrome::control(self.appearance);
        let focus=chrome::visible_focus() && di.itemState&ODS_FOCUS!=0 && di.itemState&ODS_NOFOCUSRECT==0;
        if di.CtlType==ODT_LISTBOX && id==LIST {
            let selected=di.itemState&ODS_SELECTED!=0;
            let base=if selected{mix(bg,accent,27)}else{bg};
            fill(dc,r,bg);
            if di.itemID==u32::MAX{return true}
            let i=di.itemID as usize;let is_note=self.page=="notes";
            panel(dc,inset(r,p(1)),p(7),base,if focus{accent}else if selected{mix(bg,accent,108)}else{bg});
            let mut at=r.left+p(10);
            if self.page=="clipboard"{
                let thumb=windows::Win32::Foundation::RECT{left:at,top:r.top+p(3),right:at+p(46),bottom:r.bottom-p(3)};
                if inline_images::clipboard_thumb(self,i,windows::Win32::Graphics::Gdi::HDC(dc),thumb){at+=p(52);}
            }
            if self.page=="calendar"{self.calendar_row(dc,r,i);return true}
            let mut name=String::new();
            unsafe{
                let n=SendMessageW(self.list,LB_GETTEXTLEN,i,0);
                if n>=0 && n<1024*1024{let mut s=vec![0u16;n as usize+1];if SendMessageW(self.list,LB_GETTEXT,i,s.as_mut_ptr() as _)>=0{name=String::from_utf16_lossy(&s[..n as usize]);}}
            }
            let split=is_note && self.note_ids.get(i).is_some();
            let first=RECT{left:at,right:r.right-p(6),top:r.top+p(2),bottom:if split{(r.top+r.bottom)/2+p(2)}else{r.bottom}};
            text(dc,first,&name,self.fonts[if is_note{1}else{0}],ink,LEFT);
            if split{
                if let Some(note)=self.note_ids.get(i).and_then(|id|self.records.get("notes")?.iter().find(|r|r.len()>=7&&r.first()==Some(id))){
                    text(dc,RECT{top:first.bottom,bottom:r.bottom-p(2),..first},note.get(2).and_then(|s|s.lines().next()).unwrap_or("Empty note"),self.fonts[3],muted,LEFT);
                }
            }
            return true
        }
        if di.CtlType!=ODT_BUTTON{return false}
        if self.draw_calendar_button(di){return true}
        let hot=di.itemState&(ODS_HOTLIGHT|ODS_SELECTED)!=0 || chrome::hovered(di.hwndItem);
        let tw=r.right-r.left;let th=r.bottom-r.top;
        let mut name=if (HEAD..HEAD+HEADER.len() as u16).contains(&id){String::new()}else{window_text(di.hwndItem,8192)};
        let mut canvas=bg;let mut face;let mut line;let mut color=ink;
        let mut font=self.fonts[0];let mut glyph=None;let mut size=p(16);let mut left=false;
        let mut icon_only=false;
        if id==RESIZE_HANDLE {
            fill(dc,r,bg);let color=if focus||hot{accent}else{mix(bg,muted,150)};
            panel(dc,rect(r.left+(tw-p(44))/2,r.top+th-p(8),p(44),p(3)),p(2),color,color);return true
        }
        if let Some(tab)=id.checked_sub(TAB).and_then(|i|TABS.get(i as usize)){
            name=tab.1.to_owned();glyph=Some(tab.2);font=self.fonts[11];size=p(17);
            let active=tab.0==self.current_tab();
            face=if active{mix(bg,accent,25)}else if hot{mix(bg,ink,16)}else{bg};
            line=face;color=if active{accent}else{muted};
        }else if let Some(tool)=id.checked_sub(HEAD).and_then(|i|HEADER.get(i as usize)){
            let active=tool.0==self.current_header_page();
            icon_only=true;glyph=Some(tool.2);size=p(18);
            color=if active || tool.0=="notifications"{accent}else{muted};
            face=if active{mix(bg,accent,30)}else if hot{mix(bg,ink,16)}else{bg};line=face;
        }else if id==COLLAPSE{
            icon_only=true;glyph=Some(if crate::island::frame().up{Icon::Down}else{Icon::Up});size=p(17);
            color=muted;face=if hot{mix(bg,ink,16)}else{bg};line=face;
        }else if id==COMPACT{
            // The window region clips this fill to the compact island's rounded corners.
            fill(dc,r,bg);
            let caption=RECT{left:r.left+p(8),right:r.right-p(8),..r};
            text(dc,caption,&self.compact_caption(),self.fonts[4],ink,CENTER);
            if focus{let mut ring=inset(r,p(5));unsafe{DrawFocusRect(dc,&mut ring);}}
            return true
        }else if (diagnostics::CAPTURE..=diagnostics::DOWNLOAD).contains(&id){
            face=control;line=edge;
            if di.itemState&windows_sys::Win32::UI::Controls::ODS_DISABLED!=0 {color=muted;face=bg;}
        }else if id==HOME_PICK{
            canvas=field;face=control;line=edge;left=true;font=self.fonts[1];
            name=self.home_record().map(|note|if note[1].is_empty(){"Untitled note"}else{&note[1]}).unwrap_or("Notes").into();
        }else if id==MORE_GO{
            icon_only=true;glyph=Some(Icon::More);face=control;line=edge;
        }else if id>=ACTION && id<ACTION+PRIMARY as u16{
            if self.page=="home"{canvas=field}
            if self.page=="home" && id==ACTION {
                if let Some(note)=self.home_record(){
                    let face=mix(field,accent,if hot{36}else{22});panel(dc,r,p(8),face,if focus{accent}else{mix(field,accent,100)});
                    if th>p(25){
                        text(dc,rect(r.left+p(10),r.top+p(8),tw-p(20),th-p(34)),if note[2].is_empty(){"Empty note"}else{&note[2]},self.fonts[3],ink,DT_WORDBREAK);
                    }
                    self.paint_home_stamp(dc,r,note);
                    icon(dc,r.right-p(23),r.bottom-p(20),p(13),Icon::External,muted,face);
                    return true
                }
                glyph=Some(Icon::Note);
            }else if self.page=="home" && id==ACTION+2 {glyph=Some(Icon::Music);name=activity::home_media().unwrap_or_else(||"Media controls".into());}
            else if self.page=="notes" {
                icon_only=id==ACTION && tw<=p(32);
                glyph=Some(match id-ACTION{0=>Icon::Plus,1=>Icon::Save,2=>Icon::Pin,_=>Icon::Clock});
            }
            if self.page=="notes" && id<=ACTION+1 {face=accent;line=accent;color=if (accent&255)*299+((accent>>8)&255)*587+((accent>>16)&255)*114>146000 {0x171307}else{0xffffff};font=self.fonts[1];}
            else {face=control;line=edge;}
        }else{return false}
        if hot && face!=bg {face=mix(face,ink,12);}
        if focus{line=accent;}
        let selected_navigation=(TAB..TAB+TABS.len()as u16).contains(&id) && TABS[(id-TAB) as usize].0==self.current_tab()
            || (HEAD..HEAD+4).contains(&id) && HEADER[(id-HEAD) as usize].0==self.current_header_page();
        if selected_navigation{
            if let Some((selected,selected_ink))=chrome::scroll::selection_colors(){
                face=selected;color=selected_ink;line=if focus{color}else{face};
            }
        }
        fill(dc,r,canvas);panel(dc,r,p(if id>=TAB && id<TAB+4{8}else{6}),face,line);
        if id==HOME_PICK {icon(dc,r.right-p(18),r.top+(th-p(14))/2,p(14),Icon::Down,muted,face);}
        if id.checked_sub(HEAD).and_then(|i|HEADER.get(i as usize)).is_some_and(|tool|tool.0==self.current_header_page()) {
            let marker=rect(r.left+(tw-p(10))/2,r.bottom-p(4),p(10),p(2).max(1));
            fill(dc,marker,color);
        }
        if icon_only {
            if let Some(g)=glyph{icon(dc,r.left+(tw-size)/2,r.top+(th-size)/2,size,g,color,face);}
            if di.hwndItem==self.header[3] && self.updates.available {
                chrome::update_badge(dc,r.right-p(6),r.top+p(6),p(5),face);
            }
            return true
        }
        let text_width=chrome::width(dc,&name,font);
        let block=(text_width+if glyph.is_some(){size+p(6)}else{0}).min(tw-p(8));
        let mut x=r.left+if left{p(10)}else{(tw-block)/2};
        if let Some(g)=glyph{icon(dc,x,r.top+(th-size)/2,size,g,color,face);x+=size+p(6);}
        text(dc,RECT{left:x,right:r.right-if left{p(23)}else{p(3)},..r},&name,font,color,LEFT);
        true
    }
}
