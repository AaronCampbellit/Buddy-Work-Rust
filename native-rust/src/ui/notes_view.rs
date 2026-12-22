//! Native controls and painting for the split Notes workspace.
use super::*;
use crate::chrome::{control, fill, icon, mix, panel, rect, text, width, Icon};
use std::ptr::null;
use windows_sys::Win32::{
    Foundation::{FILETIME, POINT, RECT, SYSTEMTIME},
    System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
    UI::{
        Controls::{DRAWITEMSTRUCT, ODT_BUTTON, ODT_LISTBOX, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED, WM_MOUSELEAVE},
        Input::KeyboardAndMouse::{GetFocus, TrackMouseEvent, TRACKMOUSEEVENT, TME_LEAVE},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
    },
};

const CLOSE: u16 = 2800;
const SCHEDULE: u16 = 2801;
const DISMISS: u16 = 2802;
const ROW_PIN: u16 = 2803;
const ROW_DELETE: u16 = 2804;
const AUTOSAVE: u16 = 2805;
const LIST_MENU: u16 = 2806;
const WIDGET: u16 = 2807;
const PREVIOUS:u16=2808;
const NEXT:u16=2809;
const FORMAT_FIRST: u16 = 2810;
use inline_images::formatting::TOOLS;
const ROW_HEIGHT: i32 = 61;
const LEFT: u32 = DT_VCENTER | DT_SINGLELINE | DT_LEFT;
const RIGHT: u32 = DT_VCENTER | DT_SINGLELINE | DT_RIGHT;

// Format the same short month, day and local time as the web editor. Both controls
// use the system locale and time zone, including DST at the note's timestamp.
pub(crate) fn note_date(stamp: &str) -> String {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDateFormatEx(locale: *const u16, flags: u32, time: *const SYSTEMTIME, pattern: *const u16, out: *mut u16, size: i32, calendar: *const u16) -> i32;
        fn GetTimeFormatEx(locale: *const u16, flags: u32, time: *const SYSTEMTIME, pattern: *const u16, out: *mut u16, size: i32) -> i32;
    }
    let Some(ticks) = stamp.parse::<u64>().ok().filter(|&v| v != 0)
        .and_then(|v| v.checked_add(11_644_473_600_000))
        .and_then(|v| v.checked_mul(10_000)) else { return "Unknown time".into() };
    let file = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    let mut day = [0u16; 96];
    let mut hour = [0u16; 96];
    unsafe {
        if FileTimeToSystemTime(&file, &mut utc) == 0 || SystemTimeToTzSpecificLocalTime(null(), &utc, &mut local) == 0 {
            return "Unknown time".into();
        }
        let nd = GetDateFormatEx(null(), 0, &local, wide("MMM d").as_ptr(), day.as_mut_ptr(), 96, null());
        let nt = GetTimeFormatEx(null(), 2, &local, null(), hour.as_mut_ptr(), 96); // TIME_NOSECONDS
        if nd < 2 || nt < 2 { return "Unknown time".into(); }
        format!("{}, {}", String::from_utf16_lossy(&day[..nd as usize-1]), String::from_utf16_lossy(&hour[..nt as usize-1]))
    }
}

pub(super) struct NoteControls {
    tools: [Handle; TOOLS.len()],
    previous:Handle, next:Handle,
    widget: Handle,
    close: Handle,
    schedule: Handle,
    dismiss: Handle,
}

struct Layout {
    sidebar: RECT,
    search: RECT,
    add: RECT,
    list: RECT,
    detail: RECT,
    title: RECT,
    updated: RECT,
    close: RECT,
    body: RECT,
    reminder: RECT,
    dismiss: RECT,
    more: RECT,
    widget: RECT,
}



impl Ui {
    pub(crate) fn note_scroll_anchor(&self) -> Option<String> {
        // The dedicated Notes list retains its top row across tab switches.
        unsafe {
            if self.page != "notes" || self.note_ids.is_empty()
                || SendMessageW(self.list,LB_GETCOUNT,0,0) != self.note_ids.len() as isize {
                return None;
            }
            let top=SendMessageW(self.list,LB_GETTOPINDEX,0,0);
            usize::try_from(top).ok().and_then(|i| self.note_ids.get(i)).cloned()
        }
    }
    pub(crate) fn restore_note_scroll(&self,anchor:Option<String>) {
        if let Some(row)=anchor.and_then(|id|self.note_ids.iter().position(|record|record==&id)){
            unsafe{SendMessageW(self.list,LB_SETTOPINDEX,row,0);}
        }
    }

