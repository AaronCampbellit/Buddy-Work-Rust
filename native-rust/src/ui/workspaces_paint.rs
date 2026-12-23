use super::*;

#[derive(Clone,Copy,PartialEq)]
#[repr(usize)]
pub(super) enum Symbol{Clipboard,Type,Link,Image,Trash,Folder,FolderOpen,Download,File,FileText,App,Globe,More,Pin,Pencil,Save,Copy,Close,Search,Plus,ClipboardCopy=23,Pointer,Arrow,Square,Circle,Highlight,Redact,Number,Crop,Undo,Redo,History,ZoomOut,ZoomIn,Minus,Eye}
pub(super) fn symbol(dc:HDC,x:i32,y:i32,side:i32,sym:Symbol,ink:u32,base:u32){
    use std::sync::OnceLock;
    static ART:OnceLock<image::GrayImage>=OnceLock::new();
    let art=ART.get_or_init(||image::load_from_memory(include_bytes!("workspaces_icons.png")).expect("workspace icon atlas").into_luma8());
    chrome::atlas_icon(dc,x,y,side,art,sym as usize,ink,base);
}

impl State{
    fn palette(&self)->(u32,u32,u32,u32,u32,u32){
        let (bg,field,ink,accent)=self.colors.get();(bg,field,ink,accent,mix(bg,ink,44),mix(bg,ink,162))
    }
    fn ico(&self,dc:HDC,x:i32,y:i32,side:i32,id:Symbol,color:u32,base:u32){symbol(dc,self.px(x),self.px(y),self.px(side),id,color,base);}
    fn line(&self,dc:HDC,r:RECT,s:&str,font:usize,color:u32,flags:u32){text(dc,r,s,self.fonts.get()[font],color,flags);}
    fn caption(&self,dc:HDC,r:RECT,s:&str,ico:Option<Symbol>,font:usize,color:u32,base:u32){
        if let Some(icon)=ico{
            let size=self.px(13);let length=if s.is_empty(){0}else{chrome::width(dc,s,self.fonts.get()[font])+self.px(5)};
            let x=r.left+((r.right-r.left-size-length)/2).max(self.px(1));symbol(dc,x,r.top+(r.bottom-r.top-size)/2,size,icon,color,base);
            if !s.is_empty(){self.line(dc,RECT{left:x+size+self.px(5),..r},s,font,color,LEFT);}
        }else{self.line(dc,r,s,font,color,CENTER)}
    }
    pub(super) fn paint(&self,dc:HDC,grid:bool){
        let (bg,field,ink,accent,edge,muted)=self.palette();let area=client(if grid{self.grid.get()}else{self.view.get()});
        fill(dc,area,bg);let page=self.page.get();
        if grid{
            if !self.cards.borrow().is_empty(){return}
            let populated=self.counts.get()[0]>0;
            let (title,detail,glyph)=match page{
                "clipboard" if populated=>("No matching clipboard items","Try another search or filter.",Symbol::Search),
                "clipboard"=>("No clipboard history yet","Copy text, links, or an image and Buddy will keep it here on this device.",Symbol::ClipboardCopy),
                "downloads"=>("No recent downloads.","",Symbol::Download),
                _ if populated=>("No matching items","Try another search or item type.",Symbol::FolderOpen),
                _=>("No items in Quick Access","Add files, folders, apps, or links to keep them handy.",Symbol::FolderOpen),
            };
            let width=chrome::width(dc,title,self.fonts.get()[3]).max(chrome::width(dc,detail,self.fonts.get()[0]));
            let start=((area.right-width-self.px(43))/2).max(self.px(2));let cy=area.bottom/2;
            symbol(dc,start,cy-self.px(13),self.px(27),glyph,muted,bg);let x=start+self.px(43);
            if detail.is_empty(){self.line(dc,rect(x,cy-self.px(10),area.right-x,self.px(20)),title,0,muted,LEFT);}
            else{self.line(dc,rect(x,cy-self.px(18),area.right-x,self.px(19)),title,3,ink,LEFT);
                self.line(dc,rect(x,cy+self.px(2),area.right-x,self.px(17)),detail,0,muted,LEFT);}
            return
        }
        if self.form.get()&&shelf(page){
            let w=self.dp(area.right);
            let width=self.form_width(w);
            let path=self.typed_path.get();
            let app=self.app.get();
            let editing=self.quick.editing.get().is_some();
            let icon=if path{Symbol::FolderOpen}else if app{Symbol::App}else{Symbol::Globe};
            let title=match (path,app,editing){
                (true,_,_)=>"Link a file or folder",
                (_,true,true)=>"Edit app",
                (_,true,false)=>"Add app",
                (_,false,true)=>"Edit link",
                (_,false,false)=>"Add link",
            };
            self.ico(dc,5,5,18,icon,accent,bg);
            self.line(dc,self.area(31,0,width-28,27),title,3,ink,LEFT);
            let address=if path{"File or folder path"}else if app{"Application (.exe)"}else{"Web address"};
            for (id,y,caption,span) in [(TARGET,47,address,width-if path{0}else{96}),(NAME,100,"Display name (optional)",width)]{
                if path&&id==NAME{continue}
                self.line(dc,self.area(5,y-19,width,17),caption,1,ink,LEFT);
                let border=if unsafe{GetFocus()}==self.hwnd(id){accent}else{edge};
                panel(dc,self.area(4,y,span,31),self.px(7),field,border);
            }
            if width<w-8{
                let x=width+22;
                let span=w-x-5;
                let target=window_text(self.hwnd(TARGET),32768);
                let target=if app{target.trim().trim_matches('"').to_owned()}else{workspace::quick::website(target.trim()).unwrap_or(target)};
                let name=window_text(self.hwnd(NAME),128);
                let suggested=workspace::quick::suggestion(app,&target);
                let name=if !name.trim().is_empty(){name.trim()}else if !suggested.is_empty(){suggested}else if app{"App name"}else{"Website name"};
                let meta=if !target.is_empty(){target.as_str()}else if app{"Choose an application"}else{"Enter a web address"};
                self.line(dc,self.area(x,28,span,17),"Preview",1,ink,LEFT);
                panel(dc,self.area(x,47,span,84),self.px(10),field,edge);
                self.ico(dc,x+12,76,25,icon,accent,field);
                self.line(dc,self.area(x+47,59,span-58,15),if app{"APPLICATION"}else{"WEBSITE"},2,muted,LEFT);
                self.line(dc,self.area(x+47,76,span-58,22),name,1,ink,LEFT);
                self.line(dc,self.area(x+47,99,span-58,16),meta,2,muted,LEFT);
            }
            let error=self.quick.problem.borrow();
            let y=(self.dp(area.bottom)-36).clamp(135,159);
            let hint=if path{"Use the full path to an existing file or folder."}else if app{"Browse, drop an .exe here, or paste its path."}else{"Buddy adds https:// if you leave it out."};
            let danger=if bg&255>150{0x2d23b4}else{0x8b8bff};
            self.line(dc,self.area(5,y,w-215,30),if error.is_empty(){hint}else{&error},0,if error.is_empty(){muted}else{danger},LEFT);
            return
        }
        let sr=self.search_rect.get();
        if sr.right>0{
            let r=self.area(sr.left,sr.top,sr.right-sr.left,sr.bottom-sr.top);
            panel(dc,r,self.px(16),field,if unsafe{GetFocus()}==self.hwnd(QUERY){accent}else{edge});
            self.ico(dc,sr.left+9,sr.top+7,14,Symbol::Search,muted,field);
        }
        if page=="downloads"{let (active,recent)=self.download_counts.get();self.line(dc,self.area(0,0,200,30),&format!("{active} active · {recent} recent"),2,muted,LEFT);}
    }
    pub(super) fn draw(&self,di:&DRAWITEMSTRUCT){
        let id=di.CtlID as u16;let dc=di.hDC;let r=di.rcItem;let (bg,field,ink,accent,edge,muted)=self.palette();
        let hovered=chrome::hovered(di.hwndItem)||di.itemState&ODS_SELECTED!=0;
        let focus=di.itemState&ODS_FOCUS!=0&&di.itemState&ODS_NOFOCUSRECT==0;
        let disabled=di.itemState&ODS_DISABLED!=0;
        if let Some((card,part))=self.card(id){
            let w=self.dp(r.right-r.left);let h=self.dp(r.bottom-r.top);
            if part==0{
                let index=self.first.get()+(id-FIRST_CARD)as usize/STRIDE;
                let drop=shelf(card.section)&&self.quick.destination.get()==Some(index);
                let face=if drop{mix(field,accent,48)}else if hovered&&!disabled{mix(field,ink,14)}else{field};fill(dc,r,bg);
                let border=if focus||drop||(shelf(card.section)&&self.highlight.get()==Some(index))||(card.section=="clipboard"&&self.highlight.get()==Some(card.index)){accent}else if card.pinned{mix(bg,accent,114)}else{edge};
                let radius=match card.section{"clipboard"=>14,"downloads"=>8,_=>10};
                panel(dc,r,self.px(radius),face,border);
                // SelectClipRgn works in device coordinates, whereas WM_PRINT maps
                // each child to its offset within the island's off-screen DC.
                let inner=inset(r,1);
                let mut corners=[POINT{x:inner.left,y:inner.top},POINT{x:inner.right+1,y:inner.bottom+1}];
                let cl=unsafe{
                    LPtoDP(dc,corners.as_mut_ptr(),2);
                    CreateRoundRectRgn(corners[0].x,corners[0].y,corners[1].x,corners[1].y,self.px(radius*2),self.px(radius*2))
                };
                let saved=unsafe{SaveDC(dc)};unsafe{ExtSelectClipRgn(dc,cl,RGN_AND);DeleteObject(cl);}
                let term=if disabled{muted}else{ink};
                match card.section{
                    "clipboard"=>{
                        if card.kind=="Image"{
                            let image_box=self.area(1,1,w-2,h-34);
                            if let Some(Some(pic))=self.pictures.borrow().get(&card.image){pic.draw(dc,image_box,true,face)}else{self.ico(dc,(w-24)/2,(h-32-24)/2,24,Symbol::Image,muted,face);}
                        }else{
                            let fh=self.px(15);let text_box=self.area(11,9,w-22,if card.kind=="Link"{60}else{90});
                            let font=self.fonts.get()[usize::from(card.kind=="Link")];let max=(text_box.bottom-text_box.top)/fh.max(1);
                            let lines=lines(dc,&card.title,font,text_box.right-text_box.left,max as usize);
                            for (i,line) in lines.iter().enumerate(){text(dc,rect(text_box.left,text_box.top+i as i32*fh,text_box.right-text_box.left,fh),line,font,ink,LEFT);}
                            if card.kind=="Link"{self.line(dc,self.area(11,13+lines.len()as i32*15,w-22,15),&card.meta,2,accent,LEFT);}
                        }
                        self.ico(dc,10,h-23,11,card.icon,muted,face);
                        let font=self.fonts.get()[2];
                        let label_width=self.dp(chrome::label_width(dc,&card.kind,font,muted))+2;
                        let time_width=self.dp(chrome::label_width(dc,&card.stamp,font,muted))+2;
                        let available=w-5-card.actions().len() as i32*25-4-24;
                        let mut time_x=24;
                        if available>=label_width+5+time_width{
                            self.line(dc,self.area(24,h-26,label_width,16),&card.kind,2,muted,LEFT);
                            time_x+=label_width+5;
                        }
                        if available-(time_x-24)>=time_width{
                            self.line(dc,self.area(time_x,h-26,time_width,16),&card.stamp,2,muted,LEFT);
                        }
                    }
                    "downloads"=>{
                        if let Some(Some(pic))=self.pictures.borrow().get(&card.image){pic.draw(dc,self.area(2,2,43,h-4),true,face)}else{self.ico(dc,13,(h-24)/2,24,card.icon,muted,face)}
                        self.line(dc,self.area(48,10,w-110,20),&card.title,1,term,LEFT);
                        self.line(dc,self.area(48,32,w-110,17),&card.meta,2,muted,LEFT);
                    }
                    _=>{
                        if let Some(Some(pic))=self.pictures.borrow().get(&card.image){pic.draw(dc,self.area(6,9,32,h-18),false,face)}else{self.ico(dc,9,(h-26)/2,26,card.icon,if card.kind=="Folder"{accent}else{muted},face);}
                        let kind=if card.section=="files"{format!("{}   {}",card.kind.to_uppercase(),if card.stored{"Saved copy"}else{"Link"})}else{card.kind.to_uppercase()};
                        self.line(dc,self.area(44,10,w-70,15),&kind,2,muted,LEFT);
                        self.line(dc,self.area(44,27,w-51,20),&card.title,1,term,LEFT);
                        self.line(dc,self.area(44,47,w-51,15),&card.meta,2,muted,LEFT);
                    }
                }
                unsafe{RestoreDC(dc,saved);}
                if focus{unsafe{DrawFocusRect(dc,&inset(r,self.px(3)));}}
            }else if let Some((action,glyph,_))=card.actions().get(part-1){
                let active=*action=="pin"&&card.pinned;
                let danger=if bg&255>150{0x2d23b4}else{0x8b8bff};
                let color=if disabled{mix(field,muted,88)}else if hovered&&*action=="remove"{danger}else if active{accent}else if hovered{ink}else{muted};
                let base=if active{mix(field,accent,29)}else if hovered{mix(field,color,23)}else if shelf(card.section){bg}else{field};
                let outline=if focus{accent}else if shelf(card.section){edge}else{base};
                fill(dc,r,field);panel(dc,r,self.px(6),base,outline);let side=self.px(14);symbol(dc,r.left+(r.right-r.left-side)/2,r.top+(r.bottom-r.top-side)/2,side,*glyph,color,base);
            }
            return
        }
        let page=self.page.get();let mut glyph=None;let mut face=field;let mut border=edge;let mut color=muted;let mut rad=7;let mut font=2;
        let caption=match id{
            x if (FILTER..FILTER+6).contains(&x)=>{
                let idx=(x-FILTER)as usize;rad=16;
                if idx==self.filter.get(){face=ink;color=bg;border=ink;}
                if page=="clipboard"{glyph=Some([Symbol::Clipboard,Symbol::Type,Symbol::Link,Symbol::Image,Symbol::Pin][idx]);CLIP_FILTERS[idx].into()}else{format!("{}  {}",SHELF_FILTERS[idx],self.counts.get()[idx])}
            }
            EXTRA_FILTERS=>{
                if self.filter.get()>=self.hidden_filter.get(){face=ink;color=bg;border=ink;}
                rad=16;glyph=Some(Symbol::More);String::new()
            }
            CLEAR=>{face=bg;glyph=Some(Symbol::Trash);font=0;if self.dp(r.right-r.left)<50{String::new()}else{if page=="clipboard"{"Clear unpinned"}else{"Clear history"}.into()}}
            TOGGLE|KIND|CHOOSE|ADD|FILES|FOLDER|CANCEL=>{
                font=1;
                if id==ADD{face=accent;color=if bg&255>150{0xffffff}else{0x171307};border=face;}
                else if id==CANCEL{color=ink;}
                else{face=mix(bg,accent,23);color=accent;border=mix(bg,accent,105);}
                glyph=match id{
                    CHOOSE=>Some(if self.app.get(){Symbol::FolderOpen}else{Symbol::Clipboard}),
                    CANCEL=>None,ADD if self.quick.editing.get().is_some()=>Some(Symbol::Save),
                    FILES if self.dp(r.right)<45=>Some(Symbol::File),
                    FOLDER if self.dp(r.right)<45=>Some(Symbol::Folder),
                    _=>Some(Symbol::Plus),
                };
                match id{
                    TOGGLE=>"App".into(),KIND=>"Link".into(),
                    FILES|FOLDER if self.dp(r.right)<45=>String::new(),
                    FILES=>"Files".into(),FOLDER=>"Folder".into(),
                    _=>window_text(di.hwndItem,32),
                }
            }
            DOWNLOADS=>{face=bg;glyph=Some(Symbol::Download);String::new()}
            CLEAR_QUERY=>{border=field;glyph=Some(Symbol::Close);String::new()}
            _=>String::new(),
        };
        if disabled{face=mix(bg,face,115);color=mix(bg,color,115);border=mix(bg,border,115);}else if hovered{face=mix(face,color,18);}
        fill(dc,r,if id==CLEAR_QUERY{field}else{bg});panel(dc,r,self.px(rad),face,if focus{accent}else{border});
        self.caption(dc,r,&caption,glyph,font,color,face);
    }
}

