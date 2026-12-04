//! Edit list prefixes in RichEdit character coordinates. Replacing only a prefix
//! preserves styled runs and embedded OLE objects in the rest of each paragraph.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format { Bold, Italic, Underline, Strike, Bullet, Number, Checklist }

pub(crate) const TOOLS: [(Format, &str, &str); 7] = [
    (Format::Bold, "Bold", "B"), (Format::Italic, "Italic", "𝑰"),
    (Format::Underline, "Underline", "U̲"), (Format::Strike, "Strikethrough", "S̶"),
    (Format::Bullet, "Bulleted list", "•"), (Format::Number, "Numbered list", "1."),
    (Format::Checklist, "Checklist", "☐"),
];

struct Marker { kind: Format, length: usize, number: u32 }

fn marker(line: &[u16]) -> Option<Marker> {
    let (kind, length, number) = match line {
        [0x2022,32,..] => (Format::Bullet,2,0),
        [0x2610|0x2611,32,..] => (Format::Checklist,2,0),
        _ => {
            let digits = line.iter().take_while(|c| (48..=57).contains(*c)).count();
            if digits == 0 || line.get(digits..digits+2) != Some(&[46,32]) { return None; }
            let number = String::from_utf16_lossy(&line[..digits]).parse().ok()?;
            (Format::Number,digits+2,number)
        }
    };
    Some(Marker { kind, length, number })
}

fn prefix(kind: Format, number: u32) -> String {
    match kind {
        Format::Number => format!("{number}. "),
        Format::Bullet => "• ".into(),
        Format::Checklist => "☐ ".into(),
        _ => unreachable!(),
    }
}
fn line_start(text: &[u16], cp: usize) -> usize {
    text[..cp.min(text.len())].iter().rposition(|c| *c == 13).map_or(0, |i| i+1)
}

fn replace(h: HWND, start: usize, end: usize, new: &str) {
    select(h,start,end);
    unsafe { SendMessageW(h, EM_REPLACESEL_, 1, wide(new).as_ptr() as _); }
}

pub(super) fn grouped(h: HWND, edit: impl FnOnce()) {
    let doc=interface(h).ok().and_then(|ole|ole.cast::<ITextDocument>().ok())
        .filter(|doc| unsafe { doc.BeginEditCollection().is_ok() });
    edit();
    if let Some(doc)=doc { unsafe { let _=doc.EndEditCollection(); } }
}

// Renumber consecutive items below an insertion from the bottom up so that
// crossing a digit boundary (9 to 10) does not invalidate later positions.
fn renumber_following(h: HWND, text: &[u16], line: usize, mut next: u32) {
    let mut edits=Vec::new();
    let mut cp=line;
    while let Some(end)=text[cp..].iter().position(|c| *c==13) {
        cp+=end+1;
        let Some(m)=marker(&text[cp..]).filter(|m|m.kind==Format::Number) else {break;};
        if m.number!=next { edits.push((cp,m.length,next)); }
        next=next.saturating_add(1);
    }
    for (cp,length,number) in edits.into_iter().rev() {
        replace(h,cp,cp+length,&prefix(Format::Number,number));
    }
}