    pub(crate) fn formatted_note_date(stamp:&str)->String { note_date(stamp) }

    fn edited_row(&self) -> Option<&Vec<String>> {
        let id = self.active_note.as_ref()?;
        self.records.get("notes")?.iter().find(|row| row.len() >= 7 && row.first() == Some(id))
    }

    fn note_geometry(&self, island: RECT) -> Layout {
        let p = |n: i32| (n as f32 * self.scale()).round() as i32;
        let area = RECT { left: island.left+p(30), right: island.right-p(30), top: island.top+p(88), bottom: island.bottom-p(17) };
        let available = (area.right-area.left).max(0);
        let side_width = (available / 4).min(p(180));
        let sidebar = RECT { right: area.left+side_width, ..area };
        let add = rect(sidebar.right-p(40), area.top, p(30), p(29));
        let search = RECT { right: add.left-p(6), bottom: area.top+p(29), ..area };
        let list = RECT { top: area.top+p(if self.search.is_empty(){35}else{63}), right: sidebar.right-p(10), ..sidebar };
        let detail = RECT { left: sidebar.right+p(11), top: area.top+p(6), ..area };
        let close = rect(detail.right-p(27), detail.top, p(27), p(25));
        let remove = self.edited_row().is_some_and(|r| !r[5].is_empty());
        let detail_width = detail.right-detail.left;
        let compact = detail_width < p(420);
        let stacked = detail_width < p(295);
        let reminder_top = if stacked { close.bottom+p(4) } else { detail.top };
        let controls_end = if stacked { detail.right } else { close.left-p(5) };
        let dismiss_width = p(if compact { 27 } else { 65 });
        let dismiss = rect(controls_end-dismiss_width,reminder_top,dismiss_width,p(25));
        let reminder_end = if remove { dismiss.left-p(5) } else { controls_end };
        let reminder_width = p(if compact { 145 } else { 168 }).min(reminder_end-detail.left);
        let reminder = rect(reminder_end-reminder_width,reminder_top,reminder_width,p(25));
        let title = RECT { right: if stacked { close.left } else { reminder.left }-p(6), bottom:close.bottom, ..detail };
        let body = RECT { top:reminder.bottom+p(31), bottom:area.bottom-p(33), ..detail };
        let more = rect(detail.left,area.bottom-p(29),p(27),p(25));
        let widget=rect(more.right+p(5),more.top,p(108).min((detail.right-more.right-p(5)).max(0)),p(25));
        let updated = RECT { left:widget.right+p(7), right:detail.right, ..more };
        Layout { sidebar, search, add, list, detail, title, updated, close, body, reminder, dismiss, more, widget }
    }

    fn editing_widget_note(&self)->bool {
        self.active_note.as_deref()==Some(core::setting(self,"noteWidget","")) && core::setting(self,"widgets","on")=="on"
    }

    fn note_stamp(&self) -> String {
        if self.new_note { return "New note".into(); }
        self.edited_row().map(|r| note_date(&r[6])).unwrap_or_default()
    }

    fn note_title_bounds(&self,r:RECT)->RECT {
        RECT{left:r.left+self.px(7),right:r.right-self.px(4),top:r.top+self.px(5),bottom:r.bottom-self.px(3)}
    }

    fn update_sidebar_visibility(&self,batch:&ChildLayout,r:RECT) {
        batch.place(self.list,!self.note_ids.is_empty(),r.left,r.top,r.right-r.left,r.bottom-r.top);
        unsafe{InvalidateRect(self.hwnd.0,&r,0);}
    }

