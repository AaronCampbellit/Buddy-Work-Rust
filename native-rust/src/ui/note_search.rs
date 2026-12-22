//! Search is a paint layer. Never change RichEdit formatting, the undo stack,
//! or saved RTF just to indicate a hit.
use super::*;
use std::ops::Range;
use windows_sys::Win32::Foundation::{POINT,RECT};

#[derive(Default)]
pub(super) struct Matches {
    key: Option<(String,String,u64)>,
    title: Vec<Range<usize>>,
    body: Vec<Range<usize>>,
    current: usize,
}

// map lowercased byte offsets back to UTF-16 positions in the original control.
// A lowercase mapping may grow (İ), and an emoji occupies two Windows positions.
fn ranges(text:&str,query:&str)->Vec<Range<usize>> {
    if query.is_empty(){return vec![]}
    let mut folded=String::with_capacity(text.len());
    let mut positions=Vec::with_capacity(text.len()+1);
    let mut offset=0;
    for c in text.chars(){
        folded.extend(c.to_lowercase());
        positions.resize(folded.len(),offset);
        offset+=c.len_utf16();
    }
    positions.push(offset);
    folded.match_indices(query).map(|(i,s)|{
        let mut end=i+s.len();
        while end<folded.len() && positions[end]==positions[end-1]{end+=1;}
        positions[i]..positions[end]
    }).collect()
}

impl Ui {
    pub(crate) fn filter_notes(&mut self,query:String)->Result<(),String>{
        if self.dirty_note{core::save_note(self)?;}
        self.search=query;
        core::note_rows(self);
        if self.selected().is_none() && !self.note_ids.is_empty(){
            self.select_row(0);
            core::action(self,"notes","select")?;
        }
        self.layout();
        unsafe{InvalidateRect(self.hwnd.0,std::ptr::null(),0);}
        Ok(())
    }

    pub(super) fn sync_matches(&self){
        let mut hits=self.note_matches.borrow_mut();
        let key=self.active_note.as_ref().filter(|_|!self.search.is_empty())
            .map(|id|(id.clone(),self.search.clone(),self.records.preview_revision()));
        if key==hits.key{return}
        let reveal=key.as_ref().map(|k|(&k.0,&k.1))!=hits.key.as_ref().map(|k|(&k.0,&k.1));
        let mut next=Matches{key,..Default::default()};
        if next.key.is_some(){
            let q=self.search.to_lowercase();
            next.title=ranges(&self.input(),&q);
            if let Ok((text,images))=self.images.contents(){
                next.body=ranges(&text,&q);
                for hit in &mut next.body{
                    // Inline OLE objects each take one position in RichEdit.
                    hit.end+=images.partition_point(|im|im.offset<hit.end);
                    hit.start+=images.partition_point(|im|im.offset<=hit.start);
                }
            }
        }
        if !reveal{next.current=hits.current.min(next.len().saturating_sub(1));}
        *hits=next;
        drop(hits);
        self.present_match(reveal);
    }
    pub(crate) fn match_count(&self)->String{
        let total:usize=self.note_counts.iter().sum();
        let before=self.selected().map(|row|self.note_counts.iter().take(row).sum::<usize>());
        let hits=self.note_matches.borrow();
        let index=before.filter(|_|hits.len()>0).map_or(0,|n|n+hits.current+1);
        format!("{index} / {total}")
    }
    pub(super) fn step_match(&mut self,back:bool)->Result<(),String>{
        if self.dirty_note{core::save_note(self)?;}
        if self.search.is_empty() || self.note_ids.is_empty(){return Ok(())}
        self.sync_matches();
        let count=self.note_ids.len();
        let mut hits=self.note_matches.borrow_mut();
        if back && hits.current>0{hits.current-=1;}
        else if !back && hits.current+1<hits.len(){hits.current+=1;}
        else {
            drop(hits);
            let row=match self.selected(){
                Some(i) if back=>(i+count-1)%count,
                Some(i)=>(i+1)%count,
                None if back=>count-1,
                None=>0,
            };
            self.select_row(row);
            core::action(self,"notes","select")?;
            self.layout();
            hits=self.note_matches.borrow_mut();
            hits.current=if back{hits.len().saturating_sub(1)}else{0};
        }
        drop(hits);
        self.present_match(true);
        Ok(())
    }
    fn present_match(&self,reveal:bool){unsafe{
        let hits=self.note_matches.borrow();
        if reveal{
            if let Some(hit)=hits.title.get(hits.current){
                SendMessageW(self.input_box,0xb1,hit.end,hit.end as _); // EM_SETSEL
                SendMessageW(self.input_box,0xb7,0,0); // EM_SCROLLCARET
            }else if let Some(hit)=hits.body.get(hits.current.saturating_sub(hits.title.len())){
                let h=self.images.editor;
                let line=SendMessageW(h,0x436,0,hit.start as _); // EM_EXLINEFROMCHAR
                let first=SendMessageW(h,0xce,0,0);
                SendMessageW(h,0xb6,0,(line-1).max(0)-first); // EM_LINESCROLL
            }
        }
        for h in [self.input_box,self.images.editor,self.hwnd.0]{InvalidateRect(h,std::ptr::null(),0);}
    }}
}
impl Matches{
    fn len(&self)->usize{self.title.len()+self.body.len()}
}