impl Controls {
    pub(crate) fn apply_format(&self, tool: Format) {
        let mask = match tool {
            Format::Bold => CFM_BOLD, Format::Italic => CFM_ITALIC, Format::Underline => CFM_UNDERLINE,
            Format::Strike => CFM_STRIKEOUT, _ => CFM_MASK(0),
        };
        if mask.0 != 0 {
            let mut fmt = CHARFORMATW { cbSize:size_of::<CHARFORMATW>() as _, ..Default::default() };
            unsafe {
                SendMessageW(self.editor,EM_GETCHARFORMAT,SCF_SELECTION as _,&mut fmt as *mut _ as _);
                let on = fmt.dwMask.0 & fmt.dwEffects.0 & mask.0 != 0;
                fmt.dwMask = mask;
                fmt.dwEffects = CFE_EFFECTS(if on { 0 } else { mask.0 });
                self.input.formatted.set(true);
                SendMessageW(self.editor,EM_SETCHARFORMAT,SCF_SELECTION as _,&fmt as *const _ as _);
            }
            return;
        }
        let h = self.editor;
        let text = raw_text(h);
        let (mut a, mut b) = selection(h);
        let first = line_start(&text,a);
        let mut lines = vec![first];
        for cp in first..b.saturating_sub(1).min(text.len()) {
            if text[cp] == 13 { lines.push(cp+1); }
        }
        let clear = lines.iter().all(|&cp| marker(&text[cp..]).is_some_and(|m| m.kind == tool));
        let first_number = first.checked_sub(1)
            .and_then(|prev| marker(&text[line_start(&text,prev)..first]))
            .filter(|m|m.kind==Format::Number).map_or(1,|m|m.number.saturating_add(1));
        grouped(h, || {
            if !clear && tool==Format::Number {
                renumber_following(h,&text,*lines.last().unwrap(),first_number.saturating_add(lines.len() as u32));
            }
            for (index, &cp) in lines.iter().enumerate().rev() {
                let existing=marker(&text[cp..]);
                if !clear && tool==Format::Checklist && existing.as_ref().is_some_and(|m|m.kind==tool) {continue;}
                let old=existing.map_or(0,|m|m.length);
                let new=if clear {String::new()} else {prefix(tool,first_number.saturating_add(index as u32))};
                let length=new.encode_utf16().count();
                let shift=|pos:usize| if pos<cp {pos} else {cp+length+pos.saturating_sub(cp+old)};
                replace(h,cp,cp+old,&new);
                a=shift(a); b=shift(b);
            }
            select(h,a,b);
        });
    }
}

pub(super) fn enter(h: HWND) -> bool {
    let (a,b) = selection(h);
    if a!=b { return false; }
    let text = raw_text(h);
    let start = line_start(&text,a);
    let line = text[start..].split(|c|*c==13).next().unwrap_or_default();
    let Some(m) = marker(line) else { return false; };
    if a < start+m.length { return false; }
    if line.len()==m.length { replace(h,start,a,""); }
    else {
        let next=m.number.saturating_add(1);
        grouped(h, || {
            if m.kind==Format::Number {renumber_following(h,&text,start,next.saturating_add(1));}
            replace(h,a,a,&format!("\r{}",prefix(m.kind,next)));
        });
    }
    true
}

pub(super) fn toggle_check(h: HWND, cp: usize) -> bool {
    let text=raw_text(h);
    let start=line_start(&text,cp);
    if !marker(&text[start..]).is_some_and(|m|m.kind==Format::Checklist) { return false; }
    let (a,b)=selection(h);
    replace(h,start,start+1,if text[start]==0x2610 {"☑"} else {"☐"});
    select(h,a,b);
    true
}

pub(super) unsafe fn checkbox_at(h: HWND, lp:isize) -> Option<usize> {
    use windows_sys::Win32::Foundation::POINT;
    let point=POINT{x:lp as i16 as i32,y:(lp>>16) as i16 as i32};
    let cp=SendMessageW(h,0xd7,0,&point as *const _ as _).max(0) as usize; // EM_CHARFROMPOS
    let from=cp.saturating_sub(2);
    let mut nearby=[0u16;6];
    let range=TEXTRANGEW{chrg:CHARRANGE{cpMin:from as _,cpMax:(cp+2) as _},lpstrText:windows::core::PWSTR(nearby.as_mut_ptr())};
    let count=SendMessageW(h,EM_GETTEXTRANGE,0,&range as *const _ as _).clamp(0,4) as usize;
    let index=(0..count).find(|&i| matches!(nearby[i],0x2610|0x2611) && (from+i==0 || i>0 && nearby[i-1]==13))?;
    let start=from+index;
    let mut left=POINT::default();
    let mut right=POINT::default();
    SendMessageW(h,0xd6,&mut left as *mut _ as _,start as _); // EM_POSFROMCHAR
    SendMessageW(h,0xd6,&mut right as *mut _ as _,(start+1) as _);
    (point.x>=left.x && point.x<right.x && point.y>=left.y &&
        point.y<left.y+(right.x-left.x)*2).then_some(start)
}