    pub(super) fn save_note_edits(&mut self) {
        let stamp=self.note_stamp();
        let list_was_empty=self.note_ids.is_empty();
        if let Err(e)=core::save_note(self){self.error(&e);return}
        if !self.search.is_empty(){self.sync_matches();}
        let stamp_changed=stamp!=self.note_stamp();
        let list_changed=list_was_empty!=self.note_ids.is_empty();
        if !self.expanded || !(stamp_changed || list_changed){return}
        let frame=crate::island::frame();
        let g=self.note_geometry(if frame.animating{frame.expanded_body}else{self.body()});
        let batch=ChildLayout::new(frame.animating);
        if stamp_changed {
            unsafe{InvalidateRect(self.hwnd.0,&g.updated,0);}
        }
        if list_changed {self.update_sidebar_visibility(&batch,g.list);}
        batch.apply();
        crate::workspace_layout_changed(self.hwnd.0);
    }

    pub(super) fn layout_notes(&self, visible: bool, island: RECT) {
        if !visible {
            if let Some(c) = self.note_controls.get() {
                for h in c.tools.into_iter().chain([c.close, c.schedule, c.dismiss, c.widget,c.previous,c.next]) { show(h, false); }
                unsafe {
                    if !RemovePropW(self.note_list, wide("BuddyNoteList").as_ptr()).is_null() {
                        SendMessageW(self.input_box, WM_SETFONT, self.fonts[0] as _, 0);
                        SendMessageW(self.input_box, 0x1501, 0, wide("").as_ptr() as _);
                    }
                }
            }
            return;
        }
        show(self.detail_box,false);
        if window_text(self.search_box,32768)!=self.search { label(self.search_box,&self.search); }
        let c = self.note_controls.get_or_init(|| {
            let button = |name, id| {
                let h = add(self.hwnd.0, "BUTTON", name, id, WS_TABSTOP | BS_OWNERDRAW as u32, 0, self.fonts[0]);
                chrome::install_button(h);
                h
            };
            unsafe {
                SetWindowSubclass(self.list, Some(note_list_proc), 0xB061, 0);
                SetWindowSubclass(self.input_box, Some(note_edit_proc), 0xB062, 0);
                SetWindowSubclass(self.images.editor, Some(note_edit_proc), 0xB062, 0);
                SetWindowSubclass(self.search_box, Some(note_edit_proc), 0xB062, 0);
            }
            let tools = std::array::from_fn(|i| button(TOOLS[i].1, FORMAT_FIRST+i as u16));
            chrome::install_tips(self.hwnd.0, tools.into_iter().zip(TOOLS.map(|(_,name,_)|name)));
            let previous=button("Previous match",PREVIOUS);
            let next=button("Next match",NEXT);
            chrome::install_tips(self.hwnd.0,[(previous,"Previous match (Shift+Enter)"),(next,"Next match (Enter)")]);
            NoteControls { tools, previous,next, widget:button("Show as widget", WIDGET), close: button("Close note editor", CLOSE), schedule: button("Reminder date and time", SCHEDULE), dismiss: button("Remove reminder", DISMISS) }
        });
        let g = self.note_geometry(island);
        let p = |n: i32| (n as f32 * self.scale()).round() as i32;
        let edit = self.active_note.is_some();
        let remove = self.edited_row().is_some_and(|row| !row[5].is_empty());
        unsafe {
            SetPropW(self.list, wide("BuddyNoteList").as_ptr(), 1usize as _);
            SendMessageW(self.list, LB_SETITEMHEIGHT, 0, p(ROW_HEIGHT) as _);
            SendMessageW(self.input_box, WM_SETFONT, self.fonts[1] as _, 0);
            SendMessageW(self.input_box, 0x1501, 1, wide("Untitled note").as_ptr() as _);
        }
        let batch=ChildLayout::new(crate::island::frame().animating);
        let move_to=|h,r:RECT,on|batch.place(h,on,r.left,r.top,r.right-r.left,r.bottom-r.top);
        move_to(self.search_box, RECT { left: g.search.left+p(30), right:g.search.right-p(5), top:g.search.top+p(7), bottom:g.search.bottom-p(5) }, true);
        move_to(self.buttons[0], g.add, true);
        for (h,offset) in [(c.previous,54),(c.next,26)]{
            move_to(h,rect(g.list.right-p(offset),g.search.bottom+p(3),p(26),p(24)),!self.search.is_empty());
            unsafe{windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(h,(!self.note_ids.is_empty())as _);}
        }
        move_to(self.list, g.list, !self.note_ids.is_empty());
        move_to(self.input_box, self.note_title_bounds(g.title), edit);
        for h in self.buttons.iter().skip(1) { show(*h, false); }
        let step = p(30).min((g.detail.right-g.detail.left)/TOOLS.len() as i32);
        for (i,button) in c.tools.iter().enumerate() {
            move_to(*button, rect(g.detail.left+i as i32*step,g.reminder.bottom+p(3),step-p(2),p(24)),edit);
        }
        move_to(c.close, g.close, edit);
        let name=if self.editing_widget_note(){"Hide widget"}else{"Show as widget"};
        if window_text(c.widget,64)!=name{label(c.widget,name);}
        move_to(c.widget,g.widget,edit);
        move_to(c.schedule, g.reminder, edit);
        move_to(c.dismiss, g.dismiss, edit && remove);
        move_to(self.more_go, g.more, edit || self.last_removed.is_some());
        batch.apply();
        self.images.note_layout(edit, chrome::inset(g.body,p(1)), self.zoom, self.appearance, 10);
        self.sync_matches();
    }