unsafe fn position(h:Handle,rich:bool,index:usize)->POINT{
    if rich{
        let mut p=POINT::default();
        SendMessageW(h,0xd6,&mut p as *mut _ as _,index as _);
        p
    }else{
        let pos=SendMessageW(h,0xd6,index,0);
        if pos == -1 && index>0{
            let previous=SendMessageW(h,0xd6,index-1,0);
            let mut p=POINT{x:previous as i16 as i32,y:(previous>>16)as i16 as i32};
            let text=wide(&window_text(h,32768));
            if let Some(c)=text.get(index-1){
                let dc=GetDC(h);
                let old=SelectObject(dc,SendMessageW(h,WM_GETFONT,0,0) as _);
                let mut size=Default::default();
                GetTextExtentPoint32W(dc,c,1,&mut size);
                SelectObject(dc,old);ReleaseDC(h,dc);
                p.x+=size.cx;
            }
            return p
        }
        POINT{x:pos as i16 as i32,y:(pos>>16)as i16 as i32}
    }
}
pub(super) unsafe fn paint(h:Handle,dc:HDC){
    if dc.is_null(){return}
    crate::read_ui(|ui|{
        if ui.page!="notes" || ui.search.is_empty() || ui.dirty_note{return}
        let rich=h==ui.images.editor;
        if !rich && h!=ui.input_box{return}
        let Ok(hits)=ui.note_matches.try_borrow() else{return};
        let (ranges,base)=if rich{(&hits.body,hits.title.len())}else{(&hits.title,0)};
        if ranges.is_empty(){return}
        let mut area=RECT::default();
        SendMessageW(h,0xb2,0,&mut area as *mut _ as _);
        let saved=SaveDC(dc);
        IntersectClipRect(dc,area.left,area.top,area.right,area.bottom);
        let dark=ui.appearance.1&255<128;
        let height=ui.px(if rich{15}else{17});
        let first=if rich{SendMessageW(h,0xbb,SendMessageW(h,0xce,0,0) as _,0).max(0)as usize}else{0};
        let start=ranges.partition_point(|r|r.end<=first);
        for (i,range) in ranges.iter().enumerate().skip(start){
            let mut cp=range.start.max(first);
            let mut p=position(h,rich,cp);
            if p.y>=area.bottom {break}
            let active=base+i==hits.current;
            // Idempotent raster operations preserve text even on partial paints.
            let color=match (dark,active){(true,true)=>0x0063aa,(true,false)=>0x005651,(false,true)=>0x49baff,(false,false)=>0x98efff};
            let brush=CreateSolidBrush(color);
            let old=SelectObject(dc,brush);
            while cp<range.end && p.y<area.bottom {
                let mut end=range.end;
                let mut q=position(h,rich,end);
                if rich && q.y!=p.y{
                    let line=SendMessageW(h,0x436,0,cp as _);
                    let next=SendMessageW(h,0xbb,(line+1)as _,0);
                    if next<=cp as isize{break}
                    end=end.min(next as usize);
                    q.x=position(h,true,end-1).x+ui.px(6);
                }
                let left=p.x.min(q.x);
                let width=(q.x-p.x).abs().max(2);
                PatBlt(dc,left,p.y,width,height,if dark{0x00fa0089}else{0x00a000c9});
                if active{chrome::fill(dc,chrome::rect(left,p.y+height-ui.px(2),width,ui.px(2)),ui.appearance.3);}
                cp=end;
                if cp<range.end{p=position(h,rich,cp);}
            }
            SelectObject(dc,old);DeleteObject(brush);
        }
        RestoreDC(dc,saved);
    });
}

#[test]
fn unicode_phrase_offsets(){
    assert_eq!(ranges("🐸 Frog pond\nFROG POND","frog pond"),vec![3..12,13..22]);
    assert_eq!(ranges("İ 🐸i","i"),vec![0..1,4..5]);
    assert!(ranges("frog","").is_empty());
}