fn lines(dc:HDC,s:&str,font:HFONT,max_width:i32,max:usize)->Vec<String>{
    // DrawTextW does not wrap long URLs. Break at CSS word boundaries first,
    // splitting overlong tokens at character boundaries only when necessary.
    let mut result=Vec::new();
    for paragraph in s.lines(){
        let mut line=String::new();
        for word in paragraph.split_whitespace(){
            let candidate=if line.is_empty(){word.to_owned()}else{format!("{line} {word}")};
            if chrome::width(dc,&candidate,font)<=max_width{line=candidate;continue}
            if !line.is_empty(){result.push(std::mem::take(&mut line));if result.len()>=max{return result}}
            if chrome::width(dc,word,font)<=max_width{line.push_str(word);continue}
            for c in word.chars(){let prev=line.len();line.push(c);
                if prev>0&&chrome::width(dc,&line,font)>max_width{
                    line.truncate(prev);result.push(std::mem::take(&mut line));if result.len()>=max{return result}line.push(c);
                }
            }
        }
        result.push(line);if result.len()>=max{break}
    }
    result
}

pub(super) unsafe fn print_children(h:HWND,dc:HDC){
    let top=GetTopWindow(h);if top.is_null(){return}
    let mut child=GetWindow(top,GW_HWNDLAST);
    while !child.is_null(){
        if on(child){
            let mut r=RECT::default();GetWindowRect(child,&mut r);let mut origin=POINT{x:r.left,y:r.top};ScreenToClient(h,&mut origin);
            let save=SaveDC(dc);
            if IntersectClipRect(dc,origin.x,origin.y,origin.x+r.right-r.left,origin.y+r.bottom-r.top)!=windows_sys::Win32::Graphics::Gdi::NULLREGION{
                OffsetViewportOrgEx(dc,origin.x,origin.y,null_mut());
                SendMessageW(child,WM_PRINT,dc as _,(PRF_CLIENT|PRF_NONCLIENT|PRF_CHILDREN)as _);
            }
            RestoreDC(dc,save);
        }
        child=GetWindow(child,GW_HWNDPREV);
    }
}