    pub(super) fn note_tab_stops(&self) -> Vec<Handle> {
        let mut items = vec![self.search_box, self.buttons[0], self.list, self.input_box];
        if let Some(c) = self.note_controls.get() { items.splice(1..1,[c.previous,c.next]);items.extend([c.schedule, c.dismiss, c.close]); items.extend(c.tools); items.extend([self.images.editor, c.widget]); }
        items.push(self.more_go);
        items
    }

    pub(super) fn paint_notes(&self, dc: HDC, island: RECT) {
        let p = |n: i32| (n as f32*self.scale()).round() as i32;
        let (bg, _, ink, accent) = self.appearance;
        let edge = mix(bg,ink,42);
        let muted = mix(bg,ink,162);
        let face = control(self.appearance);
        let focused = unsafe { GetFocus() };
        let g = self.note_geometry(island);
        let border = |h| if focused==h { accent } else { edge };
        fill(dc, RECT { left:g.sidebar.right-p(1), ..g.sidebar }, edge);
        panel(dc,g.search,p(6),face,border(self.search_box));
        icon(dc,g.search.left+p(8),g.search.top+p(7),p(15),Icon::Search,muted,face);
        if !self.search.is_empty(){
            text(dc,rect(g.list.left+p(5),g.search.bottom+p(3),g.list.right-g.list.left-p(60),p(24)),&self.match_count(),self.fonts[0],muted,LEFT);
        }
        if self.note_ids.is_empty() {
            let (title, sub) = if self.search.is_empty() { ("No notes yet", "Create a note to keep an idea close.") }
                else { ("No matching notes", "Try another search.") };
            let tw = width(dc,sub,self.fonts[8]).max(width(dc,title,self.fonts[1]));
            let x = ((g.list.left+g.list.right-p(31)-tw)/2).max(g.list.left);
            let y = (g.list.top+g.list.bottom)/2;
            icon(dc,x,y-p(11),p(22),Icon::Pencil,muted,bg);
            text(dc,RECT{left:x+p(31),top:y-p(14),right:g.list.right,bottom:y+p(1)},title,self.fonts[1],ink,LEFT);
            text(dc,RECT{left:x+p(31),top:y+p(2),right:g.list.right,bottom:y+p(15)},sub,self.fonts[8],muted,LEFT);
        }
        if self.active_note.is_some() {
            panel(dc,g.title,p(5),face,border(self.input_box));
            text(dc,g.updated,&self.note_stamp(),self.fonts[8],muted,RIGHT);
            panel(dc,g.body,p(6),face,border(self.images.editor));
        } else {
            let title = "Select a note or create a new one.";
            let x = (g.detail.left+g.detail.right-p(31)-width(dc,title,self.fonts[8]))/2;
            let y = (g.detail.top+g.detail.bottom)/2;
            icon(dc,x,y-p(11),p(22),Icon::Clock,muted,bg);
            text(dc,rect(x+p(31),y-p(12),g.detail.right-x-p(31),p(24)),title,self.fonts[8],muted,LEFT);
        }
    }

    pub(super) fn draw_note_item(&self, di: &DRAWITEMSTRUCT) -> bool {
        if self.page != "notes" { return false; }
        let id = di.CtlID as u16;
        let r = di.rcItem;
        let dc = di.hDC;
        let p = |n: i32| (n as f32*self.scale()).round() as i32;
        let (bg, _, ink, accent) = self.appearance;
        let muted = mix(bg,ink,162);
        let edge = mix(bg,ink,42);
        let focus = di.itemState & ODS_FOCUS != 0 && di.itemState & ODS_NOFOCUSRECT == 0;
        if di.CtlType == ODT_LISTBOX && id == LIST {
            fill(dc,r,bg);
            let Some(id) = self.note_ids.get(di.itemID as usize) else { return true };
            let Some(row) = self.records.get("notes").and_then(|v|v.iter().find(|r|r.first()==Some(id) && r.len()>=7)) else{return true};
            let selected = self.active_note.as_ref()==Some(id) && !self.new_note;
            let hovered = unsafe { GetPropW(self.list,wide("BuddyNoteHover").as_ptr()) as usize };
            let hot = hovered >> 2 == di.itemID as usize + 1;
            let area = RECT { bottom:r.bottom-p(4), ..r };
            let selection=if selected{chrome::scroll::selection_colors()}else{None};
            let base=selection.map(|pair|pair.0).unwrap_or_else(||if selected{mix(bg,accent,27)}else if hot{mix(bg,ink,16)}else{bg});
            let (ink,muted,accent)=selection.map_or((ink,muted,accent),|(_,selected_ink)|(selected_ink,selected_ink,selected_ink));
            panel(dc,area,p(8),base,if focus {accent} else if selected {mix(bg,accent,100)} else {base});
            if selected { fill(dc,rect(area.left+p(1),area.top+p(8),p(2),area.bottom-area.top-p(16)),accent); }
            let pinned = row[3]=="1";
            let left = area.left+p(10);
            let title_left = if pinned { left+p(16) } else { left };
            if pinned { icon(dc,left,area.top+p(6),p(12),Icon::Pin,accent,base); }
            let title = if row[1].is_empty() { "Untitled note" } else { &row[1] };
            text(dc,RECT{left:title_left,right:area.right-p(8),top:area.top+p(3),bottom:area.top+p(21)},title,self.fonts[1],ink,LEFT);
            let snippet=row[2].split_whitespace().take(36).collect::<Vec<_>>().join(" ");
            let preview=if snippet.is_empty(){"Empty note"}else{snippet.as_str()};
            // The title has its own line. Reserve the trailing controls only on
            // the bottom line, so similar titles can be distinguished at any DPI.
            let (pin,delete) = note_action_rects(r);
            text(dc,RECT{left,right:area.right-p(8),top:area.top+p(20),bottom:pin.top},preview,self.fonts[3],muted,LEFT);
            text(dc,RECT{left,right:pin.left-p(4),top:pin.top,bottom:pin.bottom},&note_date(&row[6]),self.fonts[8],muted,LEFT);
            for (i, (glyph, target)) in [(Icon::Pin,pin),(Icon::Trash,delete)].into_iter().enumerate() {
                let over = hot && hovered & 3 == i+1;
                let fg = if over && i==1 {mix(ink,0x4040ff,175)} else if i==0 && pinned {accent} else if over {ink} else {muted};
                let face = if over {mix(base,fg,22)} else {base};
                if over {panel(dc,chrome::inset(target,p(1)),p(5),face,face);}
                icon(dc,(target.left+target.right-p(14))/2,(target.top+target.bottom-p(14))/2,p(14),glyph,fg,face);
            }
            return true;
        }
        if di.CtlType == ODT_BUTTON {
            if let Some((_,_,glyph))=id.checked_sub(FORMAT_FIRST).and_then(|i|TOOLS.get(i as usize)) {
                let hot = chrome::hovered(di.hwndItem) || di.itemState & ODS_SELECTED != 0;
                let face = if hot { mix(bg,ink,32) } else { control(self.appearance) };
                fill(dc,r,bg);
                panel(dc,r,p(4),face,if focus { accent } else { edge });
                text(dc,r,glyph,self.fonts[1],ink,DT_CENTER|DT_VCENTER|DT_SINGLELINE);
                return true;
            }
        }
        if di.CtlType != ODT_BUTTON || !matches!(id, CLOSE|SCHEDULE|DISMISS|MORE_GO|WIDGET|PREVIOUS|NEXT) {return false;}
        let hot = chrome::hovered(di.hwndItem) || di.itemState & ODS_SELECTED != 0;
        let face = if hot {mix(bg,ink,23)} else if id == SCHEDULE {control(self.appearance)} else {bg};
        fill(dc,r,bg);
        panel(dc,r,p(6),face,if focus {accent} else if matches!(id,SCHEDULE|DISMISS|WIDGET) {edge} else {face});
        let cy = (r.top+r.bottom)/2;
        let glyph = match id { PREVIOUS=>Icon::Up,NEXT=>Icon::Down,WIDGET=>Icon::Widgets, CLOSE=>Icon::Close, SCHEDULE=>Icon::Bell, DISMISS=>Icon::BellOff, _=>Icon::More };
        let x = if matches!(id,SCHEDULE|WIDGET) || (id==DISMISS && r.right-r.left>p(32)){r.left+p(7)}else{(r.left+r.right-p(16))/2};
        icon(dc,x,cy-p(7),p(14),glyph,if id==SCHEDULE {accent} else if hot {ink} else {muted},face);
        if id==WIDGET {
            text(dc,RECT{left:x+p(20),..r},&window_text(di.hwndItem,64),self.fonts[3],ink,LEFT);
        } else if id == SCHEDULE {
            let stamp = self.edited_row().filter(|r|!r[5].is_empty()).map(|r|note_date(&r[5])).unwrap_or_else(||"Set reminder".into());
            text(dc,RECT{left:x+p(20),right:r.right-p(22),..r},&stamp,self.fonts[8],muted,LEFT);
            icon(dc,r.right-p(19),cy-p(6),p(12),Icon::Calendar,muted,face);
        } else if id == DISMISS && r.right-r.left>p(32) {
            text(dc,RECT{left:x+p(18),..r},"Remove",self.fonts[8],muted,LEFT);
        }
        true
    }

    pub(super) fn note_command(&mut self, id:u16, code:u16)->bool {
        if self.page!="notes" { return false; }
        if id==SEARCH && code==EN_CHANGE as u16 {
            if let Err(err)=self.filter_notes(window_text(self.search_box,32768)){self.error(&err);}
            return true
        }
        if matches!(id,PREVIOUS|NEXT) && code==BN_CLICKED as u16{
            if let Err(err)=self.step_match(id==PREVIOUS){self.error(&err);}
            return true
        }
        if matches!(id, INPUT|inline_images::NOTE_EDITOR) && code==EN_CHANGE as u16 && self.active_note.is_some() {
            self.dirty_note=true;
            unsafe { SetTimer(self.input_box, AUTOSAVE as usize, 350, None); }
            return true;
        }
        if code==BN_CLICKED as u16 && self.active_note.is_some() {
            if let Some(&(tool,_,_))=id.checked_sub(FORMAT_FIRST).and_then(|i|TOOLS.get(i as usize)) {
                crate::shell::focus(self.images.editor);
                self.images.apply_format(tool);
                self.dirty_note=true;
                unsafe { SetTimer(self.input_box,AUTOSAVE as usize,350,None); }
                return true;
            }
        }
        match id {
            AUTOSAVE => {
                if self.dirty_note && self.active_note.is_some() {
                    self.save_note_edits();
                }
            }
            CLOSE if code==BN_CLICKED as u16 => {
                if self.dirty_note {if let Err(e)=core::save_note(self){self.error(&e);return true;}}
                self.active_note=None; self.new_note=false; self.dirty_note=false;
                core::note_rows(self); self.layout();
                crate::shell::focus(if self.note_ids.is_empty(){self.buttons[0]}else{self.list});
            }
            WIDGET if code==BN_CLICKED as u16 => {
                self.run_action(if self.editing_widget_note(){"hide-widget"}else{"widget"});
            }
            SCHEDULE|DISMISS if code==BN_CLICKED as u16 => self.run_action(if id==SCHEDULE{"schedule"}else{"dismiss"}),
            ROW_PIN|ROW_DELETE|LIST_MENU => {
                let index = code as usize;
                let Some(target)=self.note_ids.get(index).cloned() else{return true;};
                let previous=self.active_note.clone();
                let key = if id==LIST_MENU {
                    let pinned=self.records.get("notes").and_then(|rows|rows.iter().find(|r|r.first()==Some(&target))).is_some_and(|r|r.get(3).map(String::as_str)==Some("1"));
                    let choices=[if pinned{"Unpin note"}else{"Pin note"},"Delete note","Show as widget","Copy note"].map(str::to_owned);
                    let Some(choice)=self.choose(self.list,&choices)else{return true;};
                    ["pin","delete","widget","copy"][choice]
                }else if id==ROW_PIN{"pin"}else{"delete"};
                self.select_row(index);
                if let Err(e)=core::action(self,"notes","select"){self.error(&e);return true;}
                if self.active_note.as_ref()!=Some(&target) { return true; }
                self.run_action(key);
                if previous!=Some(target) {
                    let pin_scroll=if key=="pin"{self.note_scroll_anchor()}else{None};
                    if let Some(prev)=previous {
                        if let Some(i)=self.note_ids.iter().position(|n|n==&prev){self.select_row(i);self.run_action("select");}
                    }else{self.active_note=None;core::note_rows(self);self.layout();}
                    self.restore_note_scroll(pin_scroll);
                }
            }
            MORE_GO if code==BN_CLICKED as u16 => {
                let available=self.actions.iter().copied().filter(|(key,_)| match *key {
                    "undo"=>self.last_removed.is_some(), "new"=>false, _=>self.active_note.is_some()
                }).collect::<Vec<_>>();
                let labels=available.iter().map(|(_,s)|s.to_string()).collect::<Vec<_>>();
                if let Some(index)=self.choose(self.more_go,&labels){self.run_action(available[index].0);}
            }
            _=>return false
        }
        true
    }
}

// Painted row actions track the list's actual item rectangles, including after a
// native scrollbar move. Keyboard users have the same actions on the menu key.
fn note_action_rects(row:RECT)->(RECT,RECT) {
    let scale=(row.bottom-row.top) as f32 / ROW_HEIGHT as f32;
    let p=|n:i32|(n as f32*scale).round() as i32;
    let right=row.right-p(3);
    let bottom=row.bottom-p(4);
    let delete=RECT{left:right-p(27),right,top:bottom-p(24),bottom};
    let pin=RECT{left:delete.left-p(27),right:delete.left,..delete};
    (pin,delete)
}

unsafe fn row_hit(list:Handle, lp:isize)->Option<(usize,usize)> {
    let x=lp as i16 as i32;
    let y=(lp>>16) as i16 as i32;
    let hit=SendMessageW(list,LB_ITEMFROMPOINT,0,lp) as u32;
    if hit>>16!=0 {return None;}
    let i=(hit & 0xffff) as usize;
    let mut r=RECT::default();
    if SendMessageW(list,LB_GETITEMRECT,i,&mut r as *mut _ as _)<0 || y<r.top || y>=r.bottom {return None;}
    let (pin,delete)=note_action_rects(r);
    let contains=|r:RECT|x>=r.left && x<r.right && y>=r.top && y<r.bottom;
    let zone=if contains(pin){1}else if contains(delete){2}else{0};
    Some((i,zone))
}

unsafe extern "system" fn note_list_proc(h:Handle,msg:u32,wp:usize,lp:isize,id:usize,_:usize)->isize {
    let key=wide("BuddyNoteHover");
    if msg==WM_NCDESTROY {RemoveWindowSubclass(h,Some(note_list_proc),id);}
    if !GetPropW(h,wide("BuddyNoteList").as_ptr()).is_null() {
        match msg {
            WM_LBUTTONDOWN|WM_LBUTTONDBLCLK if row_hit(h,lp).is_some_and(|(_,zone)|zone!=0)=>return 0,
            WM_LBUTTONUP=>{
                if let Some((i,zone))=row_hit(h,lp).filter(|(_,zone)|*zone!=0){
                    SendMessageW(GetParent(h),WM_COMMAND,(if zone==1{ROW_PIN}else{ROW_DELETE}) as usize|(i<<16),h as _);
                    return 0;
                }
            }
            WM_CONTEXTMENU=>{
                let index=if lp == -1 {SendMessageW(h,LB_GETCURSEL,0,0)}else{
                    let mut p=POINT{x:lp as i16 as i32,y:(lp>>16)as i16 as i32};
                    ScreenToClient(h,&mut p);
                    row_hit(h,(p.x as isize&65535)|((p.y as isize)<<16)).map_or(-1,|(i,_)|i as isize)
                };
                if index>=0{SendMessageW(GetParent(h),WM_COMMAND,LIST_MENU as usize|((index as usize)<<16),h as _);}
                return 0;
            }
            WM_MOUSEMOVE=>{
                let value=row_hit(h,lp).map_or(0,|(i,zone)|((i+1)<<2)|zone);
                if GetPropW(h,key.as_ptr()) as usize!=value{
                    if value==0 {RemovePropW(h,key.as_ptr());}else{SetPropW(h,key.as_ptr(),value as _);}
                    InvalidateRect(h,null(),0);
                    let mut event=TRACKMOUSEEVENT{cbSize:std::mem::size_of::<TRACKMOUSEEVENT>()as _,dwFlags:TME_LEAVE,hwndTrack:h,dwHoverTime:0};
                    TrackMouseEvent(&mut event);
                }
            }
            WM_MOUSELEAVE=>{RemovePropW(h,key.as_ptr());InvalidateRect(h,null(),0);}
            _=>{}
        }
    }
    DefSubclassProc(h,msg,wp,lp)
}

unsafe extern "system" fn note_edit_proc(h:Handle,msg:u32,wp:usize,lp:isize,id:usize,_:usize)->isize {
    match msg {
        WM_SETFOCUS|WM_KILLFOCUS=>{
            let parent=GetParent(h);
            let in_notes=!GetPropW(GetDlgItem(parent,LIST as i32),windows_sys::w!("BuddyNoteList")).is_null();
            if in_notes {
                // Only the frame of this edit changes color. Repainting the whole
                // workspace here can expose an empty list while focus moves to a tab.
                let mut bounds=RECT::default();
                if GetWindowRect(h,&mut bounds)!=0 {
                    MapWindowPoints(std::ptr::null_mut(),parent,(&mut bounds as *mut RECT).cast(),2);
                    let (left,top,right,bottom)=match GetDlgCtrlID(h) as u16 {
                        SEARCH=>(30,7,5,5),
                        INPUT=>(7,5,4,3),
                        _=>(1,1,1,1),
                    };
                    // Focus can change during layout while Ui is borrowed.
                    // Cover the largest supported zoom in that case.
                    let scale=crate::read_ui(|ui|ui.scale())
                        .unwrap_or_else(||crate::shell::dpi(parent) as f32/96.0*1.75);
                    let pad=|n:i32| (n as f32*scale).ceil() as i32+1;
                    bounds.left-=pad(left);bounds.top-=pad(top);
                    bounds.right+=pad(right);bounds.bottom+=pad(bottom);
                    InvalidateRect(parent,&bounds,0);
                }
            } else {InvalidateRect(parent,null(),0);}
        }
        WM_GETDLGCODE if GetDlgCtrlID(h)==SEARCH as i32 && wp==13=>return 4,
        WM_KEYDOWN if GetDlgCtrlID(h)==SEARCH as i32 && wp==13=>{
            let back=windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(16)<0;
            SendMessageW(GetParent(h),WM_COMMAND,if back{PREVIOUS}else{NEXT}as _,0);
            return 0
        }
        WM_CHAR if GetDlgCtrlID(h)==SEARCH as i32 && wp==13=>return 0,
        WM_PAINT|WM_PRINT|WM_PRINTCLIENT if GetDlgCtrlID(h)!=SEARCH as i32=>{
            let result=DefSubclassProc(h,msg,wp,lp);
            let dc=if msg==WM_PAINT{GetDC(h)}else{wp as HDC};
            note_search::paint(h,dc);
            if msg==WM_PAINT && !dc.is_null(){ReleaseDC(h,dc);}
            return result
        }
        WM_TIMER if wp==AUTOSAVE as usize=>{
            KillTimer(h,wp);
            SendMessageW(GetParent(h),WM_COMMAND,AUTOSAVE as usize,0);
            return 0;
        }
        WM_NCDESTROY=>{RemoveWindowSubclass(h,Some(note_edit_proc),id);}
        _=>{}
    }
    DefSubclassProc(h,msg,wp,lp)
}
